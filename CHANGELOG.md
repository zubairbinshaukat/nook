# Changelog

## 0.2.4

- Nook in four languages: English, Ukrainian, Polish and Russian. Pick one in
  Settings; Settings, the island, the Shelf and the agents list follow it at
  once, without resetting a timer, a draft or a session. Names of tools,
  commands, paths and whatever an agent wrote stay as they are. Contributed by
  Valentyn Fetisov.
- Clock and battery cells for the compact island, to choose beside CPU, GPU,
  memory, usage and waiting in Settings. The battery cell is offered only on a
  computer that has a battery. Contributed by Valentyn Fetisov.
- Rotate Claude and Codex usage (off by default, needs "Read Codex usage
  limits"): the compact island switches between the two every five seconds,
  only while both have fresh data, and otherwise shows Claude's usage as
  before. Contributed by Valentyn Fetisov.
- Settings, Connect now says when a tool's hooks are only partly installed:
  it shows "Needs repair" and which events are missing, and Repair adds Nook's
  missing entries and keeps your other hooks. Contributed by Valentyn Fetisov.
- T3 Code sessions work: the arrow brings T3 Code's window forward (or opens
  the session's folder in it), and a finished session's reply goes to its own
  thread through T3 Code's `t3` command. Claude Code run by T3 Code used to be
  refused as an unknown host. Only sessions T3 Code itself runs get a reply
  box, not a Claude Code typed in one of its terminals.
- The island no longer comes back as a black box after your PC was locked for
  hours, slept or woke: Nook notices the lock, the resume, the display
  changing or a WebView2 process dying, makes the island and the agents list
  transparent again and loads the page again if it died. A permission request
  still waiting is shown again on it.
- The island's window is placed in one step and checked, so the top dock no
  longer opens in the middle of the screen at 125 % display scale. Nook's log
  says where it meant to put it and where it is.
- Links to VS Code, Cursor and the Claude app open through the editor's own
  command, so a Scoop or unzipped VS Code no longer shows the Microsoft Store's
  "look for an app" prompt. When nothing is set up to open a link, Nook says so.
- Restart Nook in the tray menu, just above Quit. Before Nook restarts or
  quits it declines every request still waiting, so its relay exits at once
  and the agent asks in the terminal; nothing is ever allowed that way.
- Settings, About credits the people who contributed, with their GitHub
  pictures. The pictures come with the app; Nook fetches nothing.
## 0.2.3

- Codex's 5-hour and 7-day usage limits, beside Claude's in the header, if
  you switch on "Read Codex usage limits" (Settings → Connect → Codex, off by
  default). While a Codex session works, at most every 3 minutes, Nook starts
  the Codex app's own CLI (`codex app-server`) for a few seconds, reads the
  limits over its standard input and output, and closes it. Codex, not Nook,
  asks OpenAI for them. No console window, an 8-second limit, no retries; if
  a read fails, the limits are hidden. Needs the Codex app for Windows.
  Contributed by Valentyn Fetisov.
- Safer backups of the files Nook edits (`~/.claude/settings.json` and the
  others): two changes within the same second no longer share a backup name,
  so the first backup is never overwritten, and a change is refused if the
  file was edited by something else while the preview was open. Contributed
  by Valentyn Fetisov.

## 0.2.2

- Codex's sessions in the island, with Allow / Deny for what Codex asks
  permission for. Hooks installed from Settings into `~/.codex/hooks.json`
  with a diff, a dated backup and a click; Codex runs them once they are
  trusted with `/hooks`. "Show Codex sessions" in Settings.
- Reply to a session from the island once its turn is over: a line to type in
  on the finished card and under the session panel's journal, for Claude Code
  and Codex. Nook types the reply into the terminal the session runs in and
  sends it, so the conversation carries on there; for the Claude Code panel of
  VS Code or Cursor it opens the session with the reply in its prompt, for you
  to send. The box is there only while that window can be found. When Nook
  cannot be sure of the place — another tab is showing, the terminal runs as
  administrator — the reply is not sent anywhere, and what you typed stays in
  the box with the reason.
- An update check you switch on yourself: Settings → About has "Check for
  updates every day" (off by default) and "Check now". When a newer version
  is out, Settings and the island's header say so and open its download.
  It is the only time Nook uses the internet, and it sends nothing about you.
- Settings → Connect is grouped by tool — Claude Code, Cursor, Codex — each
  with its mark.
- The usage limits no longer disappear or go back to older numbers when
  several Claude Code sessions are open: each window keeps its newest report.
- A line of Nook's log no longer shows two timestamps when two things are
  logged in the same second.

## 0.2.1

- The uninstaller and the installer pages now use the Nook icon and artwork: the
  uninstall window, its header logo and the welcome and finish pages no longer
  show the default installer art (in 0.2.0 only the installer file's own icon
  was Nook's).
- The install guide shows the release page with the installer and
  `SHA256SUMS.txt`.
- The open island no longer hides on its own when you click outside it.
  Opened with a shortcut, it now folds to the compact island, which then
  follows "Hide the compact island after". "Hide during full-screen apps" no
  longer mistakes the Start menu, Search, the notification centre, Alt+Tab,
  the lock screen or the moment of switching windows for a full-screen app.

## 0.2.0

- Cursor's agent sessions in the island, next to Claude Code's, for their
  status only (no approvals). Hooks installed from Settings into
  `~/.cursor/hooks.json` with a diff, a dated backup and a click.
- Every session shows which tool it belongs to: a mark (Claude Code's sparkle,
  Cursor's cube) in the session list, the home view, the cards and the folded
  island, and an All / Claude Code / Cursor filter.
- "Show Cursor sessions" in Settings.
- Dock the island to the top, bottom, left or right of the screen. On the
  sides, Home, the Shelf and the compact island stand upright. It sits inside
  the work area, above the taskbar.
- An optional agents list window: one row per project with its status, elapsed
  time and context size. It stays on top and on every virtual desktop, can be
  resized, fades when idle, and a click goes to that session. Rows carry the
  Claude Code or Cursor mark.
- A global shortcut (Ctrl+Alt+N) and a tray item to hide and show the island.
  While it is hidden, it pops up for a request and hides again.
- A context meter for each session, green, amber or red, read from the Claude
  Code transcript. Cursor sessions show none.
- Reading protection: an agent that finishes no longer takes over what you are
  reading. The jump-to-end button, or the agent's row in the sidebar, wiggles
  instead. Permission requests and questions still appear at once.
- The expanded session view stays at the end of the conversation, and a small
  jump-to-end button appears when you scroll up.
- Settings reorganised into eight plain pages with coloured icons, a search and
  a reset for each section. Writing the Claude Code hooks is unchanged: a diff
  preview, a dated backup and an explicit click.
- The installer uses the Nook icon.
- Fixed: the island no longer ends up shifted after it is hidden and shown
  again.
## 0.1.0

First release of Nook, a fork of Coucou for Windows.

- An island at the top of the screen that folds to a thin pill, opens on hover
  or when a session needs you, and rests between beats.
- Claude Code sessions on one page, with their state, last message and
  subagents, and a button that goes to the window each one runs in.
- Permission requests and questions answered from the island, with a real diff
  for edits. No approval without a click; if nobody answers, Claude Code asks
  in the terminal.
- A relay (`nook-hook`) that Claude Code runs on each hook event. It never
  blocks Claude Code, checks it is talking to Nook (same user, `nook.exe`, no
  lower integrity level) and talks only over a named pipe that only the current
  user can open.
- Hooks installed and removed from Settings with a diff preview, a dated backup
  and a click.
- Claude usage limits and CPU, GPU and RAM in the header.
- Gullu, Nook's own buddy, with reactions to the pointer and to status.
- The Shelf: To-do, Timer, Reminders, Media, Mirror and Projects widgets.
- Three configurable global shortcuts, auto-hide in full-screen apps, and
  paging by swipe.
- No telemetry and no network calls.
- Own sounds, synthesized from plain tones; none of Coucou's art or sounds.
- Builds for Linux from the same code.
