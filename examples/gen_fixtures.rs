//! Generates the small test fixtures consumed by tests/test.lua:
//!
//!   tests/fixture.png  - 4x4 RGBA (R=x*40+3, G=y*40+7, checkerboard B,
//!                         alpha alternates 255/128)
//!   tests/fixture.jpg  - same pixels, RGB JPEG
//!   tests/fixture.gif  - same pixels, GIF
//!   tests/fixture.webp - same pixels, lossless WebP
//!
//! Run with: `cargo run --example gen_fixtures`
//! (the odd RGB values and 128-alpha columns let tests verify round-trips
//! pixel-exactly).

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

fn main() {
    let rgba = build_pixels();
    let img = DynamicImage::ImageRgba8(rgba.clone());

    img.save("tests/fixture.png").expect("write png");
    img.to_rgb8().save("tests/fixture.jpg").expect("write jpg");
    img.save("tests/fixture.gif").expect("write gif");
    img.save("tests/fixture.webp").expect("write webp");
    println!("wrote tests/fixture.{{png,jpg,gif,webp}} ({}x{})", W, H);
}
