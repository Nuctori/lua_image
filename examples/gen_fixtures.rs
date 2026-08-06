//! Generates the small test fixtures consumed by tests/test.lua:
//!
//!   tests/fixture.png      - 4x4 RGBA (R=x*40+3, G=y*40+7, checkerboard B,
//!                             alpha alternates 255/128)
//!   tests/fixture.jpg      - same pixels, RGB JPEG
//!   tests/fixture.gif      - same pixels, GIF
//!   tests/fixture.webp     - same pixels, lossless WebP
//!   tests/fixture-luma.png - 4x4 grayscale (L8)
//!   tests/fixture-rgb.png  - 4x4 RGB (no alpha)
//!   tests/fixture-odd.png  - 7x5 odd dimensions
//!   tests/fixture-tiny.png - 1x1
//!   tests/fixture-wide.png - 8x2 non-square
//!   tests/fixture-16.png   - 2x2 16-bit RGBA
//!
//! Run with: `cargo run --example gen_fixtures`
//! (the odd RGB values and 128-alpha columns let tests verify round-trips
//! pixel-exactly; the variants cover color spaces, bit depths and shapes).

use image::{DynamicImage, ImageBuffer, Rgba};

const W: u32 = 4;
const H: u32 = 4;

fn build_pixels() -> ImageBuffer<Rgba<u8>, Vec<u8>> {
    let mut img = ImageBuffer::new(W, H);
    for y in 0..H {
        for x in 0..W {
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

fn main() {
    let rgba = build_pixels();
    let img = DynamicImage::ImageRgba8(rgba.clone());

    img.save("tests/fixture.png").expect("write png");
    img.to_rgb8().save("tests/fixture.jpg").expect("write jpg");
    img.save("tests/fixture.gif").expect("write gif");
    img.save("tests/fixture.webp").expect("write webp");

    // variants: color spaces, odd dimensions, tiny, non-square
    // (to_luma8 drops alpha -> pure L8; grayscale() would keep it as LA8)
    img.to_luma8().save("tests/fixture-luma.png").expect("write luma");
    img.to_rgb8().save("tests/fixture-rgb.png").expect("write rgb");

    let mut odd = ImageBuffer::new(7, 5);
    fill(&mut odd, 1);
    DynamicImage::ImageRgba8(odd).save("tests/fixture-odd.png").expect("write odd");

    let mut tiny = ImageBuffer::new(1, 1);
    tiny.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
    DynamicImage::ImageRgba8(tiny).save("tests/fixture-tiny.png").expect("write tiny");

    let mut wide = ImageBuffer::new(8, 2);
    fill(&mut wide, 200);
    DynamicImage::ImageRgba8(wide).save("tests/fixture-wide.png").expect("write wide");

    // 16-bit variant (to_rgba/to_rgb/to_luma truncate to 8-bit: high byte)
    let mut img16 = ImageBuffer::<image::Rgba<u16>, Vec<u16>>::new(2, 2);
    for y in 0..2 {
        for x in 0..2 {
            img16.put_pixel(
                x,
                y,
                image::Rgba([
                    ((x as u16) << 12) | 0x123,
                    ((y as u16) << 12) | 0x456,
                    0x9abc,
                    0xffff,
                ]),
            );
        }
    }
    DynamicImage::ImageRgba16(img16)
        .save("tests/fixture-16.png")
        .expect("write 16-bit");

    println!("wrote tests/fixture.{{png,jpg,gif,webp,luma,rgb,odd,tiny,wide,16}}");
}
