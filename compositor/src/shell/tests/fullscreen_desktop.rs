//! The desktops made for full-screen windows: inserting one keeps the desktop on screen where
//! it is, and one left empty is taken away, or slid off first when it is on screen.

use anyhow::Context;
use smithay::output::Output;

use super::Fixture;
use crate::{layout::WorkspaceMode, utils::id::OutputId};

fn three_desktops() -> anyhow::Result<(Fixture, Output, OutputId)> {
    let mut fixture = Fixture::new()?;
    let output = fixture.plug("DP-1", (1920, 1080));
    let id = fixture.monitor(&output)?.id();
    fixture
        .shell
        .create_workspace(id)
        .context("second desktop")?;
    fixture
        .shell
        .create_workspace(id)
        .context("third desktop")?;
    Ok((fixture, output, id))
}

#[test]
fn inserting_before_the_desktop_on_screen_keeps_it_on_screen() -> anyhow::Result<()> {
    let (mut fixture, output, id) = three_desktops()?;
    fixture.shell.activate_index(id, 1);
    let on_screen = fixture.monitor(&output)?.active().id();
    let monitor = fixture.shell.monitor_by_id_mut(id).context("monitor")?;
    monitor.insert_workspace(0, WorkspaceMode::Floating);
    let monitor = fixture.monitor(&output)?;
    assert_eq!(monitor.workspaces().len(), 4);
    assert_eq!(monitor.active().id(), on_screen);
    assert_eq!(monitor.active_index(), 2);
    Ok(())
}

#[test]
fn an_empty_fullscreen_desktop_off_screen_goes_away() -> anyhow::Result<()> {
    let (mut fixture, output, id) = three_desktops()?;
    let home = fixture.monitor(&output)?.workspaces()[0].id();
    let monitor = fixture.shell.monitor_by_id_mut(id).context("monitor")?;
    monitor.workspaces_mut()[2].set_fullscreen_home(Some(home));
    fixture.shell.refresh();
    assert_eq!(fixture.monitor(&output)?.workspaces().len(), 2);
    Ok(())
}

#[test]
fn an_empty_fullscreen_desktop_on_screen_slides_home_first() -> anyhow::Result<()> {
    let (mut fixture, output, id) = three_desktops()?;
    let home = fixture.monitor(&output)?.workspaces()[0].id();
    let monitor = fixture.shell.monitor_by_id_mut(id).context("monitor")?;
    monitor.workspaces_mut()[1].set_fullscreen_home(Some(home));
    fixture.shell.activate_index(id, 1);
    let monitor = fixture.shell.monitor_by_id_mut(id).context("monitor")?;
    monitor.switch_mut().snap_to(1);
    fixture.shell.refresh();
    let monitor = fixture.monitor(&output)?;
    assert_eq!(
        monitor.active_index(),
        0,
        "the view goes back to the home desktop"
    );
    assert_eq!(
        monitor.workspaces().len(),
        3,
        "the desktop stays until the slide is over"
    );
    Ok(())
}
