//! Full screen on a desktop of its own, as on macOS: on a floating workspace a window that goes
//! full screen moves to a new desktop just after the one it left, and the view slides to it.
//! When it leaves full screen it moves back and the view slides home. A full-screen desktop
//! that has become empty, because its window left or closed, goes away once the view is off it.

use super::{Location, Shell, monitor::Monitor, workspace::Workspace};
use crate::{layout::WorkspaceMode, shell::tile::WindowState, utils::id::WindowId};

impl Shell {
    pub fn set_fullscreen_desktops(&mut self, enabled: bool) {
        self.fullscreen_desktops = enabled;
    }

    /// What the green title-bar button does to window `id`: full screen on a desktop of its
    /// own where that is on, as on a Mac; otherwise it fills the screen and keeps the bar.
    pub fn green_button_state(&self, id: WindowId) -> WindowState {
        let floating = self
            .location(id)
            .and_then(|location| self.workspace(location))
            .is_some_and(|workspace| {
                workspace.mode() == WorkspaceMode::Floating || workspace.fullscreen_home().is_some()
            });
        if self.fullscreen_desktops && floating {
            WindowState::Fullscreen
        } else {
            WindowState::Maximized
        }
    }

    /// Follows a window from `before` to `after`: onto its own desktop as it goes full screen,
    /// back home as it leaves.
    pub(super) fn follow_fullscreen(
        &mut self,
        id: WindowId,
        before: WindowState,
        after: WindowState,
    ) {
        match (
            before == WindowState::Fullscreen,
            after == WindowState::Fullscreen,
        ) {
            (false, true) => self.enter_fullscreen_desktop(id),
            (true, false) => self.leave_fullscreen_desktop(id),
            _ => {}
        }
    }

    fn enter_fullscreen_desktop(&mut self, id: WindowId) {
        let Some(location) = self.location(id) else {
            return;
        };
        let wants_own_desktop = self.fullscreen_desktops
            && self.workspace(location).is_some_and(|workspace| {
                workspace.mode() == WorkspaceMode::Floating && workspace.fullscreen_home().is_none()
            });
        let Some(index) = self
            .monitor_by_id(location.output)
            .and_then(|monitor| monitor.index_of(location.workspace))
            .filter(|_| wants_own_desktop)
        else {
            return;
        };
        let after = index + 1;
        let created = self.each_linked_monitor(location.output, |monitor| {
            (
                monitor.id(),
                monitor.insert_workspace(after, WorkspaceMode::Floating),
            )
        });
        let Some(&(_, desktop)) = created
            .iter()
            .find(|(output, _)| *output == location.output)
        else {
            return;
        };
        let destination = Location {
            output: location.output,
            workspace: desktop,
        };
        if let Some(workspace) = self.workspace_mut(destination) {
            workspace.set_fullscreen_home(Some(location.workspace));
        }
        if self.move_tile(id, destination) {
            if let Some(workspace) = self.workspace_mut(destination) {
                workspace.focus_window(id);
            }
            self.activate_index(location.output, after);
            tracing::info!(window = %id, desktop = after, "full screen on a desktop of its own");
        }
    }

    fn leave_fullscreen_desktop(&mut self, id: WindowId) {
        let Some(location) = self.location(id) else {
            return;
        };
        let Some(home) = self
            .workspace(location)
            .and_then(Workspace::fullscreen_home)
        else {
            return;
        };
        let Some(home_index) = self
            .monitor_by_id(location.output)
            .and_then(|monitor| monitor.index_of(home))
        else {
            return;
        };
        let destination = Location {
            output: location.output,
            workspace: home,
        };
        if self.move_tile(id, destination) {
            if let Some(workspace) = self.workspace_mut(destination) {
                workspace.focus_window(id);
            }
            self.activate_index(location.output, home_index);
            tracing::info!(window = %id, desktop = home_index, "back from full screen");
        }
    }

    /// Takes away each full-screen desktop that has nothing left on it. One still on screen
    /// first slides back to where its window came from; it goes once the slide is over.
    pub(super) fn close_empty_fullscreen_desktops(&mut self) {
        let vacated: Vec<(Location, usize, bool)> = self
            .monitors
            .iter()
            .filter(|monitor| !monitor.is_switching() && !monitor.is_swiping())
            .flat_map(|monitor| vacated_desktops(monitor))
            .collect();
        for (desktop, return_to, on_screen) in vacated {
            if on_screen {
                self.activate_index(desktop.output, return_to);
            } else {
                self.remove_workspace(desktop.output, desktop.workspace);
            }
        }
    }
}

/// The empty full-screen desktops on `monitor`, the index to return to from each, and whether
/// it is the one on screen.
fn vacated_desktops(monitor: &Monitor) -> Vec<(Location, usize, bool)> {
    monitor
        .workspaces()
        .iter()
        .enumerate()
        .filter_map(|(index, workspace)| {
            let home = workspace.fullscreen_home()?;
            if !workspace.is_empty() || !workspace.closing().is_empty() {
                return None;
            }
            let return_to = monitor
                .index_of(home)
                .unwrap_or_else(|| index.saturating_sub(1));
            let location = Location {
                output: monitor.id(),
                workspace: workspace.id(),
            };
            Some((location, return_to, monitor.active_index() == index))
        })
        .collect()
}
