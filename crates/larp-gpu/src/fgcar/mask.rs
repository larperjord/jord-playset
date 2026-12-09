//! (Stand-in: see `super`.) No car mask is ever made.

use windows::Win32::Graphics::Direct3D12::{ID3D12GraphicsCommandList, ID3D12Resource};

#[allow(dead_code)]
pub(crate) struct Inputs<'a> {
    pub depth: &'a ID3D12Resource,
    pub vectors: &'a ID3D12Resource,
    pub render: [u32; 2],
    pub vectors_size: [u32; 2],
    pub vectors_scale: [f32; 2],
    pub depth_inverted: bool,
    pub reset: bool,
    pub shadow: bool,
    pub fov: f32,
}

pub(crate) struct Mask(());

impl Mask {
    pub(crate) fn new(_size: [u32; 2]) -> Result<Mask, String> {
        Err("the car fix is not in this build".into())
    }

    pub(crate) fn size(&self) -> [u32; 2] {
        [0, 0]
    }

    pub(crate) fn record(&mut self, _list: &ID3D12GraphicsCommandList, _f: &Inputs) -> Result<&ID3D12Resource, String> {
        Err("the car fix is not in this build".into())
    }
}
