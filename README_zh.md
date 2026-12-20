# lua_image

> English · **[中文文档](README_zh.md)**

`lua_image` 是一个用 Rust 编写的 Lua C 模块，绑定
[`image`](https://crates.io/crates/image) crate：为 Lua 提供多格式图像解码、
编码与处理能力。

与社区此前两次尝试不同（`mlua-image` 已停更且内嵌独立 Lua VM；maki 的
image 模块与其插件宿主深度耦合），本模块**链接宿主 Lua ABI**（module mode，
绝无双 VM 问题），解码带防像素炸弹保护，并遵循 lua-stb 标准配备测试与 CI。

## 特性

- **decode / probe / open** — PNG、JPEG、GIF、WebP、BMP、TIFF、PNM、QOI、
  TGA、ICO（字节串或文件）
- **encode** — PNG、JPEG、WebP（无损）、GIF、BMP、TIFF、PNM、QOI、TGA、ICO
- **处理** — `resize`（nearest/triangle/catmullrom/gaussian/lanczos3）、
  `crop`、`rotate`（90/180/270）、`flip_horizontal` / `flip_vertical`
- **原始像素** — `to_rgba` / `to_rgb` 返回 `bytes, width, height`
  （与 lua_webp 强制色彩空间约定一致）
- **防像素炸弹** — 声明超过 5000 万像素的图像在分配内存前被拒绝

## 依赖要求

- Rust（stable，1.88+）— Windows 还需 `x86_64-pc-windows-gnu` 工具链
- Lua 5.4（开发头文件 + `pkg-config`；可用 `LUA_LIB`/`LUA_LIB_NAME` 覆盖）

安装示例：

```sh
# Debian / Ubuntu
sudo apt-get install lua5.4 liblua5.4-dev pkg-config

# macOS (Homebrew)
brew install lua@5.4 pkgconf

# Windows (MSYS2 / UCRT64) + rustup GNU 工具链
rustup toolchain install stable-x86_64-pc-windows-gnu
pacman -S mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-make \
  mingw-w64-ucrt-x86_64-pkgconf mingw-w64-ucrt-x86_64-lua54
```

## 构建与测试

```bash
make build       # cargo build --release + 模块符号链接
make test        # 重新生成 fixture + 运行 tests/test.lua
make test-rust   # cargo test（防炸弹、回环）
make mutants     # 变异测试（需 `cargo install cargo-mutants`）
```

### 测试套件

`tests/test.lua`（约 150 断言）覆盖：

- **probe/decode/open**：格式/尺寸检测、`to_rgba`/`to_rgb`/`to_luma` 像素级
  输出、色彩变体（L8/LA8/RGB8/RGBA8/16 位）、奇数尺寸、1×1、非方形
- **编码**：PNG/JPEG/WebP(无损)/GIF/BMP/QOI/TGA 输出、jpeg `quality` 与
  png `compression` 参数（严格校验）、jpeg 丢 alpha
- **变换**：resize（fit vs `resize_exact`）、thumbnail 保比例、crop 边界、
  rotate 90/180/270、flip、颜色操作（灰度/反相/增亮/对比度/色相/模糊）
- **变形不变量**：flip/rotate 恒等（像素级）、全图 crop 恒等、无损重编码回环
  （png/webp/tiff/bmp/qoi/pnm 逐像素）、resize 尺寸回环
- **守卫/错误**：5000 万像素输出上限、分配前像素炸弹拦截、越界 crop/像素访问、
  save 回环、垃圾/损坏输入

### CI（GitHub Actions）

`.github/workflows/ci.yml` 在每次 push/PR 时运行：

| Job | 运行环境 | 步骤 |
|-----|----------|------|
| `linux` | ubuntu-latest | `make build` → `make test` → `make test-rust` |
| `macos` | macos-latest | 相同（Homebrew lua@5.4，经 `PKG_CONFIG_PATH`/`LUA_BIN`） |
| `windows` | windows-latest | MSYS2 UCRT64 + GNU Rust 工具链 → `mingw32-make build/test/test-rust` |

所有 job 构建同一份源码；Windows job 验证 GNU 链接路径（MinGW Lua ABI）。
Rust 单测（像素炸弹守卫、50MP 边界、回环）同样在 `cargo test` 下运行。

## 使用示例

```lua
local image = require "lua_image"

-- 只读头部信息（不解码像素）
local info = image.probe(raw_bytes)      -- { format="png", width=4, height=4 }

-- 从字节解码或从文件打开
local img = image.decode(raw_bytes)
local img = image.open("photo.jpg")

-- 查看与变换
print(img:width(), img:height(), img:format())
local thumb = img:resize(256, 256, "lanczos3")
local cropped = img:crop(10, 10, 200, 200)
local rotated = img:rotate(90)

-- 编码为字节（或保存文件）
local png = img:encode("png")
local webp = img:encode("webp")          -- 无损
img:save("out.png")
thumb:save("thumb.jpg", "jpeg")

-- 原始像素：紧凑字节 + 尺寸
local rgba, w, h = img:to_rgba()
local rgb, w, h = img:to_rgb()
```

## API

| 函数 | 返回 |
|------|------|
| `image.probe(data)` | `{ format, width, height }` |
| `image.decode(data)` | `Image` userdata |
| `image.open(path)` | `Image` userdata |
| `img:width()` / `img:height()` / `img:format()` | 整数 / 格式字符串 |
| `img:color_type()` / `img:has_alpha()` | `"rgb8"` 等 / 布尔 |
| `img:encode(fmt, params?)` | 编码字节（string） |
| `img:save(path, fmt?)` | —（省略 fmt 时按扩展名推断） |
| `img:resize(w, h, filter?)` | 新 `Image`（保持宽高比，fit 在 w×h 内） |
| `img:resize_exact(w, h, filter?)` | 新 `Image`（精确尺寸） |
| `img:thumbnail(w, h)` | 新 `Image`（保持宽高比） |
| `img:crop(x, y, w, h)` | 新 `Image`（RGBA） |
| `img:rotate(deg)` | 新 `Image`（90/180/270） |
| `img:flip_horizontal()` / `img:flip_vertical()` | 新 `Image` |
| `img:grayscale()` / `img:invert()` | 新 `Image` |
| `img:brighten(factor)` / `img:contrast(c)` | 新 `Image` |
| `img:huerotate(deg)` / `img:blur(sigma)` | 新 `Image` |
| `img:get_pixel(x, y)` | `r, g, b, a` |
| `img:set_pixel(x, y, r, g, b, a?)` | `r, g, b, a`（就地修改） |
| `img:to_rgba()` / `img:to_rgb()` / `img:to_luma()` | `bytes, width, height` |

- `filter` 为 `"nearest"`、`"triangle"`、`"catmullrom"`、`"gaussian"`、
  `"lanczos3"`（默认 `"triangle"`）。
- `fmt` 为 `"png"`、`"jpeg"`/`"jpg"`、`"webp"`、`"gif"`、`"bmp"`、`"tiff"`、
  `"pnm"`/`"ppm"`/`"pgm"`/`"pam"`、`"qoi"`、`"tga"`、`"ico"`。
- `params`（encode）：`jpeg` 支持 `{ quality = 0-100 }`（默认 90）；`png`
  支持 `{ compression = "default"|"fast"|"best"|"uncompressed" }`。
  参数不适用于所选格式或未知字段都会报错。
- 所有失败抛出带 `lua_image:` 前缀的 Lua 错误。

## 已知限制

- **WebP 编码仅支持无损**（image crate 没有有损 WebP 编码器）；有损 WebP
  请用 [lua_webp](https://github.com/Nuctori/lua_webp)。
- **JPEG 编码会丢弃 alpha**（RGBA → RGB）；需要保留请编码回 PNG。
- **动画 GIF/WebP 只解码第一帧**（无警告）。
- **`resize` 保持宽高比**（fit 在 w×h 内）；需要精确尺寸用 `resize_exact`。
- `crop`/`flip_*` 输出恒为 RGBA8；其他变换保留源色彩/位深。
  `to_rgba`/`to_rgb`/`to_luma` 会将 16 位源静默截断为 8 位。
- 所有变换与解码共用 5000 万像素输出上限；超限直接报错，而非 OOM 杀死宿主。
- 解码与变换在 Lua 线程上同步执行；超大图像会阻塞调用方。
- Lua 字符串与像素数据之间传输需要拷贝。

## 许可证

MITNC-1.0，见 [LICENSE](LICENSE)。
