**Base: VODKA [v0.8.1](https://github.com/skuza-oss/vodka/releases/tag/v0.8.1)** (by skuza, commit `da4549a`)

**2.0.0 moves the playset from the LarpCity v1.3.1 base to VODKA 0.8.1.** If you prefer the old base,
[v1.0.4](https://github.com/larperjord/jord-playset/releases/tag/playset-v1.0.4) stays available, and the 1.x
source is on the [`larpcity-1.x`](https://github.com/larperjord/jord-playset/tree/larpcity-1.x) branch.

**The defaults are my own play settings, for an RX 9070 XT (16 GB) at 2560x1440.** On other hardware, change
these in `user.env` or F10: the resolution (`LARP_RESOLUTION`), the card budget (`PLAYSET_CARD_BUDGET_MB`),
frame generation and the frame-rate cap. The README explains each one.

## Why the move
On my RX 9070 XT at 1440p, native FSR, frame generation off, in one benchmark scene, this build ran at 45.9 fps
and the 1.0.4 build at 39.8 fps. That's one run each, so call it about 15% faster. Glass and window reflections
that are missing in the 1.0.4 build are there.

## What's in it
VODKA 0.8.1 plus:
- The F10 frame-rate cap holds, and 120 and 240 are offered (LarpCity #3563).
- 16x anisotropic filtering floor (larp-winner, via SousaTrashBin).
- FSR 4 frame generation on AMD's own frame-generation swap chain (SousaTrashBin), and F9 counts its frames.
- HUD-less frame generation: the HUD no longer gets smeared into generated frames (from LarpCity).
- Minimap zoom rows in F10 (from 1.x).
- A fix for night window lights flickering on AMD (BUZZARDGTA, VODKA PR #4360).
- Whole geometry on 14 GB+ cards (Vezlin1), switched off in the playset's defaults to save video memory.

## Known problems
- **Video memory builds up.** On my RX 9070 XT, video memory climbs during play. Without the playset's memory
  settings, the frame rate collapsed after about 20 minutes in the city, until I restarted the game. This is
  upstream [VODKA issue #4053](https://github.com/skuza-oss/vodka/issues/4053) and isn't fixed in 0.8.1. The
  defaults set a lower card budget (`--card-budget 13400`, about 0.7 GB under the 14.1 GB my card reports) and VODKA's copy
  slab limit to delay it. In one 80-minute session on my card with those two settings, video memory stayed between
  11.6 and 12.8 GB and the frame rate didn't collapse. The cost was distant textures being thinned for part of
  the session. That's one session on one card, not a fix.
- One AMD driver hang was seen during testing.
- The night window flicker fix is included but I haven't checked it at night yet. Its author tested it on an
  RX 9070 XT (VODKA PR #4360). `LARP_WINDOW_FENCE=0` in `user.env` turns it off.
- VODKA calls its Radeon support experimental, and I've only played this on an RX 9070 XT.

## Install
A complete portable folder; you don't need VODKA's own zip.
1. Extract **`jords-playset-v2.0.0-windows-amd.zip`** (Unblock it in Properties first) to a folder outside
   the game's folder.
2. In that folder, get the runtimes: `powershell -ExecutionPolicy Bypass -File scripts\get-runtimes.ps1 -Components D3D12,FSR`
   (VODKA's downloader: Direct3D 12 Agility SDK and AMD FidelityFX, checked by hash).
3. Run `configure.cmd`, pick your unpacked game folder, then start `play.cmd`.

The first start compiles every shader (once, slow). **Coming from 1.x:** use a new folder and copy your saves
from `Larp\data\7952987A\saves` (keep a backup). The 1.x shader cache can't be reused.

Needs a processor with AVX2 (x86-64-v3), as VODKA's own builds do.

## SHA-256
    7A88057FA28294966F5106BE669B2647B817860E15A58B6C059BFC63A86B2C06  jords-playset-v2.0.0-windows-amd.zip
    9651B5794238E3CC48DC92EB5796E507273A6854929BC658237DF80ECCBA24D1  vodka.exe (inside the zip)
