// Starting again, and leaving cleanly.
//
// "Restart Nook" in the tray and the restart button of Settings both end in
// `restart_now` (lib.rs); quitting and restarting both end in the `Exit` event,
// which is where the work that must happen either way is done: the replies Nook
// started stop (reply.rs), and the relay's socket goes (platform).
//
// Two things must not be lost, or made worse, by a restart:
//  * a permission request nobody answered. Its relay is told that nobody will,
//    so Claude Code, Codex or Cursor asks in its own terminal at once — never
//    answered for the user, never allowed (pipe.rs `Pending::decline_all`);
//  * Pause. The island's page owns that state, and tells it here as it changes;
//    a restart leaves a note in Nook's folder for the next start to read once.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use crate::pipe::Pending;
use crate::{log, settings};

/// Whether the island is paused now, as its page last said.
static PAUSED: AtomicBool = AtomicBool::new(false);
/// Whether it was paused when the Nook before this one restarted.
static PAUSED_AT_START: AtomicBool = AtomicBool::new(false);
/// A restart is under way: another ask for one does nothing.
static RESTARTING: AtomicBool = AtomicBool::new(false);

/// The note a restart leaves when the island was paused: a file of this name in Nook's own folder.
const MARKER: &str = "restart-paused";
/// A note older than this is not from the restart that just happened.
const MARKER_LIFE: Duration = Duration::from_secs(120);

/// The island's page says it was paused or resumed.
#[tauri::command]
pub fn set_paused(on: bool) {
    PAUSED.store(on, Ordering::SeqCst);
}

/// Whether the island is to start paused: Nook was restarted while it was.
#[tauri::command]
pub fn paused_at_start() -> bool {
    PAUSED_AT_START.load(Ordering::SeqCst)
}

/// Writes the note when paused, takes away an old one when not. A note that
/// cannot be written only means the island is not paused after the restart.
fn leave_note(dir: &Path, paused: bool) {
    let path = dir.join(MARKER);
    if paused {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&path, b"paused\n");
    } else {
        let _ = std::fs::remove_file(&path);
    }
}

/// Reads the note a restart left, and takes it away so that it is read once.
/// True when there was one and it is recent.
fn take_note(dir: &Path, now: SystemTime) -> bool {
    let path = dir.join(MARKER);
    let written = std::fs::metadata(&path).and_then(|meta| meta.modified());
    let _ = std::fs::remove_file(&path);
    written.is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age <= MARKER_LIFE))
}

/// At launch: was the Nook before this one restarted while paused?
pub fn start() {
    let paused = take_note(&settings::local_dir(), SystemTime::now());
    PAUSED.store(paused, Ordering::SeqCst);
    PAUSED_AT_START.store(paused, Ordering::SeqCst);
    if paused {
        log::line("restarted while paused: still paused");
    }
}

/// What a restart does, once: the first ask declines every waiting request and
/// calls `restart`; any other does nothing. True for the first.
fn restart_once(guard: &AtomicBool, pending: &Pending, restart: impl FnOnce()) -> bool {
    if guard.swap(true, Ordering::SeqCst) {
        return false;
    }
    let declined = pending.decline_all();
    if declined > 0 {
        log::line(format!("restart: {declined} request(s) declined, their agents ask in the terminal"));
    }
    restart();
    true
}

/// Closes Nook and starts it again, through the ordinary way out (the global
/// shortcuts and the single-instance lock are let go before the new process asks
/// for them). Asked twice — a double click — it restarts once.
pub fn restart_now(app: &tauri::AppHandle) {
    use tauri::Manager;
    let began = restart_once(&RESTARTING, &app.state::<Pending>(), || {
        leave_note(&settings::local_dir(), PAUSED.load(Ordering::SeqCst));
        app.request_restart();
    });
    if !began {
        log::line("restart asked for again: already restarting");
    }
}

/// The work both ways out share, at the `Exit` event: replies Nook started are
/// stopped, requests still waiting are declined, and the relay's socket goes.
pub fn on_exit(app: &tauri::AppHandle) {
    use tauri::Manager;
    app.state::<Pending>().decline_all();
    let stopped = crate::reply::stop_all(&app.state::<crate::reply::Runs>(), Duration::from_millis(1500));
    if stopped > 0 {
        log::line(format!("exit: {stopped} reply run(s) stopped"));
    }
    crate::platform::release_relay();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipe::Reply;
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::mpsc;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("nook-restart-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Requests of the three agents waiting, as `handle` leaves them.
    fn waiting(pending: &Pending, ids: &[&str]) -> Vec<mpsc::Receiver<Reply>> {
        ids.iter()
            .map(|id| {
                let (tx, rx) = mpsc::channel::<Reply>(4);
                pending.0.lock().unwrap().insert(id.to_string(), tx);
                rx
            })
            .collect()
    }

    #[test]
    fn a_restart_declines_every_waiting_request_and_is_a_no_op_the_second_time() {
        let guard = AtomicBool::new(false);
        let restarts = AtomicUsize::new(0);
        let pending = Pending::default();
        // A Claude Code request, a Codex one and a Cursor one, as the relay left them.
        let mut rxs = waiting(&pending, &["10-1", "10-2", "10-3"]);

        let first = restart_once(&guard, &pending, || {
            restarts.fetch_add(1, Ordering::SeqCst);
        });
        assert!(first);
        assert_eq!(restarts.load(Ordering::SeqCst), 1);
        assert!(pending.0.lock().unwrap().is_empty());
        for rx in &mut rxs {
            assert!(matches!(rx.try_recv(), Ok(Reply::Decline)));
            // Declined — never a decision of any kind.
            assert!(matches!(rx.try_recv(), Err(mpsc::error::TryRecvError::Disconnected)));
        }

        // The second click, and a request that came in between: nothing happens, nothing restarts twice.
        let late = waiting(&pending, &["10-4"]);
        let second = restart_once(&guard, &pending, || {
            restarts.fetch_add(1, Ordering::SeqCst);
        });
        assert!(!second);
        assert_eq!(restarts.load(Ordering::SeqCst), 1);
        assert_eq!(pending.0.lock().unwrap().len(), 1);
        drop(late);
    }

    #[test]
    fn a_restart_with_nothing_waiting_still_restarts_once() {
        let guard = AtomicBool::new(false);
        let restarts = AtomicUsize::new(0);
        let pending = Pending::default();
        for _ in 0..3 {
            restart_once(&guard, &pending, || {
                restarts.fetch_add(1, Ordering::SeqCst);
            });
        }
        assert_eq!(restarts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_paused_island_is_still_paused_after_the_restart_and_only_once() {
        let dir = scratch("paused");
        leave_note(&dir, true);
        assert!(dir.join(MARKER).is_file());
        assert!(take_note(&dir, SystemTime::now()));
        // Read once: gone, so the start after that one is not paused.
        assert!(!dir.join(MARKER).exists());
        assert!(!take_note(&dir, SystemTime::now()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_island_that_was_not_paused_leaves_no_note_and_takes_an_old_one_away() {
        let dir = scratch("running");
        assert!(!take_note(&dir, SystemTime::now()));
        leave_note(&dir, true);
        leave_note(&dir, false);
        assert!(!dir.join(MARKER).exists());
        assert!(!take_note(&dir, SystemTime::now()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_from_long_ago_is_not_from_this_restart() {
        let dir = scratch("stale");
        leave_note(&dir, true);
        let later = SystemTime::now() + MARKER_LIFE + Duration::from_secs(5);
        assert!(!take_note(&dir, later));
        // Even a stale note is taken away.
        assert!(!dir.join(MARKER).exists());
        // A folder that is not there says nothing.
        assert!(!take_note(&dir.join("missing"), SystemTime::now()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
