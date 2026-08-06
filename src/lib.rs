//! `lua_image` — Lua bindings for the Rust [`image`](https://crates.io/crates/image) crate.
//!
//! Module mode: this cdylib links against the **host** Lua (pkg-config,
//! overridable via `LUA_LIB`/`LUA_LIB_NAME`/`LUA_LINK`), never a vendored
//! VM, so it can be `require`d from any Lua 5.4 process.
//!
//! Decoding is guarded against pixel-bomb attacks (50 MP limit) and all
//! failures raise Lua errors prefixed with `lua_image:`.

pub mod fixtures;

use std::io::Cursor;

use image::imageops::FilterType;
use image::{
    codecs::jpeg::JpegEncoder,
    codecs::png::{CompressionType, FilterType as PngFilterType, PngEncoder},
    DynamicImage, GenericImage, GenericImageView, ImageFormat, ImageReader,
};
use mlua::prelude::*;

/// Decode-bomb guard: a tiny file can declare huge dimensions and balloon
/// into gigabytes of RGBA. 50 MP still covers any real camera photo.
const MAX_PIXELS: u64 = 50_000_000;

/// Output-size guard: a request beyond the cap would allocate gigabytes and
/// abort the host (uncatchable), so reject it up front.
fn exceeds_pixel_cap(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) > MAX_PIXELS
}

fn check_output_dims(w: u32, h: u32) -> Result<(), mlua::Error> {
    if exceeds_pixel_cap(w, h) {
        return Err(mlua::Error::runtime(format!(
            "lua_image: output image too large ({w}x{h}; limit {MAX_PIXELS} pixels)"
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// format helpers
// ---------------------------------------------------------------------------

fn format_name(format: ImageFormat) -> &'static str {
    // Only jpeg deviates from its primary extension ("jpg").
    if format == ImageFormat::Jpeg {
        return "jpeg";
    }
    format
        .extensions_str()
        .first()
        .copied()
        .unwrap_or("unknown")
}

/// Maps a Lua format string to an output ImageFormat, or an error message.
fn parse_output_format(name: &str) -> Result<ImageFormat, String> {
    let format = match name.to_ascii_lowercase().as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::WebP,
        "gif" => ImageFormat::Gif,
        "bmp" => ImageFormat::Bmp,
        "tiff" | "tif" => ImageFormat::Tiff,
        "pnm" | "ppm" | "pgm" | "pam" => ImageFormat::Pnm,
        "qoi" => ImageFormat::Qoi,
        "tga" => ImageFormat::Tga,
        "ico" => ImageFormat::Ico,
        other => {
            return Err(format!(
                "lua_image: unsupported output format '{other}' (png, jpeg, webp, gif, bmp, tiff, pnm, qoi, tga, ico)"
            ));
        }
    };
    Ok(format)
}

fn parse_filter(name: &str) -> Result<FilterType, String> {
    match name {
        "nearest" => Ok(FilterType::Nearest),
        "triangle" => Ok(FilterType::Triangle),
        "catmullrom" => Ok(FilterType::CatmullRom),
        "gaussian" => Ok(FilterType::Gaussian),
        "lanczos3" => Ok(FilterType::Lanczos3),
        other => Err(format!(
            "lua_image: unsupported filter '{other}' (nearest, triangle, catmullrom, gaussian, lanczos3)"
        )),
    }
}

// Strict encode-parameter validation: a parameter that does not apply to the
// chosen format is an error, as is any unknown key.
fn reject_param(params: &LuaTable, name: &str, applies_to: &str) -> Result<(), mlua::Error> {
    if params.contains_key(name)? {
        return Err(mlua::Error::runtime(format!(
            "lua_image: encode parameter '{name}' only applies to {applies_to}"
        )));
    }
    Ok(())
}

fn reject_unknown_params(params: &LuaTable, allowed: &[&str]) -> Result<(), mlua::Error> {
    for pair in params.clone().pairs::<mlua::Value, mlua::Value>() {
        let (key, _) = pair.map_err(|e| {
            mlua::Error::runtime(format!("lua_image: encode params: {e}"))
        })?;
        let key = match key {
            mlua::Value::String(s) => s.to_string_lossy().to_string(),
            _ => {
                return Err(mlua::Error::runtime(
                    "lua_image: encode param keys must be strings",
                ));
            }
        };
        if !allowed.contains(&key.as_str()) {
            return Err(mlua::Error::runtime(format!(
                "lua_image: unknown encode parameter '{key}'"
            )));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// image handle
// ---------------------------------------------------------------------------

/// Opaque decoded image. The pixels live in Rust memory until the userdata is
/// garbage collected.
struct LuaImage {
    image: DynamicImage,
    format: ImageFormat,
}

impl LuaImage {
    fn new(image: DynamicImage, format: ImageFormat) -> Self {
        LuaImage { image, format }
    }
}

impl mlua::UserData for LuaImage {
    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("width", |_, this, ()| Ok(this.image.width()));
        methods.add_method("height", |_, this, ()| Ok(this.image.height()));
        methods.add_method("format", |_, this, ()| Ok(format_name(this.format)));
        methods.add_method("color_type", |_, this, ()| {
            let name = match this.image.color() {
                image::ColorType::L8 => "l8",
                image::ColorType::La8 => "la8",
                image::ColorType::Rgb8 => "rgb8",
                image::ColorType::Rgba8 => "rgba8",
                image::ColorType::L16 => "l16",
                image::ColorType::La16 => "la16",
                image::ColorType::Rgb16 => "rgb16",
                image::ColorType::Rgba16 => "rgba16",
                _ => "other",
            };
            Ok(name)
        });
        methods.add_method("has_alpha", |_, this, ()| {
            Ok(this.image.color().has_alpha())
        });

        methods.add_method("encode", |lua, this, (format, params): (String, Option<LuaTable>)| {
            let out_format = parse_output_format(&format)
                .map_err(mlua::Error::runtime)?;
            let mut out = Vec::new();
            match out_format {
                ImageFormat::Jpeg => {
                    if let Some(t) = &params {
                        reject_param(t, "compression", "png")?;
                        reject_unknown_params(t, &["quality"])?;
                    }
                    let quality = match &params {
                        Some(t) => {
                            let v: Option<i32> = t.get("quality").map_err(|e| {
                                mlua::Error::runtime(format!("lua_image: encode param 'quality': {e}"))
                            })?;
                            match v {
                                Some(q) if !(0..=100).contains(&q) => {
                                    return Err(mlua::Error::runtime(
                                        "lua_image: encode param 'quality' must be 0-100",
                                    ));
                                }
                                Some(q) => q,
                                None => 90,
                            }
                        }
                        None => 90,
                    };
                    let enc = JpegEncoder::new_with_quality(&mut out, quality as u8);
                    this.image.write_with_encoder(enc).map_err(|e| {
                        mlua::Error::runtime(format!("lua_image: encode jpeg: {e}"))
                    })?;
                }
                ImageFormat::Png => {
                    if let Some(t) = &params {
                        reject_param(t, "quality", "jpeg")?;
                        reject_unknown_params(t, &["compression"])?;
                    }
                    let compression = match &params {
                        Some(t) => {
                            let v: Option<mlua::LuaString> = t.get("compression").map_err(|e| {
                                mlua::Error::runtime(format!(
                                    "lua_image: encode param 'compression': {e}"
                                ))
                            })?;
                            match v {
                                Some(s) => match s.as_bytes().as_ref() {
                                    b"default" => CompressionType::Default,
                                    b"fast" => CompressionType::Fast,
                                    b"best" => CompressionType::Best,
                                    b"uncompressed" => CompressionType::Uncompressed,
                                    other => {
                                        return Err(mlua::Error::runtime(format!(
                                            "lua_image: encode param 'compression' must be default/fast/best/uncompressed, got '{}'",
                                            String::from_utf8_lossy(other)
                                        )));
                                    }
                                },
                                None => CompressionType::Default,
                            }
                        }
                        None => CompressionType::Default,
                    };
                    let enc = PngEncoder::new_with_quality(
                        &mut out,
                        compression,
                        PngFilterType::Adaptive,
                    );
                    this.image.write_with_encoder(enc).map_err(|e| {
                        mlua::Error::runtime(format!("lua_image: encode png: {e}"))
                    })?;
                }
                _ => {
                    // other formats: reject params (they would be silently ignored)
                    if params.is_some() {
                        return Err(mlua::Error::runtime(format!(
                            "lua_image: encode params are only supported for jpeg (quality) and png (compression)"
                        )));
                    }
                    this.image
                        .write_to(&mut Cursor::new(&mut out), out_format)
                        .map_err(|e| {
                            mlua::Error::runtime(format!("lua_image: encode {format}: {e}"))
                        })?;
                }
            }
            lua.create_string(out)
        });

        methods.add_method(
            "save",
            |_, this, (path, format): (String, Option<String>)| {
                let format = match format {
                    Some(f) => parse_output_format(&f).map_err(mlua::Error::runtime)?,
                    // infer from the extension; the writer will validate
                    None => ImageFormat::from_path(&path).map_err(|e| {
                        mlua::Error::runtime(format!("lua_image: cannot infer format from '{path}': {e}"))
                    })?,
                };
                this.image
                    .save_with_format(&path, format)
                    .map_err(|e| mlua::Error::runtime(format!("lua_image: save '{path}': {e}")))?;
                Ok(())
            },
        );

        methods.add_method(
            "resize",
            |lua, this, (w, h, filter): (u32, u32, Option<String>)| {
                if w == 0 || h == 0 {
                    return Err(mlua::Error::runtime(
                        "lua_image: resize dimensions must be positive",
                    ));
                }
                check_output_dims(w, h)?;
                let filter = match filter {
                    Some(f) => parse_filter(&f).map_err(mlua::Error::runtime)?,
                    None => FilterType::Triangle,
                };
                // DynamicImage::resize keeps the aspect ratio (fits inside
                // w x h); use resize_exact for exact dimensions.
                let resized = this.image.resize(w, h, filter);
                lua.create_userdata(LuaImage::new(resized, this.format))
            },
        );

        // Exact-dimension resize (no aspect preservation).
        methods.add_method(
            "resize_exact",
            |lua, this, (w, h, filter): (u32, u32, Option<String>)| {
                if w == 0 || h == 0 {
                    return Err(mlua::Error::runtime(
                        "lua_image: resize_exact dimensions must be positive",
                    ));
                }
                check_output_dims(w, h)?;
                let filter = match filter {
                    Some(f) => parse_filter(&f).map_err(mlua::Error::runtime)?,
                    None => FilterType::Triangle,
                };
                let resized = this.image.resize_exact(w, h, filter);
                lua.create_userdata(LuaImage::new(resized, this.format))
            },
        );

        // Aspect-preserving thumbnail (imageops::thumbnail, faster than
        // resize for large downscales).
        methods.add_method("thumbnail", |lua, this, (w, h): (u32, u32)| {
            if w == 0 || h == 0 {
                return Err(mlua::Error::runtime(
                    "lua_image: thumbnail dimensions must be positive",
                ));
            }
            check_output_dims(w, h)?;
            let thumb = this.image.thumbnail(w, h);
            lua.create_userdata(LuaImage::new(thumb, this.format))
        });

        methods.add_method(
            "crop",
            |lua, this, (x, y, w, h): (u32, u32, u32, u32)| {
                if w == 0 || h == 0 {
                    return Err(mlua::Error::runtime(
                        "lua_image: crop dimensions must be positive",
                    ));
                }
                // imageops::crop silently clamps; reject out-of-bounds crops
                // instead of producing a 0x0 or truncated image.
                if u64::from(x) + u64::from(w) > u64::from(this.image.width())
                    || u64::from(y) + u64::from(h) > u64::from(this.image.height())
                {
                    return Err(mlua::Error::runtime(format!(
                        "lua_image: crop ({x},{y} {w}x{h}) out of bounds for {}x{}",
                        this.image.width(),
                        this.image.height()
                    )));
                }
                // crop works on a concrete RGBA buffer; the result is RGBA
                // (alpha 255 where the source had none).
                let rgba = this.image.to_rgba8();
                let cropped = image::imageops::crop_imm(&rgba, x, y, w, h).to_image();
                lua.create_userdata(LuaImage::new(
                    DynamicImage::ImageRgba8(cropped),
                    this.format,
                ))
            },
        );

        methods.add_method("rotate", |lua, this, deg: i32| {
            let rotated = match deg {
                90 => this.image.rotate90(),
                180 => this.image.rotate180(),
                270 => this.image.rotate270(),
                _ => {
                    return Err(mlua::Error::runtime(
                        "lua_image: rotate supports only 90, 180 or 270 degrees",
                    ));
                }
            };
            lua.create_userdata(LuaImage::new(rotated, this.format))
        });

        methods.add_method("flip_horizontal", |lua, this, ()| {
            let flipped =
                DynamicImage::ImageRgba8(image::imageops::flip_horizontal(&this.image));
            lua.create_userdata(LuaImage::new(flipped, this.format))
        });

        methods.add_method("flip_vertical", |lua, this, ()| {
            let flipped =
                DynamicImage::ImageRgba8(image::imageops::flip_vertical(&this.image));
            lua.create_userdata(LuaImage::new(flipped, this.format))
        });

        // Color / tone operations (each returns a new Image)
        methods.add_method("grayscale", |lua, this, ()| {
            lua.create_userdata(LuaImage::new(this.image.grayscale(), this.format))
        });
        methods.add_method("invert", |lua, this, ()| {
            // DynamicImage::invert is in-place; clone first to stay immutable.
            let mut img = this.image.clone();
            img.invert();
            lua.create_userdata(LuaImage::new(img, this.format))
        });
        methods.add_method("brighten", |lua, this, factor: i32| {
            lua.create_userdata(LuaImage::new(this.image.brighten(factor), this.format))
        });
        methods.add_method("contrast", |lua, this, c: f32| {
            lua.create_userdata(LuaImage::new(
                this.image.adjust_contrast(c),
                this.format,
            ))
        });
        methods.add_method("huerotate", |lua, this, deg: i32| {
            lua.create_userdata(LuaImage::new(this.image.huerotate(deg), this.format))
        });
        methods.add_method("blur", |lua, this, sigma: f32| {
            if sigma < 0.0 {
                return Err(mlua::Error::runtime(
                    "lua_image: blur sigma must be >= 0",
                ));
            }
            lua.create_userdata(LuaImage::new(this.image.blur(sigma), this.format))
        });

        // Pixel access (DynamicImage normalizes every color to RGBA)
        methods.add_method("get_pixel", |_, this, (x, y): (u32, u32)| {
            if x >= this.image.width() || y >= this.image.height() {
                return Err(mlua::Error::runtime(format!(
                    "lua_image: get_pixel ({x},{y}) out of bounds for {}x{}",
                    this.image.width(),
                    this.image.height()
                )));
            }
            let c = this.image.get_pixel(x, y).0;
            Ok((c[0] as i64, c[1] as i64, c[2] as i64, c[3] as i64))
        });
        methods.add_method_mut(
            "set_pixel",
            |_, this, (x, y, r, g, b, a): (u32, u32, u8, u8, u8, Option<u8>)| {
                if x >= this.image.width() || y >= this.image.height() {
                    return Err(mlua::Error::runtime(format!(
                        "lua_image: set_pixel ({x},{y}) out of bounds for {}x{}",
                        this.image.width(),
                        this.image.height()
                    )));
                }
                let alpha = a.unwrap_or(255);
                this.image.put_pixel(x, y, image::Rgba([r, g, b, alpha]));
                Ok((r as i64, g as i64, b as i64, alpha as i64))
            },
        );

        // Raw pixel access, mirroring lua_webp's forced-colorspace convention:
        // returns `bytes, width, height` (tightly packed, no stride padding).
        methods.add_method("to_rgba", |lua, this, ()| {
            let rgba = this.image.to_rgba8();
            let bytes = lua.create_string(rgba.as_raw())?;
            Ok((bytes, rgba.width(), rgba.height()))
        });

        methods.add_method("to_rgb", |lua, this, ()| {
            let rgb = this.image.to_rgb8();
            let bytes = lua.create_string(rgb.as_raw())?;
            Ok((bytes, rgb.width(), rgb.height()))
        });

        // Single-channel luma (grayscale) pixels
        methods.add_method("to_luma", |lua, this, ()| {
            let luma = this.image.to_luma8();
            let bytes = lua.create_string(luma.as_raw())?;
            Ok((bytes, luma.width(), luma.height()))
        });
    }
}

// ---------------------------------------------------------------------------
// module entry points
// ---------------------------------------------------------------------------

/// Reads image metadata (format, dimensions) from raw bytes without fully
/// decoding the pixels.
fn probe_bytes(bytes: &[u8]) -> Result<(ImageFormat, u32, u32), String> {
    let format = image::guess_format(bytes)
        .map_err(|_| "lua_image: unrecognized image format".to_string())?;
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|e| format!("lua_image: cannot read image header: {e}"))?;
    Ok((format, width, height))
}

fn decode_bytes(bytes: &[u8]) -> Result<(DynamicImage, ImageFormat), String> {
    let (format, width, height) = probe_bytes(bytes)?;
    if exceeds_pixel_cap(width, height) {
        return Err(format!(
            "lua_image: image too large to decode ({width}x{height}; limit {MAX_PIXELS} pixels)"
        ));
    }
    let image = image::load_from_memory_with_format(bytes, format)
        .map_err(|e| format!("lua_image: cannot decode: {e}"))?;
    Ok((image, format))
}

#[mlua::lua_module]
fn lua_image(lua: &Lua) -> LuaResult<LuaTable> {
    let exports = lua.create_table()?;

    // image.probe(data) -> { format, width, height }
    let probe = lua.create_function(|lua, data: mlua::LuaString| {
        let bytes = data.as_bytes();
        let (format, width, height) =
            probe_bytes(bytes.as_ref()).map_err(mlua::Error::runtime)?;
        let info = lua.create_table()?;
        info.set("format", format_name(format))?;
        info.set("width", width)?;
        info.set("height", height)?;
        Ok(info)
    })?;

    // image.decode(data) -> Image
    let decode = lua.create_function(|lua, data: mlua::LuaString| {
        let bytes = data.as_bytes();
        let (image, format) =
            decode_bytes(bytes.as_ref()).map_err(mlua::Error::runtime)?;
        lua.create_userdata(LuaImage::new(image, format))
    })?;

    // image.open(path) -> Image
    let open = lua.create_function(|lua, path: String| {
        // Header pass (format + dimensions, no pixel decode) so the
        // pixel-bomb guard runs before any allocation.
        let mut reader = ImageReader::open(&path).map_err(|e| {
            mlua::Error::runtime(format!("lua_image: cannot open '{path}': {e}"))
        })?;
        reader = reader.with_guessed_format().map_err(|e| {
            mlua::Error::runtime(format!(
                "lua_image: cannot detect format of '{path}': {e}"
            ))
        })?;
        let format = reader.format().unwrap_or(ImageFormat::Png);
        let (width, height) = reader.into_dimensions().map_err(|e| {
            mlua::Error::runtime(format!("lua_image: cannot read header of '{path}': {e}"))
        })?;
        if u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Err(mlua::Error::runtime(format!(
                "lua_image: image too large to decode ({width}x{height}; limit {MAX_PIXELS} pixels)"
            )));
        }
        // Second pass: actual decode.
        let image = ImageReader::open(&path)
            .map_err(|e| {
                mlua::Error::runtime(format!("lua_image: cannot open '{path}': {e}"))
            })?
            .with_guessed_format()
            .map_err(|e| {
                mlua::Error::runtime(format!("lua_image: cannot detect format of '{path}': {e}"))
            })?
            .decode()
            .map_err(|e| {
                mlua::Error::runtime(format!("lua_image: cannot decode '{path}': {e}"))
            })?;
        lua.create_userdata(LuaImage::new(image, format))
    })?;

    exports.set("probe", probe)?;
    exports.set("decode", decode)?;
    exports.set("open", open)?;
    Ok(exports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_identifies_png() {
        let img = DynamicImage::new_rgba8(2, 2);
        let mut bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        let (format, width, height) = probe_bytes(&bytes).unwrap();
        assert_eq!(format, ImageFormat::Png);
        assert_eq!((width, height), (2, 2));
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(decode_bytes(b"not an image").is_err());
        assert!(decode_bytes(&[]).is_err());
    }

    #[test]
    fn decode_roundtrip_png() {
        let img = DynamicImage::new_rgba8(3, 2);
        let mut bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        let (decoded, format) = decode_bytes(&bytes).unwrap();
        assert_eq!(decoded.width(), 3);
        assert_eq!(decoded.height(), 2);
        assert_eq!(format, ImageFormat::Png);
    }

    #[test]
    fn decode_rejects_pixel_bomb_before_allocating() {
        // Patch a real 1x1 PNG's IHDR to claim 10000x10000 and fix the CRC.
        // The cap must trip on the header alone, before any pixel allocation.
        let img = DynamicImage::new_rgba8(1, 1);
        let mut bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes[16..20].copy_from_slice(&10000_u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&10000_u32.to_be_bytes());
        let crc = crc32fast::hash(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&crc.to_be_bytes());

        let (_, w, h) = probe_bytes(&bytes).expect("probe reads only the header");
        assert_eq!((w, h), (10000, 10000));
        let err = decode_bytes(&bytes).unwrap_err();
        assert!(err.contains("too large to decode"), "got: {err}");
    }

    #[test]
    fn pixel_cap_boundary() {
        // 50 MP is the exact cap: at the boundary the request is allowed,
        // one pixel over is rejected. Kills the `*` -> `/`/`+` mutants in
        // exceeds_pixel_cap (the decoded/open paths share this helper).
        assert!(!exceeds_pixel_cap(10000, 5000));
        assert!(exceeds_pixel_cap(10000, 5001));
        assert!(!exceeds_pixel_cap(1, 1));
    }
}
