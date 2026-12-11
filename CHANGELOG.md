# Changelog

What changed in each Jord's Playset release. LarpCity's own changes are in its
[releases](https://github.com/larpcity/larp/releases).

## v1.0.2 (2026-12-12), on LarpCity v1.3.1-amd-rc.3

Ported from [VODKA](https://github.com/skuza-oss/vodka) (skuza, GPL-3.0), which carried most of them from
larpcity and larp upstream. Only the parts that apply on AMD; VODKA itself is NVIDIA-only.

- Phone camera photos are no longer all black on AMD (VODKA 0.3.2): the picture is taken to a copy-source
  state for the copy the game reads it through.
- No more red/blue/purple outlines along water edges (larpcity #1816 by hasmangreg and ivorycrayon;
  `LARP_ALIAS_OVERLAP_LIMIT=0` turns it off).
- Fast mouse turns keep full motion vectors for FSR: the game's ~330°/s camera turn limit between frames is
  removed (SAS CNF launcher 1.4.2 by SASKOMANDO, larpcity #3362; `LARP_TURN_LIMIT=1` keeps the limit).
- Crash and correctness fixes from larp upstream: #5466, #5473, #5488, #5490, #5504, #5522 (stale fog and
  cloud patches in open sky), and larpcity #3531 (water patch culling shader).
- Makeup and other colour layers in mirrors and close-ups render right on AMD (larpcity #3260/#3261 by
  SousaTrashBin).
- DirectStorage requests keep their file open until they finish (larp #5461).
- New F10 Display rows **Depth of field** and **Heat haze** (both on by default; take effect on the next start;
  `LARP_DEPTH_OF_FIELD=0`, `LARP_HEAT_HAZE=0`). From VODKA, after Darner / TrustNo1 and VIda. The first start
  after updating recompiles the shaders once.
- CPU-side speedups from VODKA: fewer redundant buffer bindings, lock-free checks for already-made host copies,
  cheaper lookups in the mip, queue and descriptor code.
- VODKA's shader optimiser and fast-math, **on by default** in the playset (`LARP_SHADER_OPT=vodka` in
  `playset.env`; `LARP_SHADER_OPT=` in `user.env` turns it off). It gets its own shader-cache keys, so the first
  start with it builds every shader again. On an RX 9070 XT the first test
  went from about 31 to about 38 fps at the same spot, with the GPU wait per frame down from ~6 ms to ~2.4 ms.
  It is new on AMD: AMD's compiler failed on one optimised shader, which is left out safely. Its guards against
  red smoke and water-foam artefacts are included; VODKA's fast fract shortcut is not.
- Starting settings: imposter quality back to the game's own (the settings I play with). Only for new installs.

## v1.0.1 (2026-12-10), on LarpCity v1.3.1-amd-rc.3

- PlayStation touchpad: map pan and pinch only by default (`LARP_DS_TOUCHPAD=map`), no accidental d-pad swipes while playing. A press still opens the map.
- Starting settings: both minimap zooms at 3x (normal and expanded).
- Updated 2026-12-11, starting settings for sharper distance (new installs only; an existing `settings.ini` is
  never changed): upscaler sharpening 0.3 → 0.6, imposter quality ultra, texture distance (distant) 4, texture
  upgrades a frame 10, texture level bias -0.5. Object detail distance and tree quality stay at the game's own:
  raising them cost about a third of the fps.

## v1.0.0 (2026-12-10), on LarpCity v1.3.1-amd-rc.3

Shader cache: expect the shaders to compile again on the first start after switching from plain LarpCity
(10-30 minutes; the playset's shader translation differs, for the tree outline fix). After that, each playset
release says what it does to the cache.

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
