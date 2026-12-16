// T3 Code — the desktop app that runs Claude Code through the Agent SDK.
//
// What its sessions look like to Nook: `CLAUDE_CODE_ENTRYPOINT` is `t3-code`,
// `T3CODE_THREAD_ID` names the T3 thread the session belongs to (nook-hook
// forwards it as `t3_thread_id`), and the process chain ends in the app's own
// images. There is no terminal to type into and no editor panel to fill: the
// way to a session is T3 Code's own command line, `t3`.
//
//   t3 thread send <thread> -    reads the message from stdin and sends it to the
//                                thread; a busy thread gets it as its next turn.
//   t3 app <folder>              opens a folder in the running desktop app.
//
// The rules, as everywhere in Nook:
//
// - the program is found here (`cli`): `t3` on PATH, else the one T3 Code wrote
//   in `~/.t3/bin`. No path from a hook event is ever run;
// - the thread id is held to the exact shape of a UUID before it is an argument,
//   and the text of a reply never is one: it goes through stdin. `t3.cmd` is a
//   batch file, and `cmd.exe`'s quoting cannot be trusted with free text;
// - nothing waits for ever: a command that does not answer is stopped.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::platform;

/// What T3 Code puts in `CLAUDE_CODE_ENTRYPOINT` for the sessions it runs.
pub const ENTRYPOINT: &str = "t3-code";
/// What the app is called on the island.
pub const LABEL: &str = "T3 Code";
/// The images of the desktop app, in lower case: the stable build, the beta and
/// the alpha it replaced. (target.rs `KNOWN_NAMES` and the relay's `HOST_NAMES` have them too.)
pub const IMAGES: &[&str] = &["t3 code.exe", "t3 code (beta).exe", "t3 code (alpha).exe"];

/// How long a reply may take to be handed over, and a folder to be opened.
const SEND_TIMEOUT: Duration = Duration::from_secs(15);
const APP_TIMEOUT: Duration = Duration::from_secs(10);
/// What of a command's complaint is read and kept (the log has a line of it).
const STDERR_KEPT: u64 = 8 * 1024;
const LOG_LINE_CHARS: usize = 160;
/// What `t3.cmd` exits with when the app it starts has been moved or removed.
const EXIT_APP_GONE: i32 = 127;

/// True when `name` is the image of the desktop app.
pub fn is_image(name: &str) -> bool {
    let name = name.to_lowercase();
    IMAGES.contains(&name.as_str())
}

/// True when an entry point is the one T3 Code runs its sessions through.
pub fn is_entrypoint(entrypoint: &str) -> bool {
    entrypoint.trim().eq_ignore_ascii_case(ENTRYPOINT)
}

/// A thread id as T3 Code writes it: a UUID, `8-4-4-4-12` ascii hex digits.
/// Nothing else is ever put on a command line.
pub fn valid_thread_id(id: &str) -> bool {
    const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];
    let parts: Vec<&str> = id.split('-').collect();
    parts.len() == GROUPS.len() && parts.iter().zip(GROUPS).all(|(part, len)| part.len() == len && part.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The thread a reply to a session goes to, or why there is none. Only a
/// session T3 Code itself runs (`t3-code`) has a thread to reply to: a Claude
/// Code started by hand in one of its terminals has the thread's id in its
/// environment too, but a message sent there would start another agent.
pub fn reply_thread<'a>(entrypoint: &str, thread: Option<&'a str>) -> Result<&'a str, &'static str> {
    if !is_entrypoint(entrypoint) {
        return Err("This is a Claude Code run in a terminal of T3 Code, not one of its threads.");
    }
    thread.filter(|id| valid_thread_id(id)).ok_or("Nook doesn't know which T3 Code thread this session is.")
}

// ── The command ───────────────────────────────────────────────────────────────

/// Where T3 Code writes its command: `~/.t3/bin/t3.cmd` (`t3` elsewhere).
fn own_cli(home: &Path) -> PathBuf {
    home.join(".t3").join("bin").join(if cfg!(windows) { "t3.cmd" } else { "t3" })
}

/// The `t3` command: the one on PATH, else the one T3 Code wrote in the user's
/// folder when it exists. `exists` is what a file is, so this can be tried on a
/// made-up disk.
pub fn cli_in(on_path: Option<PathBuf>, home: &Path, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    on_path.or_else(|| Some(own_cli(home)).filter(|own| exists(own)))
}

/// `cli_in` with this machine's PATH and disk.
pub fn cli() -> Option<PathBuf> {
    cli_in(platform::find_on_path("t3"), &platform::home_dir(), |path| path.is_file())
}

/// A `.cmd` or `.bat`, which `cmd.exe` runs.
fn is_batch(program: &Path) -> bool {
    program.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// Whether a folder may be an argument of a batch file: nothing `cmd.exe` reads as
/// syntax, and no control character.
fn batch_safe(arg: &str) -> bool {
    !arg.chars().any(|c| c.is_control() || matches!(c, '%' | '"' | '^' | '&' | '|' | '<' | '>' | '!' | '\''))
}

/// The folder `t3 app` is given, or why not: an absolute path to a folder that
/// exists. (It arrives in a hook payload, and the command reads `-x` as an option.)
pub fn app_folder(cwd: Option<&str>, program: &Path) -> Result<String, &'static str> {
    let folder = cwd.map(str::trim).filter(|c| !c.is_empty()).ok_or("Nook doesn't know this session's folder.")?;
    let path = Path::new(folder);
    if !(path.is_absolute() && path.is_dir()) {
        return Err("This session's folder is not on this PC any more.");
    }
    if is_batch(program) && !batch_safe(folder) {
        return Err("This session's folder has a name Nook can't pass to T3 Code.");
    }
    Ok(folder.to_string())
}

/// What a command did.
#[derive(Debug, PartialEq)]
pub enum Ran {
    /// It ended: its exit code (None when it was ended by something), and the start of what it said on stderr.
    Ended { code: Option<i32>, stderr: String },
    /// It was still going at the deadline, and was stopped.
    TimedOut,
}

/// Runs `program` with `args`, feeds `stdin` to it, and waits up to `timeout`.
/// No shell but what a `.cmd` needs, no console window, and the arguments are
/// the caller's own: nothing here reads anything it was not given.
pub fn run(program: &Path, args: &[&str], stdin: Option<&str>, timeout: Duration) -> std::io::Result<Ran> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = platform::no_console(&mut cmd).spawn()?;

    // The text is written from a thread of its own: a command that reads late must not hold us past the deadline.
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let bytes = text.as_bytes().to_vec();
        std::thread::spawn(move || {
            let _ = pipe.write_all(&bytes);
        });
    }
    let (said, heard) = mpsc::channel::<String>();
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut stderr = stderr;
            let mut kept = String::new();
            let _ = (&mut stderr).take(STDERR_KEPT).read_to_string(&mut kept);
            let _ = said.send(kept);
            // What is left is read and dropped, or the command could not end.
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        });
    }

    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            // The pipe closes with the command; a program it started may hold it open a moment longer.
            let stderr = heard.recv_timeout(Duration::from_millis(300)).unwrap_or_default();
            return Ok(Ran::Ended { code: status.code(), stderr });
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(Ran::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The first line of what a command said, without its colours and control
/// characters and cut short: what the log keeps of a failure.
pub fn log_line(stderr: &str) -> String {
    let mut plain = String::with_capacity(stderr.len());
    let mut chars = stderr.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            plain.push(c);
        } else if chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    let first = plain.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    first.chars().filter(|c| !c.is_control()).take(LOG_LINE_CHARS).collect()
}

/// A command that did not do its work: what to tell the user, in a sentence,
/// and what to put in the log.
#[derive(Debug, PartialEq)]
pub struct Failed {
    pub say: String,
    pub detail: String,
}

impl Failed {
    fn new(say: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { say: say.into(), detail: detail.into() }
    }
}

/// What a command that ended, or did not, comes to: Ok when it said it was done.
fn outcome(command: &str, ran: std::io::Result<Ran>, ended: &str, silent: &str, no_start: &str) -> Result<(), Failed> {
    match ran {
        Ok(Ran::Ended { code: Some(0), .. }) => Ok(()),
        Ok(Ran::Ended { code, stderr }) => {
            let detail = format!("{command}: exit {code:?}: {}", log_line(&stderr));
            if code == Some(EXIT_APP_GONE) {
                return Err(Failed::new("T3 Code has moved or been removed. Open it once and it repairs its command.", detail));
            }
            Err(Failed::new(ended, detail))
        }
        Ok(Ran::TimedOut) => Err(Failed::new(silent, format!("{command}: no answer in time"))),
        Err(err) => Err(Failed::new(no_start, format!("{command}: did not start: {err}"))),
    }
}

/// Sends `text` to a thread: `t3 thread send <thread> -`, the text on stdin.
/// Ok only when the command said it was done; nothing is sent twice.
pub fn send(cli: &Path, thread: &str, text: &str) -> Result<(), Failed> {
    if !valid_thread_id(thread) {
        return Err(Failed::new("Nook doesn't know which T3 Code thread this session is.", "t3 thread send: not a thread id"));
    }
    let ran = run(cli, &["thread", "send", thread, "-"], Some(text), SEND_TIMEOUT);
    outcome(
        "t3 thread send",
        ran,
        "T3 Code did not take the reply.",
        // The reply may have gone all the same: the sentence says to look before sending it again.
        "T3 Code took too long to answer. Look in its thread before you send this again.",
        "Nook couldn't start T3 Code's `t3` command.",
    )
}

/// Opens a session's folder in the running desktop app: `t3 app <folder>`.
pub fn open_app(cli: &Path, cwd: Option<&str>) -> Result<(), Failed> {
    let folder = app_folder(cwd, cli).map_err(|why| Failed::new(format!("T3 Code's window couldn't be found. {why}"), format!("t3 app: {why}")))?;
    let ran = run(cli, &["app", &folder], None, APP_TIMEOUT);
    outcome(
        "t3 app",
        ran,
        "T3 Code's window couldn't be found, and T3 Code did not open the session's folder.",
        "T3 Code's window couldn't be found, and T3 Code did not answer when asked to open the session's folder.",
        "T3 Code's window couldn't be found, and Nook couldn't start its `t3` command.",
    )
}
/// What the island says when there is neither a window nor a command to go to.
pub const NO_WAY: &str = "T3 Code's window couldn't be found, and Nook can't find T3 Code's `t3` command to open it.";

#[cfg(test)]
mod tests {
    use super::*;

    const THREAD: &str = "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f30";

    #[test]
    fn a_thread_id_is_a_uuid_and_nothing_else() {
        assert!(valid_thread_id(THREAD));
        assert!(valid_thread_id("0F8B6A3E-4C1D-4E0A-9B7F-2D5A6C8E1F30"));
        for bad in [
            "", "-", "0f8b6a3e", "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f3", "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f300",
            "0f8b6a3e4c1d4e0a9b7f2d5a6c8e1f30", "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f3g", "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f3 ",
            " 0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f30", "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f30\n", "--help", "-x-x-x-x",
            "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f30 & calc", "0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f3é",
        ] {
            assert!(!valid_thread_id(bad), "{bad:?} must be refused");
        }
    }

    #[test]
    fn only_a_thread_of_t3_code_itself_is_replied_to() {
        assert_eq!(reply_thread("t3-code", Some(THREAD)), Ok(THREAD));
        assert_eq!(reply_thread(" T3-Code ", Some(THREAD)), Ok(THREAD));
        // A Claude Code typed in one of T3 Code's terminals has the thread's id as well, and another entry point.
        assert!(reply_thread("cli", Some(THREAD)).is_err());
        assert!(reply_thread("", Some(THREAD)).is_err());
        assert!(reply_thread("sdk-ts", Some(THREAD)).is_err());
        // No thread, or one that is not an id.
        assert!(reply_thread("t3-code", None).is_err());
        assert!(reply_thread("t3-code", Some("")).is_err());
        assert!(reply_thread("t3-code", Some("--help")).is_err());
        assert!(reply_thread("t3-code", Some("0f8b6a3e-4c1d-4e0a-9b7f-2d5a6c8e1f30; calc")).is_err());
    }

    #[test]
    fn the_images_and_the_entry_point_are_told_in_any_case() {
        for image in ["T3 Code.exe", "t3 code (beta).exe", "T3 CODE (BETA).EXE", "T3 Code (Alpha).exe"] {
            assert!(is_image(image), "{image}");
        }
        for other in ["", "t3.exe", "T3 Code Helper.exe", "T3 Code (Beta)", "code.exe", "C:\\Users\\me\\T3 Code.exe"] {
            assert!(!is_image(other), "{other:?}");
        }
        assert!(is_entrypoint("t3-code") && is_entrypoint("T3-Code") && !is_entrypoint("t3") && !is_entrypoint("cli") && !is_entrypoint(""));
    }

    fn abs(path: &str) -> PathBuf {
        if cfg!(windows) { PathBuf::from(path) } else { PathBuf::from(path.replace('\\', "/").replacen("C:", "", 1)) }
    }

    #[test]
    fn the_command_is_the_one_on_path_else_the_one_t3_code_wrote_and_never_another() {
        let home = abs(r"C:\Users\me");
        let own = own_cli(&home);
        assert!(own.ends_with(if cfg!(windows) { ".t3/bin/t3.cmd".replace('/', "\\") } else { ".t3/bin/t3".to_string() }));
        let on_path = Some(abs(r"C:\tools\t3.exe"));
        // PATH first, without looking at the disk.
        assert_eq!(cli_in(on_path.clone(), &home, |_| panic!("not asked")), on_path);
        // Else T3 Code's own, when it is there.
        assert_eq!(cli_in(None, &home, |p| p == own), Some(own.clone()));
        assert_eq!(cli_in(None, &home, |_| false), None);
        // Nothing else is looked for: a file of the same name elsewhere is not it.
        assert_eq!(cli_in(None, &home, |p| p == abs(r"C:\Users\other\.t3\bin\t3.cmd")), None);
    }

    #[test]
    fn a_folder_is_an_existing_absolute_one_and_a_batch_file_gets_no_syntax() {
        let here = std::env::current_dir().unwrap();
        let folder = here.to_string_lossy().to_string();
        let exe = abs(r"C:\tools\t3.exe");
        let batch = abs(r"C:\tools\t3.cmd");
        assert_eq!(app_folder(Some(&folder), &exe).as_deref(), Ok(folder.as_str()));
        assert_eq!(app_folder(Some(&format!("  {folder}  ")), &exe).as_deref(), Ok(folder.as_str()));
        for none in [None, Some(""), Some("   ")] {
            assert!(app_folder(none, &exe).is_err(), "{none:?}");
        }
        // Relative, a file, a folder that is gone, an option.
        let file = here.join("Cargo.toml").to_string_lossy().to_string();
        for bad in ["src", ".", "..\\x", "-x", "--help", file.as_str(), "Z:\\nook-no-such-folder-9f3a"] {
            assert!(app_folder(Some(bad), &exe).is_err(), "{bad:?}");
        }
        // What `cmd.exe` reads as syntax is refused for a batch file, and for no other program.
        for tricky in ["a&b", "a%PATH%b", "a^b", "a|b", "a>b", "a<b", "a!b", "a\"b", "a'b", "a\nb"] {
            assert!(!batch_safe(tricky), "{tricky:?}");
        }
        assert!(batch_safe("D:\\work\\my project (2)\\nook-site") && is_batch(&batch) && !is_batch(&exe));
    }

    #[test]
    fn what_a_command_complained_of_is_one_plain_line_for_the_log() {
        assert_eq!(log_line(""), "");
        assert_eq!(log_line("\n  \nError: no such thread\nat main\n"), "Error: no such thread");
        assert_eq!(log_line("\u{1b}[31mError:\u{1b}[0m red \u{7}bell"), "Error: red bell");
        assert_eq!(log_line(&"x".repeat(1000)).chars().count(), LOG_LINE_CHARS);
    }

    fn said(result: Result<(), Failed>) -> String {
        result.unwrap_err().say
    }

    #[test]
    fn the_words_for_the_user_are_plain() {
        // A thread that is no thread is refused before anything is started.
        let refused = send(Path::new("never-run"), "--help", "hi").unwrap_err();
        assert_eq!(refused.say, "Nook doesn't know which T3 Code thread this session is.");
        // What an ended command, or one that never was, comes to.
        let ended = |code: Option<i32>| Ok(Ran::Ended { code, stderr: "\u{1b}[31mboom\u{1b}[0m".to_string() });
        assert_eq!(outcome("t3 x", ended(Some(0)), "ended", "silent", "no start"), Ok(()));
        assert_eq!(outcome("t3 x", ended(Some(1)), "ended", "silent", "no start"), Err(Failed::new("ended", "t3 x: exit Some(1): boom")));
        assert_eq!(outcome("t3 x", ended(None), "ended", "silent", "no start").unwrap_err().say, "ended");
        assert!(outcome("t3 x", ended(Some(EXIT_APP_GONE)), "ended", "silent", "no start").unwrap_err().say.starts_with("T3 Code has moved or been removed."));
        assert_eq!(outcome("t3 x", Ok(Ran::TimedOut), "ended", "silent", "no start").unwrap_err().say, "silent");
        let no_start = std::io::Error::new(std::io::ErrorKind::NotFound, "gone");
        assert_eq!(outcome("t3 x", Err(no_start), "ended", "silent", "no start"), Err(Failed::new("no start", "t3 x: did not start: gone")));
    }

    // A fake `t3`: a batch file that copies what it is given into files beside it.
    #[cfg(windows)]
    fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
        let program = dir.join(format!("{name}.cmd"));
        std::fs::write(&program, format!("@echo off\r\n{body}\r\n")).unwrap();
        program
    }

    #[cfg(windows)]
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nook-t3-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(windows)]
    #[test]
    fn a_reply_goes_to_the_command_on_stdin_and_never_on_its_line() {
        let dir = scratch("send");
        // The arguments to one file, the text from stdin to another.
        let program = fake(&dir, "t3", "echo %1 %2 %3 %4 > \"%~dp0args.txt\"\r\nfindstr \"^\" > \"%~dp0stdin.txt\"");
        // Everything cmd.exe reads as syntax, over several lines, in the text.
        let text = "first line & calc\nsecond \"line\" %PATH% ^ | > < !x!\nthird é😀";
        assert_eq!(send(&program, THREAD, text), Ok(()));
        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert_eq!(args.trim(), format!("thread send {THREAD} -"));
        let copied = std::fs::read(dir.join("stdin.txt")).unwrap();
        assert_eq!(String::from_utf8_lossy(&copied).replace("\r\n", "\n").trim_end(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_command_that_fails_or_never_answers_is_an_error_and_is_stopped() {
        let dir = scratch("fail");
        let failing = fake(&dir, "failing", "echo no such thread 1>&2\r\nexit /b 3");
        let refused = send(&failing, THREAD, "hi").unwrap_err();
        assert_eq!(refused.say, "T3 Code did not take the reply.");
        assert!(refused.detail.starts_with("t3 thread send: exit Some(3): no such thread"), "{}", refused.detail);
        let gone = fake(&dir, "gone", "exit /b 127");
        assert!(said(send(&gone, THREAD, "hi")).starts_with("T3 Code has moved or been removed."));
        // The exit code and what was said come back from `run`.
        match run(&failing, &[], None, Duration::from_secs(10)).unwrap() {
            Ran::Ended { code, stderr } => assert_eq!((code, stderr.trim()), (Some(3), "no such thread")),
            other => panic!("{other:?}"),
        }
        // One that does not end is stopped at the deadline.
        let slow = fake(&dir, "slow", "ping -n 8 127.0.0.1 > nul");
        let started = Instant::now();
        assert_eq!(run(&slow, &[], None, Duration::from_millis(400)).unwrap(), Ran::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        // A program that is not there does not start.
        assert!(run(&dir.join("nothing.exe"), &[], None, Duration::from_secs(1)).is_err());
        assert!(said(send(&dir.join("nothing.exe"), THREAD, "hi")).contains("couldn't start"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_is_opened_with_t3_app() {
        let dir = scratch("app");
        let program = fake(&dir, "t3", "echo %1 %2 > \"%~dp0args.txt\"");
        let folder = dir.to_string_lossy().to_string();
        assert_eq!(open_app(&program, Some(&folder)), Ok(()));
        // A path with a character such as `~` (a runner's short `RUNNER~1`) reaches a .cmd quoted: still the same folder.
        let said_args = std::fs::read_to_string(dir.join("args.txt")).unwrap().trim().replace('"', "");
        assert_eq!(said_args, format!("app {folder}"));
        // No folder to give: nothing is started, and the sentence says what is missing.
        let err = said(open_app(&program, None));
        assert!(err.starts_with("T3 Code's window couldn't be found."), "{err}");
        let failing = fake(&dir, "failing", "exit /b 1");
        assert!(said(open_app(&failing, Some(&folder))).contains("did not open the session's folder"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}