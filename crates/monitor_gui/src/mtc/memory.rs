//! F10, the fork's part: a paused viewer gives its memory back to the system.
//!
//! The pause itself is `crate::minimized`, the version offered upstream. Parking
//! frees the decoders and their pictures, but Windows leaves the freed pages in
//! the process until something else needs them. On a small PC that is most of
//! what the crew's other programs could use, so it is asked for at once.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Suspending is asynchronous: the decoders are gone a moment after the pause.
const TRIM_AFTER: Duration = Duration::from_secs(3);

/// Whether the viewer is paused right now, for the trim that was asked for
/// before a window came back.
static PAUSED: AtomicBool = AtomicBool::new(false);

/// Told by `XgViewApp::update_minimized_pause` whenever the pause begins or ends.
pub fn pause_changed(paused: bool) {
    PAUSED.store(paused, Ordering::Relaxed);
    if !paused {
        return;
    }
    let spawned = std::thread::Builder::new().name("mtc-trim".into()).spawn(|| {
        std::thread::sleep(TRIM_AFTER);
        // Restored in the meantime: the pages are in use again.
        if PAUSED.load(Ordering::Relaxed) {
            trim_working_set();
        }
    });
    if let Err(err) = spawned {
        tracing::warn!(target: "xgview::mtc", %err, "cannot start the working-set trim");
    }
}

/// Asks Windows to take every page it can out of the process. Pages still in use
/// fault back in on demand.
#[cfg(windows)]
fn trim_working_set() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // Safety: GetCurrentProcess returns a pseudo-handle that needs no closing;
    // (usize::MAX, usize::MAX) is the documented request to empty the set.
    let ok = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    if ok == 0 {
        tracing::warn!(target: "xgview::mtc", "trimming the working set failed");
    } else {
        tracing::info!(target: "xgview::mtc", "working set trimmed");
    }
}

#[cfg(not(windows))]
fn trim_working_set() {}
