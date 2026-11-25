// Opening a link in an editor — VS Code, VS Code Insiders, Cursor.
//
// Windows hands a link to whatever program is registered for its kind, and when
// none is it shows "You'll need a new app… look for an app in the Microsoft
// Store". VS Code installed through Scoop (or just unzipped) registers nothing,
// so `vscode://…` led there. The editor's own command line takes the same link
// whether or not anything is registered — `code --open-url <link>` is what the
// registered handler runs itself — so that is tried first, and the system's handler
// only when there is no command and a program really is registered.
//
// No shell anywhere: the launcher is found on PATH (platform::find_on_path), and
// the link is one argument of its own. Nothing here is told what to run by
// anything the page said; the schemes are the three below.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::platform;

/// The longest command line `cmd.exe` takes, with room to spare: past it a
/// `.cmd` launcher would fail to start.
const BATCH_LINE_MAX: usize = 7000;

/// What the island says when the Claude app can't be opened.
pub const CLAUDE_APP_MISSING: &str = "The Claude app isn't installed.";

/// An editor links can be opened in: the kind of link it answers to, what it is
/// called, and the command on PATH that opens a link in it.
struct Editor {
    scheme: &'static str,
    label: &'static str,
    launcher: &'static str,
}

const EDITORS: &[Editor] = &[
    Editor { scheme: "vscode", label: "VS Code", launcher: "code" },
    Editor { scheme: "vscode-insiders", label: "VS Code Insiders", launcher: "code-insiders" },
    Editor { scheme: "cursor", label: "Cursor", launcher: "cursor" },
];

/// How a link is opened.
#[derive(Debug, PartialEq, Eq)]
pub enum Way {
    /// The editor's own command, with these arguments.
    Launcher { program: PathBuf, args: Vec<String> },
    /// The system's handler for the link's kind: one is registered.
    Handler(String),
}

/// The words of the refusal: the editor can't be told to open a link.
pub fn not_set_up(label: &str) -> String {
    format!("{label} isn't set up to open links.")
}

/// A `.cmd` or `.bat`: started through `cmd.exe`, whose command line is short and
/// whose rules for `%` make each one eight characters long.
fn is_batch(program: &Path) -> bool {
    program.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// Whether a link is short enough for a batch launcher: Rust writes each `%` of
/// an argument for `cmd.exe` as `%%cd:~,%`, which is eight characters.
fn fits_batch(link: &str) -> bool {
    link.len() + 7 * link.matches('%').count() <= BATCH_LINE_MAX
}

/// The arguments that make an editor open a link.
fn launcher_args(link: &str) -> Vec<String> {
    vec!["--open-url".to_string(), link.to_string()]
}

/// How `link` — of the kind `scheme` — is to be opened, given what is found:
/// the editor's command (`launcher`), and whether a program is registered for the
/// kind of link (asked only when there is no command). Err is what to tell the
/// user, in a sentence, when it can't be opened at all.
pub fn plan(scheme: &str, link: &str, launcher: Option<PathBuf>, registered: impl FnOnce() -> bool) -> Result<Way, String> {
    let editor = EDITORS.iter().find(|e| e.scheme == scheme).ok_or("Nook doesn't know this editor's link.")?;
    // The link is this editor's own, or it is not opened by it.
    if !link.strip_prefix(scheme).is_some_and(|rest| rest.starts_with("://")) {
        return Err("That is not a link Nook opens.".into());
    }
    if let Some(program) = launcher.filter(|program| !is_batch(program) || fits_batch(link)) {
        return Ok(Way::Launcher { program, args: launcher_args(link) });
    }
    if registered() {
        return Ok(Way::Handler(link.to_string()));
    }
    Err(not_set_up(editor.label))
}

/// `plan` with this machine's PATH and registry.
pub fn prepare(scheme: &str, link: &str) -> Result<Way, String> {
    let launcher = EDITORS.iter().find(|e| e.scheme == scheme).and_then(|e| platform::find_on_path(e.launcher));
    plan(scheme, link, launcher, || platform::scheme_registered(scheme))
}

/// Starts it. True when the command started, or the link was handed over.
pub fn run(way: &Way) -> bool {
    match way {
        Way::Launcher { program, args } => {
            let mut cmd = Command::new(program);
            cmd.args(args);
            platform::no_console(&mut cmd).spawn().is_ok()
        }
        Way::Handler(link) => platform::open_url(link),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(name: &str) -> Option<PathBuf> {
        Some(PathBuf::from(if cfg!(windows) { format!(r"C:\tools\{name}") } else { format!("/opt/tools/{name}") }))
    }

    const LINK: &str = "vscode://anthropic.claude-code/open?session=abc&prompt=fix%20it%20%26%20go";

    #[test]
    fn the_editors_own_command_opens_the_link_as_two_arguments_and_no_shell() {
        let program = exe("code.exe").unwrap();
        let way = plan("vscode", LINK, Some(program.clone()), || panic!("a command is there: the registry is not asked")).unwrap();
        assert_eq!(way, Way::Launcher { program, args: vec!["--open-url".into(), LINK.into()] });
    }

    #[test]
    fn each_editor_has_its_own_scheme_and_label() {
        // VS Code, its Insiders build and Cursor — what Claude, Codex and Cursor sessions run in.
        for (scheme, launcher, label) in [("vscode", "code", "VS Code"), ("vscode-insiders", "code-insiders", "VS Code Insiders"), ("cursor", "cursor", "Cursor")] {
            let editor = EDITORS.iter().find(|e| e.scheme == scheme).unwrap();
            assert_eq!((editor.launcher, editor.label), (launcher, label));
            let link = format!("{scheme}://anthropic.claude-code/open?session=a");
            assert!(matches!(plan(scheme, &link, exe(launcher), || false), Ok(Way::Launcher { .. })));
            // Nothing found and nothing registered: the editor is named, and nothing is opened.
            assert_eq!(plan(scheme, &link, None, || false), Err(format!("{label} isn't set up to open links.")));
            // Nothing found, but the system has a program for it.
            assert_eq!(plan(scheme, &link, None, || true), Ok(Way::Handler(link.clone())));
        }
    }

    #[test]
    fn a_link_of_another_kind_is_not_opened() {
        // The link must be this editor's own...
        assert!(plan("vscode", "cursor://anthropic.claude-code/open", exe("code.exe"), || true).is_err());
        assert!(plan("vscode", "vscode-insiders://x/y", exe("code.exe"), || true).is_err());
        assert!(plan("vscode", "https://example.com", exe("code.exe"), || true).is_err());
        assert!(plan("vscode", "vscode:/x", exe("code.exe"), || true).is_err());
        // ...and the editor one of the three.
        assert_eq!(plan("claude", "claude://", exe("code.exe"), || true), Err("Nook doesn't know this editor's link.".into()));
        assert!(plan("", "://", None, || true).is_err());
    }

    #[test]
    fn a_batch_launcher_is_not_given_a_line_cmd_cannot_take() {
        let batch = exe("code.cmd");
        assert!(is_batch(batch.as_deref().unwrap()) && !is_batch(exe("code.exe").unwrap().as_path()));
        // A short link goes through a `.cmd`, a long one of percent signs does not...
        assert!(matches!(plan("vscode", LINK, batch.clone(), || false), Ok(Way::Launcher { .. })));
        let long = format!("vscode://anthropic.claude-code/open?session=a&prompt={}", "%C3%A9".repeat(1200));
        assert!(long.len() < 8000 && !fits_batch(&long));
        // ...and then the system's handler is the way, or the editor is said not to be set up.
        assert_eq!(plan("vscode", &long, batch.clone(), || true), Ok(Way::Handler(long.clone())));
        assert_eq!(plan("vscode", &long, batch, || false), Err("VS Code isn't set up to open links.".into()));
        // A real program has no such limit.
        assert!(matches!(plan("vscode", &long, exe("code.exe"), || false), Ok(Way::Launcher { .. })));
    }

    #[test]
    fn the_words_for_the_user_are_plain() {
        assert_eq!(not_set_up("VS Code"), "VS Code isn't set up to open links.");
        assert_eq!(CLAUDE_APP_MISSING, "The Claude app isn't installed.");
    }
}
