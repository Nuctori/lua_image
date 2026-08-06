//! `lua_image` — Lua bindings for the Rust [`image`](https://crates.io/crates/image) crate.
//!
//! Module mode: this cdylib links against the **host** Lua (pkg-config,
//! overridable via `LUA_LIB`/`LUA_LIB_NAME`/`LUA_LINK`), never a vendored
//! VM, so it can be `require`d from any Lua 5.4 process.
//!
//! Decoding is guarded against pixel-bomb attacks (50 MP limit) and all
//! failures raise Lua errors prefixed with `lua_image:`.

use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader};
use mlua::prelude::*;

/// Decode-bomb guard: a tiny file can declare huge dimensions and balloon
/// into gigabytes of RGBA. 50 MP still covers any real camera photo.
const MAX_PIXELS: u64 = 50_000_000;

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
                "unsupported output format '{other}' (png, jpeg, webp, gif, bmp, tiff, pnm, qoi, tga, ico)"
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
            "unsupported filter '{other}' (nearest, triangle, catmullrom, gaussian, lanczos3)"
        )),
    }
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

        methods.add_method("encode", |lua, this, format: String| {
            let out_format = parse_output_format(&format)
                .map_err(mlua::Error::runtime)?;
            let mut out = Vec::new();
            this.image
                .write_to(&mut Cursor::new(&mut out), out_format)
                .map_err(|e| mlua::Error::runtime(format!("lua_image: encode {format}: {e}")))?;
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
                let filter = match filter {
                    Some(f) => parse_filter(&f).map_err(mlua::Error::runtime)?,
                    None => FilterType::Triangle,
                };
                let resized = this.image.resize(w, h, filter);
                lua.create_userdata(LuaImage::new(resized, this.format))
            },
        );

        methods.add_method(
            "crop",
            |lua, this, (x, y, w, h): (u32, u32, u32, u32)| {
                if w == 0 || h == 0 {
                    return Err(mlua::Error::runtime(
                        "lua_image: crop dimensions must be positive",
                    ));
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
    }
}

// ---------------------------------------------------------------------------
// module entry points
// ---------------------------------------------------------------------------

/// Reads image metadata (format, dimensions) from raw bytes without fully
/// decoding the pixels.
fn probe_bytes(bytes: &[u8]) -> Result<(ImageFormat, u32, u32), String> {
    let format = image::guess_format(bytes)
        .map_err(|_| "unrecognized image format".to_string())?;
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .map_err(|e| format!("cannot read image header: {e}"))?;
    Ok((format, width, height))
}

fn decode_bytes(bytes: &[u8]) -> Result<(DynamicImage, ImageFormat), String> {
    let (format, width, height) = probe_bytes(bytes)?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(format!(
            "image too large to decode ({width}x{height}; limit {MAX_PIXELS} pixels)"
        ));
    }
    let image = image::load_from_memory_with_format(bytes, format)
        .map_err(|e| format!("cannot decode: {e}"))?;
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
}
