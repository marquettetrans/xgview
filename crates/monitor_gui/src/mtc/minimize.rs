//! F10: a minimized viewer lets its streams go and gives its memory back.
//!
//! Stock XGView keeps every channel streaming and decoding while its window is
//! minimized; only the drawing stops. On a pilothouse PC that is already short
//! of memory, a wall nobody can see is better parked. After a short grace - a
//! window minimized and restored within it drops nothing - the wall is
//! suspended through the same scheduler switch the blackout schedule uses, so
//! the channels are parked exactly the way a blank parks them, and the same
//! scheduler diff brings back what the grid shows once the window is restored.
//! A few seconds after parking, the process's working set is trimmed, so the
//! pages the channel workers freed go back to the system at once instead of
//! waiting for memory pressure.
//!
//! The state lives in egui's per-context data rather than in the app struct,
//! so the only upstream hook is the one call in `update_blackout`.

use std::time::Duration;

/// How long the window has to stay minimized before the wall is parked.
pub const GRACE_SECS: f64 = 10.0;

/// How long after parking the working set is trimmed: the channel workers free
/// their decoders and frame pools on their own threads, after the park.
#[cfg_attr(not(windows), allow(dead_code))]
const TRIM_AFTER: Duration = Duration::from_secs(3);

/// While minimized and not yet parked, how often a frame is asked for, so the
/// grace runs out on time even though a minimized window is not drawn.
const TICK_WHILE_MINIMIZED: Duration = Duration::from_millis(500);

/// What one frame's look at the window changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    Paused,
    Resumed,
}

/// The pause, between frames.
#[derive(Debug, Clone, Default)]
pub struct MinimizePause {
    /// When the window was first seen minimized; `None` while it is not.
    since: Option<f64>,
    paused: bool,
}

impl MinimizePause {
    /// Takes one frame's view: whether the window is minimized and the
    /// program's clock in seconds. Returns whether the wall should be parked,
    /// and what changed on this frame.
    pub fn update(&mut self, minimized: bool, now: f64, grace: f64) -> (bool, Change) {
        if !minimized {
            self.since = None;
            if self.paused {
                self.paused = false;
                return (false, Change::Resumed);
            }
            return (false, Change::None);
        }
        let since = match self.since {
            // A clock that went backwards restarts the grace rather than
            // leaving the wall up until the old start comes round again.
            Some(since) if since <= now => since,
            _ => {
                self.since = Some(now);
                now
            }
        };
        if !self.paused && now - since >= grace {
            self.paused = true;
            return (true, Change::Paused);
        }
        (self.paused, Change::None)
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }
}

/// Called once per frame from `update_blackout`, before the scheduler is told
/// whether the wall is suspended. Returns whether the wall should be parked
/// because the window is minimized.
pub fn tick(ctx: &egui::Context, now: f64) -> bool {
    let minimized = ctx.input(|input| input.viewport().minimized).unwrap_or(false);
    let id = egui::Id::new("mtc::minimize");
    let (park, change) = ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<MinimizePause>(id).update(minimized, now, GRACE_SECS)
    });
    match change {
        Change::Paused => {
            tracing::info!(target: "xgview::mtc", grace_secs = GRACE_SECS, "window minimized: streams parked");
            trim_working_set_later();
        }
        Change::Resumed => tracing::info!(target: "xgview::mtc", "window restored: streams resume"),
        Change::None => {}
    }
    if minimized && !park {
        tracing::debug!(target: "xgview::mtc", now, "frame while minimized");
        ctx.request_repaint_after(TICK_WHILE_MINIMIZED);
    }
    park
}

/// Asks Windows to take every page it can out of the process's working set,
/// a few seconds from now. Pages still in use fault back in on demand; the
/// rest return to the system.
fn trim_working_set_later() {
    #[cfg(windows)]
    {
        let spawned = std::thread::Builder::new().name("mtc-trim".into()).spawn(|| {
            std::thread::sleep(TRIM_AFTER);
            use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
            // Safety: GetCurrentProcess returns a pseudo-handle that needs no
            // closing; (usize::MAX, usize::MAX) is the documented way to ask
            // for the working set to be emptied.
            let ok = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
            if ok == 0 {
                tracing::warn!(target: "xgview::mtc", "trimming the working set failed");
            } else {
                tracing::info!(target: "xgview::mtc", "working set trimmed");
            }
        });
        if let Err(err) = spawned {
            tracing::warn!(target: "xgview::mtc", %err, "cannot start the working-set trim");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: f64 = 10.0;

    #[test]
    fn a_window_that_is_not_minimized_is_never_parked() {
        let mut p = MinimizePause::default();
        for t in 0..100 {
            assert_eq!(p.update(false, f64::from(t), G), (false, Change::None));
        }
    }

    #[test]
    fn the_wall_is_parked_once_the_grace_has_passed_and_resumes_on_restore() {
        let mut p = MinimizePause::default();
        assert_eq!(p.update(true, 100.0, G), (false, Change::None));
        assert_eq!(p.update(true, 109.9, G), (false, Change::None));
        assert_eq!(p.update(true, 110.0, G), (true, Change::Paused));
        assert_eq!(p.update(true, 200.0, G), (true, Change::None), "stays parked, no second change");
        assert!(p.is_paused());
        assert_eq!(p.update(false, 201.0, G), (false, Change::Resumed));
        assert_eq!(p.update(false, 202.0, G), (false, Change::None));
    }

    #[test]
    fn a_quick_minimize_and_restore_drops_nothing() {
        let mut p = MinimizePause::default();
        assert_eq!(p.update(true, 50.0, G), (false, Change::None));
        assert_eq!(p.update(false, 55.0, G), (false, Change::None));
        // A new minimize starts a new grace.
        assert_eq!(p.update(true, 56.0, G), (false, Change::None));
        assert_eq!(p.update(true, 65.0, G), (false, Change::None));
        assert_eq!(p.update(true, 66.0, G), (true, Change::Paused));
    }

    #[test]
    fn a_clock_that_goes_backwards_restarts_the_grace() {
        let mut p = MinimizePause::default();
        assert_eq!(p.update(true, 1000.0, G), (false, Change::None));
        assert_eq!(p.update(true, 5.0, G), (false, Change::None));
        assert_eq!(p.update(true, 14.0, G), (false, Change::None));
        assert_eq!(p.update(true, 15.0, G), (true, Change::Paused));
    }
}
