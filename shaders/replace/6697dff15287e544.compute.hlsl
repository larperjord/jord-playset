// Origin: VODKA fork (skuza-oss), shaders/replace/6697dff15287e544.compute.hlsl, commit c0014e1. License GPL-3.0.
// 6697dff15287e544, compute: volumetric froxel light-march (VOL_TILE_STRIDE = 16u). The stub for e71c92f2a86c8760 is ours
// (VODKA's header names it with stride 24u but ships no stub). The layout include is stated here so the
// build (which looks for it in the .hlsl itself) compiles both heap sizes.
#include "view_heap_layout.hlsli"
#define VOL_TILE_STRIDE 16u
#include "volumetric_froxel_march.hlsli"
