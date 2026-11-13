-- One way for every click of the oscillator strip's and the macros' actions (the plan's slice 5),
-- whichever asks for it — a trip of the page's (actions.luau, O:inPlugin) or a control of the ring
-- (main.luau) — so that both click where the tables put a point and say only what was read after:
--
--   1. BEFORE. One picture of the part the action acts on (read/open.luau, Open.PARTS), waited for
--      where the action runs — a trip's act, a control's press: handlers, where reads wait — and
--      read with pixels only (Open.part), with its text where the click needs a count or a name.
--   2. DECIDE. The action's own `decide` places the click from that read, or refuses it, and a
--      refusal clicks nothing: no count read, an index past the count, the eighth oscillator, an
--      oscillator's knob while Drums is selected. A refusal at a limit keeps the tool's focus
--      there (the eighth tab, the fourth macro tab, the only one).
--   3. CHECK. Still where the action began: `trip:inFront()` in a trip (false has ended it), the
--      overlay's own O:stillHere in the ring.
--   4. CLICK. Left or right (main.luau's clickAt, placed and checked as the ring's own clicks), a
--      double-click (doubleAt, O.doubleClick: since overlay runtime 0.15 the host's one gesture,
--      host.input.click's `clicks = 2` — on a Mac the second press marked as click 2 — with its
--      button, and its callback once both clicks are out or the second was not sent), or an item of
--      the right click's menu, chosen once a menu test sees the popup (O:chooseMenuItem; popups.luau
--      places the item) — but DRUM SQ's PATTERN MENU, SEQUENCE MENU and SPEED, whose item is clicked
--      at its point a fixed time after the opener's click is made, with no menu test (`likeOriginal`,
--      below).
--   5. CHANGE. A change wait from the picture of step 1 — after the double-click's second click,
--      after the menu took its item — on the part's rectangle or the watched boxes in it, at most
--      Act.CHANGE_WITHIN (host.screen.snapshot's `change`); then the part read again off the picture
--      it answered with. A read that shows nothing of what the action changes changed, on a picture
--      that changed — the pointer's hover drawn over a button first — looks on from that picture,
--      within the same bound: readings, not a sleep. At the bound "unchanged" is said, and what was
--      read is what the page shows.
--   6. DONE. `done(result)` once, with what was read; nil where the user moved on, and nothing is
--      said then. Every snapshot is released on every path.
--
-- A menu whose item changes nothing Avenger shows — a macro knob's reset mode, an OSC tab's Copy —
-- has no change wait: the menu taking the click is all there is to read (`menu.read = false`).
-- One whose item counts as chosen at its click (`retries = 0`, a macro button's tick) has its
-- change waited for from the picture before the right click all the same: Avenger acts on the
-- click after it has gone out, and a picture taken at once would show the buttons from before.
-- An item that opens a submenu (`menu.submenu`, a drum slot's Copy Sample to) is chosen in it by the
-- runtime (O:chooseMenuItem's `submenu`); one that opens a file dialog (`menu.dialog`, Save Drumkit
-- as) waits for the dialog, which is the user's (trip:afterDialog), in the place of the change wait,
-- and with `dialog = "read"` (DRUM SQ's sequence menu) reads the part once more after it. A menu
-- opened with the LEFT button (`menu.button`: the sample editor's Grid, Play Mode, an EQ band's
-- type, Loop-Stretch; DRUM SQ's SPEED, chosen as below) is a field with its popup attached, as the
-- zoom field's is: a failed choice that leaves it open is closed by clicking that field again, a
-- right click's with Escape (main.luau, closeLeftOpen). A menu chosen LIKE THE ORIGINAL
-- (`menu.likeOriginal`, the ms the project waits: DRUM SQ's three menus, the maintainer's decision
-- of 2026-11-13) goes through main.luau's pickAtPoint, the way MENU's Load and Save as go — the
-- documented exception to the rule against timers: no menu test, no change wait, nothing closed or
-- tried again; it says its item as clicked, and one with a file dialog waits for it as above.
-- `fields` names what the part reads as text besides, where it is shown (read/open.luau): a menu's
-- field of the sample editor's, the envelope's name.
-- Nothing is ever flipped from memory: the tool turned a macro button's state over when its read
-- was unsure; here an unsure read is "cannot be read now". And where nothing reads what the action
-- changes — a drum knob's reset — `same` is left out, and the change wait's own verdict on the
-- watched boxes is the answer: "changed" or, at its bound, "unchanged", with no looking on.

local O = host.require("com.platform.overlay")
local H = host.include("src/header.luau")
local P = host.include("src/read/picture.luau")
local Open = host.include("src/read/open.luau")
local Pp = host.include("src/popups.luau")
local Strip = host.include("src/read/strip.luau")

local Act = {}

-- What a click refused on a covered strip says (read/strip.luau, A COVERED STRIP).
Act.COVERED = Strip.COVERED .. "; nothing was clicked"

local R = nil -- main.luau's ring helpers (Act.start)
local Header = nil -- the header overlay, the one with menu tests (Act.start)

-- How long a change is looked for after the click, at most — the longest one change wait may wait
-- (docs/api/screen.md) and the project's measure of Avenger's redraw, about 150 ms and up to 500,
-- with room for a Mac's capture. A bound on looking: a change that comes is answered when it comes.
Act.CHANGE_WITHIN = 2000
-- What counts as changed in a change wait: a channel 16 apart, in 4 pixels — the host's defaults.
local TOLERANCE, MIN_PIXELS = 16, 4

-- The keys that never reach VPS Avenger while the user works in it through a hand-over — a knob
-- held (src/amount.luau: the page's trip:handOver{ kind = "keys" } and the ring's O:holdKeys), a
-- field renamed and the browsers (src/handover.luau) — swallowed with the runtime's `swallow`
-- (overlay runtime 0.16): Avenger on Windows switches its oscillators on Tab, and a Tab pressed then
-- changed the oscillator by accident (the maintainer's decision of 2026-10-25). They do nothing, and
-- each hand-over says once, at the first of them, how it ends.
Act.SWALLOWED = { "Tab", "Shift+Tab" }

-- A hand-over's `swallow`, its sentence `say`.
function Act.swallow(say)
  return { keys = Act.SWALLOWED, say = say }
end

-- Why a choice in Avenger's menu was not made, by the code of O:chooseMenuItem's error value
-- (docs/api/overlay.md), in the page's words; another code says its message.
local NOT_CHOSEN = {
  no_menu = "no menu was seen; nothing was chosen",
  closed = "the menu closed before anything was chosen",
  unplaced = "the menu cannot be placed now; nothing was chosen",
  covered = "something else is covering the menu, or it is gone; nothing was chosen",
  outside = "the menu could not be clicked; nothing was chosen",
  refused = "the menu did not take the choice",
  no_submenu = "its submenu did not open; nothing was chosen in it",
  unfit_submenu = "no submenu it can be chosen in was seen; nothing was chosen in it",
  not_ready = "its submenu cannot be followed now; nothing was chosen",
  not_in_front = "VPS Avenger is not in front; nothing was chosen",
  moved_on = "something else came first; nothing was chosen",
  gone = "VPS Avenger's window is gone; nothing was chosen",
  busy = "the last choice is still being made",
}

function Act.notChosen(err)
  return NOT_CHOSEN[err.code] or ("nothing was chosen (" .. tostring(err) .. ")")
end

-- Where no menu can be seen: a trip's overlay is the warning box while the box holds the slot (an
-- Initialize waiting for it), and the box has no menu tests, so O:chooseMenuItem and
-- trip:afterMenu raise there — a mistake in the call, by the runtime's rule. Nothing is chosen on
-- it, and the page is told so. Only the header has the menu tests (main.luau, its binding).
Act.NO_MENU_HERE = "the menu cannot be seen here; nothing was chosen"

function Act.menuHere(o)
  return o == Header
end

-- ── A reset's answer ─────────────────────────────────────────────────────────
-- What a knob's reset says — the oscillator's controls and the macro knobs (src/actions/osc.luau,
-- src/actions/macros.luau) — from the knob read before the double-click and after it, against the
-- control's default, the tool's (tables/osc.luau's DEFAULTS, tables/macros.luau's AMOUNT_DEFAULT).
-- In the third Mac test no reset took from a value off the default, and "unchanged" alone did not
-- say whether one had been needed (the avenger_control developer's report of 2026-10-25, its §7):
--   after not read                     "<Name> cannot be read now; whether it was reset is not
--                                      confirmed"
--   before and after at the default    "<words>, already at its default" — nothing to reset
--   after at the default               "<words>, reset"
--   after off it, and not as before    "<words>, not its default <default>; the reset is not
--                                      confirmed" — before not read included
--   after off it, as before            "<words>, unchanged; the reset failed"
-- "At the default" is the reading equal to it. The reader rounds (read/knob.luau): Volume and a
-- macro's amount to 10 %, Pan and Random Pitch to 25, Transpose to 12 semitones, Fine Tune to 25
-- cents — so a knob within half a step of its default reads it (a Transpose of +5 reads 0, and is
-- said already at its default), and the double-click is sent whatever was read before. Nothing is
-- taken for the default from the click: what is said is what was read after it. One log line a
-- reset, with the three values.
-- `label` the action's, `name` the control's ("Volume", a macro knob's name), `value(v)` a reading
-- in words without the name ("160 percent"), `before` and `after` the readings (nil: not read),
-- `default`, `focus` the page's element for an answer that is no error. The answer (Act.run's).
function Act.resetAnswer(label, name, value, before, after, default, focus)
  local function words(v) return name .. " " .. value(v) end
  local verdict, result
  if after == nil then
    verdict = "not read"
    result = { error = name .. " cannot be read now; whether it was reset is not confirmed" }
  elseif after == default and before == default then
    verdict = "already at its default"
    local w = words(after) .. ", already at its default"
    result = { note = w, said = w, focus = focus }
  elseif after == default then
    verdict = "reset"
    result = { said = words(after) .. ", reset", focus = focus }
  elseif before ~= nil and after == before then
    verdict = "failed: unchanged"
    result = { error = words(after) .. ", unchanged; the reset failed" }
  else
    verdict = "changed, not to its default"
    result = { error = words(after) .. ", not its default " .. value(default) .. "; the reset is not confirmed" }
  end
  host.log.info(("[avenger] [act] '%s': before %s, after %s, its default %s (the tool's) — %s"):format(label,
    before ~= nil and value(before) or "not read", after ~= nil and value(after) or "not read", value(default), verdict))
  return result
end

local function corners(r)
  return string.format("(%d,%d)-(%d,%d)", r[1], r[2], r[3], r[4])
end

-- The watched boxes of an action, table rectangles, as screen rectangles cut to the picture's
-- `region`; nil — the whole region — when it names none, or none lies in the region.
local function watched(pl, rects, region)
  if not rects then return nil end
  local out = {}
  for _, t in ipairs(rects) do
    local r = pl:rect(t)
    if r then
      r = { math.max(r[1], region[1]), math.max(r[2], region[2]), math.min(r[3], region[3]), math.min(r[4], region[4]) }
      if (r[3] - r[1]) * (r[4] - r[2]) >= MIN_PIXELS then out[#out + 1] = r end
    end
  end
  return #out > 0 and out or nil
end

-- Action `spec` on overlay `o`, in a handler where reads wait; `trip` when a trip of the page's
-- runs it. `spec`:
--   label     the action's words, in the log and as the menu's label
--   part      Open.PARTS' name, read before the click and after it
--   text, textAfter   the part's text read before the click, after it
--   fields    the fields read as text before and after the click, where they are shown (Open.part)
--   expected  the expansion known open, for the `browser` part's reads (read/browser.luau, Br.part)
--   decide(vb) -> click | nil, why, focus?   from the read before; nil refuses with `why`, and
--             `focus` the page's element the refusal leaves the focus on. A click is
--             { at = {x, y}, button = "right"?, double = true?, menu = { item = {x, y},
--             button = "left"?, retries = n?, read = false?, submenu = { x, below, row, first }?,
--             dialog = true | "read"?, likeOriginal = ms?, opener = words? }? }, points at 50 % from
--             Avenger's corner — a menu's `button`: its opener's, the right one unless it says
--             "left"; `read = false`: nothing to read after it; `submenu`: the item opens a submenu,
--             its item chosen there, at x from Avenger's corner and `below` from the submenu's own
--             top (popups.luau, Pp.submenuRow); `dialog`: the item opens a file dialog, waited for in
--             a trip, nothing read after it — with "read", the part read once more when Avenger is
--             in front again; `likeOriginal`: the item clicked that many ms after the opener's click
--             is made, with no menu test (above), `opener` the opener's words in the log
--   macroCount   the macro tabs counted before, where the part's text is not read (the tab shown)
--   readCount    the macro tabs' captions read for the count before and after the click, the
--             preset database's count only where they read none — what Add and Delete macro tab
--             change (read/open.luau, Open.part)
--   screenNames  the OSC tabs' names read off the screen before and after the click, never the
--             preset database's — what an OSC tab's menu edits (read/open.luau, THE DATABASE FIRST)
--   pictured(snap, pl)   once the click is decided, before it: what the action keeps of the picture
--             the read before was made of — its profiles, waited for, for a comparison after the
--             click (src/actions/browser.luau, Close's view list); never the picture itself, which
--             Act.run lets go of as always
--   watch(vb, click) -> { rect }?   the boxes the change is looked for in (default: the part)
--   same(vb, va) -> boolean?   nothing this action changes changed; nil — or no `same` — where
--             nothing read says it: the change wait's verdict decides
--   holds(va) -> boolean?   a read after the click is an answer at all: false for one whose
--             selection the level meter lifted (the Drums tab no longer read selected after a
--             drumkit's step) or that decided no tab (a choice of tab); one that does not hold is
--             looked on from, as an unchanged one is, and at the bound the action ends with that
--             said — `unheld`'s words, else that VPS Avenger was still redrawing — and what was read
--             before it kept
--   unheld    what the action says where no read after it held by the bound (holds)
--   sentAnyway   a click said as sent (a drumkit's or a slot's Back and Next): where no read after it
--             held by the bound, `answer` is asked with how "unheld" and no read after
--   leaves    keys the read after the click is posted without — what this action does not change
--             and a read of it may not decide (a Mute's or a Solo's selected tab: avw2-verified, A8)
--   answer(vb, va, how) -> result   how: "changed", "unchanged" (at the bound), "chosen" (a menu
--             that changes nothing shown, or a file dialog seen), "no dialog" (none within the
--             runtime's bound), "clicked" (a `likeOriginal` item, nothing read after it), "unread"
--             (no picture after the click) or "unheld" (`sentAnyway`)
-- A read before the click whose strip is COVERED — a menu of Avenger's over it (read/strip.luau, A
-- COVERED STRIP) — clicks nothing, for every part that reads the strip: the popup would take the
-- click (mt-verified, finding 4A).
-- `done(result)`: { part = { keys, values }?, error = a reason?, sentence = a whole sentence (a
-- click refused, as the ring's clicks say it)?, note = a reason?, focus = an id of the page's?, said =
-- the ring's words? } — `part` is filled in with the last read when the answer has none — or nil:
-- the user moved on.
function Act.run(o, spec, done, trip)
  local label = spec.label
  -- What this action does not change is not posted from its reads (`leaves`), whichever read the
  -- answer carries — the one after the click, or the one before a refusal.
  if spec.leaves then
    local told = done
    done = function(result)
      if result and result.part then
        local keys = {}
        for _, k in ipairs(result.part.keys) do
          if not table.find(spec.leaves, k) then keys[#keys + 1] = k end
        end
        result.part = { keys = keys, values = result.part.values }
      end
      return told(result)
    end
  end
  local function log(fmt, ...)
    host.log.info(("[avenger] [act] '%s': " .. fmt):format(label, ...))
  end
  local origin = o:origin()
  local k = origin and H.factor(origin)
  if not (origin and k) then
    log("nothing clicked — VPS Avenger cannot be placed now (no factor)")
    return done({ error = "VPS Avenger's size cannot be told now" })
  end
  local pl = P.placer(origin, k, (H.zoom(origin)))
  local region = Open.partRegion(pl, spec.part)
  if not region then
    log("nothing clicked — the %s is not on the screen", spec.part)
    return done({ error = Open.offScreen(pl, { spec.part }) or "that part of VPS Avenger is not on the screen" })
  end
  local mark = o:here()
  -- Still where the action began, after a wait; said in the log when not. A trip's check ends the
  -- trip when it fails (its give-up says the rest); the ring hears nothing.
  local function here(what)
    if trip then return trip:inFront() end
    local fine, why = o:stillHere(mark)
    if not fine then log("not going on %s — %s", what, tostring(why)) end
    return fine
  end
  local function movedOn()
    if not trip then done(nil) end
  end
  local okS, snap, whyS = pcall(host.screen.snapshot, { region = region })
  if not (okS and snap) then
    log("nothing clicked — no picture of %s: %s", corners(region), tostring(okS and whyS or snap))
    return done({ error = "VPS Avenger cannot be read now" })
  end
  -- The window the reads' values are kept by, taken once, while the plug-in is in front.
  local readOpts = { pl = pl, text = spec.text, preset = R.lastName(), macroCount = spec.macroCount,
    fields = spec.fields, expected = spec.expected, window = Open.window(), readCount = spec.readCount,
    screenNames = spec.screenNames, menuOpen = Open.menuOpen(o) }
  local okB, vb, keysB = pcall(Open.part, snap, spec.part, readOpts)
  if not okB then
    snap:release()
    log("nothing clicked — the read before failed: %s", tostring(vb))
    return done({ error = "reading VPS Avenger failed" })
  end
  if not here("after the read before the click") then
    snap:release()
    return movedOn()
  end
  local before = { keys = keysB, values = vb }
  if vb.stripCovered then
    snap:release()
    log("nothing clicked — the strip read before the click is covered")
    return done({ part = before, error = Act.COVERED })
  end
  local okD, click, refusal, refusalFocus = pcall(spec.decide, vb)
  if not okD then
    snap:release()
    log("nothing clicked — its decision failed: %s", tostring(click))
    return done({ part = before, error = "something went wrong in this module" })
  end
  if not click then
    snap:release()
    log("nothing clicked — %s", tostring(refusal))
    return done({ part = before, error = refusal, focus = refusalFocus })
  end
  -- What the action keeps of the picture before the click, which may wait: nothing is clicked in a
  -- place the user has left meanwhile.
  if spec.pictured then
    local okP, errP = pcall(spec.pictured, snap, pl)
    if not okP then log("what it keeps of the picture before the click failed: %s", tostring(errP)) end
    if not here("after the picture before the click was profiled") then
      snap:release()
      return movedOn()
    end
  end

  local afterOpts = { pl = pl, text = spec.textAfter, preset = readOpts.preset,
    macroCount = vb.macroCount or spec.macroCount, fields = spec.fields, expected = spec.expected,
    window = readOpts.window, readCount = spec.readCount, screenNames = spec.screenNames }
  local deadline = nil
  local last = nil -- { keys, values } of the latest read after the click

  local function finish(how)
    local va = last and last.values or nil
    local okA, result = pcall(spec.answer, vb, va, how)
    if not okA or type(result) ~= "table" then
      log("its answer failed: %s", tostring(result))
      result = { error = "something went wrong in this module" }
    end
    result.part = result.part or last or before
    log("%s — %s", how, tostring(result.error or result.note or result.said or "done"))
    done(result)
  end

  -- One change wait from picture `from`, then the part read off what it answered.
  local function round(from)
    local left = math.floor(math.min(Act.CHANGE_WITHIN, deadline - host.now()))
    if left < 1 then
      if from ~= snap then from:release() end
      snap:release()
      return finish("unchanged")
    end
    local change = { from = from, watch = watched(pl, spec.watch and spec.watch(vb, click) or nil, region),
      timeout = left, tolerance = TOLERANCE, minPixels = MIN_PIXELS }
    local asked, err = pcall(host.screen.snapshot, { region = region, change = change }, function(s, why, info)
      if from ~= snap then from:release() end
      if not s then
        snap:release()
        log("no picture after the click: %s", tostring(why))
        if not here("after the click") then return movedOn() end
        return finish("unread")
      end
      if not here("after the change wait") then
        s:release()
        snap:release()
        return movedOn()
      end
      afterOpts.menuOpen = Open.menuOpen(o)
      local okR, va, keys = pcall(Open.part, s, spec.part, afterOpts)
      if not okR then
        s:release()
        snap:release()
        log("the read after the click failed: %s", tostring(va))
        return done({ part = before, error = "reading VPS Avenger failed" })
      end
      if not here("after the read after the click") then
        s:release()
        snap:release()
        return movedOn()
      end
      local changed = info and info.changed == true
      -- A read that does not hold is no answer, whatever changed: looked on from within the bound,
      -- and at the bound the read before is what stands.
      if spec.holds then
        local okH, holds = pcall(spec.holds, va)
        if not (okH and holds) then
          if changed and host.now() < deadline then
            log("the picture changed and what it shows does not hold, %d ms after the click — looking on from that "
              .. "picture", Act.CHANGE_WITHIN - (deadline - host.now()))
            return round(s)
          end
          s:release()
          snap:release()
          log("what VPS Avenger showed after the click did not hold by the bound — the read before is kept")
          -- A click said as sent is said so all the same (`sentAnyway`).
          if spec.sentAnyway then return finish("unheld") end
          return done({ part = before, error = spec.unheld or "VPS Avenger was still redrawing; what it shows now was not read" })
        end
      end
      last = { keys = keys, values = va }
      -- Nothing read says whether what the action changes changed: the change wait's verdict.
      local okSame, same = true, nil
      if spec.same then okSame, same = pcall(spec.same, vb, va) end
      if okSame and same == nil then
        s:release()
        snap:release()
        return finish(changed and "changed" or "unchanged")
      end
      same = okSame and same == true
      if same and changed and host.now() < deadline then
        log("the picture changed and what this action changes did not, %d ms after the click — looking on "
          .. "from that picture", Act.CHANGE_WITHIN - (deadline - host.now()))
        return round(s)
      end
      s:release()
      snap:release()
      finish(same and "unchanged" or "changed")
    end)
    if not asked then
      if from ~= snap then from:release() end
      snap:release()
      log("no change wait: %s", tostring(err))
      finish("unread")
    end
  end

  local function watchFromNow()
    deadline = host.now() + Act.CHANGE_WITHIN
    round(snap)
  end

  if click.menu then
    local menu = click.menu
    -- A file dialog after the choice is waited for in a trip (trip:afterDialog): none without one.
    if menu.dialog and not trip then
      snap:release()
      log("nothing clicked — its file dialog is waited for only in a trip of the page's")
      return done({ part = before, error = "that is chosen from the page" })
    end
    if not Act.menuHere(o) then
      snap:release()
      log("nothing chosen — overlay '%s' has no menu tests", tostring(o.label))
      return done({ part = before, error = Act.NO_MENU_HERE })
    end
    local left = menu.button == "left"
    -- The dialog is the user's: the trip goes on once Avenger is in front again, and with "read" the
    -- part is read once more there, for what the dialog did to it. The picture before is let go.
    local function afterDialog()
      return trip:afterDialog(function(_, t2, seen)
        log("%s", seen and "its file dialog came and went" or "no file dialog came within the bound")
        if menu.dialog == "read" then
          local okS, s, whyS2 = pcall(host.screen.snapshot, { region = region })
          if not t2:inFront() then
            if okS and s then s:release() end
            return
          end
          if okS and s then
            local okR, va, keys = pcall(Open.part, s, spec.part, afterOpts)
            s:release()
            if okR then
              last = { keys = keys, values = va }
            else
              log("the read after the dialog failed: %s", tostring(va))
            end
            if not t2:inFront() then return end
          else
            log("no picture after the dialog: %s", tostring(okS and whyS2 or s))
          end
        end
        finish(seen and "chosen" or "no dialog")
      end)
    end
    if menu.likeOriginal then
      -- LIKE THE ORIGINAL (main.luau, pickAtPoint: the maintainer's documented exception to the rule
      -- against timers, widened to DRUM SQ's three menus on 2026-11-13): the opener clicked once, the
      -- item ONCE at its point `likeOriginal` ms after that click is made, no menu test, nothing
      -- closed or tried again. Nothing waits from the picture before: the item is said as clicked
      -- (how "clicked"), or its file dialog is waited for.
      snap:release()
      local clicked, said = R.pickAtPoint(o, label, { at = click.at, name = menu.opener or label,
        button = left and "left" or "right", decided = "2026-11-13" }, menu.item, menu.likeOriginal, true,
        function() return here("at the item") end, function(_, ok, why)
          if not ok then
            if why then return done({ part = before, sentence = why }) end
            return movedOn()
          end
          if menu.dialog then return afterDialog() end
          finish("clicked")
        end)
      if clicked then
        H.popup(origin)
      elseif said then
        done({ part = before, sentence = said })
      else
        done({ part = before, error = NOT_CHOSEN.busy })
      end
      return
    end
    local pick = {}
    local opened = o:chooseMenuItem({
      label = label,
      at = click.at,
      button = left and "left" or "right",
      menuItem = Pp.row(label, menu.item, pick),
      submenu = menu.submenu and { menuItem = Pp.submenuRow(label, menu.submenu) } or nil,
      retries = menu.retries,
      onDone = function(m, chosen, err)
        if not chosen then
          -- A right click's popup is closed with Escape, a left opener's by clicking the opener
          -- again (main.luau).
          if err.code ~= O.errors.BUSY then R.closeLeftOpen(m, pick, err, label, left and click.at or nil) end
          snap:release()
          return done({ part = before, error = Act.notChosen(err) })
        end
        if menu.dialog then
          snap:release()
          return afterDialog()
        end
        if menu.read == false then
          snap:release()
          return finish("chosen")
        end
        watchFromNow()
      end,
    })
    if opened then H.popup(origin) end
    return
  end
  local ok, said
  if click.double then
    -- The change watched for once the second click has gone out; one that was not made ends it.
    ok, said = R.doubleAt(o, label, click.at, click.button, true, function(okD, saidD)
      if okD then return watchFromNow() end
      snap:release()
      if not here("after the double-click") then return movedOn() end
      done({ part = before, sentence = saidD })
    end)
  else
    ok, said = R.clickAt(o, label, click.at, click.button, true)
  end
  if not ok then
    snap:release()
    return done({ part = before, sentence = said })
  end
  if not click.double then watchFromNow() end
end

-- Part `part` read before an action of a trip's own that is no click of Act.run's — a rename's
-- double-click (src/handover.luau), a knob's press (src/amount.luau) — as Act.run reads one: its
-- picture waited for, its pixels (and with `text` its words, with `fields` those fields where they
-- are shown) asked of it, the picture let go. The values and their keys, or nil, nil and the page's
-- error; `log(fmt, …)` the caller's log.
function Act.partBefore(pl, part, text, log, fields)
  local region = Open.partRegion(pl, part)
  if not region then return nil, nil, Open.offScreen(pl, { part }) or "that part of VPS Avenger is not on the screen" end
  local okS, snap, why = pcall(host.screen.snapshot, { region = region })
  if not (okS and snap) then
    log("'%s': nothing clicked — no picture of it: %s", part, tostring(okS and why or snap))
    return nil, nil, "VPS Avenger cannot be read now"
  end
  local okR, v, keys = pcall(Open.part, snap, part, { pl = pl, text = text, preset = R.lastName(), fields = fields })
  snap:release()
  if not okR then
    log("'%s': nothing clicked — the read before failed: %s", part, tostring(v))
    return nil, nil, "reading VPS Avenger failed"
  end
  if v.stripCovered then
    log("'%s': nothing clicked — the strip read before the click is covered", part)
    return nil, nil, Act.COVERED
  end
  return v, keys
end

-- What main.luau hands over: its clicks, its reads of the name and its tidying up after a popup.
function Act.start(ring, header)
  R, Header = ring, header
end

return Act
