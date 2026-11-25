// Everything that differs between operating systems, behind one set of names.
//
// The rest of the app calls `platform::…` and never touches Win32 or a Linux
// API directly. Each OS file exposes the same functions; the compiler picks one.

use std::path::{Path, PathBuf};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use self::linux::*;

/// Wall-clock time in the user's time zone, for log lines and backup names.
pub struct LocalTime {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The user's home directory, where `.claude/settings.json` lives.
pub fn home_dir() -> PathBuf {
    std::env::var_os(HOME_VAR)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

// ── Finding a program ─────────────────────────────────────────────────────────

/// A PATH entry worth looking in: absolute (never the current folder, where a
/// file could be planted) and, on Windows, not the Store's alias folder, whose
/// `codex.exe` is the desktop app's launcher, not the command-line tool.
pub fn usable_path_dir(dir: &Path, windows: bool) -> bool {
    if !dir.is_absolute() {
        return false;
    }
    !(windows
        && dir
            .components()
            .any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case("WindowsApps")))
}

/// Whether `dir` is a PATH entry to look for `stem` in. Windows Terminal is the
/// one program that really lives in the alias folder (`wt.exe` is an alias of the
/// Store app), so it alone may be found there; an editor's stub in that folder
/// only sends the user to the Store.
pub fn path_dir_for(stem: &str, dir: &Path, windows: bool) -> bool {
    usable_path_dir(dir, windows) || (windows && dir.is_absolute() && stem.eq_ignore_ascii_case("wt"))
}

/// The first of `dirs`' files called `stem` with one of `exts` after it
/// (`""` for the bare name), in the order of the folders and then of the
/// extensions. Only the folders `path_dir_for` accepts are looked in. What a
/// file is — `is_file` — is the caller's to say, so this can be tried on a
/// made-up disk.
pub fn find_in(stem: &str, dirs: impl IntoIterator<Item = PathBuf>, exts: &[String], windows: bool, is_file: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    for dir in dirs {
        if !path_dir_for(stem, &dir, windows) {
            continue;
        }
        for ext in exts {
            let candidate = dir.join(format!("{stem}{ext}"));
            if is_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

// ── Links ─────────────────────────────────────────────────────────────────────

/// The scheme of a link, in lower case: letters, digits, `+`, `-` and `.`, the
/// first a letter, then a colon. None for anything that is not one — a Windows
/// path (`C:\…`) comes out as the scheme `c`, which nothing is registered for.
pub fn scheme_of(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    let fine = first.is_ascii_alphabetic() && scheme.len() <= 32 && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    fine.then(|| scheme.to_ascii_lowercase())
}

/// Whether a link may be handed to the system to open: a web address always;
/// any other kind only when a program is registered for its scheme
/// (`registered`), or the system would show its "look for an app in the Store"
/// prompt instead of opening anything.
pub fn may_open(url: &str, registered: impl Fn(&str) -> bool) -> bool {
    match scheme_of(url) {
        Some(scheme) if scheme == "http" || scheme == "https" => true,
        Some(scheme) => registered(&scheme),
        None => false,
    }
}

/// Whether the registry says a program opens links of `scheme`: its key is a
/// URL protocol and has a command to run. `has` answers whether a key (under
/// `HKEY_CLASSES_ROOT`, which merges the user's and the machine's) has a value
/// of that name — or, with none named, whether the key is there.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn scheme_registered_in(scheme: &str, has: impl Fn(&str, Option<&str>) -> bool) -> bool {
    // The scheme becomes part of a key's name: only what a scheme is made of.
    let plain = scheme_of(&format!("{scheme}:")).is_some_and(|checked| checked == scheme);
    plain && has(scheme, Some("URL Protocol")) && has(&format!("{scheme}\\shell\\open\\command"), None)
}

/// Whether `xdg-mime query default x-scheme-handler/<scheme>` named a program.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn handler_listed(output: &str) -> bool {
    !output.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abs(path: &str) -> PathBuf {
        // An absolute path of this platform, from a Windows-style one.
        if cfg!(windows) { PathBuf::from(path) } else { PathBuf::from(path.replace('\\', "/").replacen("C:", "", 1)) }
    }

    /// A made-up disk: these files exist, and nothing else.
    fn disk(files: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |p: &Path| files.iter().any(|f| abs(f) == p)
    }

    fn exts() -> Vec<String> {
        vec![".com".into(), ".exe".into(), ".bat".into(), ".cmd".into()]
    }

    #[test]
    fn an_editor_is_not_found_in_the_store_alias_folder_but_windows_terminal_is() {
        let alias = r"C:\Users\me\AppData\Local\Microsoft\WindowsApps";
        let dirs = || vec![abs(alias), abs(r"C:\Users\me\scoop\shims")];
        let files = &[r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\code.exe", r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\wt.exe", r"C:\Users\me\scoop\shims\code.exe"];
        let on = disk(files);
        // The stub of an editor only sends the user to the Store: the real one, further on, is the one.
        assert_eq!(find_in("code", dirs(), &exts(), true, &on), Some(abs(r"C:\Users\me\scoop\shims\code.exe")));
        assert_eq!(find_in("cursor", dirs(), &exts(), true, &on), None);
        // Windows Terminal's alias is the real thing.
        assert_eq!(find_in("wt", dirs(), &exts(), true, &on), Some(abs(&format!(r"{alias}\wt.exe"))));
        assert!(path_dir_for("WT", &abs(alias), true) && !path_dir_for("wtf", &abs(alias), true) && !path_dir_for("code", &abs(alias), true));
        // Only on Windows is that folder special.
        assert!(path_dir_for("code", &abs(alias), false));
    }

    #[test]
    fn a_relative_path_entry_is_never_looked_in_not_even_for_windows_terminal() {
        let on = |_: &Path| true;
        for dir in ["", ".", "bin", r"..\x"] {
            assert_eq!(find_in("code", [PathBuf::from(dir)], &exts(), true, on), None, "{dir:?}");
            assert_eq!(find_in("wt", [PathBuf::from(dir)], &exts(), true, on), None, "{dir:?}");
            assert_eq!(find_in("code", [PathBuf::from(dir)], &[String::new()], false, on), None, "{dir:?}");
        }
    }

    #[test]
    fn the_first_folder_and_then_the_first_extension_win() {
        let files = &[r"C:\a\code.cmd", r"C:\b\code.exe", r"C:\a\code.exe"];
        let found = find_in("code", [abs(r"C:\a"), abs(r"C:\b")], &exts(), true, disk(files));
        assert_eq!(found, Some(abs(r"C:\a\code.exe")));
        assert_eq!(find_in("code", [abs(r"C:\a")], &[String::new()], false, |p: &Path| p == abs(r"C:\a\code")), Some(abs(r"C:\a\code")));
    }

    #[test]
    fn a_link_names_its_scheme_in_lower_case() {
        assert_eq!(scheme_of("vscode://anthropic.claude-code/open?session=a"), Some("vscode".into()));
        assert_eq!(scheme_of("Cursor://x"), Some("cursor".into()));
        assert_eq!(scheme_of("vscode-insiders://x"), Some("vscode-insiders".into()));
        assert_eq!(scheme_of("claude://"), Some("claude".into()));
        assert_eq!(scheme_of("https://zubyr.dev"), Some("https".into()));
        for not in ["", "no scheme", "://x", "1abc://x", "a b://x", "a_b://x", "a\\b:x", &format!("{}://x", "a".repeat(33))] {
            assert_eq!(scheme_of(not), None, "{not:?}");
        }
    }

    #[test]
    fn a_web_address_always_opens_and_any_other_link_only_when_something_is_registered_for_it() {
        let none = |_: &str| false;
        let all = |_: &str| true;
        for web in ["http://example.com", "https://zubyr.dev", "HTTPS://zubyr.dev"] {
            assert!(may_open(web, none), "{web}");
        }
        // The kinds of link Nook opens: each is refused when nothing is registered for it, for every agent's editor.
        for link in ["vscode://anthropic.claude-code/open?session=a", "vscode-insiders://x", "cursor://anthropic.claude-code/open?session=a", "claude://"] {
            assert!(!may_open(link, none), "{link}");
            assert!(may_open(link, all), "{link}");
        }
        // Only that kind's own answer counts.
        let only_cursor = |scheme: &str| scheme == "cursor";
        assert!(may_open("cursor://x", only_cursor) && !may_open("vscode://x", only_cursor) && !may_open("claude://", only_cursor));
        // Not a link at all: a path, a name.
        for not in ["C:\\Windows\\notepad.exe", "notepad", "", "file:///C:/Windows"] {
            assert!(!may_open(not, none), "{not:?}");
        }
        assert!(!may_open("notepad", all));
    }

    #[test]
    fn a_scheme_is_registered_when_its_key_is_a_url_protocol_with_a_command() {
        // A registry with `cursor` set up whole, `half` lacking its command, `nourl` lacking the protocol mark.
        let keys: &[(&str, Option<&str>)] = &[
            ("cursor", Some("URL Protocol")),
            ("cursor\\shell\\open\\command", None),
            ("half", Some("URL Protocol")),
            ("nourl", None),
            ("nourl\\shell\\open\\command", None),
        ];
        let has = |key: &str, value: Option<&str>| keys.iter().any(|(k, v)| *k == key && (value.is_none() || *v == value));
        assert!(scheme_registered_in("cursor", has));
        assert!(!scheme_registered_in("half", has));
        assert!(!scheme_registered_in("nourl", has));
        assert!(!scheme_registered_in("vscode", has));
        assert!(!scheme_registered_in("claude", has));
        // A scheme that is no scheme never reaches the registry.
        let anything = |_: &str, _: Option<&str>| true;
        for bad in ["", "a\\b", "..\\x", "a b", "Cursor", "x/y"] {
            assert!(!scheme_registered_in(bad, anything), "{bad:?}");
        }
        assert!(scheme_registered_in("vscode-insiders", anything));
    }

    #[test]
    fn a_handler_is_listed_when_xdg_names_a_program() {
        assert!(handler_listed("code.desktop\n"));
        assert!(!handler_listed(""));
        assert!(!handler_listed(" \n"));
    }
}
