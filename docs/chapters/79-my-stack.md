# 79 — My Stack

**Branch:** none. This chapter is written from `main` at `d7c1822` (v1.3.1), where the feature shipped. Read the code there.

**Starting from:** `main` after 78. Written from the public work itself.

**Goal:** Most mornings you open the same few programs. A voice app, a monitor, DevGo itself. This chapter adds *My stack*: a list of those programs that DevGo keeps. A **Stack tab** in the main window shows each one with its icon, its state, how long it has run and how much memory it uses, and starts, stops and restarts it. A small floating **pill** shows one dot per program and stays on top of your other windows. Both read one file, `stack.json`.

## Also since 78

Nothing that this chapter leans on.

> **Hold on to:**
> 1. **One list, one file.** `stack.json` in DevGo's data folder (on Windows `%APPDATA%\app.zetta.devgo\stack.json`) is the whole list. The tab edits it, the pill reads it, and a script outside DevGo can read it too. A missing file is an empty list. A file that does not parse is kept as `stack.json.bak`, as every other DevGo store does.
> 2. **DevGo does not start the stack at sign-in.** The `delay` on each row is a number of seconds that is saved in the file for a script outside DevGo. DevGo itself never reads it. The *Start all in order* button starts the stopped apps in list order, 2 s apart, and ignores `delay`. The tab's header line says "started in this order after you sign in", which is the intent of the list, not something DevGo does (see 79.7).
> 3. **The pill costs nothing you can measure on Windows.** A webview pill cost about +113 MB. On Windows the pill is now drawn by DevGo itself with no webview, so it adds no process. macOS and Linux keep the webview pill.

---

## 79.1 — The list

`src-tauri/src/services/stack.rs`. One row per app:

```json
{ "apps": [ { "name": "Voice", "process": "voice-app",
              "path": "%LOCALAPPDATA%\\Programs\\voice-app\\voice-app.exe",
              "args": [], "delay": 10 } ] }
```

- `name` is what you read, and how a row is found. Two rows cannot share a name (the form refuses, ignoring case).
- `process` is the program's file name without `.exe`. DevGo matches it with no regard to case.
- `path` may hold `%VAR%`. It is expanded when used. A variable DevGo does not know is left as you typed it.
- `args` and `delay` are optional. `delay` is whole seconds.

Saving refuses a row with no name, no path or no process name.

## 79.2 — Start, stop, restart

- **Start** does nothing if the program already runs. If the path does not exist it says so. Otherwise it starts the program in its own folder.
- **Stop** asks every process of the app to close (`taskkill` without `/F` on Windows, a plain kill elsewhere), waits up to 5 s, then kills what is left. A tray app often hides instead of closing, so expect the kill step for those.
- **Restart** is Stop, then Start.
- **Start all** starts the stopped apps in list order, 2 s apart. One failure does not stop the rest. It is an error only when nothing could start.
- **Stop all** stops every running app except DevGo, all at once, so three apps take 5 s and not 15.
- **DevGo's own row** cannot be stopped from inside DevGo. It shows *this app*, has no Start or Stop button, and Stop says to quit from the tray.

Everything that can wait runs on a blocking thread, so the window does not freeze on a click.

## 79.3 — The Stack tab

The title bar has a `Projects | Stack` switch. The Stack tab is loaded only when you open it, and its poll runs only while it is open. While the tab is open the project keyboard shortcuts do nothing.

The header says how many apps there are and how many run. Four buttons sit beside it:

| button | does |
|---|---|
| Start all in order | starts the stopped apps; off when none can start |
| Stop all except DevGo | stops the others; off when none run |
| Add app | opens a file picker for an `.exe` |
| Show pill | opens the floating pill |

Each app is a card. Left of it is a rail. The rail is the start order: a line down the list, a node on it for each app, and the text *starts at 10 s* beside the node. A node is a green dot for running, a red dot for stopped and a grey ring for not installed.

On the card:

- **Icon.** The program's own icon. A letter tile when it has none.
- **Name**, with a *this app* tag on DevGo's row.
- **State word.** *Running* (green), *Stopped* (red), *Not installed* (grey). While running it adds the uptime and the memory, for example `Running · up 2 h 14 min · 312 MB`. Memory is the working set of the app and its child processes, so an app that works in child processes is counted whole. A *Not installed* card is dashed and says to install it, then Start.
- **The path**, in small type.
- **Buttons.** Start when not running, Stop and Restart when running. They are off while a click is in flight and for a not-installed app.
- **Four small buttons.** Move earlier, move later, Edit, Remove.

Uptime and memory are read on Windows. On macOS and Linux those two parts are left out.

The tab polls every 5 s. It stops polling when the window is hidden and starts again when it shows.

## 79.4 — Add and edit

*Add app* opens the file picker first, because you know which program, not what its exe calls itself. DevGo reads the name from the exe's description (then its product name, then the file name), reads the process name from the file, and reads the icon. A form opens at the top of the list with three fields: **Name**, **Program** (with *Browse…*) and **Start after sign-in (seconds)**. A new app's delay is 10 s after the latest one, or 0 for the first. The button says *Add to stack*.

*Edit* opens the same form under that card, with *Save*. Browse there reads the new exe again. The name follows the new exe only while the name field is empty. A path typed by hand drops the old process name and the save works it out from the new path.

The form refuses: an empty name or program, a delay that is not a whole number of 0 or more, and a name already in the list. The error shows in the form.

An empty stack shows *Your stack is empty*, three short steps, and *Add your first app*.

## 79.5 — The pill

A rounded bar with a grip mark, one dot per app in list order, and a ✕. It has no frame, stays on top, and is not in the taskbar.

- **Dots.** Green running, red stopped, grey ring not installed. A pill with no apps says *No apps yet*. Colours come from the active theme. The main window hands them over on every theme change.
- **Click a dot.** A running app is stopped. A stopped app is started. A not-installed app opens the Stack tab. DevGo's own dot and a dot with a click in flight do nothing.
- **Hover a dot.** A card shows the icon, the name, the state and what a click does (*click to stop*, *click to start*, *click to fix*, or *this app*). The card shows no uptime or memory. It opens below the bar, or above it when the pill sits at the bottom of a screen.
- **Click the bar.** The main window opens on the Stack tab.
- **Drag.** Press and move more than 3 px.
- **✕** closes the pill. The pill window is destroyed, so nothing polls any more.

The pill polls every 5 s, without uptime and memory. It is as wide as its dots need. It remembers where you put it in `stack-window.json`. A saved spot is used only if it is on a screen now.

On Windows the pill is a Win32 layered window with its own thread, drawn by `tiny-skia`, with text from a system font read at run time. On macOS and Linux it is a small webview window with the same dots and card.

## 79.6 — Three ways to open the pill

- **The tray menu** has a *My stack* item.
- **`DevGo.exe --stack`** opens the pill. When DevGo is not running, the main window stays hidden and only the pill shows. When DevGo already runs, the second launch hands `stack` to the first and exits.
- **The tab's *Show pill* button.**

`--stack` is the flag a pinned shortcut would use. Pointing a taskbar or desktop shortcut at `DevGo.exe --stack` is yours to do. DevGo does not create one.

## 79.7 — What is not built

Said here so nobody looks for it.

- **No start at sign-in by DevGo.** See hold-on 2. A scheduled task or startup script of your own reads `stack.json` and honours `delay`.
- **No Start-menu entry called "DevGo Stack".** The code has no such shortcut. The plan's own words were a pinned `.lnk` to `DevGo.exe --stack`.
- **No health check beyond "a process with that name exists".** No window check, no port check.
- **No command-palette entry** for the stack.
- **No separate taskbar identity** for the pill. It is not in the taskbar at all.
- **macOS and Linux** compile and work with `ps` and `kill`, but the pill there is the webview one and icons, uptime and memory are not read. Only Windows has been walked.

## What you built

```
src-tauri/src/services/stack.rs        the list on disk, %VAR% expansion, process snapshot, start / stop / start_all / stop_all; GRACE 5 s, START_GAP 2 s
src-tauri/src/services/stack_facts.rs  name from version info, uptime, memory of an app and its children, exe icon to a PNG
src-tauri/src/stack.rs                 the stack_* commands, the webview pill window, its saved position, stack_show_tab
src-tauri/src/stack_pill/              the Windows pill: layout (hit tests, click rules), paint, palette, window
src-tauri/src/services/launch_args.rs  the --stack flag
src-tauri/src/tray.rs                  the "My stack" menu item
src/hooks/useStack.ts                  the list, the 5 s poll that pauses when hidden, the actions
src/hooks/useStackTab.ts               the tab's state and its four header buttons
src/hooks/useStackEditor.ts            add and edit in place, the file picker, the checks
src/hooks/useStackPill.ts              the webview pill's dots and hover card
src/hooks/useMainTab.ts                the Projects | Stack switch and the stack-tab event
src/stackFormat.ts                     state words, dot colours, uptime and memory text
src/components/StackTab.tsx            the tab
src/components/StackPill.tsx           the webview pill
src/components/stack-parts/            row, rail, edit panel, empty state, icon, hover card
```

- **One file, three readers** — the tab, the pill and any script outside DevGo.
- **Stopping is polite first** — ask, wait 5 s, then kill.
- **The tab pays for detail, the pill does not** — uptime and memory open each running process, so only the tab asks.
- **The pill closes for real** — no hidden window, no polling left behind.
