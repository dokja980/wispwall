//! Pixel-format helpers shared by the presenters.
//!
//! Kept free of any Windows API so the conversions are unit tested on every
//! platform.

/// Byte order of a 32-bit frame buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelOrder {
    /// R, G, B, A: what the GIF decoder produces.
    Rgba,
    /// B, G, R, X: what Media Foundation produces for `MFVideoFormat_RGB32`,
    /// and the memory layout of a 32-bit Windows DIB.
    Bgra,
}

/// Convert one frame into the BGRX layout of a 32-bit Windows DIB, forcing
/// the unused fourth byte to opaque. `destination` must be at least as long
/// as `source`; only whole pixels are converted.
pub fn to_dib(source: &[u8], order: PixelOrder, destination: &mut [u8]) {
    let pixels = source.chunks_exact(4).zip(destination.chunks_exact_mut(4));
    match order {
        PixelOrder::Rgba => {
            for (src, dst) in pixels {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = 255;
            }
        }
        PixelOrder::Bgra => {
            for (src, dst) in pixels {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = 255;
            }
        }
    }
}

/// Convert a BGRA frame to RGBA (for image encoders).
pub fn bgra_to_rgba(source: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(source.len());
    for pixel in source.chunks_exact(4) {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_is_swizzled_into_a_bgr_dib() {
        let rgba = [10, 20, 30, 0, 40, 50, 60, 7];
        let mut dib = [0u8; 8];
        to_dib(&rgba, PixelOrder::Rgba, &mut dib);
        assert_eq!(dib, [30, 20, 10, 255, 60, 50, 40, 255]);
    }

    #[test]
    fn bgra_is_kept_as_is_with_opaque_alpha() {
        // Media Foundation RGB32 is already in DIB order; swapping it again
        // would turn red video into blue video.
        let bgra = [30, 20, 10, 0, 60, 50, 40, 9];
        let mut dib = [0u8; 8];
        to_dib(&bgra, PixelOrder::Bgra, &mut dib);
        assert_eq!(dib, [30, 20, 10, 255, 60, 50, 40, 255]);
    }

    #[test]
    fn bgra_converts_to_rgba_for_encoders() {
        assert_eq!(bgra_to_rgba(&[30, 20, 10, 0]), vec![10, 20, 30, 255]);
    }

    #[test]
    fn a_partial_trailing_pixel_is_ignored() {
        let mut dib = [1u8; 6];
        to_dib(&[1, 2, 3, 4, 5, 6], PixelOrder::Bgra, &mut dib);
        assert_eq!(&dib[..4], &[1, 2, 3, 255]);
        assert_eq!(&dib[4..], &[1, 1]);
    }
}
