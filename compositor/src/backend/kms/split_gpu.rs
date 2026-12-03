//! Support for SoCs where the display controller and the GPU are separate DRM
//! devices (Apple silicon: `apple-drm` drives the panel, the GPU has only a
//! render node). The compositor scans out on the display device and renders
//! on the GPU render node.

use std::path::{Path, PathBuf};

use smithay::backend::drm::{DrmNode, NodeType};

/// True when the card node has at least one connector in sysfs, so it can
/// drive a display.
pub fn has_connectors(node: DrmNode) -> bool {
    let card_name = format!("card{}", node.minor());
    let connector_prefix = format!("{card_name}-");
    std::fs::read_dir(Path::new("/sys/class/drm").join(&card_name))
        .map(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&connector_prefix)
            })
        })
        .unwrap_or(false)
}

pub fn own_render_node(node: DrmNode) -> Option<DrmNode> {
    node.node_with_type(NodeType::Render).and_then(Result::ok)
}

/// The display node and the render node to use. When the boot GPU cannot
/// drive a display, a GPU that can becomes the display node, and the boot
/// GPU keeps rendering if the display device has no render node.
pub fn select_display_and_render(boot_gpu: DrmNode, all_gpus: &[PathBuf]) -> (DrmNode, DrmNode) {
    let boot_render_node = own_render_node(boot_gpu).unwrap_or(boot_gpu);
    if has_connectors(boot_gpu) {
        return (boot_gpu, boot_render_node);
    }
    let display_node = all_gpus
        .iter()
        .filter_map(|path| DrmNode::from_path(path).ok())
        .find(|node| *node != boot_gpu && has_connectors(*node));
    match display_node {
        Some(display_node) => {
            let render_node = own_render_node(display_node).unwrap_or(boot_render_node);
            (display_node, render_node)
        }
        None => (boot_gpu, boot_render_node),
    }
}
