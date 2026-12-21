//! The first-person crosshair (`larp_hle::crosshair`): a small white dot
//! with a dark rim, drawn in output pixels (not design units) so it stays
//! sharp. Its size follows the output's height, about 0.4% of it, so it
//! looks the same at every resolution. `larp-gpu` centres it on the picture
//! and blends it with the other overlays.

use crate::canvas::Picture;

/// The white dot's alpha (of 255): about 80%.
pub const DOT_ALPHA: u8 = 204;
/// The dark rim's alpha, enough to keep the dot visible on a bright sky.
pub const RIM_ALPHA: u8 = 140;

/// The crosshair's sizes, in output pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crosshair {
    /// The side of the white square.
    pub dot: u32,
    /// The width of the dark rim on each side of it.
    pub rim: u32,
}

impl Crosshair {
    /// For an output `height` pixels tall: a 2-pixel dot with a 1-pixel rim
    /// at 1080 lines, growing with the height.
    pub fn for_height(height: u32) -> Self {
        let unit = height as f32 / 1080.0;
        Self {
            dot: ((2.0 * unit).round() as u32).clamp(2, 64),
            rim: (unit.round() as u32).clamp(1, 32),
        }
    }

    /// The side of the whole picture: the dot and its rim.
    pub fn side(self) -> u32 {
        self.dot + 2 * self.rim
    }

    /// The picture: premultiplied white in the middle, premultiplied black
    /// around it, and the rim's four corners left clear so the outline
    /// reads as round rather than square.
    pub fn draw(self) -> Picture {
        let side = self.side();
        let count = side as usize * side as usize;
        let mut pixels = vec![[0u8; 3]; count];
        let mut alpha = vec![0u8; count];
        let inside = |v: u32| v >= self.rim && v < self.rim + self.dot;
        for y in 0..side {
            for x in 0..side {
                let i = y as usize * side as usize + x as usize;
                if inside(x) && inside(y) {
                    pixels[i] = [DOT_ALPHA; 3];
                    alpha[i] = DOT_ALPHA;
                } else if inside(x) || inside(y) {
                    // Black stays 0 premultiplied.
                    alpha[i] = RIM_ALPHA;
                }
            }
        }
        Picture { width: side, height: side, pixels, alpha, corner: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_height_at_about_four_tenths_of_a_percent() {
        for (height, dot, rim, side) in [(720, 2, 1, 4), (1080, 2, 1, 4), (1440, 3, 1, 5), (2160, 4, 2, 8)] {
            let c = Crosshair::for_height(height);
            assert_eq!((c.dot, c.rim, c.side()), (dot, rim, side), "{height}");
        }
        for height in [1440, 2160] {
            let share = Crosshair::for_height(height).side() as f32 / height as f32;
            assert!((0.003..=0.005).contains(&share), "{height}: {share}");
        }
        // Bounded at both ends.
        assert_eq!(Crosshair::for_height(0), Crosshair { dot: 2, rim: 1 });
        assert!(Crosshair::for_height(u32::MAX).side() <= 128);
    }

    #[test]
    fn white_dot_with_a_dark_rim_and_clear_corners() {
        // 1440 lines: a 3-pixel dot in a 1-pixel rim.
        let p = Crosshair::for_height(1440).draw();
        assert_eq!((p.width, p.height), (5, 5));
        assert_eq!((p.pixels.len(), p.alpha.len()), (25, 25));
        let at = |x: usize, y: usize| (p.pixels[y * 5 + x], p.alpha[y * 5 + x]);
        assert_eq!(at(2, 2), ([DOT_ALPHA; 3], DOT_ALPHA));
        assert_eq!(at(1, 1), ([DOT_ALPHA; 3], DOT_ALPHA));
        assert_eq!(at(0, 2), ([0; 3], RIM_ALPHA));
        assert_eq!(at(2, 4), ([0; 3], RIM_ALPHA));
        for (x, y) in [(0, 0), (4, 0), (0, 4), (4, 4)] {
            assert_eq!(at(x, y), ([0; 3], 0), "corner {x},{y}");
        }
        // 2160 lines: 16 dot pixels, 32 rim pixels, four clear 2 x 2 corners.
        let p = Crosshair::for_height(2160).draw();
        assert_eq!(p.width, 8);
        assert_eq!(p.alpha.iter().filter(|&&a| a == DOT_ALPHA).count(), 16);
        assert_eq!(p.alpha.iter().filter(|&&a| a == RIM_ALPHA).count(), 32);
        assert_eq!(p.alpha.iter().filter(|&&a| a == 0).count(), 16);
        // Premultiplied: no colour without alpha.
        assert!(p.pixels.iter().zip(&p.alpha).all(|(rgb, &a)| rgb.iter().all(|&v| v <= a)));
    }
}
