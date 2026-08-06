//! Test fixture generation, shared by examples/gen_fixtures.rs and the Lua
//! suite runner (tests/lua_tests.rs) so the committed/regenerated fixtures
//! stay consistent with what the tests assert against.

use image::{DynamicImage, ImageBuffer, Rgba};

/// Generates the small test fixtures in `dir`:
///
///   fixture.png      - 4x4 RGBA (R=x*40+3, G=y*40+7, checkerboard B,
///                       alpha alternates 255/128)
///   fixture.jpg      - same pixels, RGB JPEG
///   fixture.gif      - same pixels, GIF
///   fixture.webp     - same pixels, lossless WebP
///   fixture-luma.png - 4x4 grayscale (L8)
///   fixture-la8.png  - 4x4 gray+alpha (LA8)
///   fixture-rgb.png  - 4x4 RGB (no alpha)
///   fixture-16.png   - 2x2 16-bit RGBA
///   fixture-l16.png  - 2x2 16-bit luma (L16)
///   fixture-la16.png - 2x2 16-bit luma+alpha (LA16)
///   fixture-rgb16.png- 2x2 16-bit RGB (RGB16)
///   fixture-odd.png  - 7x5 odd dimensions
///   fixture-tiny.png - 1x1
///   fixture-wide.png - 8x2 non-square
///
/// The odd RGB values and 128-alpha columns let tests verify round-trips
/// pixel-exactly; the variants cover color spaces, bit depths and shapes.
pub fn generate_fixtures(dir: &str) {
    let path = |name: &str| format!("{dir}/{name}");
    let rgba = build_pixels();
    let img = DynamicImage::ImageRgba8(rgba.clone());

    img.save(path("fixture.png")).expect("write png");
    img.to_rgb8().save(path("fixture.jpg")).expect("write jpg");
    img.save(path("fixture.gif")).expect("write gif");
    img.save(path("fixture.webp")).expect("write webp");

    // variants: color spaces, odd dimensions, tiny, non-square
    // (to_luma8 drops alpha -> pure L8; grayscale() would keep it as LA8)
    img.to_luma8().save(path("fixture-luma.png")).expect("write luma");
    img.to_luma_alpha8().save(path("fixture-la8.png")).expect("write la8");
    img.to_rgb8().save(path("fixture-rgb.png")).expect("write rgb");

    // 16-bit color variants (cover the color_type match arms)
    DynamicImage::ImageLuma16(img.to_luma16())
        .save(path("fixture-l16.png"))
        .expect("write l16");
    DynamicImage::ImageLumaA16(img.to_luma_alpha16())
        .save(path("fixture-la16.png"))
        .expect("write la16");
    DynamicImage::ImageRgb16(img.to_rgb16())
        .save(path("fixture-rgb16.png"))
        .expect("write rgb16");

    let mut odd = ImageBuffer::new(7, 5);
    fill(&mut odd, 1);
    DynamicImage::ImageRgba8(odd)
        .save(path("fixture-odd.png"))
        .expect("write odd");

    let mut tiny = ImageBuffer::new(1, 1);
    tiny.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
    DynamicImage::ImageRgba8(tiny)
        .save(path("fixture-tiny.png"))
        .expect("write tiny");

    let mut wide = ImageBuffer::new(8, 2);
    fill(&mut wide, 200);
    DynamicImage::ImageRgba8(wide)
        .save(path("fixture-wide.png"))
        .expect("write wide");

    // 16-bit variant: to_rgba/to_rgb/to_luma recalibrate to 8-bit via
    // (v + 128) / 257 rounding (NOT high-byte truncation).
    // Pixel (0,1) R = 0x0081 discriminates the two: rounding gives
    // (129+128)/257 = 1, truncation would give 0.
    let mut img16 = ImageBuffer::<image::Rgba<u16>, Vec<u16>>::new(2, 2);
    for y in 0..2 {
        for x in 0..2 {
            img16.put_pixel(
                x,
                y,
                image::Rgba([
                    if x == 0 && y == 1 {
                        0x0081
                    } else {
                        ((x as u16) << 12) | 0x123
                    },
                    ((y as u16) << 12) | 0x456,
                    0x9abc,
                    0xffff,
                ]),
            );
        }
    }
    DynamicImage::ImageRgba16(img16)
        .save(path("fixture-16.png"))
        .expect("write 16-bit");
}

fn build_pixels() -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    let mut img = ImageBuffer::new(4, 4);
    for y in 0..4 {
        for x in 0..4 {
            img.put_pixel(
                x,
                y,
                Rgba([
                    (x * 40 + 3) as u8,
                    (y * 40 + 7) as u8,
                    if (x + y) % 2 == 1 { 200 } else { 40 },
                    if (x + y) % 3 == 0 { 128 } else { 255 },
                ]),
            );
        }
    }
    img
}

fn fill(buf: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, seed: u8) {
    for y in 0..buf.height() {
        for x in 0..buf.width() {
            buf.put_pixel(
                x,
                y,
                Rgba([
                    (x as u8).wrapping_mul(37).wrapping_add(seed),
                    (y as u8).wrapping_mul(19).wrapping_add(seed),
                    ((x + y) as u8).wrapping_mul(11),
                    255,
                ]),
            );
        }
    }
}
