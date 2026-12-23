---
title: "host.speech — spoken output"
sidebar_position: 17
toc_max_heading_level: 2
---

Speaks a string, through whichever screen reader or voice the platform is configured to use.

It is the whole of a module's output. A self-voicing overlay has no window and no visible state, so everything the user is meant to learn — the label of the control Tab just landed on, the state a toggle came back with, the fact that a menu item was not found — leaves through here.

`interrupt` is the choice between cutting off what is being said and queueing behind it, and it defaults to cutting off, which is right when the user has just moved and the previous sentence is now about the wrong control. Queueing is for the second half of one announcement: the overlay runtime speaks a control's name at once and appends an image-read value when it arrives, because reading that value costs a screen capture — measured at 20–42 ms per focus step — and nothing is gained by the user waiting in silence for it.

Where the words actually come out — a screen reader, a speech engine, or VoiceOver — is not the caller's choice and not something a module needs to know.

**Braille goes with it.** There is no separate call for a braille display, and that is deliberate rather than an omission: on macOS there is no separate channel to have one for, because VoiceOver brailles whatever it is told to say. A `host.braille` would do something on one platform and nothing on the other, which is an API making a promise it cannot keep. So a line that is spoken is also written to the display, wherever the screen reader has one — on Windows through a single call that does both, on macOS because it always did.

**What each call answers** is under its **Returns**, and what it can fail with under its **Errors** ([Reading an Errors table](./errors.md#reading-an-errors-table)). Only [`use`](#host-speech-use) can answer an [error value](./errors.md). Every other call here answers its value and nothing else. A message may change between versions; its code does not. Two raises are not repeated at each entry. One is the capability gate, for a module that did not declare `speech`. The other is `stopped by the host: …`, once the module has run too long ([the limits](../module-runtime-and-lifecycle.md#limits)).

## What to declare {#declare}

A module that uses this names it in its manifest:

```toml
[capabilities]
require = ["speech"]
```

See [what that list is and is not](./index.md#capabilities).

## host.speech.output(text, opts?) {#host-speech-output}

**Signature:** `host.speech.output(text: string | Error, opts: { interrupt: boolean? }?)` → nothing

Speaks `text`, cutting off what is being said unless `opts.interrupt` is `false`. Leaving `opts` out, passing `{}` and passing `{ interrupt = nil }` all interrupt; `false` queues behind what is being said. Output is **not** echoed to the console — a screen reader reading the terminal would double the speech. The call itself does not check whether the module is enabled: a disabled module's callbacks are not called, but its entry file still runs at load, and a line spoken there is heard.

```luau
host.speech.output("Reverb enabled")
host.speech.output("loading...", { interrupt = false })  -- queue, don't cut off
-- A value read from a data file may be absent; nil interrupts, as leaving it out does.
host.speech.output(item.name, { interrupt = pack.interrupt })
-- An error value is spoken as its message.
host.speech.output(host.errors.new("not_found", "no preset of that name"))
```

**Nothing the speech engine does raises; wrong arguments do.** A screen reader that refuses a line, stops answering or is not running, and a voice that fails to open, end in the line going another way or in a log line — never in an error in the module's key handler. The arguments are checked at the call (see [Errors](#host-speech-output-errors)).

**Cost.** The call hands the line to a speech thread and returns; it does not wait for the line to be said. It runs on the main thread, like every Lua call.

`interrupt` governs the platform's own queue. On the VoiceOver path, whether an announcement also cuts off what VoiceOver is saying for its own reasons is VoiceOver's decision, not one this API can make.

### Returns {#host-speech-output-returns}

Nothing: the call returns no value, at once. Where the line went, and whether it was said, is not reported to the module. The log says where speech goes whenever that changes.

### Errors {#host-speech-output-errors}

None. It never answers an error value.

**Raises** for a mistake in the call:

- a `text` that is not a string. A number is accepted and spoken as its digits, and an [error value](./errors.md#error-values) as its message, never its `detail`. `nil`, a boolean and any other table raise.
- a string that is not valid UTF-8.
- an `opts` that is neither a table nor `nil`.
- an `interrupt` that is not `true`, `false` or `nil`: `{ interrupt = 1 }` raises `host.speech.output: interrupt is true or false, not a number`.

### Windows {#host-speech-output-windows}

The line goes to the running screen reader if there is one (NVDA, JAWS, ZoomText, ZDSR, PC-Talker, Boy PC Reader or Sense Reader) and **Speak through the screen reader** is ticked in the Application settings tab, as it is by default; otherwise to OneCore, or SAPI where OneCore cannot open. Speech reaches them through prism, compiled into the application, so nothing has to be installed alongside it. What is spoken also reaches a **braille display**, unless **Also send what is said to a braille display** is unticked in the Application settings tab; JAWS shows the first 238 characters (UTF-16 units) of a longer line there and speaks all of it. An empty text, or one of spaces only, says nothing.

**The plain voice** is OneCore or SAPI, and what this section says of it goes for either. Each says its lines one after another: a line that interrupts drops what the voice is saying and what waits for it, and a line that does not waits its turn. It plays on the system's default output device, and goes over to another one that becomes the default at the next line.

- **When it is open.** It is opened when the application starts, on a thread of its own, and stays open while no screen reader is speaking the lines. It is closed once a screen reader does, because an open voice keeps an audio output running even while it says nothing, and that can keep the computer from going to sleep. When the screen reader stops taking lines, the voice is opened again at once. Once a screen reader speaks them again, the voice is closed 60 seconds after its own last line, or at once when it has said none.
- **What a line waits.** The first opening after the application started was measured at 4 to 5 seconds on one computer, 17 at worst, and every later one at 0.13. Lines handed over while it opens wait for it: of several, the last one that interrupts and all that came after it are said, in order. When a screen reader has begun to speak the lines by then, it has said what came later, so what has waited here for more than a second is dropped.
- **When none will open**, because the computer has no audio output, say: it is tried again every 3 seconds for a minute and every 30 seconds after that, and while a line is waiting every 3 seconds for five minutes and every 10 seconds after that. The newest line is kept for a voice that opens within five minutes, with the lines that followed it within a second without interrupting; everything older is dropped rather than read out late, and so is the kept line once a screen reader speaks again and the line is more than a second old. The log says `no voice would open (…)` once, with each engine's error, writes `nothing could say this yet, since no voice is open:` with the text of every line kept, says `a voice opened: …` when one does, and `what waited for a voice is not said any more: …` when a line has become too old.
- **When it refuses a line**, which an engine may go on doing once its audio device is gone, it is closed and a voice is opened afresh for that very line, OneCore first and SAPI after it, so the line comes about 0.13 seconds late. If that one refuses the line too, the line is kept and the next opening follows the times above, as if none had opened. The log says `OneCore would not say a line (…), so it is closed and opened afresh`.
- **When a line is lost in the voice itself**, because its audio device has gone, say, the log has the reason, as `[dep:prism]`: once in full, then as a count at most once a minute.
- **At the end.** Quitting the application waits until the voice has finished what it was given, 15 seconds at most.

**When the screen reader stops taking lines.** A line the screen reader refuses is said by the plain voice on the next pass of the loop, about 15 ms later, and so are a line it has not answered within 300 ms and those handed over behind it; a call that never returns is left waiting on a thread of its own. The log counts those threads (`… left this session, N of them still waiting`), and a call that comes back ends its thread; while **4** are still waiting, no new search is started — every line goes to the plain voice — until one of them comes back, so a screen reader that keeps hanging cannot leave threads behind without end. One refusal is enough: from then on every line goes to the plain voice until a screen reader has been opened afresh, and a reader that opens and then refuses again is looked for again in the same way. With braille on, NVDA, JAWS and ZDSR receive a line as two calls, speech and then braille, and so does PC-Talker while a braille display is connected to it; a failure of either call is a refusal — so when only the braille half failed, the screen reader has already spoken the line and the plain voice says it again.

**The order is kept.** A line that comes back unsaid, from the screen reader or from an engine chosen with [`use`](#host-speech-use), is said before a later line that does not interrupt, so a control's value stays behind its name. Once a later line has interrupted on the ordinary path, the one that comes back is not said at all: it would be taken for the control the user is on now.

The screen reader is then looked for on a thread of its own, at once and after that:

- **every 3 seconds for five minutes, and every 10 seconds after that, while a screen reader is running but will not open** — running as prism checks it without opening it: NVDA's control endpoint answers; JAWS's window is there and the class factory of its automation interface can be obtained; ZoomText's speech window is there; Sense Reader's window is there and the class factory of its automation interface can be obtained; PC-Talker's status call reports it running. The five minutes count from the look that first saw that reader running and refusing;
- **every 3 seconds for the first minute, and every 30 seconds after that, while none is running.** ZDSR and Boy PC Reader count as not running here even when their check says they are: for them it is whether any of their processes runs, background services included, which says the reader is installed rather than in use.

So a screen reader that answers again is used within about 3 seconds, or within about 10 seconds once it has refused for more than five minutes; one that was closed and started again is used within about 3 seconds when that happened within a minute of the search beginning, and within about 30 seconds later than that. The search itself never ends while nothing opens, but it never stays at the 3-second pace for longer than five minutes of one reader refusing, or the first minute otherwise. The same search runs when no screen reader opened when the application started, so one started afterwards — at a login where both start together, say — is used on the same schedule. It runs only while **Speak through the screen reader** is ticked: a search under way stops at its next look once the box is unticked, and ticking it again looks at once — on the next pass of the loop, about 15 ms later, whether or not anything is said.

None of this runs on the main thread. A look was measured at 31 to 50 ms of the search's own thread, on a machine with NVDA, so the 3-second pace costs about 1.2% of one core, the 10-second pace about 0.4%, and the 30-second pace about 0.1%. A reader that opens and refuses every line starts a new search after each line, which costs another 1 ms to open prism.

ZDSR, PC-Talker and Boy PC Reader are reached through a library that is installed with them, and whether it is there is looked up once, when the application starts. One of the three that is installed later is used from the application's next start on.

The log says what happened: which reader refused a line and prism's error for it (`JAWS refused a line (prism error 9: Internal backend error, …)`); at start-up with none open, `no screen reader would open` — the start-up look cannot tell a reader that is not running from one that runs and refuses; what the search's first look found (`JAWS is running but would not open (…)`, `ZDSR would not open (…); some of its processes run, but they include its background services…`, or `no screen reader is running`); when that changes; when the pace drops, to 10 or to 30 seconds; the reader once it opens — `back to JAWS` after a refusal or a stall, `JAWS is open now` for a search that began at start-up, `speaking through JAWS` after the box was ticked; and that the search stopped when the setting was unticked.

### macOS {#host-speech-output-macos}

The line goes to the platform's own voice, unless **Speak through VoiceOver** is ticked in the Application settings tab. Ticked, the line goes to VoiceOver and arrives in the user's voice, at their rate, and **on their braille display**, which nothing else can do. Every call also asks macOS whether VoiceOver is running, a lookup in its list of running applications by bundle identifier.

It is off until somebody asks for it, and the reason is the permission rather than the feature: the first line through this path is an Apple Event, and the first Apple Event makes macOS put an Automation consent dialog on screen. On by default, that dialog appears at startup — before the user has asked for anything, about a thing they may not want, in front of a person who cannot see it to dismiss it. Ticking the box is the request, and that is the moment to ask.

Three things then send a line to the platform's own voice anyway:

- **VoiceOver is not running.** Checked before every line, and deliberately not remembered: VoiceOver started later in the session simply starts being used. The check is also why the overlay cannot *start* VoiceOver — `tell application "VoiceOver"` would launch it, and a tool that switches on a screen reader nobody asked for is not acceptable behaviour.
- **VoiceOver's path refuses** a line: macOS refuses the Apple Event when it is sent, or — once lines go through `osascript`, below — the child process reports an error. The line is said by the platform's own voice, and the path is **parked**: lines go to the platform's own voice without being offered to VoiceOver. Lines already handed over and waiting behind the refused one are not offered either; the platform's own voice says them. The log says why, with the error code (`VoiceOver would not take a line (…)`), and again when the pace changes, when a refusal of another kind comes (`VoiceOver now refuses differently (…)`), and when VoiceOver takes a line again (`VoiceOver took a line again, after N failed tries over T s`). What brings the path back depends on the refusal:
  - **-1743** (`errAEEventNotPermitted`: this application may not send VoiceOver Apple Events — the Automation permission, under Privacy & Security, is refused): parked until the setting is switched off and on again, which asks for the permission.
  - **Anything else:** a **look** after 3 seconds — every 3 seconds for five minutes and then every 10 seconds while VoiceOver runs, every 3 seconds for a minute and then every 30 seconds while it does not, counted from the first refusal — and at once when VoiceOver is running as another process than the one that refused (started or restarted, with Command+F5 say, which the check before every line sees), or when the Mac wakes, the screen is unlocked or this user's session becomes active again. A refusal after which the `osascript` child had to be stopped at its limit (below) puts the rest of that run of refusals on 10 seconds while VoiceOver runs and 30 seconds while it does not at once.

  A look lets **one** line through: that line tries VoiceOver, and every line said while it is under way goes to the platform's own voice at once rather than waiting behind it. What the try costs that one line, on the speech thread, before the platform's own voice says it if it is refused again:
  - the Apple Event alone, when macOS refuses it with -1743, or with -600 (VoiceOver quit since the check; `osascript` would start it again);
  - with -1744 (`errAEEventWouldRequireUserConsent`: the Automation question has not been answered), the first such line after start-up or after the setting is ticked goes on to `osascript`, which puts the question on screen and waits for it — up to **5 seconds**. After that, each try first asks macOS whether the question has been answered, without asking the user; while it has not, the line goes to the platform's own voice at once, without an Apple Event;
  - with any other refusal, the same line goes through `osascript` as well: a child process, measured at about 0.2 s a line on a 2015 MacBook Air, and stopped when it has not answered within **5 seconds**. So the worst case is 5 seconds for the one line of a look.

  Ticking the setting again re-arms the path whatever parked it.
- **VoiceOver does not accept AppleScript**: **"Allow VoiceOver to be controlled with AppleScript"** is unticked in VoiceOver Utility's General pane (VO-Fn-F8 opens VoiceOver Utility; VO-F8 where the top row is set to standard function keys, and VO-Fn-8 works too). VoiceOver then takes every line and drops it, and nothing is refused — so the application finds out for itself, and sends every line to the platform's own voice while it is so. Seen on 2026-10-01: with the box unticked and everything else granted, the log said `speech is going to VoiceOver` and nothing was heard. The application never changes the box: it is the user's security setting, and VoiceOver Utility asks for an administrator's password to change it. Ticking it needs no restart of VoiceOver or of the application: in the same session the box was ticked with both running, and the next lines came through VoiceOver.
  - **When it looks:** at start-up, when **Speak through VoiceOver** is ticked (on the next pass of the loop, about 15 ms later, whether or not anything is said), before the first line to a VoiceOver process it has not looked for yet — VoiceOver started or restarted, which the check before every line sees — and when VoiceOver Utility quits, recognised by its bundle identifier `com.apple.VoiceOverUtility` or its bundle's name `VoiceOver Utility.app`. Each only while VoiceOver is wanted — the setting is ticked, or a module chose `voiceover` — and runs.
  - **How:** first two reads on the main thread that ask VoiceOver nothing: whether `/private/var/db/Accessibility/.VoiceOverAppleScriptEnabled` exists — VoiceOver Utility writes it when the box is ticked and removes it when it is unticked — and the preference `SCREnableAppleScript` in `com.apple.VoiceOver4/default`, which counts only before macOS 15: from 15 on VoiceOver keeps its preferences where they are not read. A `stat` and one preference read; the log gives their time in microseconds. The file decides: not there means unticked; there means ticked, except before macOS 15 with the preference off (unticked: VoiceOver needs both there) or not set (left to VoiceOver). When the file cannot be looked at, the preference decides where it counts and is set. Then, on the speech thread, **one question to VoiceOver** that waits for its answer: `get text under cursor of vo cursor` through `osascript`, a read that says nothing and moves nothing, and whose answer is not kept. It is asked only while the **Automation** permission is granted — otherwise it would put that question on screen — and only if VoiceOver still runs when it is asked, so it never starts VoiceOver. A question costs one `osascript` launch, about 0.2 s, and is stopped at **5 seconds**; lines handed over meanwhile wait for it.
  - **What VoiceOver's answer counts for:** **-1708** (`errAEEventNotHandled`, "doesn't understand") means unticked, and counts over reads that say ticked. An answer means ticked only where the reads cannot say: the question is a read, which VoiceOver may answer with the box unticked, so an answer never counts over reads that say unticked. Any other reply leaves the decision to the reads. The log says when the two disagree.
  - **What happens:** from the moment the reads say the box is unticked, and once VoiceOver's answer says so, every line goes to the platform's own voice. Lines handed over while the question is asked wait for its answer on the speech thread, and go where it says rather than being dropped. The user hears once, through the platform's own voice and without interrupting it — once per start-up, again each time the setting is ticked, and again if the box is unticked after it was found ticked: *"Automation Platform cannot speak through VoiceOver. Turn on 'Allow VoiceOver to be controlled with AppleScript' in VoiceOver Utility, General; VO-Fn-F8 opens it. Until then, this voice speaks."* Like any line it is cut off by a later line that interrupts — an overlay's next focus announcement — and it is not said again in that episode. It waits while macOS's Automation question is on screen because the setting was just ticked, and is said once a later look finds that answered; it is not said once VoiceOver is no longer wanted. While the box is unticked, the two reads are looked at again on the schedule above — every 3 seconds for five minutes and then every 10 seconds while VoiceOver runs, every 3 seconds for a minute and then every 30 seconds while it does not — and VoiceOver is asked again when they change and no longer say unticked, and while the user is still owed the sentence. When lines go to VoiceOver again because VoiceOver itself answered, VoiceOver says *"Automation Platform now speaks through VoiceOver."* — only after the user had been told it did not, and never through the platform's own voice. Opened on the reads alone — VoiceOver not asked because Automation is refused or not asked yet, or its reply saying neither — nothing is said; with Automation not asked yet, the next line to VoiceOver then puts that question as described above.
  - **When nothing can tell** — the file cannot be looked at, the preference does not count, and VoiceOver's answer says neither — the lines stay where they were: with VoiceOver at start, with the platform's own voice after VoiceOver had said no. VoiceOver is then asked again only on the occasions under *When it looks*, not on every look: each question is a process launch.
  - **What is not caught:** a line handed to VoiceOver before anything found the box unticked is lost without a word. Unticking the box in the middle of a session loses the lines said while VoiceOver Utility is still open; quitting it is when the application looks.

  The log writes the two reads whenever VoiceOver is asked because something happened — the start, the tick, a new VoiceOver, VoiceOver Utility quitting — VoiceOver's raw answer whenever it differs from the last one written, how long the first question took and any later one over 150 ms, VoiceOver Utility's two names when it quits, and each change of the verdict. The startup block's `voiceover applescript` line says `allowed`, `not allowed` or `unknown`, and the two reads it comes from — from those alone, so it reads the same whether or not VoiceOver has answered by then; VoiceOver's answer follows in the `[speech]` lines. The Permissions page says the same in plain words, with VoiceOver's last answer.

Either way the line is said, and unticking the switch turns the path off again for anyone who prefers a second, distinct voice.

Each line goes to VoiceOver as an Apple Event, sent without waiting for VoiceOver's reply: what comes back is macOS's refusal to send it, not VoiceOver's answer to it. If an event is refused for another reason than a question of permission (-1743, -1744) or VoiceOver not running (-600), and the same line then goes through `osascript` — a child process per line — every later line goes that way for the rest of the session, and the log says so. A line `osascript` takes after -1744 means the question was answered while it waited; the next line goes as an Apple Event again. A line refused both ways is VoiceOver's answer, not the transport's, and changes nothing about the transport.

---

## host.speech.engines() {#host-speech-engines}

**Signature:** `host.speech.engines()` → `{ { id: string, name: string, screenReader: boolean, available: boolean } }`

Everything that could speak on this machine, and whether it can right now.

`id` is the only field to compare — lower case, no punctuation, stable across a screen reader renaming itself between versions. `name` is what the thing calls itself and is meant to be **said**, not parsed. `screenReader` distinguishes the user's own reader — their voice, their rate, their reading order, their braille display — from a plain speech engine. `available` means it could take a line this second, which for a screen reader means it is running.

```luau
for _, e in host.speech.engines() do
  if e.available and e.screenReader then
    host.log.info("could speak through " .. e.name)
  end
end
```

The answer is a snapshot from a moment ago and a fresh look is started behind it, so the call costs microseconds rather than the tens of milliseconds a look takes — every callback, captured key and hotkey waits for the event loop, and a look asked for while a speech engine is opening waits until it has opened. For "which screen readers are running" a moment-old answer is the right kind: it changes when somebody starts or quits one, not between two lines of Luau.

**It can be empty just after start-up, and that is not the same as "nothing can speak here."** The first snapshot is taken behind the scenes, so that starting the application does not wait for it, and a module that asks immediately may be told there is nothing (on a Mac, nothing but `voiceover`). On Windows it follows the first opening of the plain voice, whether or not that succeeds. Measured: on one macOS machine the list arrived after 282 ms, while on Windows it takes as long as that opening, 4 to 5 seconds on one computer. A module that picks a voice should keep looking rather than ask once and believe the answer; `tools/speech-probe` is written that way and says how long it waited.

### Returns {#host-speech-engines-returns}

A new list at every call, one table per engine, `{ id, name, screenReader, available }`, in the order the platform sections give. Never `nil`.

- Just after start-up the list may not be read yet (above). On Windows it is then `{}`. On a Mac it then holds `voiceover` alone, until the installed voices are read.
- On the build for other systems, always `{}`.

### Errors {#host-speech-engines-errors}

None. It never answers an error value. It never raises.

### Windows {#host-speech-engines-windows}

Nine entries once the list has filled, always the same nine, because they are what the application was compiled to reach: `nvda`, `jaws`, `zoomtext`, `zdsr`, `pctalker`, `boypcreader`, `sensereader` — and `sapi` and `onecore`, which are Windows itself and therefore always available: that says the engine is there, not that the computer has an audio output to hear it on. Before it has filled there are none; see above.

A look asks every screen reader whether it runs, on a thread of its own, one look at a time. One that hangs can keep a look from ending; the list then stays as it was until that call comes back, and nothing else waits for it.

### macOS {#host-speech-engines-macos}

`voiceover` first, then every installed system voice by its AVFoundation identifier —
`com.apple.voice.compact.en-GB.Daniel` and its like. Those identifiers are stable across
sessions, which is what a module storing a choice needs.

`voiceover` is the odd one and the only one with `screenReader` true: it is not a voice but a
**transport**, handing the line to the user's own reader, at their rate, in their reading
order, and to their braille display — none of which a voice can do. It reports `available`
only while VoiceOver is running. `available` does not say whether VoiceOver accepts
AppleScript; while it does not, the lines of a module that chose `voiceover` go to the
platform's own voice, as [above](#host-speech-output) describes.

**Every voice in this list is usable, Personal ones included.** macOS only shows a Personal
Voice at all once it has been authorised, so its presence *is* its availability — an entry
here marked unavailable would describe a state that cannot occur. Getting one into the list
is what the "Offer my Personal Voice to modules" switch does.

---

## host.speech.use(id) {#host-speech-use}

**Signature:** `host.speech.use(id: string?)` → `true`, or `false, Error`

Chooses what speaks for **this module**. `nil` returns it to the ordinary path, and always answers `true`. Windows and macOS only: on the build for other systems, `host.speech.use` and [`host.speech.engine`](#host-speech-engine) are `nil`.

```luau
-- A module that wants its own voice, so its announcements are not mistaken for the reader's
local ok, err = host.speech.use("sapi")
if not ok and err.code ~= host.errors.NOT_READY then -- not_ready: ask again in a moment
  host.log.info("staying with the usual voice: " .. err)
end
```

It refuses rather than accepting and quietly speaking somewhere else, because a call that reports success and does something different is a promise not kept.

**The choice belongs to the module VM**, which is the unit this API can honestly promise. `host.speech` falls through to the VM owner rather than to the module that defined the code, so a `use` written inside a shared framework belongs to whichever module inherited it — and that is the module somebody installed and enabled, which makes it the right owner of the decision.

Two things worth knowing before reaching for it. The first line after a choice may wait for the engine to open; how long is under Windows and macOS below. And `interrupt` only ever applied to the engine being addressed — two engines are two queues, so a module speaking through its own voice will not cut off what the overlay is saying through the user's. That is the same everyday situation as another application talking over a screen reader, not a new one.

A chosen engine that cannot take a line falls through to the ordinary path rather than to silence, and the choice stands: it is used again once it can.

### Returns {#host-speech-use-returns}

- `true` — the choice is made: this module's next line goes to that engine. `host.speech.use(nil)` always answers `true`, and the module is back on the ordinary path.
- `false, err` — the engine is not there, and the choice is left as it was. `err.code` is one of the codes under Errors.

### Errors {#host-speech-use-errors}

None of these is raised. Each comes as the second value.

| code | arrives | when | message | platform |
|---|---|---|---|---|
| `not_found` | return | No engine of this build, nor any voice in the list, has that id. | `no speech engine '…' in this build` | both |
| `not_ready` | return | The list has not been read since the application started (see [`engines`](#host-speech-engines)), and the id is one it may hold: on Windows one of the nine this build reaches, on a Mac any id but `voiceover`. Ask again in a moment. | `the speech engines are not known yet` | both |
| `unavailable` | return | The engine is listed and cannot take a line now: a screen reader that is not running, or `voiceover` while VoiceOver is not running. The message names it as `engines` does, such as `'NVDA' is not running`. | `'…' is not running` | both |

**Raises** for a mistake in the call: an `id` that is neither a string, a number nor `nil`. A number is taken as its digits.

### Windows {#host-speech-use-windows}

Any id from `host.speech.engines()` that reports `available`. Before the list has filled, an id of the nine this build reaches is `not_ready` and any other is `not_found`.

The first module to choose an engine has it opened, on a thread of its own, so nothing else waits with it; a second module that chooses the same one shares it. That takes about as long as the plain voice's openings: 0.13 s for `sapi` and `onecore` once a voice has been open since the application started, which is the usual case because the plain voice is opened at start, and 4 to 5 seconds otherwise, on the computer it was measured on; a screen reader takes some milliseconds. Lines handed over meanwhile wait, and follow the same rule as the plain voice's: of several, the last one that interrupts and all that came after it.

- **An engine that will not open** gives the newest line back, with the lines that followed it within a second without interrupting, and the ordinary path says them, without interrupting and in the [order](#host-speech-output-windows) they were handed over. Until it opens, every line of the module goes the ordinary way at once. It is tried again every 3 seconds for a minute and every 30 seconds after that.
- **An engine that refuses a line** hands that line to the ordinary path in the same way, and is closed and opened afresh on the same schedule, the first time 3 seconds later.
- **A screen reader that hangs is not noticed here.** The 300 ms after which [`output`](#host-speech-output-windows) turns to the plain voice are watched on the ordinary path only: lines for a chosen screen reader that stopped answering wait until it answers. A module that only wants the user's screen reader needs no choice; the ordinary path is that.
- **It stays open** until the application ends, also after `host.speech.use(nil)`, and keeps an audio output running for that time, which can keep the computer from going to sleep.

### macOS {#host-speech-use-macos}

Any id from `host.speech.engines()` that reports `available`, including `voiceover`; `voiceover` while VoiceOver is not running is `unavailable`. Before the installed voices are read, the list holds `voiceover` alone, and any other id is `not_ready`.

There is no per-voice worker here, unlike Windows: a voice is a property of each utterance
rather than of the synthesiser, so choosing one costs nothing and the first line after a
choice is not slower than any other.

**A Personal Voice appears here only once it is allowed.** macOS does not let an application
see that such a voice exists until the user has permitted that application to use it, so
this list cannot offer one as a choice-that-asks: its presence is already the permission. The
asking happens on the **"Offer my Personal Voice to modules"** switch in the Application
settings, which is a deliberate act by the person at the keyboard rather than something a
module can trigger. Needs macOS 14 or later; on anything older the API does not exist and
nothing here pretends otherwise.

---

## host.speech.engine() {#host-speech-engine}

**Signature:** `host.speech.engine()` → `string?`

The id this module chose, or `nil` when it is on the ordinary path.

```luau
local mine = host.speech.engine()
host.log.info(mine and ("speaking through " .. mine) or "speaking the usual way")
```

It answers what was **chosen**, not what is currently speaking: a choice that cannot be honoured falls through silently to the ordinary path, and this call still reports the choice. What is actually speaking is a question for the log, which names the voice as it opens.

### Returns {#host-speech-engine-returns}

- A string — the id this module chose with [`use`](#host-speech-use), as [`engines`](#host-speech-engines) lists it.
- `nil` — it chose none, or chose `nil` since.

### Errors {#host-speech-engine-errors}

None. It never answers an error value. It never raises.

