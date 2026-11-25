// Keeping the island's window transparent.
//
// The island and the agents list are transparent windows: tao makes them so by
// asking DWM, once, to blur what is behind an empty region of them, and WebView2
// is told to draw with a clear background. After the PC has been locked for hours
// (the display off, the graphics driver or DWM reset on the way back) DWM has
// forgotten the first, and a window is opaque black wherever its page is clear: a
// black bar on the folded island, a black box when it opens, and the box stays when
// it folds again. tao knows of it (`FIXME: detect WM_DWMCOMPOSITIONCHANGED …`) and
// does nothing. Nothing but a restart put it right.
//
// So Nook looks for the moments it can happen, and puts the windows right itself:
//
//  * the desktop's composition changed, the session was unlocked, the PC resumed,
//    the display came on or changed (platform `watch_wakes`);
//  * a WebView2 process died (platform `watch_failures`).
//
// Whatever came, one pass follows a short quiet (a burst of messages is one wake):
// each window is made transparent again, its webview told to draw with a clear
// background and painted afresh, the island placed again where the settings put
// it. After a wake a second pass follows a few seconds later, for graphics that
// were still settling. A page whose process died is loaded again — at most three
// times in ten minutes — and the requests waiting for a click are shown on it again
// (pipe.rs `replay_pending`); when the browser process itself is gone, nothing of
// WebView2 is left and Nook starts again (the waiting requests go back to their
// terminals, restart.rs). One line of the log says what came and what was done.
//
// Nothing here waits on Claude Code or is waited on by it: the relay's server
// runs on its own threads, and this one is a thread of its own.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use tauri::AppHandle;

/// Told, from a window's own thread, that the desktop may have reset what makes the
/// windows transparent: why, in a few words.
pub type Wake = fn(&'static str);

/// How long nothing new has to come for a burst of messages to be one wake, and the
/// most a burst may take to be gathered.
const QUIET: Duration = Duration::from_millis(1500);
const MOST: Duration = Duration::from_secs(6);
/// After a wake the windows are looked at once more: the graphics may still have been settling.
const FOLLOW_UP: Duration = Duration::from_secs(6);
/// How long the webview is kept off the screen to be drawn afresh.
const OFF_SCREEN: Duration = Duration::from_millis(80);
/// A page is loaded again this many times at most in `RELOAD_SPAN`: one that keeps dying is left as it is.
const RELOADS: usize = 3;
const RELOAD_SPAN: Duration = Duration::from_secs(600);
/// Nook does not start again for a browser process that went in its first minute: it would go again.
const MIN_UPTIME: Duration = Duration::from_secs(60);

/// A WebView2 process that died.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The browser process: every webview of the app goes with it.
    Browser,
    /// The process of the page (or of a frame of it): the page is gone.
    Render,
    /// The graphics process: WebView2 starts another by itself, and what it draws may be lost.
    Gpu,
    /// The page does not answer.
    Unresponsive,
    /// Any other process, by WebView2's number for its kind.
    Other(i32),
}

impl Failure {
    /// From WebView2's `COREWEBVIEW2_PROCESS_FAILED_KIND`.
    pub fn from_kind(kind: i32) -> Self {
        match kind {
            0 => Failure::Browser,
            1 | 3 => Failure::Render,
            2 => Failure::Unresponsive,
            6 => Failure::Gpu,
            other => Failure::Other(other),
        }
    }

    fn words(self) -> String {
        match self {
            Failure::Browser => "the browser process exited".to_string(),
            Failure::Render => "the page's process exited".to_string(),
            Failure::Gpu => "the graphics process exited".to_string(),
            Failure::Unresponsive => "the page stopped responding".to_string(),
            Failure::Other(kind) => format!("a WebView2 process exited (kind {kind})"),
        }
    }
}

/// What asked for a pass.
#[derive(Clone, Debug, PartialEq)]
pub enum Cause {
    /// The desktop may have reset the windows: why.
    Woke(&'static str),
    /// A process of the webview of this window died.
    Failed(&'static str, Failure),
}

impl Cause {
    fn words(&self) -> String {
        match self {
            Cause::Woke(why) => (*why).to_string(),
            Cause::Failed(window, failure) => format!("{window}: {}", failure.words()),
        }
    }
}

/// The causes of a pass in one phrase, each said once, with how often it came.
pub fn describe(causes: &[Cause]) -> String {
    let mut said: Vec<(String, usize)> = Vec::new();
    for cause in causes {
        let words = cause.words();
        match said.iter_mut().find(|(seen, _)| *seen == words) {
            Some((_, count)) => *count += 1,
            None => said.push((words, 1)),
        }
    }
    said.iter().map(|(words, count)| if *count > 1 { format!("{words} x{count}") } else { words.clone() }).collect::<Vec<_>>().join(", ")
}

/// When each window's page was last loaded again.
#[derive(Default)]
pub struct History {
    reloads: Vec<(&'static str, Instant)>,
}

impl History {
    /// Whether this window's page may be loaded again now — and, when it may, the
    /// load is counted.
    fn allow_reload(&mut self, window: &'static str, now: Instant) -> bool {
        self.reloads.retain(|(_, at)| now.duration_since(*at) < RELOAD_SPAN);
        if self.reloads.iter().filter(|(label, _)| *label == window).count() >= RELOADS {
            return false;
        }
        self.reloads.push((window, now));
        true
    }
}

/// What a pass does besides making the windows transparent again.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Windows whose page died, to be loaded again.
    pub reload: Vec<&'static str>,
    /// Windows whose page died once too often lately: left as they are.
    pub held: Vec<&'static str>,
    /// The browser process is gone with every webview: Nook starts again.
    pub restart: bool,
    /// The browser process went too soon after the start to start again for it.
    pub too_soon: bool,
    /// Something woke the desktop: the windows are looked at once more later.
    pub follow_up: bool,
}

/// Decides a pass from what came. A dead page is loaded again; a dead graphics
/// process is not (WebView2 starts it again, and the page is still there: the pass
/// itself is what its drawing needs).
pub fn plan(causes: &[Cause], history: &mut History, now: Instant, uptime: Duration) -> Plan {
    let mut plan = Plan::default();
    for cause in causes {
        match cause {
            Cause::Woke(_) => plan.follow_up = true,
            Cause::Failed(_, Failure::Browser) => {
                if uptime >= MIN_UPTIME {
                    plan.restart = true;
                } else {
                    plan.too_soon = true;
                }
            }
            Cause::Failed(window, Failure::Render) => {
                if plan.reload.contains(window) || plan.held.contains(window) {
                    continue;
                }
                if history.allow_reload(window, now) {
                    plan.reload.push(window);
                } else {
                    plan.held.push(window);
                }
            }
            Cause::Failed(..) => {}
        }
    }
    plan
}

/// Waits for `first`'s burst to end: everything that comes before `quiet` has gone
/// by without anything new, or `most` has passed since `first`. All of it, in order.
pub fn gather<T>(rx: &Receiver<T>, first: T, quiet: Duration, most: Duration) -> Vec<T> {
    let began = Instant::now();
    let mut batch = vec![first];
    loop {
        let left = most.saturating_sub(began.elapsed());
        if left.is_zero() {
            return batch;
        }
        match rx.recv_timeout(quiet.min(left)) {
            Ok(next) => batch.push(next),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return batch,
        }
    }
}

// ── The pass ──────────────────────────────────────────────────────────────────

/// Starts looking: at launch, once the windows exist. Linux has no such thing to watch.
#[cfg(not(windows))]
pub fn start(_app: &AppHandle) {}

#[cfg(windows)]
pub use active::start;

#[cfg(windows)]
mod active {
    use std::sync::mpsc::{self, Sender};
    use std::sync::OnceLock;

    use tauri::webview::Color;
    use tauri::Manager;

    use super::{describe, gather, plan, AppHandle, Cause, History, Instant, Plan, FOLLOW_UP, MOST, OFF_SCREEN, QUIET};
    use crate::{agents, island, log, platform, restart};

    /// The windows that are transparent, the island first. Only it is told of the session and the display's power.
    const WINDOWS: [(&str, bool); 2] = [(island::WINDOW_LABEL, true), (agents::WINDOW_LABEL, false)];

    static CAUSES: OnceLock<Sender<Cause>> = OnceLock::new();

    fn say(cause: Cause) {
        if let Some(tx) = CAUSES.get() {
            let _ = tx.send(cause);
        }
    }

    fn woke(why: &'static str) {
        say(Cause::Woke(why));
    }

    /// On the main thread, in `setup`.
    pub fn start(app: &AppHandle) {
        let (tx, rx) = mpsc::channel();
        if CAUSES.set(tx).is_err() {
            return;
        }
        let mut watching = Vec::new();
        for (label, register) in WINDOWS {
            let Some(win) = app.get_webview_window(label) else { continue };
            let woken = platform::watch_wakes(&win, register, woke);
            let failures = platform::watch_failures(&win, move |failure| say(Cause::Failed(label, failure)));
            if !woken || failures.is_err() {
                log::line(format!("transparency: {label}: not all of it could be watched (wakes {woken}, failures {})", failures.is_ok()));
            }
            watching.push(label);
        }
        log::line(format!("transparency: watching {}", watching.join(", ")));
        let app = app.clone();
        std::thread::spawn(move || worker(app, rx));
    }

    fn worker(app: AppHandle, rx: mpsc::Receiver<Cause>) {
        let started = Instant::now();
        let mut history = History::default();
        while let Ok(first) = rx.recv() {
            let batch = gather(&rx, first, QUIET, MOST);
            let plan = plan(&batch, &mut history, Instant::now(), started.elapsed());
            pass(&app, &describe(&batch), &plan);
            if plan.restart {
                return;
            }
            if plan.follow_up {
                std::thread::sleep(FOLLOW_UP);
                pass(&app, "a second look after waking", &Plan::default());
            }
        }
    }

    /// The pass: the windows made transparent again and painted, the island placed,
    /// the pages that died loaded again — or Nook started again. One line says it.
    fn pass(app: &AppHandle, because: &str, plan: &Plan) {
        if plan.restart {
            log::line(format!("transparency: {because} — the browser process is gone: Nook starts again"));
            restart::restart_now(app);
            return;
        }
        let mut done = Vec::new();
        for (label, _) in WINDOWS {
            let Some(win) = app.get_webview_window(label) else { continue };
            let blur = platform::restore_transparency(&win);
            // The webview's own, not the window's: a window given a colour of its own would paint it.
            let clear = AsRef::<tauri::Webview>::as_ref(&win).set_background_color(Some(Color(0, 0, 0, 0)));
            let fine = blur.is_ok() && clear.is_ok();
            done.push(format!("{label} {}", if fine { "ok" } else { "FAILED" }));
            if let Err(why) = blur {
                log::line(format!("transparency: {label}: DWM would not make it transparent: {why}"));
            }
        }
        // A webview that is on show is taken off the screen for a moment, and put back: it draws again.
        let shown: Vec<_> = WINDOWS.iter().filter_map(|(label, _)| app.get_webview_window(label)).filter(|win| win.is_visible().unwrap_or(false)).collect();
        for win in &shown {
            let _ = platform::nudge_webview(win, false);
        }
        std::thread::sleep(OFF_SCREEN);
        for win in &shown {
            let _ = platform::nudge_webview(win, true);
        }
        // The island where the settings put it: the display may have changed under it.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || island::place_again(&handle));

        let mut extra = Vec::new();
        for label in &plan.reload {
            match app.get_webview_window(label).map(|win| win.reload()) {
                Some(Ok(())) => extra.push(format!("{label} page loaded again")),
                _ => extra.push(format!("{label} page could not be loaded again")),
            }
        }
        for label in &plan.held {
            extra.push(format!("{label} page not loaded again: it died {} times lately", super::RELOADS));
        }
        if plan.too_soon {
            extra.push("the browser process went in the first minute: Nook does not start again for it".to_string());
        }
        let extra = if extra.is_empty() { String::new() } else { format!("; {}", extra.join("; ")) };
        log::line(format!("transparency: {because} — {}{extra}", done.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn t0() -> Instant {
        Instant::now()
    }

    #[test]
    fn webview2s_kinds_of_failure_are_told_apart() {
        assert_eq!(Failure::from_kind(0), Failure::Browser);
        // The page's process, and a frame's.
        assert_eq!((Failure::from_kind(1), Failure::from_kind(3)), (Failure::Render, Failure::Render));
        assert_eq!((Failure::from_kind(2), Failure::from_kind(6)), (Failure::Unresponsive, Failure::Gpu));
        // A utility process, the sandbox's helper, one that is not known: named by their number.
        for kind in [4, 5, 7, 8, 9, 42, -1] {
            assert_eq!(Failure::from_kind(kind), Failure::Other(kind));
        }
    }

    #[test]
    fn a_pass_is_named_by_what_asked_for_it_each_cause_once() {
        assert_eq!(describe(&[]), "");
        let causes = [
            Cause::Woke("the session was unlocked"),
            Cause::Woke("the PC resumed"),
            Cause::Woke("the PC resumed"),
            Cause::Failed("island", Failure::Gpu),
            Cause::Woke("the PC resumed"),
        ];
        assert_eq!(describe(&causes), "the session was unlocked, the PC resumed x3, island: the graphics process exited");
        assert_eq!(describe(&[Cause::Failed("agents", Failure::Other(4))]), "agents: a WebView2 process exited (kind 4)");
    }

    #[test]
    fn a_wake_is_a_pass_and_one_more_a_few_seconds_later_and_nothing_is_loaded_again() {
        let mut history = History::default();
        let planned = plan(&[Cause::Woke("the session was unlocked"), Cause::Woke("the display came on")], &mut history, t0(), Duration::from_secs(9000));
        assert_eq!(planned, Plan { follow_up: true, ..Plan::default() });
        // Nothing asked: nothing to do.
        assert_eq!(plan(&[], &mut history, t0(), Duration::from_secs(9000)), Plan::default());
    }

    #[test]
    fn a_dead_graphics_process_is_no_reason_to_load_a_page_again() {
        let mut history = History::default();
        let planned = plan(&[Cause::Failed("island", Failure::Gpu), Cause::Failed("island", Failure::Unresponsive), Cause::Failed("agents", Failure::Other(4))], &mut history, t0(), Duration::from_secs(9000));
        assert_eq!(planned, Plan::default());
    }

    #[test]
    fn a_dead_page_is_loaded_again_once_for_each_window_and_not_without_end() {
        let mut history = History::default();
        let now = t0();
        let died = |window: &'static str| [Cause::Failed(window, Failure::Render), Cause::Failed(window, Failure::Render)];
        // Told twice in one burst: one reload.
        assert_eq!(plan(&died("island"), &mut history, now, Duration::from_secs(9000)).reload, vec!["island"]);
        // Each window has its own count.
        let both = [died("island").to_vec(), died("agents").to_vec()].concat();
        let planned = plan(&both, &mut history, now, Duration::from_secs(9000));
        assert_eq!((planned.reload.as_slice(), planned.held.as_slice()), (&["island", "agents"][..], &[][..]));
        // The third and the fourth time within ten minutes: the third is the last.
        assert_eq!(plan(&died("island"), &mut history, now, Duration::from_secs(9000)).reload, vec!["island"]);
        let held = plan(&died("island"), &mut history, now, Duration::from_secs(9000));
        assert_eq!((held.reload.is_empty(), held.held.as_slice()), (true, &["island"][..]));
        // Ten minutes on, it may be again.
        let later = now + RELOAD_SPAN + Duration::from_secs(1);
        assert_eq!(plan(&died("island"), &mut history, later, Duration::from_secs(9000)).reload, vec!["island"]);
    }

    #[test]
    fn a_dead_browser_starts_nook_again_unless_it_has_only_just_started() {
        let mut history = History::default();
        let gone = [Cause::Failed("island", Failure::Browser), Cause::Failed("agents", Failure::Browser)];
        let planned = plan(&gone, &mut history, t0(), Duration::from_secs(3600));
        assert_eq!((planned.restart, planned.too_soon), (true, false));
        let early = plan(&gone, &mut history, t0(), Duration::from_secs(5));
        assert_eq!((early.restart, early.too_soon), (false, true));
    }

    #[test]
    fn a_burst_is_gathered_until_it_goes_quiet_or_has_gone_on_long_enough() {
        let (tx, rx) = mpsc::channel();
        for n in 2..=4 {
            tx.send(n).unwrap();
        }
        // Everything that was already there, and then nothing for the quiet: done.
        let started = Instant::now();
        assert_eq!(gather(&rx, 1, Duration::from_millis(60), Duration::from_secs(5)), vec![1, 2, 3, 4]);
        assert!(started.elapsed() >= Duration::from_millis(60) && started.elapsed() < Duration::from_secs(2));

        // A burst that never goes quiet is cut at the most it may take.
        let (tx, rx) = mpsc::channel();
        let feeder = std::thread::spawn(move || {
            for n in 0..100 {
                if tx.send(n).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let started = Instant::now();
        let batch = gather(&rx, -1, Duration::from_millis(200), Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_millis(900), "{:?}", started.elapsed());
        assert_eq!(batch[0], -1);
        assert!(batch.len() > 5 && batch.len() < 60, "{}", batch.len());
        drop(rx);
        feeder.join().unwrap();

        // A channel that was closed ends the burst at once.
        let (tx, rx) = mpsc::channel::<u8>();
        drop(tx);
        assert_eq!(gather(&rx, 7, Duration::from_secs(5), Duration::from_secs(5)), vec![7]);
    }
}
