//! Stand-in for SousaTrashBin/larp's FSR 3.1 frame-generation car fix
//! (`LARP_FG_CAR_FIX`). It patches FSR 3.1's own passes and needs AMD's
//! FidelityFX shader sources built in; with AMD's frame-generation swap
//! chain (FSR 4) it does nothing, so this build leaves it out: always off.

pub(crate) mod mask;
pub(crate) mod swap;

pub(crate) fn shadow_on() -> bool {
    false
}

pub(crate) fn wanted() -> swap::Wanted {
    swap::Wanted { car: false, edge: false }
}
