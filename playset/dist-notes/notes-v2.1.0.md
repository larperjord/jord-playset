**Base: VODKA v0.9.2** (by skuza, commit `330ec30`), the last version of VODKA

**2.1.0 moves the playset from VODKA 0.8.1 to 0.9.2**, with my settings as the defaults, for an RX 9070 XT (16 GB) at
2560x1440. I go for visual fidelity at a stable, playable frame rate: native resolution, no upscaling (FSR only does
the anti-aliasing), with 2x frame generation. On other hardware, change the rows the README lists under "Change the defaults".

**I've benchmarked this version but not played it for hours yet.** Keep your 2.0.2 folder until you're happy with it.

**Any fps number of mine counts real, rendered frames only**, at native resolution with 2x frame generation on.
Generated frames are not counted, so about twice as many reach the screen.

## What's new
- **Everything in VODKA 0.9.0, 0.9.1 and 0.9.2.** The full list is in `VODKA-CHANGELOG.md`. What matters most to me: faster
  texture streaming while driving, fixes for dark tiles in local shadows and for light rings on concrete roads, and
  DualSense support (adaptive triggers, haptics, light bar, speaker, button remapping).
- **Faster than my own VODKA 0.9.0 build** (never released) in one benchmark scene: 43-44 against 38-39 fps standing
  still, and 45 against 39-40 fps while turning the camera, two runs each, with no errors in the logs. I haven't
  measured it against 2.0.2.
- **Phone photos in HDR** should no longer look washed out. `LARP_PHONE_PHOTO_SDR=0` in `user.env` turns the fix off.
- **Four of my additions gave way to VODKA's own:** the frame-rate cap, 16x anisotropic filtering, the priority for render
  targets and the night window flicker fix. `LARP_ANISOTROPY` and `LARP_RESIDENCY_TARGETS` no longer do anything.
- Starting settings: minimap zoom 1.75x, and 2.5x for the expanded map.

## Known problems
- **The frame rate can halve for the rest of a session**, after F10 changes that remake the renderer (upscaler mode,
  motion blur) or when the card's memory fills up. A restart clears it. The cause isn't proven, and I don't know yet
  whether 0.9.2 changes anything about it.
- **Video memory can build up** over a session.
- One AMD driver hang was seen on 2026-12-20, on the 0.8.1 base.
- First person: locked dialogue scenes that aren't real cutscenes still show first person.

## Install
A complete portable folder; you don't need VODKA's own files.
1. Extract **`jords-playset-v2.1.0-windows-amd.zip`** (Unblock it in Properties first) to a folder outside
   the game's folder.
2. In that folder, get the runtimes: `powershell -ExecutionPolicy Bypass -File scripts\get-runtimes.ps1 -Components D3D12,FSR`
   (VODKA's downloader: Direct3D 12 Agility SDK and AMD FidelityFX, checked by hash).
3. Run `configure.cmd`, pick your unpacked game folder, then start `play.cmd`.

**Upgrading from 2.0.x:** back up `data\` first. Delete the old `shader-replace\` folder, then extract the zip over your
install, so its `JordsPlayset` folder lands on yours (`cache\`, `data\`, `user.env` and `bindings.ini` aren't in the
zip and stay). Your own `settings.ini` is kept, so the new starting settings only apply to new installs. The first
start updates the shader cache.

**Let the first start finish.** It prepares about 100,000 shader pipelines behind a progress bar, on an upgrade too. That
took 3 to 16 minutes in my tests of different versions, and much longer once when the PC was short of memory (VODKA
then works with two threads only). Close other programs first.

Needs a processor with AVX2 (x86-64-v3), as VODKA's own builds do.

## SHA-256
    91B0F34CE10BBFFD98500960FF8BBEADA9853776E8EF4ED94F49E3F88B1739DD  jords-playset-v2.1.0-windows-amd.zip
    A3144C76B949DE6492EBA2529D7EB4DCB4E637993DC69CE5BC6D2BA792A6DCD6  vodka.exe (inside the zip)
