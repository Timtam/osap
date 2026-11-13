-- VPS Avenger's oscillator strip: the OSC tabs, Drums and Trig, with Mute and Solo above each tab
-- and a small dot in each OSC tab.
--
-- SOURCE: the avenger_control project's clicker/header_map.py and the points its clicker reads
-- the strip at (clicker/__init__.py), taken over with its developer's permission (NOTICE): at 50 %
-- of Avenger's zoom, in points from the top-left corner of Avenger's own interface, as every
-- table of this module is (geometry.luau, "Where the numbers come from"). The numbers are the
-- project's as it wrote them; the names are its names in this module's case. None has been
-- checked against an Avenger here: they are starting values, which the page's reads log and a
-- calibrating run photographs (read/open.luau, `strip-<zoom>pct.png`).

local T = {}

-- The OSC tabs begin at x 244. Their names are read between y 32 and 38.3, up to x 536 — or 548
-- with eight oscillators, where no "Add OSC" tab is left right of them. Until 0.16 from 28 to 42,
-- which held the tab's coloured rule above the name (30.6 to 31.9) and the level meter below it
-- (38.55 to 39.15, read/strip.luau, THE SELECTED TAB): every misread name of the developer's Mac
-- test of 2026-10-31 ('Penc' and 'Parc' for Perc) was read with the meter lit, and the rule kept the
-- crop from tightening ('diy' for Arp; mt-verified, finding 11). The glyphs lie from 33.75 to 37.95
-- (the descender of "Arp"). With G.place rounding half up, a bottom that keeps them and leaves the
-- meter out lies in [37.5, 38.5) at 50 %, [37.8, 39.06] at 80 %, [37.75, 38.75) at 100 % and
-- [37.875, 38.625) at 200 %: 38.3 fits all four, and the tests place it at factors 1 to 4 with
-- Avenger's corner half a pixel either way. The project's OSC_TAB_NAME_OCR_TOP and _BOTTOM are 28
-- and 42: this module's own departure from them.
--
-- Since 0.18 from 33, past the dot and at most 130 wide (T.nameSpan). Measured at 80 % on the
-- developer's pictures of his Mac test of 2026-11-11 (`strip-80pct.png` and the name crops the
-- recogniser was handed), the dots on both platforms the same: the tab's coloured rule lies in rows
-- 50 and 51 below Avenger's corner, 31.25 to 32.5 — not 30.6 to 31.9 as above — the caption in rows
-- 54 to 60, 33.75 to 38.125, and the dot from the tab's left + 1.0 to + 5.4, 34.4 to 38.1. From 32
-- the crop's first row was the rule's, in the tab's colour across its width, and its first columns
-- the dot: the host crops a small region to its content by the colour of its corners (docs/api/
-- ocr.md), and with two corners on the rule nothing was cut away — the recogniser was handed a strip
-- with a line over it and a dot before the name, and read 'Pers ,', 'PArE' and '0501' on the Mac and
-- 'ecal', 'a' or nothing on Windows (t11-verified, A1 to A3; the maintainer's decision of 2026-11-13,
-- A4). NAME_INSET leaves the dot out by 1.6 units at 50 % and more above it; one or two tabs, wider
-- than the host's small region at 80 %, are read about their middle, NAME_HALF either way — the
-- catalog's longest name of a single tab is about 96 units. Whether a long name Avenger draws over
-- the dot of one of eight narrow tabs loses a letter to the inset is unmeasured. The strip's whole
-- text read (read/strip.luau, S.namesFromWords) keeps the tab's span: it shares words out by their
-- middles, and a dot read as '•' is dropped from a name (read/ocr.luau, R.cleanOscName).
T.PANEL_LEFT = 244
T.NAME_RIGHT = 536
T.NAME_RIGHT_WITH_ADD = 548
T.NAME_TOP = 33
T.NAME_BOTTOM = 38.3
T.NAME_INSET = 7
T.NAME_HALF = 65

-- Where a tab's selection shows: y 30 to 40, across the tab — the OSC tabs as the count shares
-- the strip out, Drums from 551 to 601 and Trig from 602 to 631.
T.SELECTION_TOP = 30
T.SELECTION_BOTTOM = 40
-- Where the selected tab's dark strip is read: in the bottom rows above y 39.5 — this module's own,
-- half a point above the selection's bottom, which is the strip's own lower edge. Measured on
-- `OSC Tabs/Avenger 100, 8 OSCs, OSC 3 selected.png`: the selected tab leads by 16.8 there, by 5.4
-- half a point lower and by 0.1 a point lower. It holds with Avenger's corner placed half a point
-- off.
T.SELECTION_BAND_BOTTOM = 39.5
T.DRUMS_SELECTION = { 551, 601 }
T.TRIG_SELECTION = { 602, 631 }

-- The dots, one in each OSC tab, its left edge at the tab's left and its middle 3.25 right of it:
-- looked for from 3 below the selection's top (the project's OSC_TAB_SELECTION_TOP + 3.0) to its
-- bottom, and from 3 left of the panel's left — so that the first tab's dot is whole with Avenger's
-- corner placed 1.5 off — to the names' right with eight oscillators. Drums' and Trig's dots, from
-- 553 and 604, lie right of it. Measured on `OSC Tabs/Avenger 100, 8 OSCs, OSC 1 selected.png`.
T.DOT_TOP = T.SELECTION_TOP + 3
T.DOT_BAND = { T.PANEL_LEFT - 3, T.DOT_TOP, T.NAME_RIGHT_WITH_ADD, T.SELECTION_BOTTOM }
T.DOT_MIDDLE = T.PANEL_LEFT + 3.25

-- The tabs and their menus are clicked at y 35; Mute and Solo at y 26, 7 left and 7 right of the
-- tab's middle, each read in a box 13 wide and 8 tall. The ARP row is at y 62.
T.TAB_Y = 35
T.MENU_LEFT = 265
T.MUTE_Y = 26
T.MUTE_X_OFFSET = -7
T.SOLO_X_OFFSET = 7
T.BUTTON_STATE = { 13, 8 }
T.ARP_Y = 62

-- Add OSC, Drums and Trig, clicked at y 35.
T.ADD_X = 544
T.DRUMS_TAB_X = 576
T.TRIG_TAB_X = 616

-- The items of a tab's menu, opened with the right button at the tab's menu point (menuX, TAB_Y)
-- and clicked where the project's clicker clicks them: an OSC tab's at its menu point's x, Copy at
-- y 46, Paste at 57, Initialize at 69 and Delete at 80; the Drums and the Trig tab's one item,
-- Initialize, at their tab's x and y 69 (its click_osc_menu, click_drums_tab and click_trig_tab).
T.MENU_ITEM_Y = { Copy = 46, Paste = 57, Initialize = 69, Delete = 80 }
T.DRUMS_TRIG_MENU_Y = 69

-- Mute and Solo of Drums and of Trig: the points the project's clicker reads them at.
T.DRUMS_MUTE = { 569, 26 }
T.DRUMS_SOLO = { 583, 26 }
T.TRIG_MUTE = { 609, 26 }
T.TRIG_SOLO = { 623, 26 }

-- The whole strip as the project reads it for text: from (238, 24), 395 across and 24 down.
T.AREA = { 238, 24, 238 + 395, 24 + 24 }

-- The width of an OSC tab, and how far apart their menus are, by how many oscillators there are.
T.STEP_BY_COUNT = {
  { 293, 0 },
  { 146, 147 },
  { 97, 98 },
  { 73, 73 },
  { 58, 58 },
  { 48, 48 },
  { 41, 42 },
  { 38, 38 },
}

local function clampCount(count) return math.clamp(math.floor(count), 1, 8) end

-- The middle of OSC tab `index` of `count` (the project's osc_tab_x).
function T.tabX(index, count)
  count = clampCount(count)
  index = math.clamp(math.floor(index), 1, count)
  return T.PANEL_LEFT + (index - 0.5) * T.STEP_BY_COUNT[count][1]
end

-- Where OSC tab `index` of `count` opens its menu (the project's osc_menu_x).
function T.menuX(index, count)
  count = clampCount(count)
  index = math.clamp(math.floor(index), 1, count)
  return T.MENU_LEFT + (index - 1) * T.STEP_BY_COUNT[count][2]
end

-- The right edge the OSC tabs share out, for `count` of them.
function T.namesRight(count)
  return clampCount(count) == 8 and T.NAME_RIGHT_WITH_ADD or T.NAME_RIGHT
end

-- OSC tab `index` of `count` as a rectangle from `top` to `bottom`: the strip from the panel's
-- left to the names' right, shared out evenly (the project's tab_width).
function T.tabSpan(index, count, top, bottom)
  count = clampCount(count)
  local w = (T.namesRight(count) - T.PANEL_LEFT) / count
  local x1 = T.PANEL_LEFT + (index - 1) * w
  return { x1, top, x1 + w, bottom }
end

-- OSC tab `index` of `count`'s name region (above): its tab from NAME_TOP to NAME_BOTTOM, from
-- NAME_INSET past its left — past the dot — to its right, and no wider than twice NAME_HALF about
-- the tab's middle.
function T.nameSpan(index, count)
  local r = T.tabSpan(index, count, T.NAME_TOP, T.NAME_BOTTOM)
  local x1 = r[1] + T.NAME_INSET
  if r[3] - x1 > 2 * T.NAME_HALF then
    local mid = (r[1] + r[3]) / 2
    return { mid - T.NAME_HALF, r[2], mid + T.NAME_HALF, r[4] }
  end
  return { x1, r[2], r[3], r[4] }
end

return T
