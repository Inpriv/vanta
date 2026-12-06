use image::RgbaImage;
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// Composes a front-facing character from a 64x64 skin so the launcher can
/// preview it without a 3D renderer. Legacy 64x32 skins mirror their limbs.
pub fn character(skin: &[u8]) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let image = image::load_from_memory(skin).ok()?.to_rgba8();
    if image.width() != 64 || (image.height() != 64 && image.height() != 32) {
        return None;
    }
    let mut out = RgbaImage::new(16, 32);
    let copy = |dst: &mut RgbaImage, sx: u32, sy: u32, w: u32, h: u32, dx: u32, dy: u32| {
        for y in 0..h {
            for x in 0..w {
                let px = image.get_pixel(sx + x, sy + y);
                dst.put_pixel(dx + x, dy + y, *px);
            }
        }
    };
    copy(&mut out, 8, 8, 8, 8, 4, 0); // head
    copy(&mut out, 20, 20, 8, 12, 4, 8); // body
    copy(&mut out, 44, 20, 4, 12, 0, 8); // right arm
    if image.height() == 64 {
        copy(&mut out, 36, 52, 4, 12, 12, 8); // left arm
        copy(&mut out, 20, 52, 4, 12, 8, 20); // left leg
    } else {
        copy(&mut out, 4, 20, 4, 12, 12, 8);
        copy(&mut out, 4, 20, 4, 12, 8, 20);
    }
    copy(&mut out, 4, 20, 4, 12, 4, 20); // right leg
    let scaled = image::imageops::resize(&out, 64, 128, image::imageops::FilterType::Nearest);
    Some(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        scaled.as_raw(),
        scaled.width(),
        scaled.height(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skin(width: u32, height: u32) -> Vec<u8> {
        let image = RgbaImage::from_pixel(width, height, image::Rgba([90, 120, 200, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).expect("encode");
        png.into_inner()
    }

    #[test]
    fn renders_modern_and_legacy_skins() {
        for (width, height) in [(64, 64), (64, 32)] {
            let out = character(&skin(width, height)).expect("preview");
            assert_eq!(out.width(), 64);
            assert_eq!(out.height(), 128);
        }
    }

    #[test]
    fn rejects_other_images() {
        assert!(character(&skin(32, 32)).is_none());
        assert!(character(b"not a png").is_none());
    }
}
