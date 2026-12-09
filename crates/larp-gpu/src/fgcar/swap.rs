//! (Stand-in: see `super`.) FSR 3.1's passes are never swapped.

use windows::Win32::Graphics::Direct3D12::ID3D12Device;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wanted {
    pub(crate) car: bool,
    pub(crate) edge: bool,
}

impl Wanted {
    pub(crate) fn any(self) -> bool {
        self.car || self.edge
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Passes {
    pub(crate) disocclusion: bool,
    pub(crate) interpolation: bool,
}

/// Makes the context with `f`, patching nothing.
pub(crate) fn creating<T>(_device: &ID3D12Device, _inverted: bool, _wanted: Wanted, f: impl FnOnce() -> T) -> (T, Passes) {
    (f(), Passes::default())
}
