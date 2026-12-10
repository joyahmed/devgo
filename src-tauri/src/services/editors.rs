//! Finding the editors and terminals that are actually installed.
//!
//! One `where.exe` for every Windows candidate and one `bash -lic` per
//! running distro, never a process per editor. A stopped distro is not
//! asked: an editor list is not worth booting a VM for. On a Mac there is
//! no crossing at all: the login-shell PATH is one string, resolved once,
//! and a name is found by joining it to each entry, a stat per directory.
//!
//! One `detect()` for both platforms. What differs is the candidate table
//! and the PATH lookup, both cfg-selected; everything after (agents,
//! distros, ids) is one code path.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

use serde::Serialize;

use super::extra_editors::{self, ExtraEditor};
use super::platform::wsl;
#[cfg(windows)]
use super::platform::Quiet;
use crate::models::target::{LaunchTarget, TargetKind};
use crate::services::runtime_log::log_line;

struct Candidate {
    id: &'static str,
    name: &'static str,
    kind: TargetKind,
    /// the command as it appears on PATH. empty on a mac for a program with
    /// no cli worth calling (terminal.app, iterm2) whose only door is
    /// open -a; then args is the whole open line and app decides installed
    exe: &'static str,
    args: &'static str,
    /// how it opens a WSL project; None means it cannot, and launch_target
    /// says so rather than opening the wrong directory
    wsl_args: Option<&'static str>,
    run_args: Option<&'static str>,
    wsl_run_args: Option<&'static str>,
    /// file managers only: how it selects an item inside its parent. None
    /// everywhere else, and on linux, where no file manager has a portable
    /// verb for it and the caller opens the parent folder
    reveal_args: Option<&'static str>,
    /// mac only: the bundle name under /Applications. a mac app is installed
    /// by dragging it there and its cli is a separate step most people
    /// skip, so the bundle is the truth about installation. None on every
    /// windows row: PATH decides
    app: Option<&'static str>,
    /// windows only: the base name of the Start Menu shortcut, without
    /// `.lnk`. an installer that puts nothing on PATH still writes one of
    /// these, and it is the only machine-readable record of where the exe
    /// landed. None everywhere else, and on every row PATH already finds
    win_lnk: Option<&'static str>,
}

// the VS Code family does the crossing itself
#[cfg(windows)]
const REMOTE_URI: &str = crate::models::target::VSCODE_WSL_ARGS;

/// Editors and terminals worth looking for on the Windows side, roughly in
/// the order a WSL-first developer is likely to have them. `vscode` and `wt`
/// must keep the ids `defaults()` seeds, or detection would offer to add
/// what every install already has.
#[cfg(windows)]
const CANDIDATES: &[Candidate] = &[
    Candidate {
        id: "vscode",
        name: "VS Code",
        kind: TargetKind::Editor,
        exe: "code",
        args: "\"{path}\"",
        wsl_args: Some(REMOTE_URI),
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "vscode-insiders",
        name: "VS Code Insiders",
        kind: TargetKind::Editor,
        exe: "code-insiders",
        args: "\"{path}\"",
        wsl_args: Some(REMOTE_URI),
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "cursor",
        name: "Cursor",
        kind: TargetKind::Editor,
        exe: "cursor",
        args: "\"{path}\"",
        wsl_args: Some(REMOTE_URI),
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "windsurf",
        name: "Windsurf",
        kind: TargetKind::Editor,
        exe: "windsurf",
        args: "\"{path}\"",
        wsl_args: Some(REMOTE_URI),
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    // zed's windows cli takes the distro as a flag and resolves the linux
    // path itself; it was None until that cli shipped, and devgo refused
    // WSL projects zed opened fine by hand
    Candidate {
        id: "zed",
        name: "Zed",
        kind: TargetKind::Editor,
        exe: "zed",
        args: "\"{path}\"",
        wsl_args: Some("--wsl {distro} \"{linux_path}\""),
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "sublime",
        name: "Sublime Text",
        kind: TargetKind::Editor,
        exe: "subl",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "idea",
        name: "IntelliJ IDEA",
        kind: TargetKind::Editor,
        exe: "idea",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "webstorm",
        name: "WebStorm",
        kind: TargetKind::Editor,
        exe: "webstorm",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "pycharm",
        name: "PyCharm",
        kind: TargetKind::Editor,
        exe: "pycharm",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "rustrover",
        name: "RustRover",
        kind: TargetKind::Editor,
        exe: "rustrover",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "goland",
        name: "GoLand",
        kind: TargetKind::Editor,
        exe: "goland",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "fleet",
        name: "Fleet",
        kind: TargetKind::Editor,
        exe: "fleet",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    // terminals open WSL projects through the tmux script, like the seed;
    // WT_ARGS shared with it, so a wt removed and added back from this list
    // gets the psmux script and not the bare tab the default used to open
    Candidate {
        id: "wt",
        name: "Windows Terminal",
        kind: TargetKind::Terminal,
        exe: "wt",
        args: crate::models::target::WT_ARGS,
        wsl_args: Some("wsl -d {distro} bash \"{script}\""),
        run_args: Some(crate::models::target::WT_RUN_ARGS),
        wsl_run_args: Some(crate::models::target::WT_WSL_RUN_ARGS),
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "alacritty",
        name: "Alacritty",
        kind: TargetKind::Terminal,
        exe: "alacritty",
        args: "--working-directory \"{path}\"",
        wsl_args: Some("-e wsl -d {distro} bash \"{script}\""),
        run_args: Some("--working-directory \"{path}\" -e cmd /k {command}"),
        wsl_run_args: Some(
            "-e wsl -d {distro} --cd \"{linux_path}\" -e bash -lic \"{command}; exec ${SHELL:-bash} -l\"",
        ),
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "wezterm",
        name: "WezTerm",
        kind: TargetKind::Terminal,
        exe: "wezterm",
        args: "start --cwd \"{path}\"",
        wsl_args: Some("start -- wsl -d {distro} bash \"{script}\""),
        run_args: Some("start --cwd \"{path}\" -- cmd /k {command}"),
        wsl_run_args: Some(
            "start -- wsl -d {distro} --cd \"{linux_path}\" -e bash -lic \"{command}; exec ${SHELL:-bash} -l\"",
        ),
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    // the one file manager windows certainly has, and the same bytes the
    // seed carries. another one - trove, or anything installed by an
    // msi - puts nothing on PATH, so exe alone could never find it; the
    // Start Menu shortcut every installer does write is the second door,
    // and win_lnk is a row saying which one to knock on
    Candidate {
        id: "explorer",
        name: "File Explorer",
        kind: TargetKind::FileManager,
        exe: "explorer",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: Some("\"{path}\""),
        app: None,
        win_lnk: None,
    },
    // copied to Program Files or unzipped onto another drive, never on
    // PATH either way. /select, is explorer's own spelling of reveal and
    // trove answers to it, comma and all, with no space after it
    Candidate {
        id: "trove",
        name: "Trove",
        kind: TargetKind::FileManager,
        exe: "trove",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: Some("/select,\"{path}\""),
        app: None,
        win_lnk: Some("Trove"),
    },
];

// editors and terminals worth looking for on a mac. no wsl form anywhere,
// and every row carries its bundle name, because on a mac the bundle is
// what installed means. when the cli is on the login PATH the cli form
// runs; when only the bundle is there, locate swaps the form for
// open -a "<App>" "{path}". terminal.app and iterm2 have no cli: their
// door is open -a <App> <file>, which opens a window that runs the file,
// the {script} seam. the others have real clis with a working directory
// and a way to run a command; a bundle without its cli on PATH is still
// found, through the binary inside it (Contents/MacOS/<exe>). neovim and
// helix are not here: a mac project is local, so launch_target would
// spawn nvim with no window to live in, the entry that fails to launch
#[cfg(not(windows))]
const CANDIDATES: &[Candidate] = &[
    Candidate {
        id: "vscode",
        name: "VS Code",
        kind: TargetKind::Editor,
        exe: "code",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Visual Studio Code"),
        win_lnk: None,
    },
    Candidate {
        id: "vscode-insiders",
        name: "VS Code Insiders",
        kind: TargetKind::Editor,
        exe: "code-insiders",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Visual Studio Code - Insiders"),
        win_lnk: None,
    },
    Candidate {
        id: "cursor",
        name: "Cursor",
        kind: TargetKind::Editor,
        exe: "cursor",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Cursor"),
        win_lnk: None,
    },
    Candidate {
        id: "windsurf",
        name: "Windsurf",
        kind: TargetKind::Editor,
        exe: "windsurf",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Windsurf"),
        win_lnk: None,
    },
    Candidate {
        id: "zed",
        name: "Zed",
        kind: TargetKind::Editor,
        exe: "zed",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Zed"),
        win_lnk: None,
    },
    Candidate {
        id: "sublime",
        name: "Sublime Text",
        kind: TargetKind::Editor,
        exe: "subl",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Sublime Text"),
        win_lnk: None,
    },
    Candidate {
        id: "idea",
        name: "IntelliJ IDEA",
        kind: TargetKind::Editor,
        exe: "idea",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("IntelliJ IDEA"),
        win_lnk: None,
    },
    Candidate {
        id: "webstorm",
        name: "WebStorm",
        kind: TargetKind::Editor,
        exe: "webstorm",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("WebStorm"),
        win_lnk: None,
    },
    Candidate {
        id: "pycharm",
        name: "PyCharm",
        kind: TargetKind::Editor,
        exe: "pycharm",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("PyCharm"),
        win_lnk: None,
    },
    Candidate {
        id: "rustrover",
        name: "RustRover",
        kind: TargetKind::Editor,
        exe: "rustrover",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("RustRover"),
        win_lnk: None,
    },
    Candidate {
        id: "goland",
        name: "GoLand",
        kind: TargetKind::Editor,
        exe: "goland",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("GoLand"),
        win_lnk: None,
    },
    Candidate {
        id: "fleet",
        name: "Fleet",
        kind: TargetKind::Editor,
        exe: "fleet",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Fleet"),
        win_lnk: None,
    },
    // MAC_TERMINAL_ARGS shared with the seed, as wt shares WT_ARGS:
    // re-adding terminal from this list must give back the session script
    Candidate {
        id: "terminal",
        name: "Terminal",
        kind: TargetKind::Terminal,
        exe: "",
        args: crate::models::target::MAC_TERMINAL_ARGS,
        wsl_args: None,
        run_args: Some(crate::models::target::MAC_TERMINAL_RUN_ARGS),
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Terminal"),
        win_lnk: None,
    },
    Candidate {
        id: "iterm",
        name: "iTerm2",
        kind: TargetKind::Terminal,
        exe: "",
        args: "-a iTerm \"{script}\"",
        wsl_args: None,
        run_args: Some("-a iTerm \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: Some("iTerm"),
        win_lnk: None,
    },
    // the four emulators a mac and a linux box can both have. each opens
    // the session script the way its own cli spells "run this": -e for
    // ghostty and alacritty, start -- for wezterm, bare trailing words for
    // kitty. every one of them wants that part last, so the working
    // directory goes first - it is what the shell lands in when the script
    // finds no tmux. bash "{script}", not the file alone: a /tmp mounted
    // noexec would refuse the file
    //
    // ghostty's -e takes the rest of the line as the command; the tab
    // closes when it exits, which is ghostty's own rule
    //
    // the run form carries {script}, not {command}, for the reason
    // terminal.app's does: a bare `-e claude` is spawned with whatever
    // PATH the app was launched with, and on a mac the row goes through
    // `open`, which hands the line to launchservices and drops that PATH
    // entirely - `claude` lives in ~/.local/bin and was not found. the
    // {script} seam makes the launcher write the same devgo-run-*.command
    // terminal.app gets, preamble and interactive shell included, so one
    // script builder serves every terminal and there is one place to be
    // wrong. the exec'd login shell at the end of that script also holds
    // the tab open past the command, which ghostty's own rule would close.
    //
    // wezterm, kitty and alacritty follow for the same reasons: their run
    // forms put {command} on the line with no shell, so nothing in
    // ~/.zshrc loaded (nvm, fnm, brew shellenv), the emulator split the
    // command into words itself, and the window closed when it ended. see
    // EMULATOR_RUN_ARGS_PRE_SCRIPT
    Candidate {
        id: "ghostty",
        name: "Ghostty",
        kind: TargetKind::Terminal,
        exe: "ghostty",
        args: "--working-directory=\"{path}\" -e bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--working-directory=\"{path}\" -e bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Ghostty"),
        win_lnk: None,
    },
    Candidate {
        id: "wezterm",
        name: "WezTerm",
        kind: TargetKind::Terminal,
        exe: "wezterm",
        args: "start --cwd \"{path}\" -- bash \"{script}\"",
        wsl_args: None,
        run_args: Some("start --cwd \"{path}\" -- bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: Some("WezTerm"),
        win_lnk: None,
    },
    Candidate {
        id: "kitty",
        name: "Kitty",
        kind: TargetKind::Terminal,
        exe: "kitty",
        args: "--directory \"{path}\" bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--directory \"{path}\" bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: Some("kitty"),
        win_lnk: None,
    },
    Candidate {
        id: "alacritty",
        name: "Alacritty",
        kind: TargetKind::Terminal,
        exe: "alacritty",
        args: "--working-directory \"{path}\" -e bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--working-directory \"{path}\" -e bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: Some("Alacritty"),
        win_lnk: None,
    },
    // the linux terminal emulators. none of the rows above match a stock
    // gnome or kde box: Terminal.app and iTerm2 are mac bundles, and
    // ghostty/wezterm/kitty/alacritty are installs a distro does not ship.
    // without these a linux machine detects NO terminal at all, so the
    // terminal key has nothing to open. on a mac none of them are on PATH
    // and the rows never fire, which is why they sit in the shared table.
    //
    // each carries the {script} seam too, and tmux is the one multiplexer
    // that IS native here: without it a linux launch opened a bare shell
    // while windows and a mac both got the three named windows. the flag
    // differs per emulator and a wrong one fails silently, so each is the
    // one its own man page documents, and it is always last.
    //
    // the run form is the session form's bytes: the launcher writes the
    // command into the script, which runs it through "$SHELL" -ic and then
    // execs "$SHELL" -l, as a mac's does. `bash -lc {command}` on the line
    // was split into words by /bin/sh, ran without ~/.bashrc and closed
    // the tab when it ended. see LINUX_RUN_ARGS_PRE_SCRIPT
    Candidate {
        id: "gnome-terminal",
        name: "GNOME Terminal",
        kind: TargetKind::Terminal,
        exe: "gnome-terminal",
        // -- and not -e: -e is deprecated and reads the rest as one string
        args: "--working-directory \"{path}\" -- bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--working-directory \"{path}\" -- bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "konsole",
        name: "Konsole",
        kind: TargetKind::Terminal,
        exe: "konsole",
        // -e catches every following argument, so nothing may follow it
        args: "--workdir \"{path}\" -e bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--workdir \"{path}\" -e bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "xfce4-terminal",
        name: "Xfce Terminal",
        kind: TargetKind::Terminal,
        exe: "xfce4-terminal",
        // -x is the remainder of the line; -e would be one string to parse
        args: "--working-directory=\"{path}\" -x bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--working-directory=\"{path}\" -x bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "tilix",
        name: "Tilix",
        kind: TargetKind::Terminal,
        exe: "tilix",
        // -e runs all text after it, so the man page calls it the last one
        args: "--working-directory=\"{path}\" -e bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--working-directory=\"{path}\" -e bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "foot",
        name: "foot",
        kind: TargetKind::Terminal,
        exe: "foot",
        // foot takes the command as trailing words, with no flag at all
        args: "--working-directory=\"{path}\" bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--working-directory=\"{path}\" bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "terminator",
        name: "Terminator",
        kind: TargetKind::Terminal,
        exe: "terminator",
        // -x is the rest of the line; -e is a single command string
        args: "--working-directory=\"{path}\" -x bash \"{script}\"",
        wsl_args: None,
        run_args: Some("--working-directory=\"{path}\" -x bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "xterm",
        name: "xterm",
        kind: TargetKind::Terminal,
        exe: "xterm",
        // xterm has no working-directory flag, which is why the old form cd'd
        // by hand; the script does its own cd, so -e is the whole line now
        args: "-e bash \"{script}\"",
        wsl_args: None,
        run_args: Some("-e bash \"{script}\""),
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    // the file managers. finder is a bundle with no cli, like terminal.app,
    // so its door is open and both forms are the seed's bytes; -R is
    // the one reveal verb that selects an item, and nothing on linux has a
    // portable equivalent (xdg-open refuses -R), so every row below it
    // leaves reveal_args empty and the caller opens the parent folder.
    //
    // xdg-open first, because it is what devgo revealed with before this
    // was configurable and it honours the desktop's own choice; the named
    // managers sit under it so a box can be pointed straight at one
    Candidate {
        id: "finder",
        name: "Finder",
        kind: TargetKind::FileManager,
        exe: "",
        args: "-a Finder \"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: Some("-R \"{path}\""),
        app: Some("Finder"),
        win_lnk: None,
    },
    Candidate {
        id: "xdg-open",
        name: "Default File Manager",
        kind: TargetKind::FileManager,
        exe: "xdg-open",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "nautilus",
        name: "Files",
        kind: TargetKind::FileManager,
        exe: "nautilus",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "dolphin",
        name: "Dolphin",
        kind: TargetKind::FileManager,
        exe: "dolphin",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "nemo",
        name: "Nemo",
        kind: TargetKind::FileManager,
        exe: "nemo",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "thunar",
        name: "Thunar",
        kind: TargetKind::FileManager,
        exe: "thunar",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "caja",
        name: "Caja",
        kind: TargetKind::FileManager,
        exe: "caja",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
    Candidate {
        id: "pcmanfm",
        name: "PCManFM",
        kind: TargetKind::FileManager,
        exe: "pcmanfm",
        args: "\"{path}\"",
        wsl_args: None,
        run_args: None,
        wsl_run_args: None,
        reveal_args: None,
        app: None,
        win_lnk: None,
    },
];

/// Coding-agent CLIs, on the Windows side and inside each running distro,
/// found the way the editors are: where.exe here, command -v under bash -lic
/// there (so an nvm install is on PATH). On Windows an npm-installed CLI
/// resolves to claude.cmd; where lists it and the terminal's run template
/// runs it. On a Mac the same four names resolve on the login-shell PATH,
/// which is where nvm put them.
pub const AGENTS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("opencode", "OpenCode"),
    ("gemini", "Gemini CLI"),
];

/// Command-line editors worth looking for inside a distro, where wsl.exe
/// gives them the terminal they run in. No GUI terminal emulators: running
/// one inside WSL needs an X server, and a target that opens nothing is
/// worse than no target.
const IN_DISTRO: &[(&str, &str)] = &[
    ("nvim", "Neovim"),
    ("hx", "Helix"),
    ("vim", "Vim"),
    ("emacs", "Emacs"),
    ("micro", "Micro"),
    ("fresh", "Fresh"),
];

/// A command-line editor on the Windows side. Not a `Candidate`: there the
/// exe is both what is looked up and what is launched, and a console program
/// launched bare from a windowless cmd draws nowhere. This one is launched
/// through wt or start, so what is looked up is only the program they run.
#[cfg(any(windows, test))]
// off windows only the tests build it, and they never read exe or program_files
#[cfg_attr(not(windows), allow(dead_code))]
struct TuiEditor {
    id: &'static str,
    name: &'static str,
    exe: &'static str,
    open_arg: &'static str,
    /// where the msi puts it when it is not on PATH, under %ProgramFiles%
    program_files: Option<&'static str>,
}

// the ids are plain, and a distro's nvim is the same row (merge_in_distros)
#[cfg(any(windows, test))]
const TUI_EDITORS: &[TuiEditor] = &[
    TuiEditor {
        id: "nvim",
        name: "Neovim",
        exe: "nvim",
        open_arg: ".",
        program_files: Some(r"Neovim\bin\nvim.exe"),
    },
    TuiEditor {
        id: "hx",
        name: "Helix",
        exe: "hx",
        open_arg: ".",
        program_files: None,
    },
    TuiEditor {
        id: "fresh",
        name: "Fresh",
        exe: "fresh",
        open_arg: ".",
        program_files: None,
    },
];

/// The target for a console editor: a tab in Windows Terminal when it is
/// installed, else a console of its own through `start`, since the launch
/// itself has no window. `program` is the bare exe or its full path, and is
/// quoted when it has a space. Decided at detection, so the row it makes is
/// one fixed line.
#[cfg(any(windows, test))]
fn tui_target(t: &TuiEditor, program: &str, wt: bool) -> LaunchTarget {
    tui_row(t.id, t.name, t.open_arg, program, wt)
}

/// tui_target's line for a row that is not in the table: an extra editor
/// from extra_editors.json.
fn tui_row(
    id: &str,
    name: &str,
    open_arg: &str,
    program: &str,
    wt: bool,
) -> LaunchTarget {
    let program = if program.contains(' ') {
        format!("\"{program}\"")
    } else {
        program.to_string()
    };
    let (executable, args_template) = if wt {
        ("wt", format!("-d \"{{path}}\" {program} {}", open_arg))
    } else {
        (
            "cmd",
            format!("/c start \"\" /d \"{{path}}\" {program} {}", open_arg),
        )
    };
    LaunchTarget {
        id: id.to_string(),
        name: name.to_string(),
        kind: TargetKind::Editor,
        executable: executable.to_string(),
        args_template,
        wsl_executable: None,
        wsl_args_template: None,
        run_args_template: None,
        reveal_args_template: None,
        wsl_distros: Vec::new(),
        wsl_run_args_template: None,
    }
}

/// `rel` under the Program Files folder, if a file is there. `root` is the
/// env var's value, passed in so a test hands it a folder of its own.
#[cfg(windows)]
fn program_files_hit(
    rel: &str,
    root: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let hit = PathBuf::from(root?).join(rel);
    hit.is_file().then_some(hit)
}

fn to_target(c: &Candidate) -> LaunchTarget {
    LaunchTarget {
        id: c.id.to_string(),
        name: c.name.to_string(),
        kind: c.kind,
        executable: c.exe.to_string(),
        args_template: c.args.to_string(),
        wsl_executable: None,
        wsl_args_template: c.wsl_args.map(str::to_string),
        run_args_template: c.run_args.map(str::to_string),
        reveal_args_template: c.reveal_args.map(str::to_string),
        wsl_distros: Vec::new(),
        wsl_run_args_template: c.wsl_run_args.map(str::to_string),
    }
}

/// Fill a row's WSL form: the program as it runs inside a distro. One form
/// for every distro, `{distro}` filled from the project at launch, and
/// `distros` records which ones have it, so a project in any other is
/// refused (see LaunchTarget::installed_in). An editor gets a window of its
/// own (wsl_editor_form); an agent is a command the terminal's WSL run line
/// runs, so its args stay empty.
fn with_wsl_form(
    t: &mut LaunchTarget,
    exe: &str,
    kind: TargetKind,
    distros: Vec<String>,
    wt: bool,
) {
    if kind == TargetKind::Agent {
        t.wsl_executable = Some(exe.to_string());
        t.wsl_args_template = Some(String::new());
    } else {
        let (launcher, args) = wsl_editor_form(exe, wt);
        t.wsl_executable = Some(launcher);
        t.wsl_args_template = Some(args);
    }
    t.wsl_distros = distros;
}

/// The WSL form detection wrote before wsl_editor_form, for `exe`: wsl.exe
/// run bare. TargetStore rewrites a saved row still carrying it.
pub(crate) fn wsl_editor_args_pre_window(exe: &str) -> String {
    format!("-d {{distro}} --cd \"{{linux_path}}\" -e {exe} .")
}

/// A distro's console editor as a launch: a tab in Windows Terminal when it
/// is installed, else a console of its own through `start`, the same choice
/// tui_target makes for the Windows side. Every launch is spawned without a
/// window, so wsl.exe run bare started neovim in a console nobody could
/// see: the log said "started" and nothing opened. `bash -lic` so the
/// program is the login PATH's: a neovim in ~/.local/bin, not the older
/// one apt left in /usr/bin.
pub(crate) fn wsl_editor_form(exe: &str, wt: bool) -> (String, String) {
    let line = format!(
        "wsl -d {{distro}} --cd \"{{linux_path}}\" -e bash -lic \"{exe} .\""
    );
    if wt {
        ("wt".to_string(), line)
    } else {
        ("cmd".to_string(), format!("/c start \"\" {line}"))
    }
}

/// A program found only inside distros: one row under the program's own id
/// and plain name, the WSL form filled and the Windows form empty, so a
/// Windows project is refused rather than handed a linux binary.
fn wsl_only_target(
    exe: &str,
    name: &str,
    kind: TargetKind,
    distros: Vec<String>,
    wt: bool,
) -> LaunchTarget {
    let mut t = LaunchTarget {
        id: exe.to_string(),
        name: name.to_string(),
        kind,
        // an agent has no windows command; an editor's windows half is the
        // empty template, which launch_target reads as "cannot"
        executable: if kind == TargetKind::Agent {
            String::new()
        } else {
            "wsl".to_string()
        },
        args_template: String::new(),
        wsl_executable: None,
        wsl_args_template: None,
        run_args_template: None,
        reveal_args_template: None,
        wsl_distros: Vec::new(),
        wsl_run_args_template: None,
    };
    with_wsl_form(&mut t, exe, kind, distros, wt);
    t
}

/// A target found installed but not yet registered, with where it came
/// from so the UI can say why it is offered.
#[derive(Debug, Clone, Serialize)]
pub struct DetectedTarget {
    pub target: LaunchTarget,
    /// "path" for a program on PATH, "app" for a mac bundle found without
    /// its cli; for a program found in distros, their labels ("WSL",
    /// "Ubuntu · Debian"; see distro_label), after "Windows · " when the
    /// Windows side has it too
    pub source: String,
    /// the resolved exe path, the bundle path, or "Ubuntu-26.04 · nvim";
    /// both, joined by " | ", for a program found on both sides
    pub detail: String,
    /// A row with this id is already saved, and this detection brings a
    /// side it lacks: the WSL form for a Windows-only `nvim`, the Windows
    /// form for a WSL-only one, or distros it has not recorded. Adding it
    /// extends the saved row (see extend_saved) instead of making a second
    /// one, so the UI can say "adds WSL" rather than offering a duplicate.
    /// False for a program not saved at all. Rows that bring nothing new
    /// are not offered (see offer).
    pub extends_saved: bool,
}

// where a mac keeps its applications: the system folder, the user's own,
// and the two the os ships in (terminal.app is under utilities). on
// windows none exist and the walk finds nothing, which is right
fn app_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        // finder is not an application anyone installs; it lives here, and
        // without this directory its row could never be found again by
        // someone who removed it
        PathBuf::from("/System/Library/CoreServices"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.insert(1, PathBuf::from(home).join("Applications"));
    }
    dirs
}

// the bundle for app, if it is installed in any of the usual places
fn app_bundle(app: &str) -> Option<PathBuf> {
    app_dirs()
        .into_iter()
        .map(|d| d.join(format!("{app}.app")))
        .find(|p| p.is_dir())
}

// foot is a wayland client and nothing else: on an X11 session it prints
// "failed to connect to wayland; no compositor running?" and no window
// appears, so a box whose first terminal is foot was seeded a key that
// silently did nothing. it stays in the table because the same binary is
// right under a compositor. footclient needs a `foot --server` in that
// same session, so it is no door out and is not offered either
fn usable_in_session(c: &Candidate, wayland: bool) -> bool {
    c.id != "foot" || wayland
}

// is there a compositor? WAYLAND_DISPLAY is what one sets, and what foot
// itself reads to decide.
//
// pub(crate) because `summon.rs` asks the same question for a different
// reason - the global hotkey crate is x11-only - and two detectors that can
// disagree about which session this is would be worse than one in a module
// named after editors
pub(crate) fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

// is this candidate installed, and how is it launched? in order: its cli
// is on PATH, the cli form as the table spells it (a mac row with no exe
// skips it, no cli is the point of the row); on windows its Start Menu
// shortcut resolved, the same forms with the exe the shortcut points at;
// it has a bundle and the bundle is there, bundle_form; none of those,
// not installed and not offered. `lnks` is the batch shortcut_lookup
// already resolved, keyed by lowercased win_lnk name, and is empty
// everywhere no row asked for one
fn locate(
    c: &Candidate,
    found: &HashMap<String, String>,
    apps: &HashMap<String, String>,
    lnks: &HashMap<String, String>,
) -> Option<DetectedTarget> {
    if !c.exe.is_empty() {
        if let Some(path) = found.get(&c.exe.to_lowercase()) {
            return Some(DetectedTarget {
                target: to_target(c),
                source: "path".to_string(),
                detail: path.clone(),
                extends_saved: false,
            });
        }
    }

    // App Paths before the shortcut: it is the installer's own record of
    // the exe and survives a deleted Start Menu entry. only a row that
    // names a shortcut asks, the same rows the second door is for
    if let Some(path) = c.win_lnk.and_then(|_| apps.get(&c.exe.to_lowercase()))
    {
        let mut target = to_target(c);
        target.executable = path.clone();
        return Some(DetectedTarget {
            target,
            source: "app-paths".to_string(),
            detail: path.clone(),
            extends_saved: false,
        });
    }

    if let Some(path) = c.win_lnk.and_then(|n| lnks.get(&n.to_lowercase())) {
        // the shortcut is the only thing that knows where the installer
        // put it, so the resolved exe replaces the bare command; every
        // template is the row's own
        let mut target = to_target(c);
        target.executable = path.clone();
        return Some(DetectedTarget {
            target,
            source: "shortcut".to_string(),
            detail: path.clone(),
            extends_saved: false,
        });
    }

    let app = c.app?;
    let bundle = app_bundle(app)?;
    Some(DetectedTarget {
        target: bundle_form(c, app, &bundle),
        source: "app".to_string(),
        detail: bundle.to_string_lossy().into_owned(),
        extends_saved: false,
    })
}

// ghostty's mac app is not the cli its linux row runs. the binary inside
// the bundle is the gui: given -e bash "<script>" it opens a window and
// drops the command, no error anywhere, so a mac with ghostty and no
// ghostty on PATH did nothing at all. open -na runs the same line and the
// script really starts. wezterm and kitty ship the real cli inside their
// bundles and are verified working with it, so they keep it; alacritty's
// cask is disabled and nobody can install it to say which group it is in,
// so it keeps the form it shipped with rather than a guess
fn bundle_binary_takes_a_command(c: &Candidate) -> bool {
    c.id != "ghostty"
}

// the launch forms for a candidate whose bundle was found and whose cli
// was not on PATH. a row with no cli (terminal.app, iterm2) is launched
// through open and its args were written as the whole open line; a
// terminal whose in-bundle binary ignores a command gets the same cli
// line handed to open instead; a terminal whose binary sits inside the
// bundle keeps its cli forms with the binary's full path; anything else
// opens through open -a "<App>", with no run form, open cannot carry one.
// pure, so a test hands it a bundle of its own making instead of
// depending on /Applications
fn bundle_form(c: &Candidate, app: &str, bundle: &Path) -> LaunchTarget {
    let mut target = to_target(c);

    if c.exe.is_empty() {
        target.executable = "open".to_string();
        return target;
    }

    if c.kind == TargetKind::Terminal && !bundle_binary_takes_a_command(c) {
        target.executable = "open".to_string();
        target.args_template = format!("-na \"{app}\" --args {}", c.args);
        target.run_args_template =
            c.run_args.map(|a| format!("-na \"{app}\" --args {a}"));
        return target;
    }

    let inside = bundle.join("Contents").join("MacOS").join(c.exe);
    // a file manager is on this side of the rule for the same reason a
    // terminal is: its second template is a flag on its own cli (-R, or
    // whatever it spells select), and open -a cannot carry one
    let has_second_form =
        matches!(c.kind, TargetKind::Terminal | TargetKind::FileManager);
    if has_second_form && inside.is_file() {
        target.executable = inside.to_string_lossy().into_owned();
    } else {
        target.executable = "open".to_string();
        target.args_template = format!("-a \"{app}\" \"{{path}}\"");
        target.run_args_template = None;
        // open -a takes a path and nothing else: no command, and no way to
        // select the item inside its parent
        target.reveal_args_template = None;
    }
    target
}

/// What detection makes of a bundle, by candidate id — the same row a
/// fresh `locate` would hand back for it. `TargetStore` repairs a ghostty
/// row written before the `open` form by reading its replacement here, so
/// the repaired row and a detected one cannot drift apart. None when no
/// row answers to that id, which is every id on windows: no windows row
/// has a bundle.
pub fn bundle_target(id: &str, bundle: &Path) -> Option<LaunchTarget> {
    let c = CANDIDATES.iter().find(|c| c.id == id)?;
    Some(bundle_form(c, c.app?, bundle))
}

/// Where a candidate's bundle is installed, the same look `locate` does.
/// `TargetStore` repairs a stored row whose executable is `open`, and that
/// form carries the app's NAME and no path, so such a row cannot say where
/// its own bundle is — the only way back to it is to look again. None when
/// the app is not installed, which is the right answer: a migration that
/// rewrites a row pointing at nothing has invented a line.
pub fn candidate_bundle(id: &str) -> Option<PathBuf> {
    let c = CANDIDATES.iter().find(|c| c.id == id)?;
    app_bundle(c.app?)
}

/// Everything installed, as targets ready to be added. `running` is passed
/// in so a caller that already paid for `wsl -l --running` does not pay
/// twice; only those distros are asked. `installed` only names them (see
/// distro_label). On a Mac both are empty and the distro loops are never
/// entered.
pub fn detect(
    running: &[String],
    installed: &[String],
    extras: &[ExtraEditor],
) -> Vec<DetectedTarget> {
    let extras = usable_extras(extras);
    // the console editors and the extras ride in the same where call, so it
    // stays one spawn
    #[cfg(windows)]
    let tui_exes = TUI_EDITORS.iter().map(|t| t.exe);
    #[cfg(not(windows))]
    let tui_exes = std::iter::empty::<&str>();
    let names: Vec<&str> = CANDIDATES
        .iter()
        .map(|c| c.exe)
        .chain(tui_exes)
        .chain(extras.iter().map(|e| e.exe.as_str()))
        .filter(|e| !e.is_empty())
        .collect();
    let found = path_lookup(&names);
    let apps = app_paths_lookup(&found);
    // a row App Paths answered needs no shortcut, so powershell is not
    // started for it
    let mut known = found.clone();
    known.extend(apps.iter().map(|(k, v)| (k.clone(), v.clone())));
    let lnks = shortcut_lookup(&known);
    // a distro's console editor opens in wt too when there is one
    let has_wt = found.contains_key("wt");

    let wayland = wayland_session();
    let mut out: Vec<DetectedTarget> = CANDIDATES
        .iter()
        .filter(|c| usable_in_session(c, wayland))
        .filter_map(|c| locate(c, &found, &apps, &lnks))
        .collect();

    // console editors: on PATH, else (Neovim's msi) under Program Files.
    // wt is asked of the same lookup, its row's exe is "wt"
    #[cfg(windows)]
    {
        let wt = found.contains_key("wt");
        let how = if wt { "Windows Terminal" } else { "console" };
        for t in TUI_EDITORS {
            let (program, source, hit) = if let Some(p) = found.get(t.exe) {
                (t.exe.to_string(), "path", p.clone())
            } else if let Some(p) = t.program_files.and_then(|rel| {
                program_files_hit(rel, std::env::var_os("ProgramFiles"))
            }) {
                let p = p.to_string_lossy().into_owned();
                (p.clone(), "folder", p)
            } else {
                continue;
            };
            out.push(DetectedTarget {
                target: tui_target(t, &program, wt),
                source: source.to_string(),
                detail: format!("{hit} · {how}"),
                extends_saved: false,
            });
        }
    }

    // the user's extra editors, after the built-ins so a built-in row is
    // the one offered first
    out.extend(extra_rows(&extras, &found, has_wt, cfg!(windows)));

    // agents on the local side: one lookup for the four names
    let agent_exes: Vec<&str> = AGENTS.iter().map(|(exe, _)| *exe).collect();
    let found = path_lookup(&agent_exes);
    for (exe, name) in AGENTS {
        if !found.contains_key(*exe) {
            continue;
        }
        out.push(DetectedTarget {
            target: LaunchTarget {
                id: (*exe).to_string(),
                name: (*name).to_string(),
                kind: TargetKind::Agent,
                executable: (*exe).to_string(),
                args_template: String::new(),
                wsl_executable: None,
                wsl_args_template: None,
                run_args_template: None,
                reveal_args_template: None,
                wsl_distros: Vec::new(),
                wsl_run_args_template: None,
            },
            source: "path".to_string(),
            detail: format!("agent · {exe}"),
            extends_saved: false,
        });
    }

    // the label is read against every installed distro, not just the
    // running ones: two installed and one running is still two to tell
    // apart. a running distro is installed even if the list call failed
    let mut known: Vec<String> = installed.to_vec();
    for d in running {
        if !known.iter().any(|k| k.eq_ignore_ascii_case(d)) {
            known.push(d.clone());
        }
    }
    // a terminal extra is asked of a distro with the built-in console
    // editors, in the same bash call
    let editors_in_distro: Vec<(&str, &str)> = IN_DISTRO
        .iter()
        .copied()
        .chain(
            extras
                .iter()
                .filter(|e| e.terminal)
                .map(|e| (e.exe.as_str(), e.name.as_str())),
        )
        .collect();
    let mut in_distros: Vec<InDistros> = Vec::new();
    for distro in running {
        let tables: [(&[(&str, &str)], TargetKind); 2] = [
            (AGENTS, TargetKind::Agent),
            (&editors_in_distro, TargetKind::Editor),
        ];
        for (table, kind) in tables {
            for (exe, name) in present_in_distro(distro, table) {
                note_in_distro(&mut in_distros, exe, name, kind, distro);
            }
        }
    }
    merge_in_distros(&mut out, in_distros, &known, has_wt);
    out
}

/// Every id a built-in table gives a row: an extra with one of these is
/// dropped rather than offered as a second row for the same program.
fn builtin_ids() -> Vec<&'static str> {
    #[cfg(windows)]
    let tui = TUI_EDITORS.iter().map(|t| t.id);
    #[cfg(not(windows))]
    let tui = std::iter::empty::<&str>();
    CANDIDATES
        .iter()
        .map(|c| c.id)
        .chain(tui)
        .chain(IN_DISTRO.iter().map(|(exe, _)| *exe))
        .chain(AGENTS.iter().map(|(exe, _)| *exe))
        .collect()
}

/// The extras detection looks for: those no built-in already covers. Each
/// one dropped is a line in the log, so a user wondering why their entry
/// does nothing can find out.
fn usable_extras(extras: &[ExtraEditor]) -> Vec<&ExtraEditor> {
    let (kept, warnings) =
        extra_editors::without_builtins(extras, &builtin_ids());
    for w in warnings {
        log_line!("[DevGo] {}: {w}", extra_editors::FILE_NAME);
    }
    kept
}

/// The rows for the extras `found` (the where.exe lookup) has. A terminal
/// one is a tui row, as nvim's is; `terminal_ok` is false off Windows,
/// where that row's wt/start line means nothing, and then only the
/// windowed extras are offered. Pure, so a test hands it a lookup.
fn extra_rows(
    extras: &[&ExtraEditor],
    found: &HashMap<String, String>,
    wt: bool,
    terminal_ok: bool,
) -> Vec<DetectedTarget> {
    let how = if wt { "Windows Terminal" } else { "console" };
    let mut out = Vec::new();
    for e in extras {
        let Some(hit) = found.get(&e.exe.to_lowercase()) else {
            continue;
        };
        let (target, detail) = if e.terminal {
            if !terminal_ok {
                continue;
            }
            (
                tui_row(&e.id, &e.name, e.open_arg(), &e.exe, wt),
                format!("{hit} · {how} · {}", extra_editors::FILE_NAME),
            )
        } else {
            (
                LaunchTarget {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    kind: TargetKind::Editor,
                    executable: e.exe.clone(),
                    args_template: e.open_arg().to_string(),
                    wsl_executable: None,
                    wsl_args_template: None,
                    run_args_template: None,
                    reveal_args_template: None,
                    wsl_distros: Vec::new(),
                    wsl_run_args_template: None,
                },
                format!("{hit} · {}", extra_editors::FILE_NAME),
            )
        };
        out.push(DetectedTarget {
            target,
            source: "path".to_string(),
            detail,
            extends_saved: false,
        });
    }
    out
}

/// A program found inside one or more distros, before it becomes a row.
type InDistros<'a> = (&'a str, &'a str, TargetKind, Vec<String>);

fn note_in_distro<'a>(
    seen: &mut Vec<InDistros<'a>>,
    exe: &'a str,
    name: &'a str,
    kind: TargetKind,
    distro: &str,
) {
    match seen.iter_mut().find(|(e, _, k, _)| *e == exe && *k == kind) {
        Some((_, _, _, distros)) => {
            if !distros.iter().any(|d| d.eq_ignore_ascii_case(distro)) {
                distros.push(distro.to_string());
            }
        }
        None => seen.push((exe, name, kind, vec![distro.to_string()])),
    }
}

/// One row per program. A program the Windows side found under the same
/// id and kind (nvim, hx, claude, codex) gains the WSL form on that row;
/// one found only in distros gets a row of its own under its plain id. The
/// id is the program's, never the distro's: the project's path picks the
/// side at launch, and a WSL project its own distro.
fn merge_in_distros(
    out: &mut Vec<DetectedTarget>,
    in_distros: Vec<InDistros>,
    known: &[String],
    wt: bool,
) {
    for (exe, name, kind, distros) in in_distros {
        let place = distros
            .iter()
            .map(|d| distro_label(d, known))
            .collect::<Vec<_>>()
            .join(" · ");
        let prefix = if kind == TargetKind::Agent {
            "agent · "
        } else {
            ""
        };
        let detail = distros
            .iter()
            .map(|d| format!("{prefix}{d} · {exe}"))
            .collect::<Vec<_>>()
            .join(", ");
        match out
            .iter_mut()
            .find(|d| d.target.id == exe && d.target.kind == kind)
        {
            Some(found) => {
                with_wsl_form(&mut found.target, exe, kind, distros, wt);
                found.source = format!("Windows · {place}");
                found.detail = format!("{} | {detail}", found.detail);
            }
            None => out.push(DetectedTarget {
                target: wsl_only_target(exe, name, kind, distros, wt),
                source: place,
                detail,
                extends_saved: false,
            }),
        }
    }
}

// whether a row can open a windows project: an agent by its command, an
// editor by its args (a wsl-only editor's executable is "wsl" with empty
// args, which launch_target reads as "cannot")
fn has_windows_form(t: &LaunchTarget) -> bool {
    if t.kind == TargetKind::Agent {
        !t.executable.is_empty()
    } else {
        !t.args_template.is_empty()
    }
}

fn has_wsl_form(t: &LaunchTarget) -> bool {
    t.wsl_executable.is_some() || t.wsl_args_template.is_some()
}

/// The saved row with what a detection of the same program adds to it, or
/// None when it adds nothing. The saved row keeps its id, name and every
/// form it has; only a missing side is filled in from `found`:
///
/// - no Windows form, and `found` has one: its executable and templates.
/// - no WSL form, and `found` has one: its WSL form and distros.
/// - both have a WSL form and the saved row records distros: the distros
///   it lacks are added. A saved row that records none does not know, so
///   it never refuses, and adding a list would make it start refusing.
///
/// A different kind is a different program and is never merged.
pub(crate) fn extend_saved(
    saved: &LaunchTarget,
    found: &LaunchTarget,
) -> Option<LaunchTarget> {
    if saved.id != found.id || saved.kind != found.kind {
        return None;
    }
    let mut t = saved.clone();
    let mut changed = false;
    if !has_windows_form(saved) && has_windows_form(found) {
        t.executable = found.executable.clone();
        t.args_template = found.args_template.clone();
        if t.run_args_template.is_none() {
            t.run_args_template = found.run_args_template.clone();
        }
        if t.reveal_args_template.is_none() {
            t.reveal_args_template = found.reveal_args_template.clone();
        }
        changed = true;
    }
    if !has_wsl_form(saved) && has_wsl_form(found) {
        t.wsl_executable = found.wsl_executable.clone();
        t.wsl_args_template = found.wsl_args_template.clone();
        t.wsl_run_args_template = found.wsl_run_args_template.clone();
        t.wsl_distros = found.wsl_distros.clone();
        changed = true;
    } else if has_wsl_form(saved) && !saved.wsl_distros.is_empty() {
        for d in &found.wsl_distros {
            if !t.installed_in(d) {
                t.wsl_distros.push(d.clone());
                changed = true;
            }
        }
    }
    changed.then_some(t)
}

/// The scan list: each detected row not saved yet, plus each one whose
/// saved row of the same id it would extend (marked extends_saved). A row
/// that brings nothing new, or that a saved distro row already covers
/// (see already_saved), is left out.
pub(crate) fn offer(
    saved: &[LaunchTarget],
    found: Vec<DetectedTarget>,
) -> Vec<DetectedTarget> {
    found
        .into_iter()
        .filter_map(|mut d| {
            match saved.iter().find(|t| t.id == d.target.id) {
                Some(t) => {
                    extend_saved(t, &d.target)?;
                    d.extends_saved = true;
                }
                None if already_saved(saved, &d.target) => return None,
                None => {}
            }
            Some(d)
        })
        .collect()
}

/// The agents each running distro has, as WSL-only agent rows (one per
/// agent, every distro it was found in). Only the distros passed are
/// asked, and the caller passes the running ones: a startup that woke a
/// stopped VM to look would cost seconds and its RAM on every launch.
/// Editors are not asked, so this is one `bash -lic` per distro.
pub fn agents_in_distros(running: &[String]) -> Vec<LaunchTarget> {
    let mut seen: Vec<InDistros> = Vec::new();
    for distro in running {
        for (exe, name) in present_in_distro(distro, AGENTS) {
            note_in_distro(&mut seen, exe, name, TargetKind::Agent, distro);
        }
    }
    seen.into_iter()
        .map(|(exe, name, kind, distros)| {
            wsl_only_target(exe, name, kind, distros, false)
        })
        .collect()
}

/// Saved agent rows that have no WSL form, filled in from `found` (agents
/// detected in running distros). A row is healed only when it is an agent,
/// has no WSL form yet, and an agent of the same id was found in at least
/// one distro; the fill is extend_saved's, so id, name and the Windows side
/// stay as saved. A row that already has a WSL form, an editor or terminal,
/// and an agent not found are all left alone. Only saved rows are read, so
/// an agent the user removed is never brought back. Returns the healed
/// rows, each to replace the saved row of the same id.
pub(crate) fn heal_agent_wsl_halves(
    saved: &[LaunchTarget],
    found: &[LaunchTarget],
) -> Vec<LaunchTarget> {
    saved
        .iter()
        .filter(|s| s.kind == TargetKind::Agent && !has_wsl_form(s))
        .filter_map(|s| {
            let f = found.iter().find(|f| {
                f.id == s.id
                    && f.kind == TargetKind::Agent
                    && has_wsl_form(f)
                    && !f.wsl_distros.is_empty()
            })?;
            // only the WSL half is taken: a found row with a windows form
            // must not rewrite one the user saved without it
            let mut wsl_only = f.clone();
            wsl_only.executable = String::new();
            wsl_only.args_template = String::new();
            extend_saved(s, &wsl_only)
        })
        .collect()
}

/// Whether a detected row is already registered, so the scan list does not
/// offer it again. The same id is the plain case: a saved `nvim` is the
/// detected `nvim` (offer still lists it when it adds a side, see
/// extend_saved). The other is a WSL-only
/// program saved before one row per program and kept under its distro id
/// (`nvim-ubuntu-26-04`, see one_row_per_program): it hides a detected
/// WSL-only row of the same program and kind whose distros it already
/// lists. A detected row with a Windows form is still offered beside it,
/// since that form is something the saved row cannot do.
pub(crate) fn already_saved(
    saved: &[LaunchTarget],
    found: &LaunchTarget,
) -> bool {
    saved.iter().any(|t| {
        if t.id == found.id {
            return true;
        }
        t.kind == found.kind
            && !has_windows_form(found)
            && t.id.starts_with(&format!("{}-", found.id))
            && !t.wsl_distros.is_empty()
            && found.wsl_distros.iter().all(|d| t.installed_in(d))
    })
}

/// Which of a table's commands exist in the distro, in one bash -lic.
fn present_in_distro<'a>(
    distro: &str,
    table: &[(&'a str, &'a str)],
) -> Vec<(&'a str, &'a str)> {
    let list = table
        .iter()
        .map(|(exe, _)| *exe)
        .collect::<Vec<_>>()
        .join(" ");
    let script = format!(
        "for c in {list}; do command -v \"$c\" >/dev/null 2>&1 && echo \"$c\"; done"
    );
    let present = wsl::probe_lines(distro, &script);
    table
        .iter()
        .filter(|(exe, _)| present.iter().any(|p| p == exe))
        .copied()
        .collect()
}

/// What a distro is called in a row's name and in the scan list's "in ...".
/// The id always carries the whole distro; the name only has to tell the
/// installed distros apart, so it says as little as does that:
///
/// - one distro installed: "WSL", there is nothing to tell apart
/// - two or more: the name without its trailing version, "Ubuntu-26.04"
///   is "Ubuntu" and "Debian" stays "Debian"
/// - two that shorten to the same word (Ubuntu-24.04 and Ubuntu-26.04)
///   keep their full names, since the short one would name both
///
/// `installed` is every distro on the box; `distro` counts as one of them
/// whether or not the list has it. Docker Desktop's own distros do not
/// count (see counts_as_user_distro).
pub(crate) fn distro_label(distro: &str, installed: &[String]) -> String {
    let others: Vec<&String> = installed
        .iter()
        .filter(|d| !d.eq_ignore_ascii_case(distro) && counts_as_user_distro(d))
        .collect();
    if others.is_empty() {
        return "WSL".to_string();
    }
    let short = short_distro(distro);
    let clash = others
        .iter()
        .any(|d| short_distro(d).eq_ignore_ascii_case(short));
    if clash {
        distro.to_string()
    } else {
        short.to_string()
    }
}

// docker desktop installs its own wsl distros (docker-desktop and
// docker-desktop-data) that nobody opens an editor in. if they counted, a
// box with one ubuntu plus docker would read as two distros and the row
// would say "Neovim (Ubuntu)" instead of "Neovim (WSL)". a row's own
// distro is never asked about here: distro_label always counts it
fn counts_as_user_distro(distro: &str) -> bool {
    !distro.to_ascii_lowercase().starts_with("docker-desktop")
}

// the distro name with its trailing version dropped: a last segment, after
// a - or _, made only of digits and dots. repeated, so OracleLinux_9_1 is
// OracleLinux, while SUSE-Linux-Enterprise-15-SP6 keeps its name because
// SP6 is not a number. a name that is all version stays whole
fn short_distro(distro: &str) -> &str {
    let mut s = distro;
    while let Some(cut) = s.rfind(['-', '_']) {
        let tail = &s[cut + 1..];
        let version = !tail.is_empty()
            && tail.chars().all(|c| c.is_ascii_digit() || c == '.')
            && tail.chars().any(|c| c.is_ascii_digit());
        if !version || cut == 0 {
            break;
        }
        s = &s[..cut];
    }
    s
}

fn distro_row_name(name: &str, label: &str) -> String {
    format!("{name} ({label})")
}

/// The new name for a saved WSL row still carrying the name detection gave
/// it before distro_label: "Neovim (Ubuntu-26.04)" on nvim-ubuntu-26-04.
/// That exact form is what marks a row nobody renamed: the name is one of
/// the tables' names, the distro in brackets slugifies to the id's tail,
/// and the kind matches the table. Anything else is the user's and gets
/// None, and so does a distro the installed list does not have, since its
/// label cannot be read without knowing what it sits beside. None too when
/// the new name is the old one (Debian beside Ubuntu-26.04 stays Debian).
pub(crate) fn renamed_wsl_row(
    t: &LaunchTarget,
    installed: &[String],
) -> Option<String> {
    t.wsl_executable.as_ref()?;
    let tables = [(AGENTS, TargetKind::Agent), (IN_DISTRO, TargetKind::Editor)];
    for (table, kind) in tables {
        if t.kind != kind {
            continue;
        }
        for (exe, name) in table {
            let Some(slug) = t.id.strip_prefix(&format!("{exe}-")) else {
                continue;
            };
            let Some(distro) = t
                .name
                .strip_prefix(&format!("{name} ("))
                .and_then(|r| r.strip_suffix(')'))
            else {
                continue;
            };
            if slugify(distro) != slug || !installed.iter().any(|d| d == distro)
            {
                continue;
            }
            let new = distro_row_name(name, &distro_label(distro, installed));
            return (new != t.name).then_some(new);
        }
    }
    None
}

/// A saved row as detection made it before one row per program: one
/// program in one distro, its id `<exe>-<slug>`. Returns the table's exe
/// and name and the distro the slug names. Only a row of that exact shape
/// counts: the exe is one of the tables' with the table's kind, the slug
/// is an installed distro's, the Windows form is empty, the WSL form is
/// there, and no distro list has been recorded yet. A row someone added by
/// hand, `vscode-insiders`, or a row already moved, is None.
fn old_distro_row(
    t: &LaunchTarget,
    installed: &[String],
) -> Option<(&'static str, &'static str, String)> {
    if !t.wsl_distros.is_empty()
        || t.wsl_executable.is_none()
        || t.wsl_args_template.is_none()
        || !t.args_template.is_empty()
    {
        return None;
    }
    let table = match t.kind {
        TargetKind::Agent if t.executable.is_empty() => AGENTS,
        TargetKind::Editor => IN_DISTRO,
        _ => return None,
    };
    table.iter().find_map(|(exe, name)| {
        let slug = t.id.strip_prefix(&format!("{exe}-"))?;
        let distro = installed.iter().find(|d| slugify(d) == slug)?;
        Some((*exe, *name, distro.clone()))
    })
}

// the name detection gave a distro row: the plain name, or the name with
// any distro label after it. anything else is a name the user chose
fn auto_named(t: &LaunchTarget, name: &str) -> bool {
    t.name == name
        || t.name
            .strip_prefix(&format!("{name} ("))
            .is_some_and(|r| r.ends_with(')'))
}

// the windows row a program's distro rows merge into: the program's own
// id, the same kind, a windows form and no wsl form of its own yet
fn windows_twin(t: &LaunchTarget, exe: &str, kind: TargetKind) -> bool {
    t.id == exe && t.kind == kind && has_windows_form(t) && !has_wsl_form(t)
}

/// An id that moved in one_row_per_program: (old, new).
pub(crate) type Moved = (String, String);

/// The saved list moved to one row per program, and the ids that moved
/// (old, new) so the defaults pointing at them can follow. None when there
/// is nothing to move. Rules, per program and kind:
///
/// - the old distro rows (see old_distro_row) the detection named, plain
///   or "Neovim (WSL)" / "Neovim (Ubuntu-26.04)", merge into one row. That
///   row is the Windows twin when there is one (the program's own id, a
///   Windows form, no WSL form yet) and keeps its name, whatever it is;
///   else the first of the distro rows, which keeps its id, so a default
///   pointing at it stays valid, and takes the plain name. The merged row
///   gets the distro rows' WSL form and records every distro they named;
///   the others are removed and their ids move to it.
/// - the distro rows must agree on the WSL form. One someone edited makes
///   the forms differ, and then no row merges: each keeps its own form and
///   only records its distro and loses the label in its name.
/// - a distro row the user renamed is theirs: it stays its own row, keeps
///   its name and form, and only records its distro.
///
/// The installed list names the distros; a slug none of them has is left
/// as it is, so an empty list (every mac and linux box) moves nothing, and
/// so does a second pass, since a moved row has its distros recorded.
pub(crate) fn one_row_per_program(
    targets: &[LaunchTarget],
    installed: &[String],
) -> Option<(Vec<LaunchTarget>, Vec<Moved>)> {
    let old: Vec<(usize, &'static str, &'static str, String)> = targets
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            old_distro_row(t, installed).map(|(e, n, d)| (i, e, n, d))
        })
        .collect();
    if old.is_empty() {
        return None;
    }
    let mut rows = targets.to_vec();
    let mut gone: Vec<usize> = Vec::new();
    let mut moved: Vec<(String, String)> = Vec::new();
    let mut groups: Vec<(&'static str, TargetKind)> = Vec::new();
    for (i, exe, _, _) in &old {
        let key = (*exe, targets[*i].kind);
        if !groups.contains(&key) {
            groups.push(key);
        }
    }
    for (exe, kind) in groups {
        let group: Vec<&(usize, &str, &str, String)> = old
            .iter()
            .filter(|(i, e, _, _)| *e == exe && targets[*i].kind == kind)
            .collect();
        let (auto, renamed): (Vec<_>, Vec<_>) = group
            .into_iter()
            .partition(|(i, _, name, _)| auto_named(&targets[*i], name));
        // a renamed row records its distro and is otherwise left alone
        for (i, _, _, distro) in &renamed {
            rows[*i].wsl_distros = vec![distro.clone()];
        }
        let Some((first, _, name, _)) = auto.first() else {
            continue;
        };
        let form = |i: usize| {
            let t = &targets[i];
            (
                t.wsl_executable.clone(),
                t.wsl_args_template.clone(),
                t.wsl_run_args_template.clone(),
            )
        };
        if auto.iter().any(|(i, ..)| form(*i) != form(*first)) {
            for (i, _, name, distro) in &auto {
                rows[*i].name = (*name).to_string();
                rows[*i].wsl_distros = vec![distro.clone()];
            }
            continue;
        }
        let distros: Vec<String> =
            auto.iter().map(|(.., d)| d.clone()).collect();
        let twin = targets.iter().position(|t| windows_twin(t, exe, kind));
        let (into, (wsl_executable, wsl_args, wsl_run)) = match twin {
            Some(w) => (w, form(*first)),
            None => {
                rows[*first].name = (*name).to_string();
                (*first, form(*first))
            }
        };
        rows[into].wsl_executable = wsl_executable;
        rows[into].wsl_args_template = wsl_args;
        rows[into].wsl_run_args_template = wsl_run;
        rows[into].wsl_distros = distros;
        for (i, ..) in &auto {
            if *i != into {
                gone.push(*i);
                moved.push((targets[*i].id.clone(), targets[into].id.clone()));
            }
        }
    }
    let rows = rows
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !gone.contains(i))
        .map(|(_, t)| t)
        .collect();
    Some((rows, moved))
}

pub(crate) fn slugify(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    cleaned.trim_matches('-').replace("--", "-")
}

/// Resolve names against PATH in one spawn. `where` exits non-zero when any
/// name is missing, which is the normal case here, so the status is ignored
/// and stdout parsed: each line is a full path, mapped back to the name that
/// asked for it by file stem.
#[cfg(windows)]
fn path_lookup(names: &[&str]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    if names.is_empty() {
        return found;
    }
    let Ok(out) = Command::new("where.exe").quiet().args(names).output() else {
        return found;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let path = line.trim();
        if path.is_empty() {
            continue;
        }
        // where prints several hits per name (code, code.cmd); the first wins
        if let Some(stem) = std::path::Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
        {
            found.entry(stem).or_insert_with(|| path.to_string());
        }
    }
    found
}

/// The second door on Windows, and one nobody knocks on for free: only a
/// candidate whose cli missed PATH and which names a shortcut is looked
/// for, the Start Menu is not walked unless one does, and powershell is
/// not started unless a `.lnk` was actually found. Keyed by the lowercased
/// `win_lnk` name, so `locate` asks the same question the table spells.
#[cfg(windows)]
fn shortcut_lookup(found: &HashMap<String, String>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let wanted: Vec<&'static str> = CANDIDATES
        .iter()
        .filter(|c| {
            c.exe.is_empty() || !found.contains_key(&c.exe.to_lowercase())
        })
        .filter_map(|c| c.win_lnk)
        .collect();
    if wanted.is_empty() {
        return out;
    }

    let dirs = start_menu_dirs();
    let (mut names, mut lnks) = (Vec::new(), Vec::new());
    for name in wanted {
        if let Some(lnk) = find_shortcut(&dirs, name) {
            names.push(name);
            lnks.push(lnk);
        }
    }
    for (name, target) in names.iter().zip(resolve_shortcuts(&lnks)) {
        if let Some(exe) = resolved_exe(&target) {
            out.insert(name.to_lowercase(), exe);
        }
    }
    out
}

/// `HKCU` then `HKLM` `...\CurrentVersion\App Paths\<exe>.exe`, default
/// value: the exe an installer registered (trove's NSIS writes it). Only
/// for rows that name a shortcut and missed PATH; a value whose file is
/// gone is no answer. Keyed by the lowercased exe, as `found` is.
#[cfg(windows)]
fn app_paths_lookup(
    found: &HashMap<String, String>,
) -> HashMap<String, String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    let mut out = HashMap::new();
    for c in CANDIDATES {
        let key = c.exe.to_lowercase();
        if c.win_lnk.is_none() || key.is_empty() || found.contains_key(&key) {
            continue;
        }
        let sub = format!(
            r"Software\Microsoft\Windows\CurrentVersion\App Paths\{key}.exe"
        );
        let hit =
            [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
                .iter()
                .find_map(|h| {
                    let raw: String = RegKey::predef(*h)
                        .open_subkey(&sub)
                        .ok()?
                        .get_value("")
                        .ok()?;
                    let exe = app_path_value(&raw)?;
                    std::path::Path::new(&exe).is_file().then_some(exe)
                });
        if let Some(exe) = hit {
            out.insert(key, exe);
        }
    }
    out
}

#[cfg(not(windows))]
fn app_paths_lookup(
    _found: &HashMap<String, String>,
) -> HashMap<String, String> {
    HashMap::new()
}

/// An App Paths default value as an exe path: trimmed, outer quotes off,
/// None when empty. Pure, so every OS tests it; only windows calls it
#[cfg_attr(not(windows), allow(dead_code))]
fn app_path_value(raw: &str) -> Option<String> {
    let v = raw.trim().trim_matches('"').trim();
    (!v.is_empty()).then(|| v.to_string())
}

// off windows there are no shortcuts, so the map is empty and locate's
// win_lnk rule can never fire; one signature, no cfg at the call site
#[cfg(not(windows))]
fn shortcut_lookup(
    _found: &HashMap<String, String>,
) -> HashMap<String, String> {
    HashMap::new()
}

/// The two Start Menus: the user's own and the machine-wide one. Which of
/// them an installer wrote to depends on whether it asked for admin, so
/// both are walked and a missing one is simply not there.
#[cfg(windows)]
fn start_menu_dirs() -> Vec<PathBuf> {
    ["APPDATA", "ProgramData"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|v| {
            PathBuf::from(v).join(r"Microsoft\Windows\Start Menu\Programs")
        })
        .filter(|d| d.is_dir())
        .collect()
}

/// How far below a Start Menu root the walk will go. file_type follows a
/// reparse point, so a junction pointing back at its own parent would
/// otherwise be an endless descent inside detect. Real shortcuts sit one
/// or two folders down — a vendor folder, at most a product folder under
/// it — so eight is far past anything an installer writes and still a
/// number the walk cannot run past.
#[cfg(windows)]
const SHORTCUT_MAX_DEPTH: usize = 8;

/// The `<name>.lnk` under any of `dirs`, matched case-insensitively and
/// searched all the way down: an installer drops its shortcut in a vendor
/// folder as often as at the top level. Pure filesystem, no spawn, so a
/// test hands it a tree it built itself rather than the real Start Menu.
#[cfg(windows)]
fn find_shortcut(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    let wanted = format!("{}.lnk", name.to_lowercase());
    // the depth rides with each directory rather than counting the loop:
    // a stack walk visits siblings between levels, so one shared counter
    // would not say how deep the directory in hand actually is
    let mut stack: Vec<(PathBuf, usize)> =
        dirs.iter().map(|d| (d.clone(), 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                if depth < SHORTCUT_MAX_DEPTH {
                    stack.push((entry.path(), depth + 1));
                }
            } else if entry.file_name().to_string_lossy().to_lowercase()
                == wanted
            {
                return Some(entry.path());
            }
        }
    }
    None
}

/// The script `resolve_shortcuts` runs, built apart from the spawn so a
/// test can read the quoting without a shell or a real `.lnk`. Single
/// quotes throughout: the script goes over as one argument, which std
/// re-quotes with double quotes, and a double quote inside it would not
/// survive the round trip. A single quote in a path is doubled, which is
/// PowerShell's own escape, and a single-quoted string is literal, so a
/// `$` in a path is a `$` and not a variable.
#[cfg(windows)]
fn shortcut_script(lnks: &[PathBuf]) -> String {
    let list = lnks
        .iter()
        .map(|p| format!("'{}'", p.to_string_lossy().replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "$w = New-Object -ComObject WScript.Shell; \
         foreach ($p in @({list})) {{ \
         try {{ Write-Output ([string]$w.CreateShortcut($p).TargetPath) }} \
         catch {{ Write-Output '' }} }}"
    )
}

/// Every shortcut resolved in one `powershell.exe`, the way `path_lookup`
/// is one `where.exe`. WScript.Shell is the only reader of a `.lnk`
/// without a COM crate, and a shell is worth starting once, never once
/// per row. One line out per path in, in order, so a shortcut that cannot
/// be read is a blank line rather than a shift in the pairing.
#[cfg(windows)]
fn resolve_shortcuts(lnks: &[PathBuf]) -> Vec<String> {
    if lnks.is_empty() {
        return Vec::new();
    }
    let script = shortcut_script(lnks);
    let Ok(out) = Command::new("powershell.exe")
        .quiet()
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(script)
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .collect()
}

/// A TargetPath is an answer only while something is still there: a
/// shortcut outlives the program it pointed at, and an uninstalled one
/// would otherwise be offered as a target that cannot launch.
#[cfg(windows)]
fn resolved_exe(target: &str) -> Option<String> {
    let t = target.trim();
    (!t.is_empty() && Path::new(t).is_file()).then(|| t.to_string())
}

// the detector's resolution rule, and nothing else: join the name to each
// directory of `path` in order, first file wins, which is what the shell
// would do. pulled out of path_lookup so the launcher's preamble can be
// tested against the very function that decides what devgo detected,
// instead of a second copy of the rule written in the test. compiled on
// windows under test only, for the same reason the mac preamble is: the
// agreement it anchors has no windows half to run.
#[cfg(any(not(windows), test))]
pub(crate) fn binary_on_path(path: &str, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

// the mac twin of the where.exe batch, in no spawns: the PATH is one
// string login_path resolved once, and a name is found by joining it to
// each entry and asking the filesystem, first hit wins, which is what the
// shell would do. not env::var("PATH"): a dock-launched app has the bare
// four directories and every editor cli lives elsewhere. same shape as
// the windows result, lowercase name to resolved path
#[cfg(not(windows))]
fn path_lookup(names: &[&str]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    if names.is_empty() {
        return found;
    }

    let path = super::platform::login_path();

    for name in names {
        if name.is_empty() {
            continue;
        }
        if let Some(hit) = binary_on_path(&path, name) {
            found
                .entry(name.to_lowercase())
                .or_insert_with(|| hit.to_string_lossy().into_owned());
        }
    }

    found
}

/// The first terminal on PATH, in the order the table lists them.
///
/// Linux seeds its registry with this rather than a constant, because there
/// is no one terminal every distro ships: gnome has gnome-terminal, kde has
/// konsole, a wlroots box may have only foot. A machine with none gets no
/// terminal row at all, which is honest - better than a row whose command
/// cannot run.
#[cfg(target_os = "linux")]
pub fn first_terminal() -> Option<LaunchTarget> {
    first_on_path(TargetKind::Terminal)
}

/// The file-manager twin, for the same reason: gnome has nautilus, kde has
/// dolphin, and xdg-open — the row the table lists first — is what the
/// desktop itself answers with. A box with none of them gets no row.
#[cfg(target_os = "linux")]
pub fn first_file_manager() -> Option<LaunchTarget> {
    first_on_path(TargetKind::FileManager)
}

/// The first candidate of a kind whose cli is on PATH, in table order.
#[cfg(target_os = "linux")]
fn first_on_path(kind: TargetKind) -> Option<LaunchTarget> {
    let names: Vec<&str> = CANDIDATES
        .iter()
        .filter(|c| c.kind == kind && !c.exe.is_empty())
        .map(|c| c.exe)
        .collect();
    let found = path_lookup(&names);
    let wayland = wayland_session();
    CANDIDATES
        .iter()
        .find(|c| {
            c.kind == kind
                && !c.exe.is_empty()
                && usable_in_session(c, wayland)
                && found.contains_key(&c.exe.to_lowercase())
        })
        .map(to_target)
}

/// Is this executable resolvable? A full path the user typed, or one
/// `locate` resolved inside a bundle, is checked directly: the PATH lookup
/// only searches PATH and would call it missing.
pub fn is_on_path(exe: &str) -> bool {
    let direct = Path::new(exe);
    if direct.is_absolute() {
        return direct.is_file();
    }
    !path_lookup(&[exe]).is_empty()
}

/// Is this executable a path that is there, but is not a program? The one
/// people hit is a directory: the folder gets typed into the field
/// instead of the binary inside it, and `is_on_path` says the same "not
/// installed" it says for a typo, which sends them looking for an install
/// they already have. Only a full path can be asked; a bare name is
/// PATH's business.
pub fn exists_but_not_a_program(exe: &str) -> bool {
    let direct = Path::new(exe);
    direct.is_absolute() && direct.exists() && !runnable(direct)
}

// windows decides by extension, so being a file is the whole question
#[cfg(windows)]
fn runnable(path: &Path) -> bool {
    path.is_file()
}

// a unix program is a file with an execute bit; without one the shell
// answers "permission denied" on a stderr nobody reads
#[cfg(not(windows))]
fn runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // what where and command -v are asked for, verbatim: no paths, no
    // extensions, so claude.cmd on windows and claude in a distro both
    // resolve
    #[test]
    fn agent_names_are_plain_commands() {
        for (exe, name) in AGENTS {
            assert!(exe.chars().all(|c| c.is_ascii_lowercase()), "{exe}");
            assert!(!name.is_empty());
        }
        assert_eq!(AGENTS.len(), 4);
    }

    // the shell that certainly exists, so the lookup is exercised for real
    #[cfg(windows)]
    const SHELL: &str = "cmd";
    #[cfg(not(windows))]
    const SHELL: &str = "sh";

    #[test]
    fn every_candidate_id_is_unique() {
        let mut ids: Vec<&str> = CANDIDATES.iter().map(|c| c.id).collect();
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), before, "duplicate id in the candidate table");
    }

    // is every occurrence of `seam` inside a double-quoted stretch of the
    // template? nothing in the crate splits a resolved line itself - cmd /c
    // and sh -c do - and both keep a quoted word whole however many spaces
    // are in it. outside the quotes the same value is several arguments
    fn quoted_everywhere(template: &str, seam: &str) -> bool {
        let (bytes, needle) = (template.as_bytes(), seam.as_bytes());
        let mut inside = false;
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'"' {
                inside = !inside;
            } else if bytes[i..].starts_with(needle) {
                if !inside {
                    return false;
                }
                i += needle.len();
                continue;
            }
            i += 1;
        }
        true
    }

    /// A project under `G:\01_tauri\my project`, a temp directory under
    /// `C:\Users\Joy Ahmed`, a distro home at `/home/joy/my project`: every
    /// one of them is one argument only while the template quotes the seam.
    /// {command} is deliberately not in the list - a command is shell syntax
    /// the user typed, and quoting it would run the whole line as a program.
    #[test]
    fn every_shipped_template_quotes_the_path_and_script_seams() {
        use crate::models::target::{
            LINUX_ARGS_PRE_TMUX, MAC_TERMINAL_ARGS, MAC_TERMINAL_RUN_ARGS,
            VSCODE_WSL_ARGS, WT_ARGS, WT_ARGS_PRE_PSMUX, WT_RUN_ARGS,
            WT_RUN_ARGS_PRE, WT_WSL_RUN_ARGS, WT_WSL_RUN_ARGS_PRE,
        };
        let mut templates: Vec<String> = vec![
            WT_ARGS.into(),
            WT_ARGS_PRE_PSMUX.into(),
            WT_RUN_ARGS.into(),
            WT_RUN_ARGS_PRE.into(),
            WT_WSL_RUN_ARGS.into(),
            WT_WSL_RUN_ARGS_PRE.into(),
            VSCODE_WSL_ARGS.into(),
            MAC_TERMINAL_ARGS.into(),
            MAC_TERMINAL_RUN_ARGS.into(),
            wsl_editor_args_pre_window("nvim"),
        ];
        for wt in [true, false] {
            templates
                .push(tui_target(&TUI_EDITORS[0], "nvim", wt).args_template);
            templates.push(wsl_editor_form("nvim", wt).1);
        }
        templates
            .extend(LINUX_TERMINAL_ARGS.iter().map(|(_, a)| a.to_string()));
        // the forms an upgrade reads as well as the ones it writes: a
        // migration compares bytes, so a bare seam here is a bad match
        templates
            .extend(LINUX_ARGS_PRE_TMUX.iter().map(|(_, p, _)| p.to_string()));
        for (_, pre, new) in crate::models::target::LINUX_RUN_ARGS_PRE_SCRIPT
            .iter()
            .chain(crate::models::target::EMULATOR_RUN_ARGS_PRE_SCRIPT)
        {
            templates.extend([pre.to_string(), new.to_string()]);
        }
        for (pre, new) in crate::models::target::WSL_RUN_ARGS_PRE_LOGIN_SHELL {
            templates.extend([pre.to_string(), new.to_string()]);
        }
        for c in CANDIDATES {
            templates.push(c.args.to_string());
            templates.extend(c.wsl_args.map(str::to_string));
            templates.extend(c.run_args.map(str::to_string));
            templates.extend(c.wsl_run_args.map(str::to_string));
            templates.extend(c.reveal_args.map(str::to_string));
        }
        for t in crate::models::target::defaults() {
            templates.push(t.args_template);
            templates.extend(t.wsl_args_template);
            templates.extend(t.run_args_template);
            templates.extend(t.wsl_run_args_template);
            templates.extend(t.reveal_args_template);
        }

        for template in &templates {
            for seam in ["{path}", "{script}", "{linux_path}"] {
                assert!(
                    quoted_everywhere(template, seam),
                    "{seam} is bare, so a space in it splits the line: {template}"
                );
            }
        }
    }

    /// A console editor is not a window program: in Windows Terminal it gets
    /// a tab started in the project, and a WSL project has no Windows form.
    #[test]
    fn a_windows_terminal_editor_opens_in_wt_at_the_project() {
        let nvim = tui_target(&TUI_EDITORS[0], "nvim", true);
        assert_eq!(
            nvim.resolve(r"G:\01_tauri\my app", None),
            Some(("wt".into(), r#"-d "G:\01_tauri\my app" nvim ."#.into()))
        );
        assert!(nvim.resolve("x", Some(("Ubuntu", "/home"))).is_none());
    }

    /// The launch has no window, so without wt the editor is handed to
    /// `start`, which gives it a console of its own.
    #[test]
    fn without_wt_a_terminal_editor_gets_its_own_console() {
        let nvim = tui_target(&TUI_EDITORS[0], "nvim", false);
        assert_eq!(
            nvim.resolve(r"G:\01_tauri\my app", None),
            Some((
                "cmd".into(),
                r#"/c start "" /d "G:\01_tauri\my app" nvim ."#.into()
            ))
        );
    }

    #[test]
    fn a_program_files_neovim_is_quoted() {
        let exe = r"C:\Program Files\Neovim\bin\nvim.exe";
        let quoted = format!("\"{exe}\"");
        let wt = tui_target(&TUI_EDITORS[0], exe, true);
        assert_eq!(wt.args_template, format!("-d \"{{path}}\" {quoted} ."));
        let console = tui_target(&TUI_EDITORS[0], exe, false);
        assert_eq!(
            console.args_template,
            format!("/c start \"\" /d \"{{path}}\" {quoted} .")
        );
    }

    // the shipped rel path uses backslashes, which only windows splits on
    #[cfg(windows)]
    #[test]
    fn program_files_hit_finds_the_msi_folder_only() {
        let root = std::env::temp_dir().join("devgo-editors-pf-test");
        let _ = std::fs::remove_dir_all(&root);
        let rel = r"Neovim\bin\nvim.exe";
        // folder there, file not
        std::fs::create_dir_all(root.join("Neovim").join("bin")).unwrap();
        assert!(program_files_hit(rel, Some(root.clone().into())).is_none());
        std::fs::write(root.join("Neovim").join("bin").join("nvim.exe"), "")
            .unwrap();
        let hit = program_files_hit(rel, Some(root.clone().into()));
        assert_eq!(hit, Some(root.join(rel)));
        assert!(program_files_hit(rel, None).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Every WSL run line detection offers is one an upgrade also lands on,
    /// so an added Alacritty and a migrated one are the same bytes, and
    /// none of them leaves the tab in bash when the user's shell is zsh.
    #[cfg(windows)]
    #[test]
    fn every_offered_wsl_run_line_ends_in_the_login_shell() {
        use crate::models::target::WSL_RUN_ARGS_PRE_LOGIN_SHELL;
        let offered: Vec<&str> =
            CANDIDATES.iter().filter_map(|c| c.wsl_run_args).collect();
        assert_eq!(offered.len(), WSL_RUN_ARGS_PRE_LOGIN_SHELL.len());
        for line in offered {
            assert!(
                WSL_RUN_ARGS_PRE_LOGIN_SHELL
                    .iter()
                    .any(|(_, new)| *new == line),
                "{line}"
            );
            assert!(line.ends_with("exec ${SHELL:-bash} -l\""), "{line}");
        }
    }

    /// A detected VS Code or Windows Terminal is the seeded one: same id, so
    /// it is never offered as new, and the same templates, so a fresh install
    /// and a detected add behave alike.
    #[test]
    fn detected_seeds_match_the_seeded_defaults() {
        for seed in crate::models::target::defaults() {
            let c = CANDIDATES
                .iter()
                .find(|c| c.id == seed.id)
                .unwrap_or_else(|| panic!("{} has no candidate", seed.id));
            // a row with no cli (terminal.app) is only ever launched as
            // its bundle form, so that is the one to compare
            let t = match c.app {
                Some(app) if c.exe.is_empty() => {
                    bundle_form(c, app, Path::new(""))
                }
                _ => to_target(c),
            };
            assert_eq!(t.executable, seed.executable);
            assert_eq!(t.args_template, seed.args_template);
            assert_eq!(t.wsl_args_template, seed.wsl_args_template);
            assert_eq!(t.run_args_template, seed.run_args_template);
            assert_eq!(t.wsl_run_args_template, seed.wsl_run_args_template);
            assert_eq!(t.reveal_args_template, seed.reveal_args_template);
        }
    }

    /// A VS Code fork carries the remote-URI form; a Windows-only editor
    /// carries none, so launch_target refuses rather than opening the wrong
    /// directory.
    #[cfg(windows)]
    #[test]
    fn wsl_form_decides_whether_a_target_can_open_wsl() {
        let code = CANDIDATES.iter().find(|c| c.id == "cursor").unwrap();
        let t = to_target(code);
        assert!(t.resolve("x", Some(("Ubuntu", "/home/user"))).is_some());

        let subl = CANDIDATES.iter().find(|c| c.id == "sublime").unwrap();
        let t = to_target(subl);
        assert!(t.resolve("x", Some(("Ubuntu", "/home/user"))).is_none());
        assert!(t.resolve(r"G:\dev", None).is_some(), "still opens Windows");

        // a third form: the program crosses with its own flag
        let zed = CANDIDATES.iter().find(|c| c.id == "zed").unwrap();
        let (_, args) = to_target(zed)
            .resolve("x", Some(("Ubuntu", "/home/user/p")))
            .unwrap();
        assert_eq!(args, "--wsl Ubuntu \"/home/user/p\"");
    }

    fn distros(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn one_installed_distro_reads_wsl() {
        let one = distros(&["Ubuntu-26.04"]);
        assert_eq!(distro_label("Ubuntu-26.04", &one), "WSL");
        // the list call failed: the distro still counts as one
        assert_eq!(distro_label("Ubuntu-26.04", &[]), "WSL");
    }

    #[test]
    fn docker_desktop_distros_are_not_counted() {
        let box_ =
            distros(&["Ubuntu-26.04", "docker-desktop", "docker-desktop-data"]);
        assert_eq!(distro_label("Ubuntu-26.04", &box_), "WSL");
        let upper = distros(&["Ubuntu-26.04", "Docker-Desktop"]);
        assert_eq!(distro_label("Ubuntu-26.04", &upper), "WSL");
        // two real distros beside docker still tell each other apart
        let two = distros(&[
            "Ubuntu-26.04",
            "Debian",
            "docker-desktop",
            "docker-desktop-data",
        ]);
        assert_eq!(distro_label("Ubuntu-26.04", &two), "Ubuntu");
        assert_eq!(distro_label("Debian", &two), "Debian");
    }

    #[test]
    fn two_distinct_distros_read_their_short_names() {
        let two = distros(&["Ubuntu-26.04", "Debian"]);
        assert_eq!(distro_label("Ubuntu-26.04", &two), "Ubuntu");
        assert_eq!(distro_label("Debian", &two), "Debian");
        assert_eq!(short_distro("OracleLinux_9_1"), "OracleLinux");
        assert_eq!(short_distro("openSUSE-Leap-15.6"), "openSUSE-Leap");
        assert_eq!(
            short_distro("SUSE-Linux-Enterprise-15-SP6"),
            "SUSE-Linux-Enterprise-15-SP6"
        );
        assert_eq!(short_distro("kali-linux"), "kali-linux");
        assert_eq!(short_distro("-26.04"), "-26.04");
    }

    #[test]
    fn two_distros_that_shorten_alike_keep_their_full_names() {
        let both = distros(&["Ubuntu-24.04", "Ubuntu-26.04", "Debian"]);
        assert_eq!(distro_label("Ubuntu-24.04", &both), "Ubuntu-24.04");
        assert_eq!(distro_label("Ubuntu-26.04", &both), "Ubuntu-26.04");
        // only the pair that collides keeps the long form
        assert_eq!(distro_label("Debian", &both), "Debian");
        // a bare Ubuntu beside Ubuntu-26.04 collides the same way
        let bare = distros(&["Ubuntu", "Ubuntu-26.04"]);
        assert_eq!(distro_label("Ubuntu", &bare), "Ubuntu");
        assert_eq!(distro_label("Ubuntu-26.04", &bare), "Ubuntu-26.04");
    }

    fn saved_row(id: &str, name: &str, kind: TargetKind) -> LaunchTarget {
        LaunchTarget {
            id: id.into(),
            name: name.into(),
            kind,
            executable: String::new(),
            args_template: String::new(),
            wsl_executable: Some("wsl".into()),
            wsl_args_template: Some(String::new()),
            run_args_template: None,
            reveal_args_template: None,
            wsl_distros: Vec::new(),
            wsl_run_args_template: None,
        }
    }

    #[test]
    fn only_a_saved_row_with_the_old_auto_name_is_renamed() {
        let one = distros(&["Ubuntu-26.04"]);
        let two = distros(&["Ubuntu-26.04", "Debian"]);
        let nvim = saved_row(
            "nvim-ubuntu-26-04",
            "Neovim (Ubuntu-26.04)",
            TargetKind::Editor,
        );
        let codex = saved_row(
            "codex-ubuntu-26-04",
            "Codex (Ubuntu-26.04)",
            TargetKind::Agent,
        );
        assert_eq!(
            renamed_wsl_row(&nvim, &one).as_deref(),
            Some("Neovim (WSL)")
        );
        assert_eq!(
            renamed_wsl_row(&codex, &two).as_deref(),
            Some("Codex (Ubuntu)")
        );

        // the user's own name, a name that would not change, a distro the
        // list does not have, and the wrong kind are all left alone
        let mine =
            saved_row("nvim-ubuntu-26-04", "My Neovim", TargetKind::Editor);
        assert_eq!(renamed_wsl_row(&mine, &one), None);
        let debian =
            saved_row("nvim-debian", "Neovim (Debian)", TargetKind::Editor);
        assert_eq!(renamed_wsl_row(&debian, &two), None);
        assert_eq!(renamed_wsl_row(&nvim, &distros(&["Debian"])), None);
        let odd = saved_row(
            "nvim-ubuntu-26-04",
            "Neovim (Ubuntu-26.04)",
            TargetKind::Agent,
        );
        assert_eq!(renamed_wsl_row(&odd, &one), None);
        // a distro whose slug is not the id's tail is someone's edit
        let moved = saved_row(
            "nvim-debian",
            "Neovim (Ubuntu-26.04)",
            TargetKind::Editor,
        );
        assert_eq!(renamed_wsl_row(&moved, &two), None);

        // and the renamed row is not renamed again
        let mut done = nvim.clone();
        done.name = renamed_wsl_row(&nvim, &one).unwrap();
        assert_eq!(renamed_wsl_row(&done, &one), None);
        assert_eq!(renamed_wsl_row(&done, &two), None);
    }

    const NVIM_WSL_ARGS: &str =
        "wsl -d {distro} --cd \"{linux_path}\" -e bash -lic \"nvim .\"";
    // what a row saved before the window fix carries, and what the one
    // row per program merge copies across unchanged
    const NVIM_WSL_ARGS_PRE: &str =
        "-d {distro} --cd \"{linux_path}\" -e nvim .";

    fn found(target: LaunchTarget, source: &str) -> DetectedTarget {
        DetectedTarget {
            target,
            source: source.into(),
            detail: String::new(),
            extends_saved: false,
        }
    }

    fn windows_claude() -> LaunchTarget {
        LaunchTarget {
            id: "claude".into(),
            name: "Claude Code".into(),
            kind: TargetKind::Agent,
            executable: "claude".into(),
            args_template: String::new(),
            wsl_executable: None,
            wsl_args_template: None,
            run_args_template: None,
            reveal_args_template: None,
            wsl_distros: Vec::new(),
            wsl_run_args_template: None,
        }
    }

    fn claude_in(names: &[&str]) -> LaunchTarget {
        wsl_only_target(
            "claude",
            "Claude Code",
            TargetKind::Agent,
            distros(names),
            false,
        )
    }

    /// The row Joy had: claude saved with only its Windows half. Found in a
    /// running distro, it gains the WSL half and keeps everything saved.
    #[test]
    fn a_windows_only_agent_found_in_a_running_distro_is_healed() {
        let mut saved = windows_claude();
        saved.name = "My Claude".into();
        let healed = heal_agent_wsl_halves(
            std::slice::from_ref(&saved),
            &[claude_in(&["Ubuntu"])],
        );
        assert_eq!(healed.len(), 1);
        let t = &healed[0];
        assert_eq!((t.id.as_str(), t.name.as_str()), ("claude", "My Claude"));
        assert_eq!(t.executable, "claude");
        assert_eq!(t.wsl_executable.as_deref(), Some("claude"));
        assert_eq!(t.wsl_args_template.as_deref(), Some(""));
        assert_eq!(t.wsl_distros, distros(&["Ubuntu"]));
    }

    #[test]
    fn an_agent_that_already_has_a_wsl_form_is_not_healed() {
        let mut saved = windows_claude();
        saved.wsl_executable = Some("claude".into());
        saved.wsl_args_template = Some(String::new());
        saved.wsl_distros = distros(&["Debian"]);
        let healed = heal_agent_wsl_halves(&[saved], &[claude_in(&["Ubuntu"])]);
        assert!(healed.is_empty(), "{healed:?}");
    }

    #[test]
    fn a_row_that_is_not_an_agent_is_not_healed() {
        let mut saved = windows_claude();
        saved.kind = TargetKind::Editor;
        saved.args_template = ".".into();
        let healed = heal_agent_wsl_halves(&[saved], &[claude_in(&["Ubuntu"])]);
        assert!(healed.is_empty(), "{healed:?}");
    }

    #[test]
    fn an_agent_not_found_in_any_distro_is_not_healed() {
        let saved = vec![windows_claude()];
        assert!(heal_agent_wsl_halves(&saved, &[]).is_empty());
        let codex = wsl_only_target(
            "codex",
            "Codex",
            TargetKind::Agent,
            distros(&["Ubuntu"]),
            false,
        );
        assert!(heal_agent_wsl_halves(&saved, &[codex]).is_empty());
        // found with no distro is not found
        assert!(heal_agent_wsl_halves(&saved, &[claude_in(&[])]).is_empty());
    }

    // a found row's windows form never lands on a saved row without one
    #[test]
    fn healing_takes_only_the_wsl_half() {
        let mut saved = windows_claude();
        saved.executable = String::new();
        let mut found = claude_in(&["Ubuntu"]);
        found.executable = "claude".into();
        let healed = heal_agent_wsl_halves(&[saved], &[found]);
        assert_eq!(healed.len(), 1);
        assert_eq!(healed[0].executable, "");
        assert_eq!(healed[0].wsl_distros, distros(&["Ubuntu"]));
    }

    // what detect gives a box with neovim and claude on windows and in two
    // distros, without asking a real distro
    fn detected_on_both_sides() -> Vec<DetectedTarget> {
        let mut out = vec![
            found(tui_target(&TUI_EDITORS[0], "nvim", true), "path"),
            found(windows_claude(), "path"),
        ];
        let mut seen = Vec::new();
        for d in ["Ubuntu-26.04", "Debian"] {
            note_in_distro(&mut seen, "nvim", "Neovim", TargetKind::Editor, d);
        }
        // the same distro noted twice is recorded once
        note_in_distro(
            &mut seen,
            "nvim",
            "Neovim",
            TargetKind::Editor,
            "ubuntu-26.04",
        );
        note_in_distro(
            &mut seen,
            "claude",
            "Claude Code",
            TargetKind::Agent,
            "Ubuntu-26.04",
        );
        merge_in_distros(
            &mut out,
            seen,
            &distros(&["Ubuntu-26.04", "Debian"]),
            true,
        );
        out
    }

    #[test]
    fn detection_merges_a_program_found_on_windows_and_in_distros_into_one_row()
    {
        let out = detected_on_both_sides();
        assert_eq!(out.len(), 2, "{out:?}");
        let nvim = &out[0].target;
        assert_eq!((nvim.id.as_str(), nvim.name.as_str()), ("nvim", "Neovim"));
        assert_eq!(nvim.executable, "wt", "the windows form stays");
        assert_eq!(nvim.wsl_executable.as_deref(), Some("wt"));
        assert_eq!(nvim.wsl_args_template.as_deref(), Some(NVIM_WSL_ARGS));
        assert_eq!(nvim.wsl_distros, distros(&["Ubuntu-26.04", "Debian"]));
        assert_eq!(out[0].source, "Windows · Ubuntu · Debian");
        let claude = &out[1].target;
        assert_eq!(claude.id, "claude");
        assert_eq!(claude.executable, "claude");
        assert_eq!(claude.wsl_executable.as_deref(), Some("claude"));
        assert_eq!(claude.wsl_args_template.as_deref(), Some(""));
        assert_eq!(claude.wsl_distros, distros(&["Ubuntu-26.04"]));
        assert_eq!(out[1].source, "Windows · Ubuntu");
    }

    #[test]
    fn a_program_found_only_in_distros_is_one_row_with_only_the_wsl_form() {
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for d in ["Ubuntu-26.04", "Debian"] {
            note_in_distro(&mut seen, "hx", "Helix", TargetKind::Editor, d);
            note_in_distro(&mut seen, "codex", "Codex", TargetKind::Agent, d);
        }
        // no wt on this box: the editor gets a console of its own
        merge_in_distros(
            &mut out,
            seen,
            &distros(&["Ubuntu-26.04", "Debian"]),
            false,
        );
        assert_eq!(out.len(), 2, "{out:?}");
        let hx = &out[0].target;
        assert_eq!((hx.id.as_str(), hx.name.as_str()), ("hx", "Helix"));
        assert_eq!(out[0].source, "Ubuntu · Debian");
        assert_eq!(hx.wsl_distros, distros(&["Ubuntu-26.04", "Debian"]));
        assert!(hx.resolve(r"G:\dev", None).is_none(), "no windows form");
        let (exe, args) =
            hx.resolve("x", Some(("Debian", "/srv/app"))).unwrap();
        assert_eq!(exe, "cmd");
        assert_eq!(
            args,
            "/c start \"\" wsl -d Debian --cd \"/srv/app\" -e bash -lic \"hx .\""
        );
        let codex = &out[1].target;
        assert_eq!(codex.id, "codex");
        assert!(codex.executable.is_empty(), "no windows command");
        assert_eq!(codex.wsl_executable.as_deref(), Some("codex"));
    }

    /// The merged row opens a Windows project with its Windows form and a
    /// WSL project with its WSL form, in the distro the project names.
    #[test]
    fn the_project_side_picks_the_form_and_a_wsl_project_its_own_distro() {
        let out = detected_on_both_sides();
        let nvim = &out[0].target;
        let (exe, args) = nvim.resolve(r"G:\dev\app", None).unwrap();
        assert_eq!(exe, "wt");
        assert_eq!(args, "-d \"G:\\dev\\app\" nvim .");
        for distro in ["Ubuntu-26.04", "Debian"] {
            let (exe, args) =
                nvim.resolve("x", Some((distro, "/home/u/app"))).unwrap();
            assert_eq!(exe, "wt", "a window to draw in");
            assert_eq!(
                args,
                format!(
                    "wsl -d {distro} --cd \"/home/u/app\" -e bash -lic \"nvim .\""
                )
            );
        }
        assert!(nvim.installed_in("debian"), "matched without case");
        assert!(!nvim.installed_in("kali-linux"));
    }

    #[test]
    fn a_saved_row_that_already_has_every_side_hides_the_detected_one() {
        let out = detected_on_both_sides();
        let saved: Vec<LaunchTarget> =
            out.iter().map(|d| d.target.clone()).collect();
        assert!(already_saved(&saved, &out[0].target));
        assert!(offer(&saved, out).is_empty());

        // a wsl-only row kept under its old distro id covers a wsl-only
        // detection in the distros it lists, and not a windows form
        let mut old = wsl_only_target(
            "nvim",
            "Neovim",
            TargetKind::Editor,
            distros(&["Ubuntu-26.04"]),
            true,
        );
        old.id = "nvim-ubuntu-26-04".into();
        let saved = vec![old];
        let wsl_only = wsl_only_target(
            "nvim",
            "Neovim",
            TargetKind::Editor,
            distros(&["Ubuntu-26.04"]),
            true,
        );
        assert!(already_saved(&saved, &wsl_only));
        let in_debian = wsl_only_target(
            "nvim",
            "Neovim",
            TargetKind::Editor,
            distros(&["Debian"]),
            true,
        );
        assert!(!already_saved(&saved, &in_debian));
        let both = detected_on_both_sides();
        let offered = offer(&saved, both);
        assert_eq!(offered.len(), 2);
        assert!(offered.iter().all(|d| !d.extends_saved));
    }

    /// A Windows-only nvim saved before neovim was found in a distro is not
    /// hidden for good: the scan offers it as extending the saved row, and
    /// adding it fills in the WSL form under the saved id and name.
    #[test]
    fn a_rescan_extends_a_windows_only_saved_nvim_with_the_wsl_form() {
        let mut windows = tui_target(&TUI_EDITORS[0], "nvim", true);
        windows.name = "My Neovim".into();
        let saved = vec![windows.clone(), windows_claude()];
        let offered = offer(&saved, detected_on_both_sides());
        assert_eq!(offered.len(), 2, "{offered:?}");
        assert!(offered.iter().all(|d| d.extends_saved));

        let t = extend_saved(&windows, &offered[0].target).unwrap();
        assert_eq!((t.id.as_str(), t.name.as_str()), ("nvim", "My Neovim"));
        assert_eq!(t.args_template, windows.args_template);
        assert_eq!(t.wsl_args_template.as_deref(), Some(NVIM_WSL_ARGS));
        assert_eq!(t.wsl_distros, distros(&["Ubuntu-26.04", "Debian"]));
        // once extended, the same scan has nothing left to add
        assert!(extend_saved(&t, &offered[0].target).is_none());
        assert!(offer(std::slice::from_ref(&t), detected_on_both_sides())
            .iter()
            .all(|d| d.target.id != "nvim"));

        // a new distro is added to a row that records distros
        let mut one = t.clone();
        one.wsl_distros = distros(&["Ubuntu-26.04"]);
        let more = extend_saved(&one, &offered[0].target).unwrap();
        assert_eq!(more.wsl_distros, distros(&["Ubuntu-26.04", "Debian"]));
        // a row that records none never refuses, and stays that way
        let mut unknown = t.clone();
        unknown.wsl_distros.clear();
        assert!(extend_saved(&unknown, &offered[0].target).is_none());
        // the windows side fills a wsl-only saved row the same way
        let wsl = wsl_only_target(
            "nvim",
            "Neovim",
            TargetKind::Editor,
            distros(&["Ubuntu-26.04", "Debian"]),
            true,
        );
        let filled = extend_saved(&wsl, &offered[0].target).unwrap();
        assert_eq!(filled.executable, "wt");
        assert_eq!(filled.args_template, windows.args_template);
        // another kind under the same id is another program
        let mut agent = windows.clone();
        agent.kind = TargetKind::Agent;
        assert!(extend_saved(&agent, &offered[0].target).is_none());
    }

    // a row as detection saved it before one row per program
    fn old_row(
        id: &str,
        name: &str,
        kind: TargetKind,
        exe: &str,
    ) -> LaunchTarget {
        let mut t = saved_row(id, name, kind);
        if kind == TargetKind::Agent {
            t.wsl_executable = Some(exe.into());
        } else {
            t.executable = "wsl".into();
            t.wsl_args_template = Some(format!(
                "-d {{distro}} --cd \"{{linux_path}}\" -e {exe} ."
            ));
        }
        t
    }

    /// The real-world file: a Windows nvim and claude beside the rows the
    /// old detection added for them in the one distro, and a Helix only in
    /// the distros. Each program ends as one row; the defaults' ids follow.
    #[test]
    fn the_migration_merges_each_windows_row_with_its_distro_rows() {
        let one = distros(&["Ubuntu-26.04"]);
        let rows = vec![
            tui_target(&TUI_EDITORS[0], "nvim", true),
            old_row(
                "nvim-ubuntu-26-04",
                "Neovim (WSL)",
                TargetKind::Editor,
                "nvim",
            ),
            windows_claude(),
            old_row(
                "claude-ubuntu-26-04",
                "Claude Code (WSL)",
                TargetKind::Agent,
                "claude",
            ),
        ];
        let (after, moved) = one_row_per_program(&rows, &one).unwrap();
        assert_eq!(after.len(), 2, "{after:?}");
        assert_eq!(
            moved,
            vec![
                ("nvim-ubuntu-26-04".to_string(), "nvim".to_string()),
                ("claude-ubuntu-26-04".to_string(), "claude".to_string()),
            ]
        );
        let nvim = &after[0];
        assert_eq!((nvim.id.as_str(), nvim.name.as_str()), ("nvim", "Neovim"));
        assert_eq!(nvim.executable, "wt");
        assert_eq!(nvim.wsl_args_template.as_deref(), Some(NVIM_WSL_ARGS_PRE));
        assert_eq!(nvim.wsl_distros, one);
        let claude = &after[1];
        assert_eq!(claude.id, "claude");
        assert_eq!(claude.executable, "claude");
        assert_eq!(claude.wsl_executable.as_deref(), Some("claude"));
        assert_eq!(claude.wsl_distros, one);
        // a second pass has nothing to move
        assert!(one_row_per_program(&after, &one).is_none());
        // and a box with no distro list moves nothing
        assert!(one_row_per_program(&rows, &[]).is_none());
    }

    #[test]
    fn distro_rows_with_no_windows_twin_merge_into_the_first_one() {
        let two = distros(&["Ubuntu-26.04", "Debian"]);
        let rows = vec![
            old_row(
                "hx-ubuntu-26-04",
                "Helix (Ubuntu)",
                TargetKind::Editor,
                "hx",
            ),
            old_row("hx-debian", "Helix (Debian)", TargetKind::Editor, "hx"),
        ];
        let (after, moved) = one_row_per_program(&rows, &two).unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(
            after[0].id, "hx-ubuntu-26-04",
            "a default still points at it"
        );
        assert_eq!(after[0].name, "Helix");
        assert_eq!(after[0].wsl_distros, two);
        assert_eq!(
            moved,
            vec![("hx-debian".to_string(), "hx-ubuntu-26-04".to_string())]
        );
    }

    #[test]
    fn a_distro_row_the_user_renamed_keeps_its_name_and_its_own_row() {
        let one = distros(&["Ubuntu-26.04"]);
        let rows = vec![
            tui_target(&TUI_EDITORS[0], "nvim", true),
            old_row(
                "nvim-ubuntu-26-04",
                "My Linux Neovim",
                TargetKind::Editor,
                "nvim",
            ),
        ];
        let (after, moved) = one_row_per_program(&rows, &one).unwrap();
        assert!(moved.is_empty());
        assert_eq!(after.len(), 2);
        assert_eq!(after[1].name, "My Linux Neovim");
        assert_eq!(after[1].wsl_distros, one, "it only records its distro");
        assert!(after[0].wsl_executable.is_none(), "the twin is untouched");
        assert!(one_row_per_program(&after, &one).is_none());
    }

    /// The shell is always present, so this is the real lookup: cmd.exe (or
    /// /bin/sh through the login PATH) resolves, an invented name does not.
    #[test]
    fn path_lookup_finds_real_programs_and_rejects_invented_ones() {
        assert!(is_on_path(SHELL), "{SHELL} must resolve on PATH");
        assert!(!is_on_path("devgo-definitely-not-a-real-program"));
    }

    // neither a mac nor a linux box has a second filesystem, so no candidate
    // may claim a wsl form: one that did would make launch_target accept a
    // \\wsl.localhost path and spawn wsl, which does not exist here.
    //
    // the bundle rule USED to be "every row has one", which was true while
    // this table was mac-only. it now also carries the linux emulators, which
    // are found on PATH and have no bundle. the invariant that actually
    // matters is that a row can be found at all - locate() tries the exe then
    // the bundle, so a row with neither is dead weight nobody can launch.
    #[cfg(not(windows))]
    #[test]
    fn no_candidate_claims_a_wsl_form_and_every_row_is_detectable() {
        for c in CANDIDATES {
            assert!(c.wsl_args.is_none(), "{}", c.id);
            assert!(c.wsl_run_args.is_none(), "{}", c.id);
            assert!(
                !c.exe.is_empty() || c.app.is_some(),
                "{} has neither a cli nor a bundle, so it can never be detected",
                c.id
            );
            assert!(
                !c.exe.is_empty() || c.args.starts_with("-a "),
                "a row without a cli is launched through open: {}",
                c.id
            );
        }
    }

    // the session form of every terminal a linux box can have, pinned here
    // as well as in the table: a linux-only row is invisible to a windows
    // compiler, so these are the rules that run everywhere. the comparison
    // against the table itself is the test below, where the rows exist
    const LINUX_TERMINAL_ARGS: &[(&str, &str)] = &[
        (
            "ghostty",
            "--working-directory=\"{path}\" -e bash \"{script}\"",
        ),
        ("wezterm", "start --cwd \"{path}\" -- bash \"{script}\""),
        ("kitty", "--directory \"{path}\" bash \"{script}\""),
        (
            "alacritty",
            "--working-directory \"{path}\" -e bash \"{script}\"",
        ),
        (
            "gnome-terminal",
            "--working-directory \"{path}\" -- bash \"{script}\"",
        ),
        ("konsole", "--workdir \"{path}\" -e bash \"{script}\""),
        (
            "xfce4-terminal",
            "--working-directory=\"{path}\" -x bash \"{script}\"",
        ),
        (
            "tilix",
            "--working-directory=\"{path}\" -e bash \"{script}\"",
        ),
        ("foot", "--working-directory=\"{path}\" bash \"{script}\""),
        (
            "terminator",
            "--working-directory=\"{path}\" -x bash \"{script}\"",
        ),
        ("xterm", "-e bash \"{script}\""),
    ];

    /// tmux is the multiplexer linux ships, and linux was the platform that
    /// never saw it: write_local_script only fires on a template carrying
    /// {script}, so every one of these rows opened a bare shell. The command
    /// flag is last in all of them because -e, -x and -- each swallow the
    /// rest of the line, and the working directory stays in front, since
    /// that is where a shell outliving the script sits.
    #[test]
    fn every_linux_terminal_runs_the_session_script_last() {
        for (id, args) in LINUX_TERMINAL_ARGS {
            assert!(args.contains("{script}"), "{id} opens a bare shell");
            assert!(args.ends_with("bash \"{script}\""), "{id}: {args}");
            // xterm is the one with no working-directory flag to keep
            assert_eq!(args.contains("{path}"), *id != "xterm", "{id}: {args}");
            for mac_only in ["open ", "-a ", "brew", "/Applications"] {
                assert!(!args.contains(mac_only), "{id}: {mac_only}");
            }
        }
        assert_eq!(LINUX_TERMINAL_ARGS.len(), 11);
    }

    /// An install from before the seam is migrated onto these same bytes,
    /// so the two tables are one thing said twice and have to agree: an
    /// upgrade landing anywhere else is a form the app never shipped.
    #[test]
    fn the_upgrade_lands_on_the_shipped_session_form() {
        use crate::models::target::LINUX_ARGS_PRE_TMUX;
        for (id, pre, seam) in LINUX_ARGS_PRE_TMUX {
            let (_, args) = LINUX_TERMINAL_ARGS
                .iter()
                .find(|(p, _)| p == id)
                .unwrap_or_else(|| panic!("{id} has no session form"));
            assert_eq!(seam, args, "{id}");
            assert!(!pre.contains("{script}"), "{id} was never bare");
        }
        assert_eq!(LINUX_ARGS_PRE_TMUX.len(), LINUX_TERMINAL_ARGS.len());
    }

    /// foot on X11 opens nothing and says so only on a stderr nobody
    /// reads, so it is not offered and not seeded without a compositor.
    /// Every other row is unconditional: a terminal that fails on a
    /// desktop it cannot see is the only case this covers.
    #[test]
    fn foot_is_offered_only_in_a_wayland_session() {
        let foot = Candidate {
            id: "foot",
            name: "foot",
            kind: TargetKind::Terminal,
            exe: "foot",
            args: "--working-directory=\"{path}\" bash \"{script}\"",
            wsl_args: None,
            run_args: None,
            wsl_run_args: None,
            reveal_args: None,
            app: None,
            win_lnk: None,
        };
        assert!(!usable_in_session(&foot, false));
        assert!(usable_in_session(&foot, true));
        for c in CANDIDATES {
            assert!(usable_in_session(c, true), "{}", c.id);
            assert_eq!(usable_in_session(c, false), c.id != "foot", "{}", c.id);
        }
    }

    // the same bytes as the table, and no terminal with a cli left without
    // the seam - four of these rows are the mac's too, so a row dropped
    // here is a bare shell on both
    #[cfg(not(windows))]
    #[test]
    fn the_candidate_table_carries_exactly_those_terminal_forms() {
        for (id, args) in LINUX_TERMINAL_ARGS {
            let c = CANDIDATES
                .iter()
                .find(|c| c.id == *id)
                .unwrap_or_else(|| panic!("{id} left the table"));
            assert_eq!(&c.args, args, "{id}");
        }
        // and the run form is where an upgrade lands it
        for (id, _, new) in crate::models::target::LINUX_RUN_ARGS_PRE_SCRIPT
            .iter()
            .chain(crate::models::target::EMULATOR_RUN_ARGS_PRE_SCRIPT)
        {
            let c = CANDIDATES.iter().find(|c| c.id == *id).unwrap();
            assert_eq!(c.run_args, Some(*new), "{id}");
        }
        for c in CANDIDATES
            .iter()
            .filter(|c| c.kind == TargetKind::Terminal && !c.exe.is_empty())
        {
            assert!(
                LINUX_TERMINAL_ARGS.iter().any(|(id, _)| *id == c.id),
                "{} has a cli and no pinned session form",
                c.id
            );
            // a run line with {command} on it runs with no shell: no rc
            // file, no nvm, split into words by the emulator, closed at
            // the end. every one of them runs the script instead
            let run = c.run_args.unwrap_or_else(|| panic!("{}", c.id));
            assert!(!run.contains("{command}"), "{}: {run}", c.id);
            assert_eq!(run, c.args, "{} runs a different line", c.id);
        }
    }

    // the path a fresh linux install really takes: defaults() seeds what
    // this finds, so a row without the seam is a machine that never gets
    // the named windows
    #[cfg(target_os = "linux")]
    #[test]
    fn the_terminal_linux_seeds_asks_for_a_session_script() {
        let Some(t) = first_terminal() else {
            return;
        };
        assert_eq!(t.kind, TargetKind::Terminal);
        assert!(t.args_template.contains("{script}"), "{}", t.id);
        assert!(t.wsl_args_template.is_none(), "{}", t.id);
    }

    // the three shapes locate can give a mac candidate, decided without
    // touching /Applications: the cli form when the cli resolved, open -a
    // for an editor found only by bundle, and the bundle's own binary for
    // a terminal found only by bundle
    #[cfg(not(windows))]
    #[test]
    fn a_bundle_without_its_cli_is_launched_through_open_or_its_own_binary() {
        let code = CANDIDATES.iter().find(|c| c.id == "vscode").unwrap();
        let mut found = HashMap::new();
        found.insert("code".to_string(), "/opt/homebrew/bin/code".to_string());
        let d = locate(code, &found, &HashMap::new(), &HashMap::new())
            .expect("on PATH");
        assert_eq!(d.source, "path");
        assert_eq!(d.target.executable, "code");
        assert_eq!(d.target.args_template, "\"{path}\"");

        let ghost = Candidate {
            id: "ghost",
            name: "Ghost",
            kind: TargetKind::Editor,
            exe: "ghost",
            args: "\"{path}\"",
            wsl_args: None,
            run_args: None,
            wsl_run_args: None,
            reveal_args: None,
            app: Some("DevGo Ghost Editor That Does Not Exist"),
            win_lnk: None,
        };
        assert!(locate(
            &ghost,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new()
        )
        .is_none());

        let root = std::env::temp_dir().join("devgo-editors-bundle-test");
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("Fake Term.app/Contents/MacOS");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("faketerm"), "").unwrap();
        std::fs::create_dir_all(root.join("Fake Editor.app/Contents/MacOS"))
            .unwrap();

        let term = Candidate {
            id: "faketerm",
            name: "Fake Term",
            kind: TargetKind::Terminal,
            exe: "faketerm",
            args: "--working-directory \"{path}\"",
            wsl_args: None,
            run_args: Some("--working-directory \"{path}\" -e {command}"),
            wsl_run_args: None,
            reveal_args: None,
            app: Some("Fake Term"),
            win_lnk: None,
        };
        let editor = Candidate {
            id: "fakeed",
            name: "Fake Editor",
            kind: TargetKind::Editor,
            exe: "fakeed",
            args: "\"{path}\"",
            wsl_args: None,
            run_args: None,
            wsl_run_args: None,
            reveal_args: None,
            app: Some("Fake Editor"),
            win_lnk: None,
        };
        let no_cli = Candidate {
            id: "fakeopen",
            name: "Fake Open",
            kind: TargetKind::Terminal,
            exe: "",
            args: "-a \"Fake Editor\" \"{script}\"",
            wsl_args: None,
            run_args: Some("-a \"Fake Editor\" \"{script}\""),
            wsl_run_args: None,
            reveal_args: None,
            app: Some("Fake Editor"),
            win_lnk: None,
        };

        // none of these fakes is in /Applications, so locate itself says no
        for c in [&term, &editor, &no_cli] {
            assert!(
                locate(c, &HashMap::new(), &HashMap::new(), &HashMap::new())
                    .is_none(),
                "{}",
                c.id
            );
        }

        let t = bundle_form(&term, "Fake Term", &root.join("Fake Term.app"));
        assert_eq!(t.executable, bin.join("faketerm").to_string_lossy());
        assert_eq!(t.args_template, "--working-directory \"{path}\"");
        assert!(t.run_args_template.is_some(), "the run form survives");
        assert!(is_on_path(&t.executable), "an absolute exe passes the gate");

        let editor_bundle = root.join("Fake Editor.app");
        let t = bundle_form(&editor, "Fake Editor", &editor_bundle);
        assert_eq!(t.executable, "open");
        assert_eq!(t.args_template, "-a \"Fake Editor\" \"{path}\"");
        assert!(t.run_args_template.is_none(), "open cannot carry a command");

        let t = bundle_form(&no_cli, "Fake Editor", &editor_bundle);
        assert_eq!(t.executable, "open");
        assert_eq!(t.args_template, "-a \"Fake Editor\" \"{script}\"");
        assert_eq!(
            t.run_args_template.as_deref(),
            Some("-a \"Fake Editor\" \"{script}\"")
        );

        // a file manager keeps the binary inside its bundle for the same
        // reason a terminal does: its select flag is a flag on that cli, and
        // open -a takes a path and nothing else. where there is no binary to
        // keep, the reveal form goes with the cli it belonged to rather than
        // staying behind as a line open would refuse
        let manager = Candidate {
            id: "fakefm",
            name: "Fake Files",
            kind: TargetKind::FileManager,
            exe: "faketerm",
            args: "\"{path}\"",
            wsl_args: None,
            run_args: None,
            wsl_run_args: None,
            reveal_args: Some("--select \"{path}\""),
            app: Some("Fake Term"),
            win_lnk: None,
        };
        let t = bundle_form(&manager, "Fake Term", &root.join("Fake Term.app"));
        assert_eq!(t.executable, bin.join("faketerm").to_string_lossy());
        assert_eq!(
            t.reveal_args_template.as_deref(),
            Some("--select \"{path}\"")
        );

        let t = bundle_form(&manager, "Fake Editor", &editor_bundle);
        assert_eq!(t.executable, "open");
        assert_eq!(t.args_template, "-a \"Fake Editor\" \"{path}\"");
        assert!(t.reveal_args_template.is_none(), "open -a cannot select");

        let _ = std::fs::remove_dir_all(&root);
    }

    // one of the four rows a mac and a linux box share, written out because
    // a windows compiler has no such row to read; the test below holds
    // these bytes against the real ones where they exist
    fn shared_terminal(
        id: &'static str,
        name: &'static str,
        app: &'static str,
        args: &'static str,
        run_args: &'static str,
    ) -> Candidate {
        Candidate {
            id,
            name,
            kind: TargetKind::Terminal,
            exe: id,
            args,
            wsl_args: None,
            run_args: Some(run_args),
            wsl_run_args: None,
            reveal_args: None,
            app: Some(app),
            win_lnk: None,
        }
    }

    fn ghostty_row() -> Candidate {
        shared_terminal(
            "ghostty",
            "Ghostty",
            "Ghostty",
            "--working-directory=\"{path}\" -e bash \"{script}\"",
            "--working-directory=\"{path}\" -e bash \"{script}\"",
        )
    }

    // a bundle with its binary in place, so the in-bundle branch is the one
    // the test has to beat rather than one a missing file already ruled out.
    //
    // a row with no cli at all — terminal.app, iterm2, finder, `exe: ""` —
    // has no binary to place: `open -a` is how it is launched by design, so
    // the bundle standing there IS its present case and there is no
    // in-bundle branch for it to beat. writing that empty name would target
    // `bin.join("")`, which is `bin` itself, and a write over a directory is
    // an IsADirectory error — the one that failed this suite on mac and
    // linux while windows, where the whole module is cfg'd out, passed
    fn fake_bundle(dir: &str, app: &str, exe: &str) -> PathBuf {
        let root = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&root);
        let bundle = root.join(format!("{app}.app"));
        let bin = bundle.join("Contents").join("MacOS");
        std::fs::create_dir_all(&bin).unwrap();
        if !exe.is_empty() {
            std::fs::write(bin.join(exe), "").unwrap();
        }
        bundle
    }

    /// Ghostty's mac app is not the cli its linux row runs: handed
    /// `-e bash "<script>"` the binary inside the bundle opens a window and
    /// throws the command away, with no error anywhere, so shift+enter on a
    /// mac with no ghostty on PATH did nothing at all. `open -na` is the
    /// form a tester watched start the script for real. The {script} seam
    /// has to survive into it, too: the launcher writes no script for a
    /// line that does not ask for one.
    #[test]
    fn a_ghostty_bundle_is_launched_through_open_and_not_its_own_binary() {
        let c = ghostty_row();
        let bundle = fake_bundle("devgo-editors-ghostty", "Ghostty", "ghostty");
        let inside = bundle.join("Contents").join("MacOS").join("ghostty");
        assert!(inside.is_file(), "the tempting branch is available");

        let t = bundle_form(&c, "Ghostty", &bundle);
        assert_eq!(t.executable, "open");
        assert_ne!(t.executable, inside.to_string_lossy());

        let (exe, args) = t.resolve("/tmp/my app", None).unwrap();
        assert_eq!(exe, "open");
        assert!(args.contains("{script}"), "no script would be written");
        assert_eq!(
            args.replace("{script}", "/tmp/devgo-1a2b3c4d.sh"),
            "-na \"Ghostty\" --args --working-directory=\"/tmp/my app\" \
             -e bash \"/tmp/devgo-1a2b3c4d.sh\""
        );

        // the run form goes the same way, or the command key would open a
        // window and drop the command exactly as the session key did - and
        // it keeps the {script} seam, because `open` hands the line to
        // launchservices and no PATH of ours survives that: the command
        // has to arrive inside the script that exports one
        let (_, run) =
            t.resolve_run("/tmp/my app", None, "npm run dev").unwrap();
        assert!(
            run.contains("{script}"),
            "no script would be written: {run}"
        );
        assert_eq!(
            run.replace("{script}", "/tmp/devgo-run-app.command"),
            "-na \"Ghostty\" --args \
             --working-directory=\"/tmp/my app\" \
             -e bash \"/tmp/devgo-run-app.command\""
        );

        let _ = std::fs::remove_dir_all(bundle.parent().unwrap());
    }

    /// WezTerm and Kitty were verified working through the binary inside
    /// their bundles, so a later fix for a fifth emulator must not quietly
    /// move them onto `open`. Alacritty is here as the honest unknown: its
    /// cask was disabled for failing Gatekeeper, so nobody can install it
    /// to find out which of the two it behaves like, and a row nobody can
    /// test keeps the form it shipped with rather than a guess.
    #[test]
    fn wezterm_kitty_and_alacritty_keep_the_binary_in_their_bundles() {
        let rows = [
            shared_terminal(
                "wezterm",
                "WezTerm",
                "WezTerm",
                "start --cwd \"{path}\" -- bash \"{script}\"",
                "start --cwd \"{path}\" -- bash \"{script}\"",
            ),
            shared_terminal(
                "kitty",
                "Kitty",
                "kitty",
                "--directory \"{path}\" bash \"{script}\"",
                "--directory \"{path}\" bash \"{script}\"",
            ),
            shared_terminal(
                "alacritty",
                "Alacritty",
                "Alacritty",
                "--working-directory \"{path}\" -e bash \"{script}\"",
                "--working-directory \"{path}\" -e bash \"{script}\"",
            ),
        ];
        for c in &rows {
            let app = c.app.unwrap();
            let bundle =
                fake_bundle(&format!("devgo-editors-{}", c.id), app, c.exe);
            let inside = bundle.join("Contents").join("MacOS").join(c.exe);

            let t = bundle_form(c, app, &bundle);
            assert_eq!(t.executable, inside.to_string_lossy(), "{}", c.id);
            assert_eq!(t.args_template, c.args, "{}", c.id);
            assert_eq!(t.run_args_template.as_deref(), c.run_args, "{}", c.id);
            assert!(!t.args_template.contains("open"), "{}", c.id);

            let _ = std::fs::remove_dir_all(bundle.parent().unwrap());
        }
    }

    /// The rule the ghostty regression broke, held over the whole table.
    /// `open` does not run the program, it asks launchservices to, and
    /// launchservices starts an app with launchd's PATH —
    /// `/usr/bin:/bin:/usr/sbin:/sbin` — no matter what the spawning shell
    /// had. So no `open` line can carry a PATH, and the only way a command
    /// reaches the user's own is inside the `.command` the launcher writes,
    /// which `run_script_args` writes only for a template asking for
    /// `{script}`. A run form going through `open` without the seam runs
    /// with those four directories: `claude` in `~/.local/bin` is not
    /// found, and nothing says so. Every terminal detection can put behind
    /// `open`, both branches that can do it, both templates.
    #[cfg(not(windows))]
    #[test]
    fn nothing_launched_through_open_runs_a_command_without_the_script_seam() {
        let mut checked = 0;
        for c in CANDIDATES.iter().filter(|c| c.app.is_some()) {
            let app = c.app.unwrap();
            // both sides of the in-bundle branch: a bundle whose binary is
            // there, and one whose is not. either can end on `open`
            for present in [true, false] {
                let dir = format!("devgo-editors-seam-{}-{present}", c.id);
                let bundle = if present {
                    fake_bundle(&dir, app, c.exe)
                } else {
                    let root = std::env::temp_dir().join(&dir);
                    let _ = std::fs::remove_dir_all(&root);
                    root.join(format!("{app}.app"))
                };

                let t = bundle_form(c, app, &bundle);
                if t.executable == "open" {
                    if let Some(run) = t.run_args_template.as_deref() {
                        assert!(
                            run.contains("{script}"),
                            "{} runs a command through open with no seam: {run}",
                            c.id
                        );
                        checked += 1;
                    }
                }
                let _ =
                    std::fs::remove_dir_all(std::env::temp_dir().join(&dir));
            }
        }
        assert!(checked > 0, "no open-launched run form was reached");
    }

    /// The fix is the bundle form and nothing else. On linux ghostty is on
    /// PATH, `locate` hands back the row itself, and the plain `-e` line is
    /// the right one there — so the row, the session form pinned for every
    /// platform, and the bytes an old install is migrated onto are all one
    /// thing still, and none of them mentions `open`.
    #[test]
    fn the_ghostty_path_form_and_its_upgrade_are_untouched() {
        use crate::models::target::LINUX_ARGS_PRE_TMUX;
        let t = to_target(&ghostty_row());
        assert_eq!(t.executable, "ghostty");
        assert_eq!(
            t.args_template,
            "--working-directory=\"{path}\" -e bash \"{script}\""
        );
        for line in [Some(&t.args_template), t.run_args_template.as_ref()] {
            let line = line.unwrap();
            for mac_only in ["open ", "-na ", "--args ", "/Applications"] {
                assert!(!line.contains(mac_only), "{mac_only}: {line}");
            }
        }
        let (_, args) = LINUX_TERMINAL_ARGS
            .iter()
            .find(|(id, _)| *id == "ghostty")
            .unwrap();
        assert_eq!(*args, t.args_template);
        let (_, _, seam) = LINUX_ARGS_PRE_TMUX
            .iter()
            .find(|(id, _, _)| *id == "ghostty")
            .unwrap();
        assert_eq!(*seam, t.args_template);
    }

    // the rows the three tests above stand in for are the table's own, and
    // ghostty is the only row whose in-bundle binary is not trusted with a
    // command - wezterm and kitty are verified working with it
    #[cfg(not(windows))]
    #[test]
    fn those_stand_in_rows_are_the_table_rows() {
        for stand_in in [
            ghostty_row(),
            shared_terminal(
                "wezterm",
                "WezTerm",
                "WezTerm",
                "start --cwd \"{path}\" -- bash \"{script}\"",
                "start --cwd \"{path}\" -- bash \"{script}\"",
            ),
            shared_terminal(
                "kitty",
                "Kitty",
                "kitty",
                "--directory \"{path}\" bash \"{script}\"",
                "--directory \"{path}\" bash \"{script}\"",
            ),
            shared_terminal(
                "alacritty",
                "Alacritty",
                "Alacritty",
                "--working-directory \"{path}\" -e bash \"{script}\"",
                "--working-directory \"{path}\" -e bash \"{script}\"",
            ),
        ] {
            let c = CANDIDATES
                .iter()
                .find(|c| c.id == stand_in.id)
                .unwrap_or_else(|| panic!("{} left the table", stand_in.id));
            assert_eq!(c.name, stand_in.name, "{}", c.id);
            assert_eq!(c.exe, stand_in.exe, "{}", c.id);
            assert_eq!(c.app, stand_in.app, "{}", c.id);
            assert_eq!(c.args, stand_in.args, "{}", c.id);
            assert_eq!(c.run_args, stand_in.run_args, "{}", c.id);
        }
        for c in CANDIDATES {
            assert_eq!(
                bundle_binary_takes_a_command(c),
                c.id != "ghostty",
                "{}",
                c.id
            );
        }
    }

    /// The Start Menu walk, without a Start Menu: a shortcut in a vendor
    /// subfolder is found by name whatever its case, a name nothing
    /// matches is None, and a near miss is not a match.
    #[cfg(windows)]
    #[test]
    fn a_shortcut_is_found_by_name_anywhere_under_the_start_menu() {
        let root = std::env::temp_dir().join("devgo-editors-lnk-test");
        let _ = std::fs::remove_dir_all(&root);
        let nested = root.join("Programs").join("Joy Software");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("Trove.lnk"), "").unwrap();
        std::fs::write(root.join("Programs").join("Trovex.lnk"), "").unwrap();
        std::fs::write(root.join("Programs").join("Trove.txt"), "").unwrap();

        let dirs = vec![root.join("Programs")];
        let hit = find_shortcut(&dirs, "Trove").expect("in the subfolder");
        assert_eq!(hit, nested.join("Trove.lnk"));
        // the name the table spells is matched however the file is cased
        assert!(find_shortcut(&dirs, "trove").is_some());
        assert!(find_shortcut(&dirs, "Trov").is_none(), "not a prefix match");
        assert!(find_shortcut(&dirs, "Trove.lnk").is_none(), "name only");
        assert!(find_shortcut(&[], "Trove").is_none(), "no dirs, no walk");

        // a TargetPath is only an answer while the exe is still there
        let exe = root.join("trove.exe");
        assert!(resolved_exe(&exe.to_string_lossy()).is_none());
        std::fs::write(&exe, "").unwrap();
        assert_eq!(
            resolved_exe(&format!("  {}  ", exe.display())).as_deref(),
            Some(exe.to_string_lossy().as_ref())
        );
        assert!(resolved_exe("").is_none());
        assert!(resolved_exe(&root.to_string_lossy()).is_none(), "a dir");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// The walk stops at a fixed depth, which is what keeps a junction
    /// loop under the Start Menu from hanging detect: a shortcut inside
    /// the cap is found, one a level past it is not.
    #[cfg(windows)]
    #[test]
    fn the_start_menu_walk_stops_at_a_fixed_depth() {
        let root = std::env::temp_dir().join("devgo-editors-depth-test");
        let _ = std::fs::remove_dir_all(&root);
        let mut deep = root.clone();
        for i in 0..=SHORTCUT_MAX_DEPTH {
            deep = deep.join(format!("level{i}"));
        }
        std::fs::create_dir_all(&deep).unwrap();
        // the last folder within the cap, and the first one past it
        let inside = deep.parent().unwrap().to_path_buf();
        std::fs::write(inside.join("Near.lnk"), "").unwrap();
        std::fs::write(deep.join("Far.lnk"), "").unwrap();

        let dirs = vec![root.clone()];
        assert!(find_shortcut(&dirs, "Near").is_some(), "inside the cap");
        assert!(find_shortcut(&dirs, "Far").is_none(), "past the cap");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// A path with the characters a shell would read: the single quote is
    /// doubled, the space and the dollar ride along literally, and the
    /// list stays one quoted string per path in order.
    #[cfg(windows)]
    #[test]
    fn a_shortcut_path_with_shell_characters_is_quoted_whole() {
        let odd = PathBuf::from(r"C:\Joy's Apps\$env Tools\Trove.lnk");
        let plain = PathBuf::from(r"C:\Program Files\Trove\Trove.lnk");
        let script = shortcut_script(&[odd, plain]);

        assert!(
            script.contains(
                r"@('C:\Joy''s Apps\$env Tools\Trove.lnk','C:\Program Files\Trove\Trove.lnk')"
            ),
            "quoted in order, the quote doubled: {script}"
        );
        // no bare single quote could end the string early
        let body = script.split_once("@(").unwrap().1;
        let list = body.split_once(')').unwrap().0;
        assert_eq!(list.matches('\'').count() % 2, 0, "quotes stay balanced");
        assert!(!script.contains("''''"), "only the real quote is doubled");
        assert!(shortcut_script(&[]).contains("@()"), "no paths, empty list");
    }

    /// locate reads the shortcut map only for a row that asked for one:
    /// a candidate with win_lnk None is missing when its cli is missing,
    /// however full the map is, and one with a win_lnk gets the resolved
    /// exe in place of the bare command while keeping its own templates.
    #[cfg(windows)]
    #[test]
    fn only_a_row_that_names_a_shortcut_reads_the_shortcut_map() {
        let mut lnks = HashMap::new();
        lnks.insert("trove".to_string(), r"E:\Apps\Trove\trove.exe".into());

        let explorer = CANDIDATES.iter().find(|c| c.id == "explorer").unwrap();
        assert!(explorer.win_lnk.is_none());
        assert!(
            locate(explorer, &HashMap::new(), &HashMap::new(), &lnks).is_none(),
            "a row with no win_lnk is untouched by the map"
        );

        let trove = CANDIDATES.iter().find(|c| c.id == "trove").unwrap();
        // nothing resolved, nothing offered
        assert!(locate(
            trove,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new()
        )
        .is_none());

        let d = locate(trove, &HashMap::new(), &HashMap::new(), &lnks)
            .expect("resolved");
        assert_eq!(d.source, "shortcut");
        assert_eq!(d.target.executable, r"E:\Apps\Trove\trove.exe");
        assert_eq!(d.detail, r"E:\Apps\Trove\trove.exe");
        assert_eq!(d.target.args_template, "\"{path}\"");
        assert_eq!(
            d.target.reveal_args_template.as_deref(),
            Some("/select,\"{path}\"")
        );

        // PATH still wins when both could answer
        let mut found = HashMap::new();
        found.insert("trove".to_string(), r"C:\bin\trove.exe".to_string());
        let d = locate(trove, &found, &HashMap::new(), &lnks).expect("on PATH");
        assert_eq!(d.source, "path");
        assert_eq!(d.target.executable, "trove");
    }

    /// App Paths answers before the shortcut and after PATH, and only for
    /// a row that names a shortcut: an installer's registered exe beats a
    /// Start Menu entry that may be gone, but never a command on PATH.
    #[cfg(windows)]
    #[test]
    fn app_paths_beats_the_shortcut_and_loses_to_path() {
        let mut apps = HashMap::new();
        apps.insert("trove".to_string(), r"D:\Trove\trove.exe".to_string());
        let mut lnks = HashMap::new();
        lnks.insert("trove".to_string(), r"E:\Apps\Trove\trove.exe".into());

        let trove = CANDIDATES.iter().find(|c| c.id == "trove").unwrap();
        let d =
            locate(trove, &HashMap::new(), &apps, &lnks).expect("app paths");
        assert_eq!(d.source, "app-paths");
        assert_eq!(d.target.executable, r"D:\Trove\trove.exe");
        assert_eq!(d.detail, r"D:\Trove\trove.exe");
        assert_eq!(d.target.args_template, "\"{path}\"");

        // PATH still wins over App Paths
        let mut found = HashMap::new();
        found.insert("trove".to_string(), r"C:\bin\trove.exe".to_string());
        let d = locate(trove, &found, &apps, &lnks).expect("on PATH");
        assert_eq!(d.source, "path");
        assert_eq!(d.target.executable, "trove");

        // a row with no win_lnk never reads the App Paths map
        let explorer = CANDIDATES.iter().find(|c| c.id == "explorer").unwrap();
        let mut apps = HashMap::new();
        apps.insert(explorer.exe.to_lowercase(), r"C:\x\explorer.exe".into());
        assert!(
            locate(explorer, &HashMap::new(), &apps, &HashMap::new()).is_none(),
            "a row with no win_lnk ignores App Paths"
        );
    }

    /// An App Paths default value is often quoted and padded; the path
    /// comes back bare, and a blank value is no answer.
    #[test]
    fn an_app_paths_value_loses_its_quotes_and_blanks() {
        assert_eq!(
            app_path_value("  \"C:\\Program Files\\Trove\\trove.exe\"  ")
                .as_deref(),
            Some("C:\\Program Files\\Trove\\trove.exe")
        );
        assert_eq!(
            app_path_value(r"D:\Trove\trove.exe").as_deref(),
            Some(r"D:\Trove\trove.exe")
        );
        assert_eq!(app_path_value(""), None);
        assert_eq!(app_path_value("   "), None);
        assert_eq!(app_path_value("\"\""), None);
    }

    /// Nothing is spawned and nothing is walked for a table whose rows are
    /// all on PATH: the only row naming a shortcut is satisfied, so the
    /// lookup short-circuits to an empty map.
    #[cfg(windows)]
    #[test]
    fn shortcut_lookup_costs_nothing_when_every_row_resolved_on_path() {
        let mut found = HashMap::new();
        for c in CANDIDATES {
            if c.win_lnk.is_some() {
                found.insert(
                    c.exe.to_lowercase(),
                    format!(r"C:\bin\{}.exe", c.exe),
                );
            }
        }
        assert!(shortcut_lookup(&found).is_empty());
    }

    fn extras_from(json: &str) -> Vec<ExtraEditor> {
        let (extras, warnings) = extra_editors::parse(json);
        assert!(warnings.is_empty(), "{warnings:?}");
        extras
    }

    /// An extra whose id a built-in row already has is not offered twice:
    /// Fresh and nvim are in the tables, vscode is a candidate, claude an
    /// agent. Only the new one is kept.
    #[test]
    fn an_extra_with_a_builtin_id_is_ignored() {
        let extras = extras_from(
            r#"[
                {"exe": "nvim", "terminal": true},
                {"exe": "fresh", "terminal": true},
                {"id": "vscode", "exe": "code"},
                {"exe": "claude"},
                {"exe": "kak", "terminal": true}
            ]"#,
        );
        let kept = usable_extras(&extras);
        let ids: Vec<&str> = kept.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["kak"]);
    }

    /// The rows detect adds for the extras PATH has: a terminal one in a
    /// Windows Terminal tab like nvim, a windowed one run with its args,
    /// and nothing for one PATH does not have.
    #[test]
    fn extras_on_path_become_rows() {
        let extras = extras_from(
            r#"[
                {"name": "Kakoune", "exe": "kak", "terminal": true},
                {"id": "lapce", "name": "Lapce", "exe": "Lapce"},
                {"exe": "notinstalled"}
            ]"#,
        );
        let refs: Vec<&ExtraEditor> = extras.iter().collect();
        let found: HashMap<String, String> =
            [("kak", r"C:\bin\kak.exe"), ("lapce", r"C:\Lapce\lapce.exe")]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();

        let rows = extra_rows(&refs, &found, true, true);
        assert_eq!(rows.len(), 2);
        let kak = &rows[0].target;
        assert_eq!(kak.id, "kak");
        assert_eq!(kak.name, "Kakoune");
        assert_eq!(kak.executable, "wt");
        assert_eq!(kak.args_template, "-d \"{path}\" kak .");
        assert!(rows[0].detail.contains(extra_editors::FILE_NAME));
        let lapce = &rows[1].target;
        assert_eq!(lapce.executable, "Lapce");
        assert_eq!(lapce.args_template, "\"{path}\"");
        assert!(lapce.wsl_args_template.is_none());

        // off windows a terminal extra has no line to run, so only the
        // windowed one is offered
        let rows = extra_rows(&refs, &found, true, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target.id, "lapce");
    }

    /// A terminal extra found in a distro too is one row, as nvim is: the
    /// Windows row gains the WSL form, keyed by the exe that is its id.
    #[test]
    fn a_terminal_extra_in_a_distro_joins_its_windows_row() {
        let extras = extras_from(r#"[{"exe": "kak", "terminal": true}]"#);
        let refs: Vec<&ExtraEditor> = extras.iter().collect();
        let found: HashMap<String, String> =
            [("kak".to_string(), r"C:\bin\kak.exe".to_string())].into();
        let mut out = extra_rows(&refs, &found, true, true);
        let mut seen: Vec<InDistros> = Vec::new();
        note_in_distro(
            &mut seen,
            &extras[0].exe,
            &extras[0].name,
            TargetKind::Editor,
            "Ubuntu-26.04",
        );
        merge_in_distros(&mut out, seen, &["Ubuntu-26.04".to_string()], true);
        assert_eq!(out.len(), 1);
        let kak = &out[0].target;
        assert_eq!(kak.executable, "wt");
        assert_eq!(kak.wsl_executable.as_deref(), Some("wt"));
        assert_eq!(kak.wsl_distros, ["Ubuntu-26.04"]);
        assert!(out[0].source.starts_with("Windows · "));
    }
}
