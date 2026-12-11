//! Ported from VODKA (github skuza-oss/vodka v0.5.5, `crates/larp-shader/src/emit/postfx.rs`,
//! GPL-3.0), which ported it from Darner (crates/darner-shader/src/emit/postfx.rs, GPL-3.0,
//! TrustNo1, git.gtahub.st/trustno1/Darner, release v2026.12.04.01). Darner ported it from VIda
//! (`victory-shader`'s `emit`). The matchers are Darner's and VODKA's, shape for shape and
//! constant for constant. Only depth of field and heat haze are ported: this fork leaves the
//! vignette and the screen gradient out another way (`larp_hle::screenfx`, the time-of-day
//! values), so VODKA's vignette and gradient strips are not here. larp's own additions, kept: a
//! program a code rule by hash applies to ([`super::by_hash`]) is left as it is (the rule is
//! keyed by the code as stored, which a strip would change), and the strips are put back when
//! the translation unwinds.
//!
//! The screen effects left out at the settings' request (each kept unless asked): depth of
//! field (the `F10` `depth_of_field` row, `LARP_DEPTH_OF_FIELD=0`: the circle of confusion each
//! depth of field program works out is made 0), and heat haze (`heat_haze`,
//! `LARP_HEAT_HAZE=0`: takes the built-in zero-heat-haze skip path in
//! `PS_EarlyComposite_HeatHaze_*` and `CS_*ApplyDiffusionInScattering_HeatHaze` while keeping
//! atmospheric in-scattering intact). `larp-gpu`'s `shader_cache` takes them from the settings
//! and sets them around each translation ([`with_postfx_strips`]).
//!
//! The console code is patched before translation, and only where a program has exactly the
//! shape looked for; any other is left as it is. Without a strip asked ([`Strips::any`])
//! nothing here changes a program, so this file is a scoped source (`crate::scoped_sources`):
//! only the cache keys of the programs a strip changes take it (`larp-gpu` `shader_cache`
//! `postfx_key`, [`postfx_source`]).

use super::Container;
use crate::dxbc::FourCC;
use crate::gfx10::{self, Fields, Operand};
use crate::native::{HwStage, NativeProgram};

/// Which effects a translation leaves out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Strips {
    pub dof: bool,
    pub heat_haze: bool,
}

impl Strips {
    pub fn any(self) -> bool {
        self != Strips::default()
    }
}

thread_local! {
    /// What this thread's translations leave out.
    static STRIPS: std::cell::Cell<Strips> = const {
        std::cell::Cell::new(Strips {
            dof: false,
            heat_haze: false,
        })
    };
}

/// Runs `f` with `strips` left out of what it translates. The strips before
/// are put back when `f` returns or unwinds.
pub fn with_postfx_strips<R>(strips: Strips, f: impl FnOnce() -> R) -> R {
    struct Restore(Strips);
    impl Drop for Restore {
        fn drop(&mut self) {
            STRIPS.set(self.0);
        }
    }
    let _restore = Restore(STRIPS.replace(strips));
    f()
}

/// This file's text: part of the cache key of each program a strip changes, and of no other
/// (`larp-gpu` `shader_cache` `postfx_key`).
pub fn postfx_source() -> &'static str {
    crate::SCOPED_POSTFX
}

/// Depth of field (`LARP_DEPTH_OF_FIELD=0`): the programs that need a pixel's
/// circle of confusion work it out inline and end with a clamp to 23 pixels,
/// `v_med3_f32 coc, x, low, 23.0`, `low` being -23.0 (`s_mov_b32 low, -23.0`
/// earlier) or, where one side only is wanted, 0. Each such clamp becomes
/// `v_mov_b32 coc, 0` and two `s_nop` (the same three dwords): everything is
/// in focus. The branches that skip the sum already give 0. Seen in
/// `PS_CopyColorAndCoC`, `PS_DownsampleColorAndCoC`, the tile
/// classifications, the `DOFAware` temporal resolves and some composites.
fn dof_clamps(native: &NativeProgram) -> Vec<(usize, u32)> {
    const MAX: u32 = 0x41b8_0000; // 23.0
    const MIN: u32 = 0xc1b8_0000; // -23.0
    const LITERAL: u32 = 0xff;
    const ZERO: u32 = 0x80; // the inline constant 0
    const NOP: u32 = 0xbf80_0000;
    if !matches!(native.stage, HwStage::Ps | HwStage::Cs) {
        return Vec::new();
    }
    let Ok(insns) = gfx10::decode(&native.code) else {
        return Vec::new();
    };
    let mut lows: Vec<u32> = Vec::new();
    let mut out = Vec::new();
    for i in &insns {
        match *i.words.as_slice() {
            // s_mov_b32 s<d>, -23.0
            [w, MIN] if w & 0xff80_ffff == 0xbe80_03ff => lows.push((w >> 16) & 0x7f),
            // v_med3_f32, no abs, clamp or output modifiers
            [w0, w1, MAX] if w0 >> 8 == 0x00d5_5700 && w1 >> 27 == 0 => {
                let (low, high) = ((w1 >> 9) & 0x1ff, (w1 >> 18) & 0x1ff);
                if high == LITERAL && (low == ZERO || lows.contains(&low)) {
                    let mov = 0x7e00_0200 | ((w0 & 0xff) << 17) | ZERO;
                    out.extend([(i.offset, mov), (i.offset + 4, NOP), (i.offset + 8, NOP)]);
                }
            }
            _ => {}
        }
    }
    out
}

/// Heat haze (`LARP_HEAT_HAZE=0`) in `PS_EarlyComposite_HeatHaze_*`: the
/// four early-composite variants (`Simple`, `Double`, and their `Downsample`
/// counterparts) test the heat-haze intensity constants at CB offset `0x118`,
/// preload the undistorted `(uv.x, uv.y)` into the export VGPRs, and guard
/// the entire 8-sample spherical-noise UV distortion block with
/// `s_cbranch_vccnz +rel16`. Turning that conditional branch into an
/// unconditional `s_branch +rel16` takes the shader's own built-in no-haze
/// fast path, exporting clean undistorted UVs while leaving the rest of the
/// early composite intact.
fn early_composite_heat_haze_branch(native: &NativeProgram) -> Option<(usize, u32)> {
    if native.stage != HwStage::Ps {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    insns.windows(11).find_map(|w| {
        let [load, wait, or, cmp, csel, mov_f, vcmp, mov_y, mov_x, andn2, branch] = w else {
            return None;
        };
        if load.name() != Some("s_buffer_load_dwordx2")
            || wait.name() != Some("s_waitcnt")
            || or.name() != Some("s_or_b32")
            || cmp.name() != Some("s_cmp_lg_u32")
            || csel.name() != Some("s_cselect_b32")
            || mov_f.name() != Some("v_mov_b32")
            || vcmp.name() != Some("v_cmp_eq_u32")
            || mov_y.name() != Some("v_mov_b32")
            || mov_x.name() != Some("v_mov_b32")
            || andn2.name() != Some("s_andn2_b64")
            || branch.name() != Some("s_cbranch_vccnz")
        {
            return None;
        }
        let Fields::Smem {
            data: Some(Operand::Scalar { dwords: 2, .. }),
            offset: 0x118,
            ..
        } = load.fields(native.wave64)
        else {
            return None;
        };
        let &[word] = branch.words.as_slice() else {
            return None;
        };
        let rel = word & 0xffff;
        if word >> 16 != 0xbf87 || rel == 0 || rel >= 0x8000 {
            return None;
        }
        Some((branch.offset, 0xbf82_0000 | rel))
    })
}

/// Heat haze (`LARP_HEAT_HAZE=0`) in `CS_ApplyDiffusionInScattering_HeatHaze`
/// and `CS_IndirectApplyDiffusionInScattering_HeatHaze`: both compute shaders
/// split lanes into a "no heat haze" `if` branch (`v_mov_b32 v<h>, 0;
/// s_waitcnt vmcnt(0)`) and a heat-haze `else` branch (`s_andn2_b64 exec,
/// s[save], exec; s_cbranch_execz +rel`) containing the 6-sample spherical
/// noise distortion guarded by the `1e-5` (`0x3727c5ac`) amplitude threshold,
/// followed by the atmospheric sky/in-scattering pass. Making every active
/// lane take the `if` branch (`s_and_saveexec_b64 s[d:d+1], vcc` ->
/// `s_mov_b64 s[d:d+1], exec`, or `v_cmpx_eq_u32 exec, 0, v<m>` -> `s_nop`)
/// zeros the haze factor, skips the entire heat-haze distortion & motion
/// perturbation block, preserves `vcc`, and leaves sky/atmosphere scattering
/// untouched.
fn scattering_heat_haze_guard(native: &NativeProgram) -> Option<(usize, u32)> {
    const THRESHOLD: u32 = 0x3727_c5ac; // 1e-5f heat-haze amplitude threshold
    const NOP: u32 = 0xbf80_0000;
    if native.stage != HwStage::Cs {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    let has_threshold = insns.iter().any(|i| {
        i.name() == Some("v_cmpx_lt_f32") && matches!(i.words.as_slice(), [_, THRESHOLD])
    });
    if !has_threshold {
        return None;
    }
    insns.windows(6).find_map(|w| {
        let [guard, skip_if, zero, wait, flip, skip_else] = w else {
            return None;
        };
        if skip_if.name() != Some("s_cbranch_execz")
            || skip_if.words.first().copied() != Some(0xbf88_0002)
            || zero.name() != Some("v_mov_b32")
            || !matches!(zero.words.as_slice(), &[z] if z & 0xfe01_ffff == 0x7e00_0280)
            || wait.name() != Some("s_waitcnt")
            || flip.name() != Some("s_andn2_b64")
            || skip_else.name() != Some("s_cbranch_execz")
        {
            return None;
        }
        let &[else_w] = skip_else.words.as_slice() else {
            return None;
        };
        let rel = else_w & 0xffff;
        if else_w >> 16 != 0xbf88 || rel < 0x100 || rel >= 0x8000 {
            return None;
        }
        let &[gw] = guard.words.as_slice() else {
            return None;
        };
        if guard.name() == Some("s_and_saveexec_b64") && gw & 0xff80_ffff == 0xbe80_246a {
            let sdst = (gw >> 16) & 0x7f;
            // s_mov_b64 s[sdst:sdst+1], exec (preserves vcc and keeps all active lanes in `if`)
            return Some((guard.offset, 0xbe80_047e | (sdst << 16)));
        }
        if guard.name() == Some("v_cmpx_eq_u32") && gw & 0xfffe_00ff == 0x7da4_0080 {
            // exec already equals the saved mask (from the prior s_mov_b64 s[save], exec)
            return Some((guard.offset, NOP));
        }
        None
    })
}

/// Heat haze patch for either early-composite pixel shaders or atmospheric
/// scattering compute shaders.
fn heat_haze_patch(native: &NativeProgram) -> Option<(usize, u32)> {
    early_composite_heat_haze_branch(native).or_else(|| scattering_heat_haze_guard(native))
}

/// Whether a code rule by hash applies to `native` on this host
/// ([`super::by_hash`]): such a program is left as it is, as the rule is
/// keyed by the code as stored, which a strip would change.
fn ruled(native: &NativeProgram) -> bool {
    super::by_hash::code_rules(&native.code).next().is_some()
}

/// Every word `strips` changes in `native`: byte offset and replacement.
/// All are found in the program as it was.
fn patches(native: &NativeProgram, strips: Strips) -> Vec<(usize, u32)> {
    let mut out = Vec::new();
    if !strips.any() || ruled(native) {
        return out;
    }
    if strips.dof {
        out.extend(dof_clamps(native));
    }
    if strips.heat_haze {
        out.extend(heat_haze_patch(native));
    }
    out
}

/// Patches `native` with what [`with_postfx_strips`] asks.
pub(super) fn apply(native: &mut NativeProgram) {
    let found = patches(native, STRIPS.get());
    for &(at, word) in &found {
        native.code[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
}

/// Which of `asked` change something in the program of `container`: one that works out a
/// circle of confusion, or one of the heat-haze programs.
pub fn postfx_strips_for(container: &[u8], asked: Strips) -> Strips {
    let none = Strips::default();
    if !asked.any() {
        return none;
    }
    // (cheap tests first: this is asked of every shader while an effect is left out)
    // (the names of the programs that work out a circle of confusion)
    const DOF: [&[u8]; 5] = [
        b"CoC",
        b"DOF",
        b"Composite",
        b"TileDownsample",
        b"Downsample8x8",
    ];
    let dof = asked.dof
        && container.len() <= 16_384
        && DOF
            .iter()
            .any(|n| container.windows(n.len()).any(|w| w == *n));
    let heat_haze = asked.heat_haze
        && container.len() <= 16_384
        && container.windows(8).any(|w| w == b"HeatHaze");
    if !dof && !heat_haze {
        return none;
    }
    let Ok(c) = Container::parse(container) else {
        return none;
    };
    let Some(dxil) = c.part(FourCC::DXIL) else {
        return none;
    };
    let Ok(programs) = crate::native_programs(dxil.data) else {
        return none;
    };
    // (a program a code rule applies to is left as it is: [`patches`])
    let has =
        |find: &dyn Fn(&NativeProgram) -> bool| programs.iter().filter(|p| !ruled(p)).any(find);
    Strips {
        dof: dof && has(&|p| !dof_clamps(p).is_empty()),
        heat_haze: heat_haze && has(&|p| heat_haze_patch(p).is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hand-written programs of the shapes looked for.
    const ENDPGM: u32 = 0xbf81_0000;
    const NOP: u32 = 0xbf80_0000;
    const WAIT: u32 = 0xbf8c_0000;
    const DOF: Strips = Strips {
        dof: true,
        heat_haze: false,
    };
    const HEAT_HAZE: Strips = Strips {
        dof: false,
        heat_haze: true,
    };
    const ALL: Strips = Strips {
        dof: true,
        heat_haze: true,
    };

    fn program(stage: HwStage, words: &[u32]) -> NativeProgram {
        NativeProgram {
            stage,
            wave64: true,
            vgprs: 64,
            layout: Vec::new(),
            used: Vec::new(),
            io: Default::default(),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    fn names(p: &NativeProgram, at: &[(usize, u32)]) -> Vec<&'static str> {
        let insns = gfx10::decode(&p.code).unwrap();
        at.iter()
            .map(|&(a, _)| {
                insns
                    .iter()
                    .find(|i| i.offset == a)
                    .unwrap()
                    .name()
                    .unwrap()
            })
            .collect()
    }

    /// `s_mov_b32 s8, -23.0` ; `v_med3_f32 v1, v2, s8, 23.0` ;
    /// `v_med3_f32 v7, v7, 0, 23.0` ; one from s9, which holds no -23.0.
    fn clamps() -> NativeProgram {
        #[rustfmt::skip]
        let words = [
            0xbe88_03ff, 0xc1b8_0000,
            0xd557_0001, 0x03fc_1102, 0x41b8_0000,
            0xd557_0007, 0x03fd_0107, 0x41b8_0000,
            0xd557_0002, 0x03fc_1302, 0x41b8_0000,
            ENDPGM,
        ];
        program(HwStage::Ps, &words)
    }

    /// `head`, then `skip` dwords of room for its branch to land in, then the end.
    fn padded(stage: HwStage, head: &[u32], skip: usize) -> NativeProgram {
        let mut words = head.to_vec();
        words.resize(words.len() + skip, NOP);
        words.push(ENDPGM);
        program(stage, &words)
    }

    /// The `PS_EarlyComposite_HeatHaze_*` guard: `s_buffer_load_dwordx2` at 0x118 ...
    /// `s_cbranch_vccnz +0x12a`.
    fn early_composite() -> NativeProgram {
        padded(
            HwStage::Ps,
            &[
                0xf424_0016,
                0xfa00_0118, // s_buffer_load_dwordx2 s[0:1], s[44:47], 0x118
                WAIT,
                0x8800_0100, // s_or_b32 s0, s0, s1
                0xbf07_8000, // s_cmp_lg_u32 s0, 0
                0x8500_80c1, // s_cselect_b32 s0, -1, 0
                0x7e0a_0200, // v_mov_b32 v5, s0
                0x7d84_0ac1, // v_cmp_eq_u32 vcc, -1, v5
                0x7e0a_0302, // v_mov_b32 v5, v2
                0x7e0e_0300, // v_mov_b32 v7, v0
                0x8aea_6a7e, // s_andn2_b64 vcc, exec, vcc
                0xbf87_012a, // s_cbranch_vccnz +0x12a
            ],
            0x12a,
        )
    }

    /// The `CS_ApplyDiffusionInScattering_HeatHaze` guard:
    /// `s_and_saveexec_b64 s[74:75], vcc`.
    fn scattering_direct() -> NativeProgram {
        padded(
            HwStage::Cs,
            &[
                0xbeca_246a, // s_and_saveexec_b64 s[74:75], vcc
                0xbf88_0002, // s_cbranch_execz +2
                0x7e12_0280, // v_mov_b32 v9, 0
                0xbf8c_3f70, // s_waitcnt vmcnt(0)
                0x8afe_7e4a, // s_andn2_b64 exec, s[74:75], exec
                0xbf88_015e, // s_cbranch_execz +0x15e
                0x7c22_24ff,
                0x3727_c5ac, // v_cmpx_lt_f32 exec, 1e-5, v18
            ],
            0x15e,
        )
    }

    /// The `CS_IndirectApplyDiffusionInScattering_HeatHaze` guard:
    /// `v_cmpx_eq_u32 exec, 0, v8`.
    fn scattering_indirect() -> NativeProgram {
        padded(
            HwStage::Cs,
            &[
                0x7da4_1080, // v_cmpx_eq_u32 exec, 0, v8
                0xbf88_0002, // s_cbranch_execz +2
                0x7e14_0280, // v_mov_b32 v10, 0
                0xbf8c_3f70, // s_waitcnt vmcnt(0)
                0x8afe_7e4a, // s_andn2_b64 exec, s[74:75], exec
                0xbf88_015d, // s_cbranch_execz +0x15d
                0x7c22_26ff,
                0x3727_c5ac, // v_cmpx_lt_f32 exec, 1e-5, v19
            ],
            0x15d,
        )
    }

    #[test]
    fn the_circle_of_confusion_clamps_become_zero() {
        let mut p = clamps();
        let found = patches(&p, DOF);
        assert_eq!(
            found,
            [
                (8, 0x7e02_0280),
                (12, NOP),
                (16, NOP),
                (20, 0x7e0e_0280),
                (24, NOP),
                (28, NOP)
            ]
        );
        assert!(patches(&p, HEAT_HAZE).is_empty());
        with_postfx_strips(DOF, || apply(&mut p));
        assert_eq!(names(&p, &[found[0], found[3]]), ["v_mov_b32"; 2]);
    }

    #[test]
    fn nothing_is_stripped_from_what_is_no_container() {
        assert_eq!(postfx_strips_for(b"CoC", ALL), Strips::default());
        assert_eq!(
            postfx_strips_for(b"PS_EarlyComposite_HeatHaze_Simple", ALL),
            Strips::default()
        );
    }

    #[test]
    fn nothing_changes_without_a_strip() {
        for mut p in [
            clamps(),
            early_composite(),
            scattering_direct(),
            scattering_indirect(),
        ] {
            let original = p.code.clone();
            assert!(patches(&p, Strips::default()).is_empty());
            // Neither outside any scope (this thread's default) nor inside one that asks nothing.
            apply(&mut p);
            with_postfx_strips(Strips::default(), || apply(&mut p));
            assert_eq!(p.code, original);
        }
        let none = Strips::default();
        assert_eq!(postfx_strips_for(b"Composite CoC DOF HeatHaze", none), none);
    }

    #[test]
    fn each_strip_patches_only_its_own_shape() {
        // (the matchers of one effect find nothing in another's program)
        assert!(patches(&clamps(), Strips { dof: false, ..ALL }).is_empty());
        for p in [early_composite(), scattering_direct(), scattering_indirect()] {
            assert!(patches(&p, Strips { heat_haze: false, ..ALL }).is_empty());
        }
        // The same programs, a stage they do not run at: nothing.
        let mut vs_clamps = clamps();
        vs_clamps.stage = HwStage::Vs;
        let mut cs_early = early_composite();
        cs_early.stage = HwStage::Cs;
        let mut ps_direct = scattering_direct();
        ps_direct.stage = HwStage::Ps;
        let mut ps_indirect = scattering_indirect();
        ps_indirect.stage = HwStage::Ps;
        for p in [vs_clamps, cs_early, ps_direct, ps_indirect] {
            assert!(patches(&p, ALL).is_empty());
        }
    }

    #[test]
    fn the_strips_are_put_back() {
        let mut p = clamps();
        let original = p.code.clone();
        with_postfx_strips(ALL, || {
            assert_eq!(STRIPS.get(), ALL);
            apply(&mut p);
        });
        assert_eq!(
            p.code
                .chunks(4)
                .zip(original.chunks(4))
                .filter(|(a, b)| a != b)
                .count(),
            6
        );
        assert_eq!(STRIPS.get(), Strips::default());
        // Put back when the translation unwinds too.
        let unwound = std::panic::catch_unwind(|| {
            with_postfx_strips(ALL, || -> usize { panic!("a translation that panics") })
        });
        assert!(unwound.is_err());
        assert_eq!(STRIPS.get(), Strips::default());
        // And nested: the outer strips again after the inner scope.
        with_postfx_strips(DOF, || {
            with_postfx_strips(HEAT_HAZE, || assert_eq!(STRIPS.get(), HEAT_HAZE));
            assert_eq!(STRIPS.get(), DOF);
        });
    }

    #[test]
    fn heat_haze_guards_skip_only_when_asked() {
        // EarlyComposite_HeatHaze guard: s_cbranch_vccnz +0x12a -> s_branch +0x12a.
        let mut ps = early_composite();
        assert!(patches(&ps, Strips { heat_haze: false, ..ALL }).is_empty());
        let found = patches(&ps, HEAT_HAZE);
        assert_eq!(found, [(44, 0xbf82_012a)]);
        with_postfx_strips(HEAT_HAZE, || apply(&mut ps));
        assert_eq!(names(&ps, &found), ["s_branch"]);

        // CS_ApplyDiffusionInScattering_HeatHaze guard: s_and_saveexec_b64 s[74:75], vcc -> s_mov_b64 s[74:75], exec.
        let mut cs_direct = scattering_direct();
        assert!(patches(&cs_direct, Strips { heat_haze: false, ..ALL }).is_empty());
        let found = patches(&cs_direct, HEAT_HAZE);
        assert_eq!(found, [(0, 0xbeca_047e)]);
        with_postfx_strips(HEAT_HAZE, || apply(&mut cs_direct));
        assert_eq!(names(&cs_direct, &found), ["s_mov_b64"]);

        // CS_IndirectApplyDiffusionInScattering_HeatHaze guard: v_cmpx_eq_u32 exec, 0, v8 -> s_nop.
        let mut cs_indirect = scattering_indirect();
        assert!(patches(&cs_indirect, Strips { heat_haze: false, ..ALL }).is_empty());
        let found = patches(&cs_indirect, HEAT_HAZE);
        assert_eq!(found, [(0, NOP)]);
        with_postfx_strips(HEAT_HAZE, || apply(&mut cs_indirect));
        assert_eq!(names(&cs_indirect, &found), ["s_nop"]);
    }

    #[test]
    #[ignore = "requires LARP_TEST_HEATHAZE_DIR with unpacked game .cdxil containers"]
    fn heat_haze_containers_validate_with_dxil() {
        let dir = std::env::var("LARP_TEST_HEATHAZE_DIR")
            .expect("set LARP_TEST_HEATHAZE_DIR to a directory of .cdxil containers");
        let path = super::super::validator::Validator::default_path()
            .expect("dxil.dll not found via Windows SDK default_path");
        let mut validator =
            super::super::validator::Validator::load(Some(&path)).expect("load dxil.dll");
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("read_dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "cdxil"))
            .collect();
        entries.sort_by_key(|e| e.file_name());
        let mut matched = 0usize;
        let mut skipped = 0usize;
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let bytes = std::fs::read(entry.path()).expect("read container");
            let strips = postfx_strips_for(&bytes, HEAT_HAZE);
            if strips.heat_haze {
                matched += 1;
                let base = super::super::translate(&bytes).expect("baseline translate");
                let mut patched = with_postfx_strips(HEAT_HAZE, || {
                    super::super::translate(&bytes).expect("patched translate")
                });
                assert_ne!(base.dxil, patched.dxil, "{name}: patch did not change DXIL");
                validator
                    .validate(&mut patched.dxil)
                    .unwrap_or_else(|e| panic!("{name}: dxil.dll validation failed: {e}"));
                eprintln!(
                    "VALIDATED {name}: base={}B -> patched={}B (dxil.dll OK)",
                    base.dxil.len(),
                    patched.dxil.len()
                );
            } else {
                skipped += 1;
                eprintln!("SKIPPED   {name}: heat_haze=false");
            }
        }
        assert_eq!(matched, 6, "expected 6 matched HeatHaze containers");
        assert_eq!(skipped, 3, "expected 3 skipped HeatHaze mask containers");
    }
}
