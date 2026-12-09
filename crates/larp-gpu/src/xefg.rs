//! Stand-in for SousaTrashBin/larp's XeSS frame generation (Intel's swap
//! chain). Not in this build: always off.

pub(crate) fn on() -> bool {
    false
}

pub(crate) fn by_variable() -> bool {
    false
}

pub(crate) fn generating_named() -> bool {
    false
}

pub(crate) fn requested() -> bool {
    false
}

pub(crate) fn shown_per_frame() -> u32 {
    0
}

pub(crate) fn why_not_live() -> String {
    "XeSS Frame Generation is not in this build".into()
}
