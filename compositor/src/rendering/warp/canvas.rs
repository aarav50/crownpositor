//! The decorated window, painted into a texture a warp can bend.

use std::{collections::HashMap, mem};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, Frame, Offscreen, Renderer, Texture,
            damage::OutputDamageTracker,
            element::{Id, Kind, RenderElement},
            gles::{GlesRenderer, GlesTexture},
            utils::CommitCounter,
        },
    },
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};

use crate::{
    rendering::{
        corners::CornerMemory,
        morph::{Content, morph_elements},
        rounded::GlesDecorator,
        surface_tree::transformed_surface_elements,
        warp::{WarpRequest, carried::CarriedIcons},
    },
    shell::{morph::Morph, tile::Tile},
    utils::id::WindowId,
};

/// Transparent border round the window, physical pixels: the edges a warp
/// bends are then filtered against it instead of cut off hard.
const PAD: i32 = 2;
const TRANSPARENT: [f32; 4] = [0.0; 4];
/// Copies of the canvas, each half the size of the one before, that a blur reads instead of
/// mipmaps: the GPU draws them, where some drivers build mipmaps on the CPU.
pub const BLUR_LEVELS: usize = 6;

/// One output's canvases, kept only while a warp draws from them, and the
/// launcher icons its morphs carry.
#[derive(Debug, Default)]
pub struct WarpCanvases {
    canvases: HashMap<WindowId, Canvas>,
    pub(super) carried: CarriedIcons,
}

#[derive(Debug)]
struct Canvas {
    texture: GlesTexture,
    id: Id,
    commit: CommitCounter,
    painted: bool,
    used: bool,
    /// What the texture shows: each element drawn into it and the commit it was at.
    drawn_from: Option<ContentKey>,
    /// The half-size copies, smallest last; made again with the texture.
    levels: Vec<GlesTexture>,
}

/// The elements a canvas was painted from, each at its commit. The same key twice means the
/// window looks the same, and the texture and its mipmaps can be kept.
type ContentKey = Vec<(Id, CommitCounter)>;

/// A canvas ready to draw from this frame.
#[derive(Debug, Clone)]
pub struct Painted {
    pub texture: GlesTexture,
    /// The texture halved again and again: [`BLUR_LEVELS`] copies, smallest last.
    pub levels: Vec<GlesTexture>,
    pub id: Id,
    pub commit: CommitCounter,
    /// Where the canvas covers the window at rest, padding included:
    /// output-local physical pixels.
    pub rect: Rectangle<f64, Physical>,
}

impl WarpCanvases {
    /// Lets go of the canvases no warp drew from last frame.
    pub fn begin_frame(&mut self) {
        self.canvases
            .retain(|_, canvas| mem::take(&mut canvas.used));
        self.carried.begin_frame();
    }

    /// The window `request` names, painted as it stands. A live window is
    /// repainted every frame so a playing video keeps playing; a closed one's
    /// last frame is painted once.
    pub(super) fn paint(
        &mut self,
        gles: &mut GlesRenderer,
        request: &mut WarpRequest<'_, '_>,
    ) -> Option<Painted> {
        let scale = request.scale;
        let animated = request.tile.render_rect();
        let window = Rectangle::new(animated.loc + request.offset, animated.size);
        let size = window.size.to_physical_precise_round(scale) + Size::from((2 * PAD, 2 * PAD));
        let buffer = Size::<i32, BufferCoords>::from((size.w, size.h));

        let canvas = self.sized(gles, request.tile.id(), buffer)?;
        if matches!(request.content, Content::Live) || !canvas.painted {
            render_window(
                gles,
                &mut canvas.texture,
                &mut canvas.drawn_from,
                &mut canvas.levels,
                request,
                size,
                animated.loc,
            )?;
            canvas.painted = true;
        }

        let origin = window.loc.to_physical_precise_round(scale) - Point::from((PAD, PAD));
        Some(canvas.drawn(Rectangle::new(origin, size).to_f64()))
    }

    /// `tile`'s client content alone, at the size the client last drew it,
    /// to be drawn over `rect`.
    pub(super) fn paint_content(
        &mut self,
        gles: &mut GlesRenderer,
        tile: &Tile,
        scale: Scale<f64>,
        rect: Rectangle<i32, Physical>,
    ) -> Option<Painted> {
        let size = tile
            .window()
            .geometry()
            .size
            .to_physical_precise_round(scale);
        if size.is_empty() {
            return None;
        }
        let canvas = self.sized(gles, tile.id(), (size.w, size.h).into())?;
        render_content(
            gles,
            &mut canvas.texture,
            &mut canvas.drawn_from,
            &mut canvas.levels,
            tile,
            size,
            scale,
        )?;
        Some(canvas.drawn(rect.to_f64()))
    }

    /// `window`'s canvas, reallocated when it is not `size` texels big.
    fn sized(
        &mut self,
        gles: &mut GlesRenderer,
        window: WindowId,
        size: Size<i32, BufferCoords>,
    ) -> Option<&mut Canvas> {
        if self
            .canvases
            .get(&window)
            .is_none_or(|canvas| canvas.texture.size() != size)
        {
            let texture = gles.create_buffer(Fourcc::Abgr8888, size).ok()?;
            let id = self
                .canvases
                .get(&window)
                .map_or_else(Id::new, |canvas| canvas.id.clone());
            self.canvases.insert(
                window,
                Canvas {
                    texture,
                    id,
                    commit: CommitCounter::default(),
                    painted: false,
                    used: false,
                    drawn_from: None,
                    levels: Vec::new(),
                },
            );
        }
        self.canvases.get_mut(&window)
    }
}

impl Canvas {
    fn drawn(&mut self, rect: Rectangle<f64, Physical>) -> Painted {
        self.used = true;
        self.commit.increment();
        Painted {
            texture: self.texture.clone(),
            levels: self.levels.clone(),
            id: self.id.clone(),
            commit: self.commit,
            rect,
        }
    }
}

/// Draws the window at rest, frame and all, with its top left `PAD` into
/// `texture`. Glass is left out: there is no scene behind a canvas to blur.
fn render_window(
    gles: &mut GlesRenderer,
    texture: &mut GlesTexture,
    drawn_from: &mut Option<ContentKey>,
    levels: &mut Vec<GlesTexture>,
    request: &mut WarpRequest<'_, '_>,
    size: Size<i32, Physical>,
    at: Point<f64, Logical>,
) -> Option<()> {
    let scale = request.scale;
    let pad = f64::from(PAD) / scale.x;
    let offset = Point::<f64, Logical>::from((pad, pad)) - at;

    let mut corners = CornerMemory::default();
    let mut canvases = WarpCanvases::default();
    let mut decorator = GlesDecorator::new(None, &mut corners, &mut canvases);
    let mut elements = Vec::new();
    morph_elements(
        &mut elements,
        request.shell,
        request.tile,
        &Morph::resting(),
        request.content,
        gles,
        &mut decorator,
        scale,
        offset,
        request.radius,
        request.style,
    );

    fill(gles, texture, drawn_from, levels, &elements, size, scale)
}

/// Draws the client's surfaces with its window geometry's corner at the
/// texture's.
fn render_content(
    gles: &mut GlesRenderer,
    texture: &mut GlesTexture,
    drawn_from: &mut Option<ContentKey>,
    levels: &mut Vec<GlesTexture>,
    tile: &Tile,
    size: Size<i32, Physical>,
    scale: Scale<f64>,
) -> Option<()> {
    let origin = Point::default()
        - tile
            .window()
            .geometry()
            .loc
            .to_physical_precise_round(scale);
    let elements =
        transformed_surface_elements(gles, tile.surface(), origin, scale, 1.0, Kind::Unspecified);
    fill(gles, texture, drawn_from, levels, &elements, size, scale)
}

/// Replaces `texture` with `elements`, then draws its half-size copies. When
/// the elements are the ones the texture was painted from, at the same
/// commits, nothing is drawn: a window that shrinks into the dock or blurs
/// while it resizes mostly does not change from one frame to the next. The
/// copies stand in for mipmaps, which some GPU drivers build on the CPU,
/// every frame, and make animations stutter.
fn fill<E: RenderElement<GlesRenderer>>(
    gles: &mut GlesRenderer,
    texture: &mut GlesTexture,
    drawn_from: &mut Option<ContentKey>,
    levels: &mut Vec<GlesTexture>,
    elements: &[E],
    size: Size<i32, Physical>,
    scale: Scale<f64>,
) -> Option<()> {
    let key: ContentKey = elements
        .iter()
        .map(|element| (element.id().clone(), element.current_commit()))
        .collect();
    if drawn_from.as_ref() == Some(&key) {
        return Some(());
    }
    let mut target = gles.bind(texture).ok()?;
    OutputDamageTracker::new(size, scale, Transform::Normal)
        .render_output(gles, &mut target, 0, elements, TRANSPARENT)
        .ok()?;
    drop(target);
    halve(gles, texture, levels)?;
    *drawn_from = Some(key);
    Some(())
}

/// Draws `texture` into `levels`, each copy half the size of the one before. A linear-filtered
/// draw at half size averages each two by two texels, as a mipmap level does.
fn halve(
    gles: &mut GlesRenderer,
    texture: &GlesTexture,
    levels: &mut Vec<GlesTexture>,
) -> Option<()> {
    let mut source = texture.clone();
    for level in 0..BLUR_LEVELS {
        let size = source.size();
        let half = Size::<i32, BufferCoords>::from(((size.w / 2).max(1), (size.h / 2).max(1)));
        if levels.get(level).is_none_or(|copy| copy.size() != half) {
            let copy = gles.create_buffer(Fourcc::Abgr8888, half).ok()?;
            levels.truncate(level);
            levels.push(copy);
        }
        let area = Rectangle::from_size(Size::<i32, Physical>::from((half.w, half.h)));
        let mut target = gles.bind(&mut levels[level]).ok()?;
        let mut frame = gles
            .render(&mut target, area.size, Transform::Normal)
            .ok()?;
        frame.clear(TRANSPARENT.into(), &[area]).ok()?;
        frame
            .render_texture_from_to(
                &source,
                Rectangle::from_size(size).to_f64(),
                area,
                &[area],
                &[],
                Transform::Normal,
                1.0,
                None,
                &[],
            )
            .ok()?;
        // The next copy and the warp draw on this same context, which keeps the order of its
        // commands, so there is no fence to wait for.
        let _in_order = frame.finish().ok()?;
        drop(target);
        source = levels[level].clone();
    }
    levels.truncate(BLUR_LEVELS);
    Some(())
}
