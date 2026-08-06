# lua_image

> **[中文文档](README_zh.md)** · English

`lua_image` is a Lua C module (built with Rust) binding the
[`image`](https://crates.io/crates/image) crate: multi-format image decoding,
encoding and processing for Lua.

Unlike the two earlier attempts in the ecosystem (`mlua-image`, abandoned and
built on a vendored Lua VM; maki's image module, coupled to its plugin host),
this module links the **host** Lua ABI (module mode, never a second VM),
guards decoding against pixel-bomb attacks, and ships with tests and CI
following the lua-stb standard.

## Features

- **decode / probe / open** — PNG, JPEG, GIF, WebP, BMP, TIFF, PNM, QOI, TGA,
  ICO (from bytes or file)
- **encode** — PNG, JPEG, WebP (lossless), GIF, BMP, TIFF, PNM, QOI, TGA, ICO
- **process** — `resize` (nearest/triangle/catmullrom/gaussian/lanczos3),
  `crop`, `rotate` (90/180/270), `flip_horizontal` / `flip_vertical`
- **raw pixels** — `to_rgba` / `to_rgb` return `bytes, width, height`
  (same convention as lua_webp's forced colorspaces)
- **pixel-bomb guard** — images declaring more than 50 MP are rejected before
  any allocation

## Requirements

- Rust (stable, 1.88+) — Windows additionally needs the
  `x86_64-pc-windows-gnu` toolchain
- Lua 5.4 (dev headers + `pkg-config`; overridable via `LUA_LIB`/`LUA_LIB_NAME`)

Install examples:

```sh
# Debian / Ubuntu
sudo apt-get install lua5.4 liblua5.4-dev pkg-config

# macOS (Homebrew)
brew install lua@5.4 pkgconf

# Windows (MSYS2 / UCRT64) + rustup GNU toolchain
rustup toolchain install stable-x86_64-pc-windows-gnu
pacman -S mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-make \
  mingw-w64-ucrt-x86_64-pkgconf mingw-w64-ucrt-x86_64-lua54
```

## Build & Test

```bash
make build       # cargo build --release + module symlink
make test        # regenerate fixtures + run tests/test.lua
make test-rust   # cargo test (pixel-bomb guard, round-trips)
```

## Usage

```lua
local image = require "lua_image"

-- probe header-only (no pixel decode)
local info = image.probe(raw_bytes)      -- { format="png", width=4, height=4 }

-- decode from bytes or open from a file
local img = image.decode(raw_bytes)
local img = image.open("photo.jpg")

-- inspect and transform
print(img:width(), img:height(), img:format())
local thumb = img:resize(256, 256, "lanczos3")
local cropped = img:crop(10, 10, 200, 200)
local rotated = img:rotate(90)

-- encode to bytes (or save to a file)
local png = img:encode("png")
local webp = img:encode("webp")          -- lossless
img:save("out.png")
thumb:save("thumb.jpg", "jpeg")

-- raw pixels, tightly packed, with dimensions
local rgba, w, h = img:to_rgba()
local rgb, w, h = img:to_rgb()
```

## API

| Function | Returns |
|----------|---------|
| `image.probe(data)` | `{ format, width, height }` |
| `image.decode(data)` | `Image` userdata |
| `image.open(path)` | `Image` userdata |
| `img:width()` / `img:height()` / `img:format()` | integers / format string |
| `img:encode(fmt, params?)` | encoded bytes (string) |
| `img:save(path, fmt?)` | — (fmt inferred from extension if omitted) |
| `img:resize(w, h, filter?)` | new `Image` |
| `img:thumbnail(w, h)` | new `Image` (aspect preserved) |
| `img:crop(x, y, w, h)` | new `Image` (RGBA) |
| `img:rotate(deg)` | new `Image` (90/180/270) |
| `img:flip_horizontal()` / `img:flip_vertical()` | new `Image` |
| `img:grayscale()` / `img:invert()` | new `Image` |
| `img:brighten(factor)` / `img:contrast(c)` | new `Image` |
| `img:huerotate(deg)` / `img:blur(sigma)` | new `Image` |
| `img:get_pixel(x, y)` | `r, g, b, a` |
| `img:set_pixel(x, y, r, g, b, a?)` | `r, g, b, a` (modifies in place) |
| `img:to_rgba()` / `img:to_rgb()` / `img:to_luma()` | `bytes, width, height` |

- `filter` is one of `"nearest"`, `"triangle"`, `"catmullrom"`, `"gaussian"`,
  `"lanczos3"` (default `"triangle"`).
- `fmt` is one of `"png"`, `"jpeg"`/`"jpg"`, `"webp"`, `"gif"`, `"bmp"`,
  `"tiff"`, `"pnm"`/`"ppm"`/`"pgm"`/`"pam"`, `"qoi"`, `"tga"`, `"ico"`.
- `params` (encode): `{ quality = 0-100 }` for `jpeg` (default 90),
  `{ compression = "default"|"fast"|"best"|"uncompressed" }` for `png`.
  A parameter that does not apply to the chosen format, or an unknown key,
  raises an error.
- All failures raise Lua errors prefixed with `lua_image:`.

## Known limitations

- **WebP encoding is lossless-only** (the `image` crate has no lossy WebP
  encoder); for lossy WebP use [lua_webp](https://github.com/Nuctori/lua_webp).
- Decoding runs synchronously on the Lua thread; very large images block the
  caller (a 50 MP cap bounds the worst case).
- `crop` always produces RGBA (alpha 255 where the source had none).
- Lua string ↔ pixel data transfer copies the bytes.

## License

MIT. See [LICENSE](LICENSE).
