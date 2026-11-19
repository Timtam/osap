-- DRUM SQ's actions (the plan's slice 8, its other half), for the page's trips and the ring alike:
-- each a spec for src/act.luau, as drums.luau's are, but one — LENGTH, a flow of its own below. By
-- the avenger_control tool's names and arguments (its actions.py), with its points and menu rows
-- (its clicker and header_map.py, src/tables/centre.luau), and its defects fixed: the tool clicked
-- DRUM SQ whatever the central tab showed — over the sample editor's tabs and envelope — and
-- answered most of them with nothing read. Here nothing is clicked unless the read before shows
-- DRUM SQ as the central tab, with any tab of the strip selected (the page shows DRUM SQ whatever the
-- strip shows), and every answer is what was read after — but the three menus', said as clicked, as
-- the tool chooses them (below):
--
--   central_drum_sq_pattern_player, central_drum_sq_auto_follow   PATTERN CHAIN, AUTO FOLLOW;
--                         read after
--   select_central_drum_sq_pattern {pattern}   A to D; the pattern read as selected after (the tool
--                         wrote it)
--   toggle_central_drum_sq_pattern {pattern}   B, C or D with the right button; its state read after
--   central_drum_sq_pattern_menu_item {item}   PATTERN MENU with the right button, its item at the
--                         tool's row, said as clicked; a COPY is kept as a fact of the session, which
--                         the page's PASTE follows (state.luau, `sqCopied`), as the tool's page set it
--                         at the click
--   central_drum_sq_speed {item}   SPEED, a menu opened with the LEFT button on its field, its item
--                         said as clicked — nothing read, as the tool reads nothing and neither page
--                         shows a speed
--   central_drum_sq_sequence_menu_item {item}   SEQUENCE MENU with the right button; its item opens
--                         a file dialog, waited for, and DRUM SQ read once more after it
--   central_drum_sq_length {steps}   LENGTH double-clicked, which sets 64, then dragged from there
--                         to the length asked, as the tool does; LENGTH is a knob with no length
--                         drawn, so the length set is kept and shown as set, not read
--   reset_central_drum_sq_control {control}   a double-click on VEL AMOUNT or SHUFFLE: the change
--                         wait's verdict, no value claimed
--
-- VEL AMOUNT and SHUFFLE turned (central_drum_sq_control) are a press held through a hand-over of the
-- keys (src/amount.luau, Am.drumSq), which refuses as these do (Sq.refusal).
--
-- THE THREE MENUS LIKE THE ORIGINAL (the maintainer's decision of 2026-11-13, B1 (a), widening D1's
-- documented exception to the rule against timers to exactly these three): the opener clicked once,
-- then, OPEN_DELAY after that click is made, the item clicked ONCE at the tool's row — no menu test,
-- no change wait, nothing closed or tried again (src/act.luau's `likeOriginal`, main.luau's
-- pickAtPoint, as MENU's Load and Save as). The developer's Mac test of 2026-11-11: the drawn test
-- saw the pattern menu's popup and rejected it as not filled, so nothing was chosen, and he asked
-- that DRUM SQ's menus have no recognition his tool does not have. The risk is the tool's own: an
-- item clicked before the popup is drawn lands on what lies under it — the step grid, for the
-- pattern menu.

local H = host.include("src/header.luau")
local P = host.include("src/read/picture.luau")
local C = host.include("src/tables/centre.luau")
local Q = host.include("src/read/drumsq.luau")
local Open = host.include("src/read/open.luau")
local S = host.include("src/state.luau")
local Drums = host.include("src/actions/drums.luau")
local Sa = host.include("src/actions/sample.luau")

local Sq = {}

local E = nil -- what actions.luau hands over (Sq.start)

local box, told, itemKey = Drums.box, Drums.told, Drums.itemKey

-- How long LENGTH's change is looked for after the double-click and after the drag: as Act.run's.
local CHANGE_WITHIN = 2000

-- The ms from a menu's opener click made to its item's click: the tool's time.sleep(0.08) before
-- the item of exactly these three menus (its clicker, the pattern menu's, the sequence menu's and
-- SPEED's). A timer deciding that the popup is drawn: the documented exception (above).
local OPEN_DELAY = 80

-- Why nothing is clicked unless DRUM SQ reads as the central tab, and where the focus goes then.
function Sq.refusal(vb)
  if vb.central == nil then return "the central tab cannot be read now" end
  if vb.central ~= "drum_sq" then return "DRUM SQ is not the central tab; nothing was clicked", "central-tab-drum_sq" end
  return nil
end

local function onDrumSq(click)
  return function(vb)
    local why, focus = Sq.refusal(vb)
    if why then return nil, why, focus end
    return click
  end
end

local function sq(v) return v and v.drumSq end

-- A switch of the patterns' row: PATTERN CHAIN or AUTO FOLLOW, `key` its field of `drumSq`.
local function switch(at, size, key, words, focus)
  return function(_, label)
    local function valueOf(v) local d = sq(v); return d and d[key] end
    return {
      label = label,
      part = "drumsq",
      decide = onDrumSq({ at = at }),
      watch = function() return { box(at, size) } end,
      same = function(vb, va)
        local a = valueOf(va)
        return a ~= nil and a == valueOf(vb)
      end,
      answer = function(_, va, how)
        local a = valueOf(va)
        if a == nil then return { error = words .. " cannot be read now" } end
        return told(words .. " " .. (a and "ON" or "OFF"), how, focus)
      end,
    }
  end
end
Sq.central_drum_sq_pattern_player = switch(C.SQ_PATTERN_PLAYER, C.SQ_PATTERN_PLAYER_STATE, "chain", "PATTERN CHAIN",
  "central-drum-sq-pattern-player")
Sq.central_drum_sq_auto_follow = switch(C.SQ_AUTO_FOLLOW, C.SQ_AUTO_FOLLOW_STATE, "follow", "AUTO FOLLOW",
  "central-drum-sq-auto-follow")

function Sq.select_central_drum_sq_pattern(args, label)
  local p = args.pattern
  if not (type(p) == "string" and C.SQ_PATTERNS[p]) then return nil, tostring(p) .. " is no pattern of DRUM SQ's" end
  local word = "Pattern " .. string.upper(p)
  local function selectedOf(v) local d = sq(v); return d and d.selected end
  return {
    label = label,
    part = "drumsq",
    decide = onDrumSq({ at = C.SQ_PATTERNS[p] }),
    watch = function() return { Q.ROW } end,
    same = function(vb, va)
      local a = selectedOf(va)
      return a ~= nil and a == selectedOf(vb)
    end,
    answer = function(_, va, how)
      local s = selectedOf(va)
      if s == nil then return { error = "the selected pattern cannot be read now" } end
      local w = "Pattern " .. string.upper(s)
      if how == "unchanged" then
        return { note = "unchanged, " .. w .. " is selected", said = w .. " is selected, unchanged" }
      end
      -- With AUTO FOLLOW on and a sequence playing, the selection moves by itself.
      if s ~= p then return { said = w .. " selected", note = word .. " was clicked; " .. w .. " reads selected" } end
      return { said = w .. " selected", focus = "central-drum-sq-pattern-" .. p }
    end,
  }
end

-- B, C and D, in the order of `drumSq.states`.
local STATE_INDEX = { b = 1, c = 2, d = 3 }

function Sq.toggle_central_drum_sq_pattern(args, label)
  local p = args.pattern
  if p == "a" then return nil, "Pattern A cannot be switched on or off" end
  local i = type(p) == "string" and STATE_INDEX[p] or nil
  if not i then return nil, tostring(p) .. " is no pattern of DRUM SQ's" end
  local word = "Pattern " .. string.upper(p)
  local function stateOf(v) local d = sq(v); return d and d.states and d.states[i] end
  return {
    label = label,
    part = "drumsq",
    -- A plain right click, as the tool's: no menu opens on it.
    decide = onDrumSq({ at = C.SQ_PATTERNS[p], button = "right" }),
    watch = function() return { box(C.SQ_PATTERNS[p], C.SQ_PATTERN_STATE) } end,
    same = function(vb, va)
      local a = stateOf(va)
      return a ~= nil and a == stateOf(vb)
    end,
    answer = function(_, va, how)
      local a = stateOf(va)
      if a == nil then return { error = word .. " cannot be read now" } end
      return told(word .. " " .. (a and "ON" or "OFF"), how, "central-drum-sq-pattern-toggle-" .. p)
    end,
  }
end

-- The pattern menu's items, the page's words, and what a COPY copies.
Sq.PATTERN_ITEMS = { copy = "COPY", paste = "PASTE", copy_first_half = "COPY FIRST HALF",
  copy_second_half = "COPY SECOND HALF", paste_to_first_half = "PASTE TO FIRST HALF",
  paste_to_second_half = "PASTE TO SECOND HALF", clear = "CLEAR" }
local COPIES = { copy = "whole", copy_first_half = "first", copy_second_half = "second" }

function Sq.central_drum_sq_pattern_menu_item(args, label)
  local item = itemKey(args.item)
  local words = Sq.PATTERN_ITEMS[item]
  if not words then return nil, tostring(args.item) .. " is no item of the pattern menu" end
  local copy = COPIES[item]
  local focus = "central-drum-sq-pattern-menu"
  return {
    label = label,
    part = "drumsq",
    -- PASTE is not refused without a COPY: Avenger's own menu decides. Nothing is read after the
    -- item — nothing reads a step, and the popup itself lies over the steps, so a change wait from
    -- the picture before the right click would take a popup still open for a pattern redrawn.
    decide = onDrumSq({ at = C.SQ_PATTERN_MENU, button = "right", menu = {
      item = { C.SQ_PATTERN_MENU_X, C.SQ_PATTERN_MENU_Y[item] }, likeOriginal = OPEN_DELAY,
      opener = "PATTERN MENU" } }),
    answer = function(vb)
      if copy then
        local d = sq(vb)
        return { facts = { sqCopied = { pattern = d and d.selected, part = copy } }, said = words .. " clicked",
          focus = focus }
      end
      return { said = words .. " clicked", focus = focus }
    end,
  }
end

function Sq.central_drum_sq_speed(args, label)
  local item = Sa.noteKey(args.item)
  local words = C.VALUE_WORDS.sq_speed
  if not words[item] then return nil, tostring(args.item) .. " is no speed of DRUM SQ's" end
  return {
    label = label,
    part = "drumsq",
    -- Its field is not read, before or after: the tool reads nothing, and neither page shows a speed
    -- (the developer's Mac test of 2026-11-11: no recognition his tool does not have).
    decide = onDrumSq({ at = C.SQ_SPEED, menu = { button = "left", item = { C.SQ_SPEED_MENU_X, C.SQ_SPEED_MENU_Y[item] },
      likeOriginal = OPEN_DELAY, opener = "SPEED" } }),
    answer = function()
      return { said = "SPEED " .. words[item] .. " clicked", focus = "central-drum-sq-speed" }
    end,
  }
end

Sq.SEQUENCE_ITEMS = { save_sequence_as = "SAVE SEQUENCE AS", import_midi = "IMPORT MIDI",
  export_to_midi = "EXPORT TO MIDI" }

function Sq.central_drum_sq_sequence_menu_item(args, label)
  local item = itemKey(args.item)
  local words = Sq.SEQUENCE_ITEMS[item]
  if not words then return nil, tostring(args.item) .. " is no item of the sequence menu" end
  return {
    label = label,
    part = "drumsq",
    -- Each item opens a file dialog, the user's: waited for, and DRUM SQ read once more after it —
    -- IMPORT MIDI may change the patterns.
    decide = onDrumSq({ at = C.SQ_SEQUENCE_MENU, button = "right", menu = {
      item = { C.SQ_SEQUENCE_MENU_X, C.SQ_SEQUENCE_MENU_Y[item] }, likeOriginal = OPEN_DELAY,
      opener = "SEQUENCE MENU", dialog = "read" } }),
    answer = function(_, _, how)
      if how == "chosen" then return { said = words .. " chosen", focus = "central-drum-sq-sequence-menu" } end
      return { note = "no file dialog was seen" }
    end,
  }
end

-- VEL AMOUNT and SHUFFLE, by the tool's keys and aliases, and their words.
Sq.CONTROL_WORDS = { vel_amount = "VEL AMOUNT", shuffle = "SHUFFLE" }
local CONTROL_ALIASES = { vel = "vel_amount", velocity = "vel_amount", velocity_amount = "vel_amount" }

function Sq.controlKey(control)
  local key = string.gsub(string.lower(tostring(control or "")), "^%s+", "")
  key = string.gsub(string.gsub(key, "%s+$", ""), " ", "_")
  key = CONTROL_ALIASES[key] or key
  if Sq.CONTROL_WORDS[key] then return key end
  return nil, tostring(control) .. " is no control of DRUM SQ's"
end

function Sq.reset_central_drum_sq_control(args, label)
  local c, why = Sq.controlKey(args.control)
  if not c then return nil, why end
  local word = Sq.CONTROL_WORDS[c]
  return {
    label = label,
    part = "drumsq",
    decide = onDrumSq({ at = C.SQ_CONTROLS[c], double = true }),
    watch = function() return { C.sqKnobBox(c) } end,
    -- No `same`: nothing reads DRUM SQ's knobs.
    answer = function(_, _, how)
      local focus = "central-drum-sq-reset-" .. (string.gsub(c, "_", "-"))
      if how == "changed" then return { said = "VPS Avenger redrew " .. word, focus = focus } end
      if how == "unchanged" then return { note = "unchanged: VPS Avenger drew no change at " .. word } end
      return { error = word .. " cannot be read now" }
    end,
  }
end

-- ── LENGTH ───────────────────────────────────────────────────────────────────

-- The steps asked, as the tool takes them: a whole number rounded to four, 4 to 64 (30 is 32, 70
-- is 64); nil and why for no number — the tool took 32.
function Sq.lengthArg(args)
  local n = tonumber(args.steps)
  if not n then return nil, "no length was named" end
  return math.clamp(P.round(math.floor(n) / 4) * 4, 4, 64)
end

-- LENGTH's words, the page's (ui/panel.js, centralDrumSqLengthWords).
function Sq.lengthWords(steps)
  local beats = steps // 4
  return string.format("LENGTH %d BEAT%s, %d STEPS", beats, beats == 1 and "" or "S", steps)
end

-- Every picture `held` keeps, let go.
local function release(held)
  for k, s in pairs(held) do
    s:release()
    held[k] = nil
  end
end

-- central_drum_sq_length {steps}: in trip `trip`'s act on overlay `o`, a handler where reads wait,
-- and `trip:inFront()` after every wait — false has ended the trip, and its give-up says the rest:
--   1. DRUM SQ pictured and read, the picture held; nothing clicked off DRUM SQ;
--   2. LENGTH double-clicked where the tool double-clicks it, both clicks left: 64 steps, the tool's;
--   3. a change wait on LENGTH's knob from that picture;
--   4. a drag from LENGTH's point by `C.SQ_LENGTH_STEP` points per four steps from 64 to the length
--      asked, down (host.input.drag) — none for 64;
--   5. a change wait from the picture after the double-click.
-- LENGTH is a knob with no length drawn anywhere (read/drumsq.luau), so nothing reads the length:
-- the answer is the length set — kept as a fact of the session for the preset read now and shown
-- as set, not read (state.luau, `sqLengthSet`), as the tool wrote the length it dragged to — where
-- the knob changed after the last click; "unchanged" where it did not, and the length not kept.
function Sq.length(o, trip, steps, label)
  local function log(fmt, ...)
    host.log.info(("[avenger] [length] " .. fmt):format(...))
  end
  local origin = o:origin()
  local k = origin and H.factor(origin)
  if not (origin and k) then return trip:done({ error = "VPS Avenger's size cannot be told now" }) end
  local pl = P.placer(origin, k, (H.zoom(origin)))
  local region = Open.partRegion(pl, "drumsq")
  local field = region and pl:rect(C.valueRect("sq_length"))
  if not (region and field) then return trip:done({ error = "that part of VPS Avenger is not on the screen" }) end
  local watch = { { math.max(field[1], region[1]), math.max(field[2], region[2]), math.min(field[3], region[3]),
    math.min(field[4], region[4]) } }
  local held = {}   -- the pictures held: before, mid
  local words = {}  -- the log's, in order

  -- 1. Before.
  local okS, snap, whyS = pcall(host.screen.snapshot, { region = region })
  if not (okS and snap) then
    log("nothing clicked — no picture of DRUM SQ: %s", tostring(okS and whyS or snap))
    return trip:done({ error = "VPS Avenger cannot be read now" })
  end
  held.before = snap
  local okB, vb, keysB = pcall(Open.part, snap, "drumsq", { pl = pl })
  if not trip:inFront() then return release(held) end
  if not okB then
    release(held)
    log("the read failed: %s", tostring(vb))
    return trip:done({ error = "reading VPS Avenger failed" })
  end
  local before = { keys = keysB, values = vb }
  local why, focus = Sq.refusal(vb)
  if why then
    release(held)
    log("nothing clicked — %s", why)
    return trip:done({ part = before, error = why, focus = focus })
  end
  -- The preset the length is kept for: the name last read in this window.
  local w = E.plugin()
  local known = w and S.values(w.id)
  local preset = known and known.preset

  -- 6. The answer: the length set where LENGTH's knob changed after the last click.
  local function answer(changed)
    log("%s — %s", table.concat(words, "; "), changed and ("set to " .. steps .. " steps") or "LENGTH did not change")
    if not changed then
      return trip:done({ part = before, note = "unchanged after the click; the length is not known" })
    end
    return trip:done({ part = before, facts = { sqLengthSet = preset and { preset = preset, steps = steps } or false },
      said = Sq.lengthWords(steps) .. ", set", focus = "central-drum-sq-length" })
  end

  -- A change wait on LENGTH's knob from picture `from`, then `next(picture or nil, changed)` — the
  -- trip still in front.
  local function waitFrom(from, next)
    local asked, err = pcall(host.screen.snapshot, { region = region, change = { from = from, watch = watch,
      timeout = CHANGE_WITHIN, tolerance = 16, minPixels = 4 } }, function(s, whyW, info)
      if not trip:inFront() then
        if s then s:release() end
        return release(held)
      end
      if not s then log("no picture after the change wait: %s", tostring(whyW)) end
      next(s, type(info) == "table" and info.changed == true)
    end)
    if not asked then
      log("no change wait: %s", tostring(err))
      next(nil, false)
    end
  end

  -- 4 and 5: the drag from what the double-click set, and the change after it.
  local function drag(changedBefore)
    local d = (C.SQ_LENGTH_RESET - steps) / 4 * C.SQ_LENGTH_STEP
    if math.abs(d) <= 0.05 then
      words[#words + 1] = "no drag"
      release(held)
      return answer(changedBefore)
    end
    local x0, y0 = E.ring.pointOf(o, label, C.SQ_LENGTH, true)
    local x1, y1 = nil, nil
    if x0 then x1, y1 = E.ring.pointOf(o, label, { C.SQ_LENGTH[1], C.SQ_LENGTH[2] + d }, true) end
    if not x1 then
      release(held)
      local said = x0 and y1 or y0
      log("%s; not dragged — %s", table.concat(words, "; "), tostring(said))
      return trip:done({ part = before, sentence = said })
    end
    host.input.drag(x0, y0, x1, y1)
    words[#words + 1] = string.format("dragged %.1f points (%d,%d)→(%d,%d)", d, x0, y0, x1, y1)
    if not trip:inFront() then return release(held) end
    waitFrom(held.mid, function(s, changed)
      if s then s:release() end
      release(held)
      answer(changed)
    end)
  end

  -- 2 and 3: the double-click, and the change after it — not where the double-click was not made whole.
  local function afterDouble(okD, saidD)
    if not okD then
      release(held)
      if not trip:inFront() then return end
      return trip:done({ part = before, sentence = saidD })
    end
    -- What LENGTH is from here on is not known until the action is done: a give-up posts it so.
    if w then S.note(w.id, "sqLengthSet", nil) end
    waitFrom(held.before, function(s, changed)
      held.before:release()
      held.before = nil
      words[#words + 1] = string.format("the double-click — %s", changed and "changed" or "unchanged")
      -- No picture to wait from after it: the drag would have no baseline, and nothing is dragged.
      if not s then return answer(false) end
      held.mid = s
      drag(changed)
    end)
  end

  local clicked, said = E.ring.doubleAt(o, label, C.SQ_LENGTH, nil, true, afterDouble)
  if not clicked then
    release(held)
    return trip:done({ part = before, sentence = said })
  end
end

-- Each read after a click counts only where it reads DRUM SQ as the central tab (Sq.refusal;
-- src/actions/drums.luau, Drums.holding).
for _, name in ipairs({ "central_drum_sq_pattern_player", "central_drum_sq_auto_follow",
  "select_central_drum_sq_pattern", "toggle_central_drum_sq_pattern", "central_drum_sq_pattern_menu_item",
  "central_drum_sq_speed", "central_drum_sq_sequence_menu_item", "reset_central_drum_sq_control" }) do
  Sq[name] = Drums.holding(Sq[name], Sq.refusal)
end

-- What actions.luau hands over: { ring = main.luau's helpers, plugin = () -> the window the page was
-- shown beside }.
function Sq.start(env)
  E = env
end

return Sq
