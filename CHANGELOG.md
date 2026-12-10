# Changelog

What changed in each Jord's Playset release. LarpCity's own changes are in its
[releases](https://github.com/larpcity/larp/releases).

## v1.0.0 (2026-12-10), on LarpCity v1.3.1-amd-rc.3

Shader cache: **FULL** the first time you switch from plain LarpCity (the tree outline fix and the 16x
filtering change translated shaders). After that, a playset update says what it does to the cache.

First release.

**Own:**
- HUD-less FSR frame generation where the game's last pass grades a picture the HUD is already in: the HUD
  is no longer morphed into generated frames (phone, HUD text, world icons). `LARP_FG_HUDLESS=0` turns it off.
- Minimap zoom: two F10 rows (normal and expanded), 0.75x to 3x.
- Map cursor: the mouse is captured again as soon as the map closes; a controller press hands the map cursor
  back to the game.
- The performance overlay counts the frames AMD's swap chain generates.
- Starting F10 settings for new installs (an existing install keeps its own).
- `bin\playset.env`: the playset's default switches, read before your `user.env`.

**From other forks:**
- FSR 4 frame generation on AMD's frame-generation swap chain, Anti-Lag 2 frame-generation markers, FSR Ray
  Regeneration (off): SousaTrashBin.
- Tree outline fix on AMD: bobjoe400.
- FSR texture mip bias: egemego.
- 16x anisotropic filtering floor: larp-winner.
- AMD driver crash workarounds: Jaxe.
- Longest-first recording order and async compute with extra recording threads: harp.

**Known issues:** scrolling HUD text (phone) moves at the game's real frame rate under frame generation. Area
name popups show only on the first visit, as in the game. Both are being looked at.
