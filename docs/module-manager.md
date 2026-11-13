---
title: Module Manager
sidebar_position: 3
---

# Module Manager

The platform runs as a **system-tray app**: a single resident process that hosts
every installed module (one Luau VM each) and shares one event loop. The tray
icon opens a native, screen-reader-friendly window for managing modules — install,
enable/disable, configure, update, reload, and uninstall — without restarting.

All controls are **native OS controls** (real checkboxes, list, buttons, dialogs)
so a screen reader (NVDA/JAWS) exposes their state and labels correctly. Dialogs
are read silently by the screen reader — the app never speaks over it.

> **On macOS this is not yet true of the module list.** wxWidgets draws its tree
> control itself there rather than using a real one, so VoiceOver sees a single
> opaque element and there are no checkboxes to tick. The list is therefore
> read-only for now: enabling and disabling a module happens through the same
> mechanism as before, but not from that list. Everything else in the window —
> the tabs, the buttons, the dialogs, the settings fields — is native and behaves
> as described. See [macos-port.md](macos-port.md).

> Closing the window **hides it to the tray**; modules keep running. Use the
> tray icon's **Quit** to actually exit, or the [quit key](#quit-key) from anywhere.

The window's title ends with the version and the build, for example
`Automation Platform — Modules (0.1.0, build 6c95c8b)`, so the build can be heard without
opening the log: on Windows a screen reader reads it whenever the window gets focus. The log
names the same build at the start of every session (`[host] version 0.1.0, build 6c95c8b`);
quote it when you report a problem.

## Starting it again brings the window forward

Only one copy runs per user (on Windows, per user and session). Starting the application
while it is already running does not start a second copy: the running one shows its module
window and brings it to the front, and the new start ends without writing anything to the log.
The running copy logs `[instance] another start of the application asked for the module
window; showing it` (on Windows with the new start's process id after "application", as
`(pid …)`). This holds for any second start, from any folder: two copies in two folders would
still fight over the same hotkeys and keyboard hook.

- On Windows, when one of the manager's messages or dialogs is open at that moment, the dialog
  is brought to the front rather than the window behind it, so the keyboard lands where an
  answer is expected.
- A copy that is shutting down says so from the moment **Quit** is chosen. The new start waits
  for it, up to 10 seconds, and then starts normally.
- When the new start cannot show the running copy's window, it does not start either. It shows
  a message saying why, and leaves one line in the running copy's log, marked `[instance] a
  second copy of the application (pid …) did not start`, with the reason and the lock. The
  message is a system message box, read by the screen reader when it appears; nothing is
  spoken. The reasons:
  - the running copy did not respond for 10 seconds (the message says how to end it: Task
    Manager on Windows, Activity Monitor on a Mac);
  - it was still shutting down after 10 seconds (start it again in a moment);
  - it is a different version that does not understand the request (this is said at once,
    without the wait; quit it from its tray icon or menu-bar item first);
  - on Windows, it could not be confirmed to be the same user's copy (see the next point).
- A copy started as administrator (Windows) and one started normally are still one copy:
  - Started as administrator while a normal copy runs, the start is handed to the normal copy,
    which shows its window. To run as administrator, quit the running copy first.
  - Started normally while a copy runs as administrator, the start finds the administrator
    copy's lock, although Windows does not let it open that lock. It hands over when Windows
    lets it confirm that the running copy is the same user's; otherwise it waits 10 seconds and
    ends with the message that another copy is running that it could not confirm as yours. It
    never starts a second host beside it.
- On macOS, opening the `.app` again from the Finder, Launchpad, Spotlight or the Dock never
  starts a second copy in the first place; macOS tells the running one instead, which shows
  its window the same way. The guard matters for the bare binary (`run-dev.sh`) and for
  anything that starts the executable inside the bundle directly.
- Headless runs are not part of this. They neither take the lock nor ask for the window, so a
  headless run and a windowed one can run side by side; see [Headless mode](#headless-mode).
- Neither is a build from before this rule: it takes no lock and looks for none, so it runs
  beside a newer copy, started before it or after, and the two compete for hotkeys as two
  programs would. Quit it from its tray icon.

How it works: the lock is wxWidgets' single-instance checker (a named mutex on Windows, a lock
file on macOS), and the request travels over a named pipe (Windows) or a Unix-domain socket
(macOS). The names contain the user's SID and session id (Windows) or user id (macOS). The
Windows pipe admits only that user and the system, and the new start checks, before it asks
anything, that the copy answering runs as the same user in the same session. The macOS lock
file and socket are in `~/Library/Application Support/AutomationPlatform` (in the user's
temporary folder only when that path would be too long for a socket), and each side checks the
other's user id. A lock file left behind by a crash is removed by wxWidgets at once when the
process it names no longer exists. When that process id has since been reused by another
program, the lock file is taken over after 10 seconds in which nothing answered, provided the
process is not running this application.

## What the log says about its dialogs and menus

A dialog or a menu of the application runs a loop of its own, and the modules keep running
inside it: the pump goes on from its timer there, so while a module's callback runs, the dialog
or the menu answers nothing — neither the keyboard nor a program asking what it shows, as a
screen reader does. The log says how much ran there, under `[gui]`:

- `dialog 'Module settings' is open` as a dialog of the application opens (a module's or the
  application's settings, a message, an install or update review), and as it closes
  `dialog 'Module settings' closed after 12.3 s; 41 pump iteration(s) ran inside it, the
  longest 120 ms`. With no iteration inside, the longest is left out. Both lines are written on
  the event loop, around the dialog.
- On Windows, `the tray menu is open (our hidden tray window took the foreground)` as the tray
  icon's menu opens — the tray icon puts a hidden window of the application in front for its
  menu, which is how its menu is told from the others — or `a menu of ours is open ('Automation
  Platform — Modules (…)' in front)` for another menu of the application's, such as the window's
  File menu; and as it closes, `the tray menu closed after 2.1 s; 3 pump iteration(s) ran inside
  it, the longest 16 ms; in front now: 'REAPER v7.22' (reaper.exe)` (`the menu closed …` for the
  others). The keyboard watch's thread hears the system's menu events for this process
  (`EVENT_SYSTEM_MENUPOPUPSTART`, `EVENT_SYSTEM_MENUPOPUPEND`) and writes these lines, so the
  menu waits for nothing of it. A menu with submenus is one menu, from its first popup to the
  end of its last. A popup whose end the system does not report is taken as closed once it is
  no longer shown: when the next popup opens and, once the keyboard hook has been installed, when
  the next window comes to the front. Its menu's line is then written at that moment, and its time
  runs to it.
- On macOS no menu line is written: the status item's menu is not followed.

What counting costs the pump: one load per iteration while no dialog or menu is open, and a lock
per iteration while one is. One of the application's windows coming to the front and going is
said, on Windows, by the keyboard hook's lines (see "Out of the chain in this application's own windows"
under [host.keys](api/keys.md#host-keys-capture)), and on macOS by the event tap's (see "Keys in this
application's own windows" there).

## Installed tab

Lists every loaded module with a native checkbox. Below the list: **Settings…**,
**Details…**, **Reload**, and **Uninstall** (each acts on the selected module).

### Enable / disable

Unchecking a module disables it **at runtime** — its hotkeys are released at the
OS, its captured keys stop being suppressed, its overlays deactivate (an active
overlay's `onDeactivate` runs once, so it can tear down), its
[pages](api/gui.md#host-gui-webview) are hidden, and its callbacks (triggers,
timers, keys, controller events, its pages' callbacks) are not called any more —
except `host.settings.onChange`, which still fires when a setting changes. Re-checking
delivers them again. Disabling does not unload the module: its VM and
everything it registered stay, and its entry file does not run again when it is
re-enabled (see [the lifecycle](module-runtime-and-lifecycle.md#lifecycle--states)).
The enabled set is **persisted** in `settings.toml` beside the application (next
to the `.exe` on Windows, in the folder that holds the `.app` on macOS), so a
disabled module stays disabled across restarts — and is still loaded at start-up,
with its callbacks switched off.

**A module the application stopped.** A module whose callback ran for 2 seconds of
processor time or 10 seconds in all without returning, or ran out of memory without
catching it, is turned off by the application itself, until the next start (see
[A callback that runs too long, or a module that uses too much memory](module-runtime-and-lifecycle.md#limits)).
When a loop in a library's own Luau spent the processor time, the library and every
module that runs its code are turned off together. You hear a sentence and get the error
window, and each row is unticked and says why at its end — the callback, the host call
the time ran out in, and the place:

```
Game helper  v1.2.0   (com.example.game) — stopped: its hotkey callback ran too long, at src/main.luau:40
Game helper  v1.2.0   (com.example.game) — stopped: its hotkey callback ran too long, in host.element.find, at src/main.luau:71
Game helper  v1.2.0   (com.example.game) — stopped: its hotkey callback needed more than 256 MiB of memory
Synth overlay  v1.0.0   (com.example.synth) — stopped: its hotkey callback ran too long, in host.element.find, at Overlay kit's src/main.luau:1595
Overlay kit  v1.0.0   (com.example.kit) — stopped: its code ran too long in Synth overlay's hotkey callback, at src/main.luau:9
Sampler overlay  v1.0.0   (com.example.sampler) — stopped with Overlay kit: its code ran too long in Synth overlay's hotkey callback, at src/main.luau:9
```

The place is the file in the module's folder and the line where its code was when it
was stopped. A file of another module is named with it: in the fourth row a whole-window
image match the library made for Synth overlay ran out the wall clock, and only Synth
overlay was stopped. The last two rows are a loop in the library's own code.

The row changes on the next tick of the window — the screen reader may read the
selected row again then. Ticking the row turns the module on again at once and the
note goes; it is **built afresh**, as Reload builds it, not picked up where the stop
left it — a stop ends a callback anywhere, an overlay half-way through giving up its
keys, say — so it runs its entry file again and reads its settings as they are now.
Ticking the library of a library's stop turns on every module the stop took with it,
each built afresh; ticking one of the others turns on only that one. If a module cannot
be built afresh, it stays off, and the error window says why. Left as it is, the module
is on again at the next start: the application stopped it, you did not, so
`settings.toml` keeps it on. To keep it off after a restart too, tick it and untick it.
A Reload of a stopped module rebuilds it and leaves it off, and the reload key's report
counts the stopped modules that stay off ("11 modules reloaded; 1 stopped module stays
off"). Details… says when and why it was stopped.

### Settings… {#settings}

Opens a per-module dialog built from the settings the module declared via
[`host.settings.define`](api/settings.md#host-settings-define): a native control per
setting (checkbox / number field / dropdown / text), each labelled for the screen
reader. It shows the values stored when it opens — a change made since the application
started, in this dialog or by the module's own code, included. Changes are validated and
persisted, and each one that changed a value is logged (`[settings] <module id> <key> is now
<value>`); a module can react live via `host.settings.onChange`. **OK applies every field**, changed or not, so every
setting's `onChange` callbacks fire — and the button works for a disabled module
too, whose `onChange` callbacks then fire as well. For a module the application
stopped they do not run; the values are saved, and the module reads them when it is
turned on again and built afresh.

The **Overlay runtime** has one: **Calibration keys and pictures in overlays, for writing an
overlay**, the switch every overlay module asks ([`O.calibrating`](api/overlay.md#o-calibrating)).
It takes effect immediately.

### Details… {#details}

Shows what the application knows about the selected module, in a read-only text
field that has the focus when the window opens, so the screen reader reads it at
once: its name, version and id; whether it is on, turned off in this list, or stopped
by the application (when, and why, in the words of the stop's sentence); the memory
its VM may use, how that limit is made up, and how much it uses now; where else its
code runs; and the modules it depends on. For a module that declares 300 MiB and
depends on a library whose code runs in its VM:

```
Synth overlay 0.1.0 (com.example.synth)
State: on.
Memory: its VM may use up to 556 MiB — 300 of its own (set in its module.toml) and 256 for Overlay kit (com.example.kit), whose code runs in it. In use now: 1.9 MiB.
Its code runs only in its own VM.
Depends on: com.example.kit.
```

Stopped three minutes ago, its state line reads:

```
State: off — stopped by the application 3 minutes ago: Stopped Synth overlay: its hotkey callback needed more than the 556 megabytes of memory it may use. Its keys went to the program in front again. It stays off until you tick it in the Installed list or start the application again; ticked, it is built afresh. To keep it off after a restart too, tick it and untick it.
```

For a `code_module` the fourth line names the modules whose VMs run its code —
`Its code also runs in the VMs of: Kontakt (com.platform.kontakt), …` — since a limit
of its own counts in each of those VMs too. The limit and the declaration behind it
are explained in [module-package-format.md](module-package-format.md#limits). For a
row whose module this platform will not run, Details… says that instead.

### Reload

Rebuilds the selected module's VM **in place** from its source directory — edit a
module's code and reload it in the running app, no restart, without disturbing the
modules that do not depend on it. Its state starts afresh: its pages are closed, and
the new VM runs the entry file again. Useful while **developing** a module.

Only a module that is already loaded can be reloaded: Reload never looks for new folders
under `modules/`. A module folder copied in by hand is loaded by the
[reload key](#reload-key) in a session started without folders on its command line, or at
the next start after **Quit**; one installed from the Browse tab is loaded at once.

- A broken `module.toml` leaves the running module intact (the manifest is
  re-read before anything is torn down).
- What the manifest says now applies: its `[capabilities]`, `[limits]` and `[screen]`.
  A dependency it names since the start, and that this session has not loaded, is not
  loaded by Reload: the rebuild of a module that needs its code fails on it. Nor is one
  the reload key no longer loads: the module is rebuilt with a copy of its code, and the
  dependency itself stays unloaded, with no row and its own `activate` not run. The
  [reload key](#reload-key) loads both.
- A broken rebuild reports the error and leaves the module inactive until you fix
  it and reload again; persisted settings are preserved.
- Every module that depends on this one through `dependencies` — directly, or
  through other modules — is **rebuilt with it**, after it, in dependency order, so
  a module holding a copy of its code takes up the new one; the result names them.
  A module that reaches it only through `optional_dependencies` keeps the old copy
  until it is reloaded itself.

### Reload everything: Ctrl+Alt+Shift+Win+F5, or Command-Shift-F5 on a Mac {#reload-key}

> Not the same chord translated: the Windows one would carry Control-Option on a Mac, which
> is VoiceOver's own modifier and never reaches an application while VoiceOver keeps its
> default setting. So the host picks one chord per platform, `Ctrl+Shift+Win+Alt+F5` and
> `Cmd+Shift+F5` in the [key spec](api/keys.md#key-spec-string-format), and its log names it
> `Ctrl+Alt+Shift+Win+F5` on Windows and `Shift+Cmd+F5` on a Mac. Either way it uses an
> F-key, so on a Mac it needs "Use F1, F2, etc. as standard function keys" turned on in
> System Settings or the `fn` key held down as well.

The same rebuild for **every** module at once, on a **system-wide** key — it works from
inside the plugin you are testing, so you never have to leave it, find the tray, and
come back. The result is **spoken** ("11 modules reloaded", or the names of the ones
that failed), because the window you are looking at is not ours and there is nothing on
screen to check.

It reads **every `module.toml` again first**, and builds from what they say now, as a
start with the same command line would:

- **Which modules.** Started without folders on its command line, the application reads
  every folder under `modules/` again, so a module copied in since is loaded; started
  with folders, it reads those, and the ones installed from the Browse tab since. Each
  module's dependencies are found as at start — beside it, or in a `modules/` folder
  beside that — so a dependency named since is loaded too. A module the set no longer
  holds is **no longer loaded**: its folder is gone, its `supported_os` now names other
  systems, or nothing in the set depends on it any more. Its row leaves the list and its
  hotkeys and keys go; its enabled state and settings are kept, and it comes back if a
  later reload finds it again, or when a module installed from the Browse tab needs it.
  Not while a module that is not rebuilt (below) still runs its code: then it stays as it
  runs too, named as not rebuilt.
- **In which order.** **Dependencies first**, on the dependencies the manifests declare
  now: a module copies its code dependencies' functions when it is built, so the other
  order would hand a module the old code and the change would only appear after a
  restart — the exact thing this key exists to avoid.
- **With what.** Each module's `[capabilities]`, `[limits]` and `[screen]` as they are
  written now, and the list's rows — names, versions, dependencies — afterwards.

A module that **cannot be built** is not torn down: one whose `module.toml` does not
read, or that needs a module that is not found, does not run on this system, is at a
version it does not accept or cannot be built itself, or whose dependencies go round in
a circle. It goes on running as it was — one that was not loaded stays unloaded, and one
whose last build failed stays inactive — until a reload after the fix. It runs with the
code of the modules it depended on, so those stay loaded even when nothing else names them
or their folder is gone — rebuilt where they are found, and otherwise left as they run: a
typo in one module's manifest takes nothing under it down. A manifest that does not read
is named in the announcement with the entry and the line, whoever needs it — a dependency
named since whose folder is there but whose manifest has a typo is named by its folder,
not reported as missing — and one that needs it as not rebuilt:

```
10 modules reloaded; the manifest of Overlay kit is wrong at dependencies, line 5; not rebuilt: Synth overlay
```

The announcement also names the modules loaded for the first time ("new: …") and the
ones no longer loaded ("no longer loaded: …"). One module failing does not stop the
rest: it is named as failed, and it is inactive until a reload after the fix. A module
that needs it is not built after it, which would fail on it too: it goes on as it was,
and is named as not rebuilt, because "it needs …, whose build failed". The error
window, "Reload: modules to fix", then lists every module that failed or was not built,
with the whole reason — for a manifest, the parser's own words:

```
• Overlay kit (com.example.kit): its module.toml is wrong at `dependencies`, line 5: invalid type: string "com.example.base", expected a sequence. It goes on running as it was; reload again once it is fixed.
```

The log has a `[manager]` line for each, and one that counts what the reload did
(`reload-all: 10 rebuilt, 0 new, 0 dropped, 0 failed, 2 not built`).

The combination is awkward on purpose: it rebuilds every VM in the application, and it
has to be impossible to hit by accident while working in a plugin. If something else on
the system already owns it, the app logs that at startup and carries on without it, and tries
the key again whenever the host next works out who holds which key, as for the
[quit key](#quit-key). That something is never a module: modules load before the application
registers its keys, and [`host.hotkey.register`](api/hotkey.md#host-hotkey-register-errors)
refuses the reload and the quit key to every module, in any spelling (`taken`, `… is Automation
Platform's own key, …`), so none can hold either first.

### Quit: Ctrl+Alt+Shift+Win+Q, or Control-Shift-Command-Q on a Mac {#quit-key}

> The reload key's family, with Q. On a Mac it cannot be the reload key's Command-Shift with
> Q, which is the system's Log Out, nor Option-Shift-Command-Q, which logs out without
> asking; and Control-Option belongs to VoiceOver, as above. So the Mac's chord is
> Command-Shift with Control: `Ctrl+Shift+Win+Alt+Q` and `Meta+Cmd+Shift+Q` in the
> [key spec](api/keys.md#key-spec-string-format), which the log names
> `Ctrl+Alt+Shift+Win+Q` on Windows and `Meta+Shift+Cmd+Q` on a Mac. It has not been tried on
> a Mac yet. Control-Command-Q, the same chord without Shift, locks the screen.

Quits the application from anywhere, on a **system-wide** key — the tray's **Quit**
without the tray, for when you cannot find the icon or its menu does not answer. It
quits exactly as that Quit does: the window loop ends, every module stops with it, the
text recognisers are released and the log is closed. Before it goes it says one
sentence, "Automation Platform is quitting.", spoken, only while a screen reader runs
(VoiceOver on a Mac). Not as a notification, as the reload key's report is on Windows: the
tray icon is taken away as the window loop ends, and Windows takes a notification away with
its icon, so nothing is shown on the way out.

With one of the module window's dialogs open — Details, Settings, a question such as
Uninstall's, or the review before an install or an update — that dialog is closed first,
as its Cancel would close it, so nothing is installed, updated, removed or saved; then the
application quits. The tray's **Quit** does the same. The message that reports how an
install or an update went is the exception: while it is open the modules wait for it, and
so does this key, which is answered once the message is closed.

On the way out, whichever Quit it was, the tray icon goes first, as the window loop ends,
so that none is left in the notification area until the pointer passes over it; on a Mac
the menu-bar item goes with the application. Then the settings are saved, every captured
key and hotkey goes back to the program in front, and the application waits, 15
seconds at most, until what it had handed to speech — a module's last words, and the
sentence above where it is spoken — has been taken by the screen reader or the voice.
Taken is not said: a screen reader says it in a process of its own, but on a Mac the
system voice, which says it unless "Speak through VoiceOver" is on, says it in this one
and can be cut short as the application ends (not checked on a Mac yet).

Pressed while a module's callback holds the application, it is not dropped with the
keys Windows drops then: the application quits once the callback is stopped, as the reload
key's press reloads then (see [A callback that runs too long](module-runtime-and-lifecycle.md#limits)).
When both keys were pressed, it only quits: a reload asked for while the application is on
its way out is not answered, and the log says `… is not answered: the application is
quitting`.

Among the log's start lines, the two keys are named one after the other:

```
[manager] Ctrl+Alt+Shift+Win+F5 reloads every module
[manager] Ctrl+Alt+Shift+Win+Q quits the application
```

and a press writes `[keys] hotkey Ctrl+Alt+Shift+Win+Q arrived` and `[manager]
Ctrl+Alt+Shift+Win+Q was pressed: the application quits, as the tray's Quit does`. If
something else already owns the combination — another program, never a module, as for the
reload key — the start line says `quit hotkey … unavailable` with the reason, and the tray's Quit
is the way out. The key is tried again whenever the
host next works out who holds which key — at any module's next hotkey registration or
release, and at every change to the enabled set — before any module's claim, and the line
`[manager] Ctrl+Alt+Shift+Win+Q quits the application — held now, refused at start` says
when it is held; the reload key the same way. On a Mac it is also what follows a hotkey
handler that could not be installed ([`host.hotkey.register`](api/hotkey.md#host-hotkey-register-errors)).

**When Windows ends the session** — a shut-down, a restart or a log-off — the application is
ended with it, without the way out above and without its lines. The log says so as Windows asks
and as it ends the session, each in one line from then: `[system] Windows asks whether the
session may end — a shut-down or a restart (WM_QUERYENDSESSION)`, then `[system] Windows is
ending the session — a shut-down or a restart: the application ends with it, without the lines
of a Quit (WM_ENDSESSION)`, with `a log-off` instead where it is one, and `the application asked
to close (…)` or `forced` added where Windows says so; `[system] Windows is not ending the
session after all (WM_ENDSESSION)` when the end is called off. A log that stops after the second
line ended with the session, not in a crash. Nothing else is done about it, and the application
does not object to the end.

### Uninstall

Removes the selected module's files and disables it immediately. **Dependency-safe:**
if another loaded module (transitively) depends on it, the uninstall is blocked
and names the dependents. After a successful uninstall you're offered to also
remove dependencies it pulled in that nothing else needs (orphan cleanup).

## Browse tab

Searches the public module ecosystem — GitHub repositories tagged with the module
topic — and installs by `owner/repo`. There is **no central registry**; discovery
is by topic (HFS-style).

**One repository is one module**, with its `module.toml` at the repository root.
It is installed as a plain folder, `modules/<repository name>/` beside the
application. A pack of many modules cannot be installed from one repository: put
each module's folder directly under `modules/` instead, then **Quit** from the tray
icon and start the application again — the folders load at that start. Closing the
window only hides it, and starting the application while it runs only brings the
window forward ([above](#starting-it-again-brings-the-window-forward)), so neither
reads the new folders; nor does **Reload**, which rebuilds modules already loaded. The
[reload key](#reload-key) does, in a session started without folders on its command
line: it reads every folder under `modules/` again and loads the new ones. At a start, a
folder there whose `module.toml` does not parse is skipped, with a line in the log
saying why; the reload key names it in its announcement and in the error window, with
the entry and the line. One whose name starts with `.` is skipped without a word. When
two folders carry the same module id, the first one the file system lists is loaded and
the other is skipped without a line in the log — the reload key takes the same one — so
keep one folder per id. See
[where modules are found](module-package-format.md#where-modules-are-found).

**Search** follows GitHub's result pages, 100 results each, up to GitHub's own ceiling of
1000 results. What you type is sent as written — `c++` and `a & b` are searched for, not
mangled — and narrows the module topic.

**Install selected** first works out everything the install would **add**, and writes
nothing while it does: the module you chose and, recursively, every dependency it declares
that is not installed yet. Each dependency id is resolved to a repository through the topic
search — the most-starred repository that declares that id wins; its manifests are read in
star order until the id turns up, and a further page of results is fetched only when the ones
already fetched are used up — and the chosen module's **optional dependencies** are resolved
too, with what they need. The status line says *Checking what owner/repo needs…* meanwhile. A
required dependency that cannot be found fails the install there, with its id in the message;
nothing has been written.

A module is installed into the folder named after its repository, so two modules can ask for
one folder. The plan is refused — before the review — when a module it adds would go into a
folder that holds an installed module with another id, or when two of its modules would share
a folder; folder names are compared without case, as Windows and macOS compare them. An
optional module in that position is left out and named, with the reason, instead. The message
names the module in the way: uninstall it first. A folder under `modules/` that is not a
readable module at all — somebody's work in progress, say — is never replaced either; the
install stops before anything is downloaded and asks for the folder to be moved away.

Then a **review** dialog lists every module the install adds, numbered, each with its name,
version, id, the repository it comes from, why it is there (*the module you chose*, *needed
by …*, *optional for …*) and, one per line, what its **capabilities** let it do — *read text
on the screen (ocr)*, *speak through your screen reader (speech)*, and so on; a module that
asks for none says so. The text is in a read-only field that has the focus when the dialog
opens, so the screen reader reads it at once, and it can be read again line by line. A
module that asks for more memory than the default says so in its paragraph: *It may use up to 512 MiB of memory; most modules use the default of 256 MiB.* — or, for a
`code_module`, whose amount counts wherever its code runs, *Its code may use up to 1024 MiB of memory in its own VM and in the VM of each module that uses its code; most modules use the default of 256 MiB.* A manifest that writes the default out, `memory_mib = 256`, says nothing here. Optional
modules are listed in their own section after the required ones, and an optional dependency
that cannot be installed is named with the reason. The buttons are **Install** and
**Cancel** — or, when there are optional modules, **Install with the optional modules**,
**Install without them** and **Cancel**. Escape and the close box cancel, and no button is
the default, so Enter in the text installs nothing. Cancelling leaves nothing on disk. The
modules already running keep running while the review is open; an error one of them hits
meanwhile is held back and shown when the review closes, so the error window does not take
the focus away from the text being read.

What a module's author wrote — its name, the systems it claims, a capability name the
application does not know, and a reason an optional module cannot be installed — is shown on
one line: line breaks, other control characters and text-direction controls become spaces, and
it is cut to at most 100 characters (300 for a reason). A name cannot add lines of its own to
the review.

Each module is **pinned** to the commit whose `module.toml` the review showed, and that commit
is what is downloaded — a repository that changes between the review and the download does not
change what is installed.

An install is **all or nothing**. Every module of it is first downloaded and unpacked into one
staging folder beside the others, `modules/.staging-…`, and checked there: it must be a
readable module, and its `module.toml` must equal the one reviewed in every field. Only when
every module has passed is any of them moved into `modules/`, dependencies before the modules
that need them, each in place of the folder of the same name if there is one; that folder is
moved aside into the staging folder and deleted with it at the end. So an install that fails
anywhere on the way — a download that breaks off, an archive that breaks a rule, a manifest
that differs, in any of its modules — leaves none of its modules behind, and every version
installed before it exactly as it was; the message ends with *Nothing in modules/… was
changed.* If moving a module in fails — on Windows, while a file in the folder it replaces is
open — the modules moved in before it are taken out again, the last first, and the versions
they replaced are put back, with the same message. Should one of those moves fail as well, the
message ends with *Undoing the install did not finish:* and names what stayed installed and
where a version that was installed before is now; the staging folder is kept while such a
version is in it. A module that cannot be taken out stops the taking back: it and the modules
moved in before it stay — they come before it in dependency order, so nothing that stays lacks
a dependency.

A staging folder left behind — by a crash, or because a file in it could not be deleted, which
the log then names — is skipped like every folder whose name starts with `.`. **At start-up**
the application removes each one that has not changed for an hour, and the log says how many:
*removed 2 staging folder(s) that interrupted installs left in modules/*. A younger one is left
alone, as it may belong to an install running in another process — the command line beside the
manager, say: a running install changes its staging folder with every module it downloads, and
a download gives up well within the hour (the limits are below). One that holds a version an
install moved aside and did not put back, of a module that is not installed now, is kept
however old it is, since that is the module's only copy. The log names it at every start, with
the path as the system writes it — *kept `C:\…\modules\.staging-…\root\old`: it holds
com.example.root, which an install moved aside and did not put back, and which is not installed
now. To use the module again, move that folder into modules/ and rename it root* — the name of
the folder it was moved out of: an update installs into that folder, and under another name
the module would then be in `modules/` twice, only one of them loaded. For a staging folder of
an earlier build that name is read from a `.source.toml`; when there is none, the line says to
rename the folder after the module. A version moved aside whose module is installed — in its
new version, or put back — goes with its staging folder. The hour is fixed; there is no setting
for it.

A freshly installed module is **hot-loaded** into the running app — usable without a restart —
and its new dependencies with it.

A module whose manifest declares `supported_os` without this system is **flagged in that
same review** — *"it can be installed, but it will not be loaded here"* — and installed
anyway if you say so. It then names itself in the log at every start instead of loading.
Omitting the field means no claim and no exclusion; see
[module-package-format.md](module-package-format.md).

The archive is unpacked by the application's own loop, not by a general unzip: every name in
it must be a plain relative path inside the repository's one folder that Windows can create —
no `..` that leads out of it, no drive, no absolute path, no `:` or Windows device name, no
two names that are one file when case is ignored — and it may have at most 10,000 members,
which together may unpack to at most 256 MB. The rules are listed in
[module-package-format.md](module-package-format.md#archives).

Every request to GitHub gives up rather than hang: 15 seconds each to look the name up, to
connect and to send the request, 30 seconds for GitHub to start answering, and 60 seconds for
a whole answer to arrive — 10 minutes for a module's archive; one that takes longer to arrive fails.
A stalled connection ends in an error message, and the buttons come back. The limits are
fixed; there is no setting for them.

## Updates tab

**Check for updates** compares each remotely-installed module against its upstream
`module.toml` `version` (semver). An update is offered **only when the version is
bumped** — commits *between* releases don't trigger one. Each entry shows the
transition, e.g. `v0.1.0 → v0.2.0`. (A version that is not semver on either side falls back
to comparing the latest commit.)

**Update selected** first compares the new version with the installed one. When the new
version asks for a **capability** the installed one did not, starts using a module it did not
— as a dependency or an optional dependency that is already installed, whose code will then
run for it — or needs a module that is **not installed yet**, a review dialog shaped like the
install review lists exactly that: the new capabilities, the modules it starts using with
their capabilities, and each module to be installed with it. **Update** applies it; **Cancel**,
Escape and the close box change nothing. An update that asks for nothing new is applied
without a question. Capabilities or dependencies the new version *drops* are not asked about.
When the new version changes how much memory it may use, the review says so too — *It may
now use up to 1024 MiB of memory; the installed version may use 512 MiB.* — but that alone
does not bring up a review: memory is not a capability.

Like an install, the update is pinned to the commit the comparison read, and the modules it
newly needs are installed and hot-loaded before the updated module is reloaded — together with
every module that depends on it through `dependencies`, directly or not, as **Reload** does;
the message names them.

An update that fails leaves the installed version in place and installs none of the modules it
newly needs, as a failed install does (see the staging folder above). On Windows a folder
cannot be moved while a file in it is open, so an update fails, changing nothing, while the
running module holds one of its files open — a sound it is playing, say; it can be tried again
once that is over.

A module installed from a branch whose name holds characters a URL does not carry as they
are — `fix#12`, say — is checked for updates with the branch percent-encoded in the address.

## The Installed list is a different control on each platform

Windows uses a native tree with real OS checkboxes (`wxTreeCtrl` + `TVS_CHECKBOXES`); macOS
uses a `wxCheckListBox`, which there is a real `NSTableView` with a checkbox column.

Not a whim. Off Windows, wxWidgets compiles its whole accessibility layer out
(`include/wx/chkconf.h`) and its tree control is a scrolled window that paints its own rows —
so VoiceOver did not read that list badly, it skipped the control entirely. One control for
both platforms was built and tried first: `wxCheckListBox` on Windows is an owner-drawn
listbox, and the accessible wxWidgets supplies for it reports the checkbox correctly but no
item positions and no selected state. With NVDA that was worse than the tree. Giving up the
platform that works to fix the one that does not is the wrong trade, so both stay, behind one
seam that shows the rest of the window nothing but a row index.

## Application settings tab

The platform's own settings — the ones about the application rather than about any module.
On every system:

- **Detailed (trace) logging** — takes effect immediately. It does not spell out the text typed
  into other programs. On a Mac, where the event tap sees every key typed into any application,
  a key no module claimed
  is named (`tap: saw vk 0x25 mask 0, nothing had claimed it`) only when it types no character —
  an arrow, Tab, Return or the keypad's Enter, Escape, an F-key, Home, End, Page Up, Page Down,
  Delete or Forward Delete — or is held with Command or Control. Every other key, also one held
  with Shift or Option alone (which type characters on a Mac), and a key with no Windows
  equivalent, is counted and never named, and the count is written at most every ten seconds —
  the first after a quiet spell at once — so that it shows neither a field's length nor the
  rhythm of the typing: `tap: 37 unclaimed character key(s) since the last count, not named (a
  count at most every 10 s)`. On Windows the keyboard hook traces no key nothing claimed. The
  line about keys that reached the keyboard hook or the event tap late, which is written with
  trace logging off too ([host.keys](api/keys.md)), names a key by the same rule: `vk 0x09` for
  Tab, and `a character key, not named` for a letter.
- **Save the images OCR was given** — takes effect immediately.
- **Load modules not meant for this system** (their `supported_os` excludes it) — restart to
  apply.
- **Run without a window** — restart to apply.

Calibration, for writing an overlay, is not among them: it concerns only the overlay runtime,
so it is that module's own setting ([Settings…](#settings)).

On Windows only:

- **Speak through the screen reader** (NVDA, JAWS…) instead of a separate voice — on by
  default.
- **Also send what is said to a braille display** — on by default.
- **Let modules that ask for it read the screen through the graphics card** — desktop
  duplication, for the modules that declare `[screen] capture = "duplication"` (see
  [Which picture a read sees](api/screen.md#which-picture-a-read-sees)). On by default; it does
  nothing for a module that did not ask. Turning it off makes those modules read the standard
  way (or get no picture, under `fallback = "none"`); turning it off and on again gives
  duplication another try after it stopped answering.

On macOS only:

- **Speak through VoiceOver** instead of a separate voice.
- **Offer my Personal Voice to modules** — asks macOS for permission when ticked.
- **Show a Dock icon while the module manager is open**, so Command-Tab can reach it — on by
  default.

**A setting that does not exist on this system is not shown.** The VoiceOver one appears on a
Mac and nowhere else, because a checkbox somebody can tick and that then changes nothing is
the same broken promise as a control announcing an action it cannot perform.

A tab rather than a dialog, and **each change applies as it is made**. There is no OK button,
for the same reason the module checkboxes in the Installed list have none: the change is the
action. A modal would mean opening it, changing something, confirming, and only then finding
out what it did; a tab is somewhere you can be, tick something, hear the result, and untick
it.

Every label says **when its setting takes effect** — immediately, the next time the window
opens, or after a restart — because a setting that appears to do nothing is worse than one that admits
it needs a restart. Under each checkbox is a sentence saying what the setting is for.
Changes are written to `settings.toml` beside the application, so they survive a restart.

These were environment variables, and a variable is the wrong shape for them: it has to be
decided before the process starts, cannot be changed while it runs, is invisible to anybody
who did not set it, and has to be typed into a terminal to be used at all. Somebody who needs
trace logging for one keystroke should be able to switch it on, do the thing, and switch it
off again.

The variables still work, for the launches that have no window to click in — a CI job running
headless, a tester told to start with tracing on. A variable that is set **forces** its
setting on for that run; its checkbox is shown ticked and disabled, with the reason in its
name, rather than accepting a click it cannot honour. The log's session header lists every
setting that is on and which of the two turned it on.

## Conflict detection

Two modules from different authors can end up wanting the same **global hotkey**.
Only one module can hold a combination at a time, so the clash is surfaced in an
accessible dialog naming **both** modules and the combo — you can see *why* a
hotkey isn't working instead of it silently failing.

Both modules stay loaded, and the one that missed out keeps a standing **claim**.
The module that loaded first holds the combination, and a module that is already
holding one keeps it. **The claim is honoured the moment the combination is free** —
disable, uninstall or reload the module holding it and the hotkey passes over by
itself. Nothing needs restarting. (Before 2026-09-03 it did: a claim that lost was
not recorded at all, so there was nothing left to hand the key to.)

(Captured keys are *not* flagged, and they are not shared either. While an enabled
module captures a key, the hook suppresses it — within the limits
[`host.keys`](api/keys.md) describes: each module's capture scope, an open menu, and on
Windows a held screen-reader modifier let it through — and each press it swallows goes
to **one** callback: the earliest capture of that key still standing among the enabled
modules scoped to the window in front, or to every window. A module that captured the
same key later, in the same window or everywhere, simply never hears it — without a
dialog. Overlays avoid the clash by capturing only while they are active, scoped to
their own window; see [`host.keys`](api/keys.md).)

## Crash protection

A bug in a module — a Luau error or even a Rust panic in one of its callbacks —
**never takes down the app or the other modules**. The faulting callback is
caught and isolated, and the concrete Luau error (with its traceback) is surfaced
in an accessible dialog, attributed to the module, so the author can debug it —
once per module and kind of callback, until the module is disabled and enabled
again. Every occurrence is also written to the log file
(`automation-platform.log` beside the application, or in
`%LOCALAPPDATA%\AutomationPlatform` / `~/Library/Application Support/AutomationPlatform`
when that folder cannot be written). A module that keeps failing is **not**
disabled automatically.

A module's time and memory are limited: a callback that runs for 2 seconds of the
event loop's processor time or 10 seconds in all without returning, or runs its VM
out of memory without catching it, stops the module until the next start — with a
sentence, the error window and a note in its row (see [Enable / disable](#enable--disable)
and [A callback that runs too long, or a module that uses too much memory](module-runtime-and-lifecycle.md#limits)).
A loop that does not end therefore costs about 2 seconds during which nothing answers
— every module, speech, every key and hotkey callback, and on macOS the event tap —
and then its keys go back to the program in front. Keys pressed meanwhile are dropped
on Windows, so another overlay does not get them all at once afterwards — all but the
application's own reload and quit keys, which are answered after the stop.

What this does not cover is a host call that never returns — an accessibility query
into a program that has stopped answering, say. The module is stopped only once the
call comes back, so until then the one thread everything runs on is held, until the
application is ended. (The Windows keyboard hook has a thread of its own, so typing
elsewhere goes on, and captured keys stay swallowed, their callbacks never coming.)

## Headless mode

Setting `AUTOMATION_PLATFORM_HEADLESS=1` runs without the tray window — it loads
the given modules and (for a module with hotkeys/keys/triggers) runs the event
loop, useful for testing/automation. Module activity is written to the log file
rather than the screen. A module with no triggers loads and exits; a trigger
module runs until the process is killed.

A headless run is exempt from the [one-copy rule](#starting-it-again-brings-the-window-forward):
CI and the development tools start one beside a running application on purpose. It does not
stop a windowed copy from starting and is not stopped by one, and its log says
`[instance] headless: not guarded against a second copy, and not visible to one`. Two hosts
side by side still compete for any hotkey they both register, so a headless tool should not
claim a combination the running application's modules use.

## CLI

A few operations are also available from the command line (they act on the
portable modules directory, not a running instance):

```text
automation-platform search <query>      # search the module topic on GitHub
automation-platform install <owner/repo># review every module it adds, then install them
automation-platform list                # list installed modules
automation-platform update              # update bumped modules; asks when one asks for more
automation-platform uninstall <id>      # dependency-safe uninstall + orphan cleanup
automation-platform <dir> [<dir> …]     # run the given module directories (dev)
```

The last line starts the application with those folders instead of the installed modules, and
only when no copy is running: with one in the tray, starting the application without one of
the commands above — with folders or without — brings that copy's window forward and ends, and
the folders are ignored ([one copy](#starting-it-again-brings-the-window-forward)). A headless
start (`AUTOMATION_PLATFORM_HEADLESS=1`) loads its folders beside the running copy.

The `search`, `install`, `list`, `update` and `uninstall` commands are not starts of the
application: they run and end beside a running copy, and do not ask it anything. What they
change in the modules folder reaches the running copy only when it next starts — it goes on
with the modules it loaded, and does not load one installed this way until then.
