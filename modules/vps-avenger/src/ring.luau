-- The ring's oscillator strip and macros (the plan's slice 5, §2.5): controls after Zoom, each
-- saying the latest read of its part of Avenger in this stay, and acting through the same specs as
-- the page's trips (src/actions/osc.luau, src/actions/macros.luau, src/act.luau):
--
--   Oscillator            a stepper over OSC 1 to n, Drums and Trig: the tab read as selected, an
--                         OSC tab by its name as the page names it — since 0.16 the preset
--                         database's FIRST where it has the preset and this session edited none of
--                         its tabs, as the page key's read checked it (marked where the two
--                         disagreed), which reverses 0.14's order, the screen's name first (the
--                         maintainer's decision of 2026-10-31: read/open.luau, THE DATABASE FIRST);
--                         elsewhere as the page last read it under the same preset's name and
--                         count; else Avenger's "OSC 1" (src/actions/osc.luau, Osc.oscName;
--                         read/open.luau, wordsFor; the avenger_control developer's report of
--                         2026-10-26). These cost no read: the strip's read places the preset
--                         anyway
--   Mute, Solo            the selected tab's, by the same name, on or off as read — a Mute under
--                         another tab's Solo said as silenced by it (read/strip.luau,
--                         Strip.silencedBy); Return clicks it
--   Add oscillator        Return adds one, none at eight
--   the Drums tab's group (the plan's slice 8), shown once the strip read in this stay reads the
--   Drums tab selected, and kept — "selection not read now" — while a later read of it decides no
--   tab, until one DECIDES another (the developer's Mac test of 2026-10-31: an undecided read before
--   Slot mute hid the whole group; the maintainer's decision of that day, B4's variant that claims
--   nothing), through the specs of src/actions/drums.luau:
--     Drum pattern        on or off as read; Return clicks it
--     Drum mode           a stepper over DRUMKIT and SEQUENCE: the mode read
--     Drum lock           locked or unlocked as read; Return clicks LOCK
--     Back, Next          the drumkit's Back and Next, the developer's panel's words and place
--                         (its pages.py), saying what they step by the mode and the lock read —
--                         "drumkit", "sequence" in SEQUENCE mode without the lock, "drumkit and its
--                         sequence" with it; Return sends ONE click, said as sent ("Next drumkit
--                         sent"), as the page's (src/actions/drums.luau, kitStep) — no text read
--                         (the developer's Mac test of 2026-11-11: 23 s looked for between Drum lock
--                         and Drum slot)
--     Drum slot           a stepper over the twelve slots: the slot read as selected, by its
--                         role in the kit — the twelve fixed names Avenger draws abbreviated, never
--                         read (read/drums.luau, THE NAMES)
--     Slot mute, Slot solo   the selected slot's, on or off as read; Return clicks it
--     Central tab         a stepper over EDITOR, ARP, DRUM SQ and STEP SQ: the central tab read
--     and in it DRUM SQ's group (the plan's slice 8, its other half), shown only once a read in this
--     stay reads DRUM SQ as the central tab, through the specs of src/actions/drumsq.luau — not
--     LENGTH or SPEED, which have no value read:
--       Pattern chain, Auto follow   on or off as read; Return clicks it
--       Pattern           a stepper over A and the patterns read on: the pattern read as selected
--       Pattern B, Pattern C, Pattern D   on or off as read; Return turns it on or off
--   Level, Pan, Transpose, Fine tune, Random pitch   the selected oscillator's knobs as read — not
--                         while the tab the ring's reads show is Drums or Trig, which have no
--                         oscillator knobs: the developer's panel offers them on an OSC tab only, as
--                         the page does (his Mac test of 2026-11-11: ten stops that could not act),
--                         by the rule the Drums group is kept by, the other way round (shownTab); Return
--                         turns the knob as the tool's knob button does and as the page's knobs are
--                         turned (src/amount.luau, Am.hold): the knob pressed and held (the right
--                         button for Pan and Random Pitch), the tool's sentence ("Please press Page Up
--                         or Down to set the volume of OSC 1. To Confirm, press Return."), Page Up and
--                         Page Down one move each, held for the ring with the overlay's O:holdKeys
--                         (overlay runtime 0.13), Return letting go and the knob read and said,
--                         Escape letting go. Each followed by its own reset — Reset level, Reset pan,
--                         Reset transpose, Reset fine tune, Reset random pitch — as the tool's panel
--                         has them, separate buttons: a double-click on the knob (the right button for
--                         Pan and Random Pitch), then the knob read
--   Macro tab             a stepper over the macro tabs: the tab read as shown, of how many — the
--                         preset database's count where it has the preset (read/macros.luau)
--   Add macro tab, Delete last macro tab
--   Macro 1 to 3          a knob's name and amount as read — the name the preset database's where it
--                         has the preset, no field read for it (read/open.luau, THE DATABASE
--                         FIRST); Return turns it as the oscillator's knobs
--                         are turned (above; the tool's sentence for a macro: "… set the amount of
--                         the Cutoff Slider …"); each followed by Reset macro 1 to 3, the tool's
--                         separate reset: a double-click, then the amount read
--   Macro button 1, 2     a button's name, on or off as read; Return clicks it
--
-- A part is read when one of its controls is first announced or pressed in a stay — the overlay's
-- onActivate may not wait for a read (docs/api/overlay.md, "Where a hook runs") — and again after
-- each of the ring's own actions on it, whose read after the click is what the control says next.
-- A read of the strip that DECIDED no tab — the strip covered by a menu of Avenger's, or no tab
-- standing out (read/strip.luau) — is announced as it was read, and read again at the next PRESS:
-- only a decided read marks the part read (mt-verified, findings 4A and 4C; until 0.16 one covered
-- read answered four presses with "cannot be counted now" and no new picture).
-- Forgotten when the overlay leaves the front, where the preset may have changed with nothing read
-- since (main.luau's `unseen`, ◀ and ▶), and at every trip of the page's, which acts on Avenger
-- while the ring is away — but a trip that loads nothing keeps the tab the last decided read
-- showed, and with it the ring's shape, claiming no value of it (the maintainer's decision of
-- 2026-11-13, B4: the developer's Mac test of 2026-11-11 lost the Drums group, and his place in it,
-- at every page trip); a trip that may load a preset forgets it too, as ◀ and ▶ do (actions.luau,
-- `forget`). One action at a time: a press while one is out sends nothing and says so
-- once, "<control>: still working on the last press", without cutting into speech — the second Mac
-- test's three Oscillator presses dropped in silence; the one out says what it read. Everything the
-- ring says is in the log too ("[avenger] [ring] said: …"), its refusals among it. A knob turned
-- is one action from its press to the read after Return: Tab and Shift+Tab do nothing while the
-- knob is held — swallowed, as in every hand-over of the module's (Act.SWALLOWED), the first saying
-- "Return confirms, Escape cancels." once — and move on again from Return or Escape on, while the
-- read is out; the press of another control that would click Avenger — the ring's, and the
-- header's ◀, ▶, MENU's items, Zoom, Undo and the redo list (Ring.stillWorking) — says it is still
-- working on the last one; the name and Preset info, which only read, are read.
--
-- The tabs' menus, the macro knobs' reset modes and the macro buttons' menus are the page's only
-- (the plan's question Q5-2): a stepper over their items would have no value read to say. So are a
-- drum slot's menu for the same reason; a slot's knobs, Browse and Edit Sample, a trip's hand-overs
-- and the sample editor's. So are DRUM SQ's pattern and sequence menus and SPEED, whose items are
-- chosen with nothing read (src/actions/drumsq.luau), LENGTH, whose value is drawn nowhere, and its
-- knobs; and the whole sample editor, whose controls lie on four tabs, its menus, fields and browser
-- among them, where a stepper over its tabs would say a tab and offer nothing on it. The drumkit's
-- Back and Next were left out until 0.18, "with nothing short to say after a step"; since 0.16 they
-- say "Next drumkit sent", and they are in the Drums group.
--
-- The DRUM SQ watcher (src/watch.luau) reads this stay's values (Ring.values), waits while an action
-- of the ring's is out (Ring.busy), and writes what it read into them (Ring.seen).

local H = host.include("src/header.luau")
local P = host.include("src/read/picture.luau")
local Open = host.include("src/read/open.luau")
local Act = host.include("src/act.luau")
local Osc = host.include("src/actions/osc.luau")
local Macros = host.include("src/actions/macros.luau")
local Drums = host.include("src/actions/drums.luau")
local Sq = host.include("src/actions/drumsq.luau")
local D = host.include("src/tables/drums.luau")
local C = host.include("src/tables/centre.luau")
local Strip = host.include("src/read/strip.luau")
local Am = host.include("src/amount.luau")
local S = host.include("src/state.luau")

local Ring = {}

local R = nil -- main.luau's ring helpers (Ring.build)

-- What was read in this stay: the values, and which parts — `parts` those read with a decided
-- selection where they read the strip, `seen` those read at all. `gen` counts the actions, so that
-- an action that ends after the cache was forgotten writes nothing into the new one. `centralAt`:
-- when the central tab was last read into it (host.now). `off`: by part, what a part that lay off
-- the screen at its last try says (read/open.luau, Open.offScreen). `tab`: the tab the last read
-- that decided one read as selected — the Drums group and the oscillator's knobs are kept by it
-- while a later read decides none (shownTab), and it claims nothing of them.
local cache = { values = {}, parts = {}, seen = {}, gen = 0, off = {} }
local pending = nil -- the gen of the action out, or nil

-- Everything read in this stay forgotten. `opts.keepShape`: all but `tab` — a trip of the page's
-- that loads nothing (actions.luau, go) — so that the groups the ring shows stay, and each of their
-- controls reads its part again at its next announcement or press, as after any forget.
function Ring.forget(opts)
  local tab = opts and opts.keepShape and cache.tab or nil
  cache = { values = {}, parts = {}, seen = {}, gen = cache.gen + 1, off = {}, tab = tab }
  pending = nil
end

-- What a control of part `part` says where nothing of it was read: that the part lies off the
-- screen, and how to bring it back, where it does — else `default` ("not read").
local function unread(part, default)
  return cache.off[part] or default or "not read"
end

-- Whether an action of the ring's is out.
function Ring.busy()
  return pending ~= nil
end

-- This stay's values where they hold the central tab, and when it was read; nil otherwise.
function Ring.values()
  if cache.values.central == nil then return nil end
  return cache.values, cache.centralAt
end

local function noteCentral(keys)
  if table.find(keys, "central") then cache.centralAt = host.now() end
end

-- What another read of this module's made of `keys` (the DRUM SQ watcher's), merged as a part's read
-- is, but no part marked read: the controls read their part again when they first need it.
function Ring.seen(keys, values)
  for _, k in ipairs(keys) do cache.values[k] = values[k] end
  noteCentral(keys)
end

local log = function(s) host.log.info("[avenger] [ring] " .. s) end

-- `words` said, and written to the log; `quiet`: without cutting into what is being said.
local function say(words, quiet)
  log("said: " .. words)
  host.speech.output(words, { interrupt = not quiet })
end

-- What part `name`'s read gives, merged: each key it read replaced, as state.luau's S.part does.
-- The part marked read only where it decided its strip's selection (`selectionState` "read") — a
-- part with no strip always, and a read that leaves the selection out (a Mute's: src/act.luau,
-- `leaves`) as it was; marked seen whatever it found.
local function merge(name, keys, values)
  for _, k in ipairs(keys) do cache.values[k] = values[k] end
  noteCentral(keys)
  local judged = Open.PARTS[name] and Open.PARTS[name].strip and table.find(keys, "selectionState") ~= nil
  local decided = not judged or values.selectionState == "read"
  if judged and decided then cache.tab = values.selectedType end
  -- The tab part reads the strip and the knobs too; the knobs, the drums and the central parts the
  -- strip; the central part DRUM SQ as the drumsq part does.
  local also = { name }
  if name == "tab" then also = { name, "strip", "knobs" } end
  if name == "knobs" or name == "drums" then also = { name, "strip" } end
  if name == "central" then also = { name, "strip", "drumsq" } end
  for _, n in ipairs(also) do
    cache.seen[n] = true
    if decided then
      cache.parts[n] = true
    elseif judged and n ~= "drumsq" then
      cache.parts[n] = nil
    end
  end
  if judged and not decided then
    log(string.format("the %s read decided no tab (%s) — read again at the next press", name,
      tostring(values.selectionState)))
  end
end

-- The tab the ring's reads show selected: the strip's read now, else — while a later read decides
-- none, or after a trip that loaded nothing — the last read that decided one (cache.tab); nil
-- before any read in this stay.
local function shownTab()
  local t = cache.values.selectedType
  if t ~= nil then return t end
  return cache.tab
end

-- Whether the Drums group is shown: the tab shown is the Drums tab.
local function drumsShown()
  return shownTab() == "drums"
end

-- Whether the selected oscillator's knobs and their resets are shown: not while the tab shown is
-- Drums or Trig, which have none; offered before anything decided a tab in this stay — their own
-- read decides them, and an undecided read after an OSC tab keeps them, saying "selection not read
-- now". Hidden only on a read that DECIDED a tab, as the Drums group is shown only on one: the two
-- move together, so the ring never offers the Drums group and the knobs at once, a shape Avenger
-- never has, and a covered read does not add ten stops and take them away again.
local function oscKnobsShown()
  local t = shownTab()
  return t ~= "drums" and t ~= "trig"
end

-- What a Drums group's control says instead of its value where the strip does not read the Drums
-- tab selected now: the strip covered, another tab read selected — the one announcement before the
-- group leaves the ring, the read that decided it being that control's own (after a page trip that
-- loaded nothing, B4) — or the selection not read; nil where it reads Drums.
local function drumsUnread(v)
  if v.selectedType == "drums" then return nil end
  if v.stripCovered then return Strip.COVERED end
  if v.selectedType ~= nil then return "the Drums tab is not selected now" end
  return "selection not read now"
end

-- Whether the words for the OSC tabs this stay's read holds (read/open.luau's wordsFor) were taken
-- for the preset's name known now — always, for a part that reads no strip. A read made while no
-- name was known — ▶'s watch out (main.luau, lastName) — is not, once one is: part `name` is read
-- again, once, for the new preset's tabs.
local function placedNow(name)
  if not Open.PARTS[name].strip then return true end
  local now = R.lastName()
  return now == nil or cache.values.oscWordsOf == now
end

-- Part `name` read now, unless it was in this stay with its words taken for the name known now
-- (placedNow) — in the handler that asks, where the picture and its questions wait. A PRESS
-- (`press`: a step, an activation) reads again a strip whose last read decided no tab; an
-- announcement says what that read found. The values, or nil when nothing could be read.
local function ensure(o, name, text, press)
  local have
  if press then have = cache.parts[name] else have = cache.seen[name] end
  if have and (not text or cache.parts[name .. " text"]) and placedNow(name) then
    return cache.values
  end
  if pending then return nil end
  local origin = o:origin()
  local k = origin and H.factor(origin)
  if not (origin and k) then return nil end
  local pl = P.placer(origin, k, (H.zoom(origin)))
  local region = Open.partRegion(pl, name)
  cache.off[name] = not region and Open.offScreen(pl, { name }) or nil
  if not region then return nil end
  local mark = o:here()
  local ok, snap = pcall(host.screen.snapshot, { region = region })
  if not (ok and snap) then
    log("the " .. name .. " could not be pictured: " .. tostring(snap))
    return nil
  end
  local gen = cache.gen
  local okR, v, keys = pcall(Open.part, snap, name, { pl = pl, text = text, preset = R.lastName(),
    macroCount = cache.values.macroCount, menuOpen = Open.menuOpen(o) })
  snap:release()
  if not okR then
    log("the " .. name .. " could not be read: " .. tostring(v))
    return nil
  end
  if gen ~= cache.gen or not o:stillHere(mark) then return nil end
  merge(name, keys, v)
  if text then cache.parts[name .. " text"] = true end
  return cache.values
end

-- Action `spec` from the ring: run, its read merged, and what it read said — unless `quiet` (a
-- stepper, whose own announcement says the value). `label` begins a refusal. Whether done came
-- before Act.run returned with something to say: a refusal, said at once.
local function run(o, label, spec, quiet)
  cache.gen += 1
  local gen = cache.gen
  pending = gen
  local early = true
  local refused = false
  Act.run(o, spec, function(result)
    if pending == gen then pending = nil end
    if not result then return end
    -- What the action did that no read shows (an Add or Delete macro tab that changed the count:
    -- state.luau, S.macrosEdited), noted in the window as a trip of the page's notes it.
    if result.facts then
      local id = Open.window()
      for k, v in pairs(result.facts) do S.note(id, k, v) end
    end
    if gen ~= cache.gen then return end
    if result.part then
      merge(spec.part, result.part.keys, result.part.values)
      if spec.textAfter then cache.parts[spec.part .. " text"] = true end
    end
    local words = result.sentence or (result.error and (label .. ": " .. result.error))
    if early and words then refused = true end
    if quiet and not refused then return end
    words = words or result.said or (result.note and (label .. ": " .. result.note))
    if words then say(words) end
  end)
  early = false
  return refused
end

-- The selected tab's words, and the spec builders that act on it.
local function selectedTab(v)
  if v.selectedType == "osc" and v.selectedIndex then return "osc", v.selectedIndex end
  if v.selectedType == "drums" or v.selectedType == "trig" then return v.selectedType end
  return nil
end

-- A spec, or nil and why said: the builder's refusal.
local function built(label, build, args)
  local spec, why = build(args, label, cache.values)
  if not spec then
    say(label .. ": " .. tostring(why))
    return nil
  end
  return spec
end

local function busy(label)
  if pending then
    log(string.format("'%s': an action of the ring is still out — this press is not sent", label))
    say(label .. ": still working on the last press", true)
    return true
  end
  return false
end

-- The same for a control of the header's (main.luau) that clicks Avenger or chooses in its menus:
-- true, and said, while an action of the ring's is out. A knob the ring holds would otherwise be
-- dragged to that click's point (docs/api/input.md, move: a move while a button is held is a drag),
-- and a preset step forgets what the ring read, the action out with it.
Ring.stillWorking = busy

-- ── The oscillator strip ─────────────────────────────────────────────────────

local function oscillatorStepper(ov)
  local ctl
  ctl = ov:addStepper({
    label = "Oscillator",
    settle = 3000,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, "strip")
      if not v then return unread("strip") end
      if v.stripCovered then return Strip.COVERED end
      return Osc.tabWords(v) or "not read"
    end,
    onStep = function(dir, o)
      if busy("Oscillator") then return false end
      local v = ensure(o, "strip", nil, true)
      local n = v and v.oscCount
      local kind, index = nil, nil
      if v then kind, index = selectedTab(v) end
      if not (n and kind) then
        say("Oscillator: " .. ((v and v.stripCovered) and Strip.COVERED or (v and n and "the selected tab cannot be read now"
          or unread("strip", "the oscillator tabs cannot be counted now"))))
        return false
      end
      local at = kind == "osc" and index or (kind == "drums" and n + 1 or n + 2)
      local to = at + dir
      if to < 1 or to > n + 2 then
        ctl.settle = 1
        return
      end
      ctl.settle = 3000
      local spec
      if to <= n then
        spec = built("Oscillator", Osc.select_osc_tab, { index = to })
      elseif to == n + 1 then
        spec = built("Oscillator", Osc.select_drums_tab, {})
      else
        spec = built("Oscillator", Osc.select_trig_tab, {})
      end
      if not spec then return false end
      if run(o, "Oscillator", spec, true) then return false end
    end,
  })
end

-- Mute or Solo of the selected tab.
local function switch(ov, title)
  local lower = string.lower(title)
  ov:addCustomButton({
    label = title,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, "strip")
      if not v then return unread("strip") end
      if v.stripCovered then return Strip.COVERED end
      local kind, index = selectedTab(v)
      local on
      if kind == "osc" then
        local list = v[lower == "mute" and "oscMute" or "oscSolo"]
        on = list and list[index]
      elseif kind then
        on = v[kind .. title]
      end
      -- The tab as the Oscillator stepper says it (Osc.oscName: an OSC tab by its name).
      local who = Osc.tabWords(v)
      -- Under another tab's Solo, a Mute says nothing of its own (read/strip.luau, Strip.silencedBy).
      local silenced = lower == "mute" and kind and Strip.silencedBy(v, kind, index, function(j)
        return Osc.oscName(j, v)
      end)
      if silenced then return who .. ", " .. silenced end
      if on == nil then return "not read" end
      return who .. ", " .. (on and "on" or "off")
    end,
    onActivate = function(o)
      if busy(title) then return end
      local v = ensure(o, "strip", nil, true)
      local kind, index = nil, nil
      if v then kind, index = selectedTab(v) end
      if not kind then return say(title .. ": " .. ((v and v.stripCovered) and Strip.COVERED
        or (v and "the selected tab cannot be read now" or unread("strip", "the selected tab cannot be read now")))) end
      local build = Osc["toggle_" .. kind .. "_" .. lower]
      local spec = built(title, build, { index = index })
      if spec then run(o, title, spec) end
    end,
  })
end

local function addOscillator(ov)
  ov:addCustomButton({
    label = "Add oscillator",
    onActivate = function(o)
      if busy("Add oscillator") then return end
      local spec = built("Add oscillator", Osc.add_osc, {})
      if spec then run(o, "Add oscillator", spec) end
    end,
  })
end

-- A knob turned from the ring, `label` its control's ("Level"), `build` its spec's builder (Am.osc,
-- Am.macro): the page's gesture with the ring's hold of the keys (src/amount.luau, Am.hold), one
-- action of the ring's from the press to its end. What it read is merged as another read of the
-- module's is (Ring.seen: no part marked read) and said as the ring's actions say theirs; a gesture
-- that moved on, or whose overlay left the front, says nothing.
local function turn(o, label, build, args)
  if busy(label) then return end
  local spec = built(label, build, args)
  if not spec then return end
  cache.gen += 1
  local gen = cache.gen
  pending = gen
  Am.hold(o, spec, {
    known = function() return cache.values end,
    seen = function(p)
      if gen == cache.gen then Ring.seen(p.keys, p.values) end
    end,
    say = function(words) say(words, true) end,
    done = function(result)
      if pending == gen then pending = nil end
      if not result or gen ~= cache.gen then return end
      if result.part then Ring.seen(result.part.keys, result.part.values) end
      local words = result.sentence or (result.error and (label .. ": " .. result.error)) or result.said
        or (result.note and (label .. ": " .. result.note))
      if words then say(words) end
    end,
  })
end

-- A knob's reset, `label` ("Reset level"), after the knob: the tool's separate button
-- (Osc.reset_osc_control, Macros.reset_macro_amount).
local function resetButton(ov, label, build, args)
  ov:addCustomButton({
    label = label,
    onActivate = function(o)
      if busy(label) then return end
      local spec = built(label, build, args)
      if spec then run(o, label, spec) end
    end,
  })
end

-- A knob of the selected oscillator, its value as read; Return turns it (turn), and the reset after
-- it resets it. Off an OSC tab it says why it has no value — the Drums or the Trig tab read
-- selected, in the words a press of it is refused with (Am.oscRefusal), for the one announcement
-- before it leaves the ring (oscKnobsShown); the selection not read, or covered.
local function oscKnob(ov, label, key)
  local field = Osc.CONTROLS[key].field
  ov:addCustomButton({
    label = label,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, "knobs")
      if not v then return unread("knobs") end
      if v.selectedType ~= "osc" then
        local why = v.selectedType and Am.oscRefusal(v)
        if why then return why end
        return v.stripCovered and Strip.COVERED or "selection not read now"
      end
      local a = v.osc and v.osc[field]
      if a == nil then return "not read" end
      return string.sub(Osc.CONTROLS[key].words(a), #Osc.CONTROL_NAMES[key] + 2)
    end,
    onActivate = function(o) turn(o, label, Am.osc, { control = key }) end,
  })
  resetButton(ov, "Reset " .. string.lower(label), Osc.reset_osc_control, { control = key })
end

-- ── The Drums tab ────────────────────────────────────────────────────────────

-- A button of the group: `text(v)` its words from the part `part` read, `act(v)` the builder and
-- its arguments, or nil and why — said.
-- `drums`: a control of the Drums group, which says why its value is not said where the strip does
-- not read the Drums tab selected now (drumsUnread).
local function drumButton(ov, label, part, text, act, drums)
  ov:addCustomButton({
    label = label,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, part)
      if not v then return unread(part) end
      local why = drums and drumsUnread(v)
      if why then return why end
      return text(v)
    end,
    onActivate = function(o)
      if busy(label) then return end
      local v = ensure(o, part, nil, true)
      if not v then return say(label .. ": " .. unread(part, "VPS Avenger cannot be read now")) end
      local build, args, why = act(v)
      if not build then return say(label .. ": " .. why) end
      local spec = built(label, build, args)
      if spec then run(o, label, spec) end
    end,
  })
end

-- A stepper of the group over `list`: `at(v)` the place in it read (or nil and why), `words(v)` what
-- it says, `step(to)` the builder and its arguments for entry `to`.
local function drumStepper(ov, label, part, count, at, words, step)
  local ctl
  ctl = ov:addStepper({
    label = label,
    settle = 3000,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, part)
      if not v then return unread(part) end
      local why = drumsUnread(v)
      if why then return why end
      return words(v)
    end,
    onStep = function(dir, o)
      if busy(label) then return false end
      local v = ensure(o, part, nil, true)
      local now, why = nil, unread(part, "VPS Avenger cannot be read now")
      if v then
        now, why = at(v)
        if v.selectedType ~= "drums" then now, why = nil, drumsUnread(v) end
      end
      if not now then
        say(label .. ": " .. why)
        return false
      end
      local to = now + dir
      if to < 1 or to > count then
        ctl.settle = 1
        return
      end
      ctl.settle = 3000
      local build, args = step(to)
      local spec = built(label, build, args)
      if not spec then return false end
      if run(o, label, spec, true) then return false end
    end,
  })
end

-- ── DRUM SQ ──────────────────────────────────────────────────────────────────

-- On or off as read, or "not read".
local function onOff(on)
  if on == nil then return "not read" end
  return on and "on" or "off"
end

-- A and the patterns read on, in order.
local function patternsOn(d)
  local list = { "a" }
  for i, p in ipairs({ "b", "c", "d" }) do
    if d.states and d.states[i] then list[#list + 1] = p end
  end
  return list
end

-- Pattern: a stepper over A and the patterns read on, from the pattern read as selected.
local function patternStepper(ov)
  local ctl
  ctl = ov:addStepper({
    label = "Pattern",
    settle = 3000,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, "drumsq")
      local d = v and v.drumSq
      if not (d and d.selected) then return "not read" end
      local list = patternsOn(d)
      local at = table.find(list, d.selected)
      if not at then return string.upper(d.selected) .. ", not on" end
      return string.upper(d.selected) .. ", " .. at .. " of " .. #list
    end,
    onStep = function(dir, o)
      if busy("Pattern") then return false end
      local v = ensure(o, "drumsq")
      local d = v and v.drumSq
      local list = d and patternsOn(d)
      local at = list and d.selected and table.find(list, d.selected)
      if not at then
        say(d and d.selected and "Pattern: the pattern selected is not one read on"
          or "Pattern: the selected pattern cannot be read now")
        return false
      end
      local to = at + dir
      if to < 1 or to > #list then
        ctl.settle = 1
        return
      end
      ctl.settle = 3000
      local spec = built("Pattern", Sq.select_central_drum_sq_pattern, { pattern = list[to] })
      if not spec then return false end
      if run(o, "Pattern", spec, true) then return false end
    end,
  })
end

local function drumSqGroup(ov)
  ov:group(function() return cache.values.central == "drum_sq" end, function(q)
    drumButton(q, "Pattern chain", "drumsq", function(v)
      return onOff(v.drumSq and v.drumSq.chain)
    end, function() return Sq.central_drum_sq_pattern_player, {} end)
    drumButton(q, "Auto follow", "drumsq", function(v)
      return onOff(v.drumSq and v.drumSq.follow)
    end, function() return Sq.central_drum_sq_auto_follow, {} end)
    patternStepper(q)
    for i, p in ipairs({ "b", "c", "d" }) do
      drumButton(q, "Pattern " .. string.upper(p), "drumsq", function(v)
        return onOff(v.drumSq and v.drumSq.states and v.drumSq.states[i])
      end, function() return Sq.toggle_central_drum_sq_pattern, { pattern = p } end)
    end
  end)
end

local MODE_ORDER = { "drum", "sq" }
local MODE_WORDS = { drum = "DRUMKIT", sq = "SEQUENCE" }

-- The slot read as selected, or nil and why.
local function selectedSlot(v)
  if v.kitSelected then return v.kitSelected end
  return nil, "the selected slot cannot be read now"
end

-- A slot's Mute or Solo, the selected slot's.
local function slotSwitch(ov, label, button)
  local key = Drums.BUTTONS[button][1]
  drumButton(ov, label, "drums", function(v)
    local s = selectedSlot(v)
    if not s then return "the selected slot cannot be read now" end
    local on = v[key] and v[key][s]
    return D.PART_LABELS[s] .. ", " .. (on == nil and "not read" or (on and "on" or "off"))
  end, function(v)
    local s, why = selectedSlot(v)
    if not s then return nil, nil, v.selectedType ~= "drums" and drumsUnread(v) or why end
    return Drums.toggle_drumkit_button, { index = s, button = button }
  end, true)
end

-- What the drumkit's Back and Next step, by the mode and the lock read: the developer's panel's help
-- ("Select the previous drumkit with its corresponding sequence", "… sequence", "… drumkit") and the
-- page's names (ui/panel.js). The press's own answer comes from kitStep's read before its click
-- (src/actions/drums.luau). A lock not read is said in either mode: with it on, the pair steps the
-- drumkit and its sequence.
local function kitStepWords(v)
  if v.drumLock then return "drumkit and its sequence" end
  local unlocked = v.drumLock == false
  if v.drumMode == "sq" then return unlocked and "sequence" or "sequence, the lock not read" end
  if v.drumMode == "drum" then return unlocked and "drumkit" or "drumkit, the lock not read" end
  return "the drum mode not read"
end

-- The drumkit's Back or Next (`build`, Drums.previous_drumkit or Drums.next_drumkit): one click,
-- said as sent; nothing clicked unless the strip reads the Drums tab selected now.
local function kitStepButton(g, label, build)
  drumButton(g, label, "strip", kitStepWords, function(v)
    if v.selectedType ~= "drums" then return nil, nil, drumsUnread(v) end
    return build, {}
  end, true)
end

local function drumsGroup(ov)
  ov:group(drumsShown, function(g)
    drumButton(g, "Drum pattern", "strip", function(v)
      if v.drumPattern == nil then return "not read" end
      return v.drumPattern and "on" or "off"
    end, function() return Drums.toggle_drum_pattern, {} end, true)
    drumStepper(g, "Drum mode", "strip", #MODE_ORDER, function(v)
      if v.drumMode == nil then return nil, "the drum mode cannot be read now" end
      return table.find(MODE_ORDER, v.drumMode)
    end, function(v) return v.drumMode and MODE_WORDS[v.drumMode] or "not read" end,
    function(to) return Drums.select_drum_mode, { mode = MODE_ORDER[to] } end)
    drumButton(g, "Drum lock", "strip", function(v)
      if v.drumLock == nil then return "not read" end
      return v.drumLock and "locked" or "unlocked"
    end, function() return Drums.select_drum_mode, { mode = "lock" } end, true)
    kitStepButton(g, "Back", Drums.previous_drumkit)
    kitStepButton(g, "Next", Drums.next_drumkit)
    drumStepper(g, "Drum slot", "drums", #D.PART_LABELS, selectedSlot, function(v)
      local s = v.kitSelected
      if not s then return "not read" end
      return D.PART_LABELS[s] .. ", " .. s .. " of " .. #D.PART_LABELS
    end, function(to) return Drums.select_drumkit_part, { index = to } end)
    slotSwitch(g, "Slot mute", "mute")
    slotSwitch(g, "Slot solo", "solo")
    drumStepper(g, "Central tab", "central", #C.TAB_ORDER, function(v)
      if v.central == nil then return nil, "the central tab cannot be read now" end
      return table.find(C.TAB_ORDER, v.central)
    end, function(v) return v.central and Drums.CENTRAL_WORDS[v.central] or "not read" end,
    function(to) return Drums.select_central_tab, { tab = C.TAB_ORDER[to] } end)
    drumSqGroup(g)
  end)
end

-- ── The macros ───────────────────────────────────────────────────────────────

local function macroTabStepper(ov)
  local ctl
  ctl = ov:addStepper({
    label = "Macro tab",
    settle = 3000,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, "macros", true)
      if not v then return unread("macros") end
      if not v.macroCount then return "not read" end
      if not v.macroSelected then return "of " .. v.macroCount .. ", the one shown not read" end
      return v.macroSelected .. " of " .. v.macroCount
    end,
    onStep = function(dir, o)
      if busy("Macro tab") then return false end
      local v = ensure(o, "macros", true)
      if not (v and v.macroCount and v.macroSelected) then
        say("Macro tab: " .. (v and v.macroCount and "the macro tab shown cannot be read now"
          or unread("macros", "the macro tabs cannot be counted now")))
        return false
      end
      local to = v.macroSelected + dir
      if to < 1 or to > v.macroCount then
        ctl.settle = 1
        return
      end
      ctl.settle = 3000
      local spec = built("Macro tab", Macros.select_macro_tab, { index = to })
      if not spec then return false end
      if run(o, "Macro tab", spec, true) then return false end
    end,
  })
end

local function macroButtonOf(ov, label, build, args)
  ov:addCustomButton({
    label = label,
    onActivate = function(o)
      if busy(label) then return end
      local spec = built(label, build, args)
      if spec then run(o, label, spec) end
    end,
  })
end

-- Macro knob `i`: its name and amount as read; Return turns it (turn), and the reset after it
-- resets it.
local function macroKnob(ov, i)
  local label = "Macro " .. i
  ov:addCustomButton({
    label = label,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, "macros", true)
      if not v then return unread("macros") end
      local name = v.macroLabels and v.macroLabels[i]
      local a = v.macroAmounts and v.macroAmounts[i]
      return (name and (name .. ", ") or "") .. (a and (a .. " percent") or "amount not read")
    end,
    onActivate = function(o) turn(o, label, Am.macro, { index = i }) end,
  })
  resetButton(ov, "Reset macro " .. i, Macros.reset_macro_amount, { index = i })
end

-- Macro button `i`: its name, on or off as read; Return clicks it.
local function macroButton(ov, i)
  local label = "Macro button " .. i
  ov:addCustomButton({
    label = label,
    text = function(o)
      if pending then return nil end
      local v = ensure(o, "macros", true)
      if not v then return unread("macros") end
      local name = v.macroLabels and v.macroLabels[3 + i]
      local on = v.macroButtons and v.macroButtons[i]
      return (name and (name .. ", ") or "") .. (on == nil and "not read" or (on and "on" or "off"))
    end,
    onActivate = function(o)
      if busy(label) then return end
      local spec = built(label, Macros.toggle_macro_button, { index = i })
      if spec then run(o, label, spec) end
    end,
  })
end

-- Adds the controls to overlay `ov`, after the header's own. `ring`: main.luau's helpers.
function Ring.build(ov, ring)
  R = ring
  oscillatorStepper(ov)
  switch(ov, "Mute")
  switch(ov, "Solo")
  addOscillator(ov)
  drumsGroup(ov)
  -- The knobs' resets join the group too: oscKnob adds them through the overlay it is handed.
  ov:group(oscKnobsShown, function(g)
    oscKnob(g, "Level", "volume")
    oscKnob(g, "Pan", "pan")
    oscKnob(g, "Transpose", "transpose")
    oscKnob(g, "Fine tune", "fine_tune")
    oscKnob(g, "Random pitch", "random_pitch")
  end)
  macroTabStepper(ov)
  macroButtonOf(ov, "Add macro tab", Macros.add_macro_tab, {})
  macroButtonOf(ov, "Delete last macro tab", Macros.delete_macro_tab, {})
  for i = 1, 3 do macroKnob(ov, i) end
  for i = 1, 2 do macroButton(ov, i) end
end

return Ring
