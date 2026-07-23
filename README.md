# paint_replica

Rust 库：复刻金山画王（NEWPAINT.EXE）的铅笔 / 画笔 / 粉笔绘制与纸张材质效果。

**核心库零 GUI 依赖**，提供离屏 RGBA 画板；可选 `demo` feature 附带 egui 交互演示程序。

- 直接加载原版 `paper/*.dat` 与 `grnd/A-*.pcx` 资源
- 内置 cvid (Cinepak) 解码器，不依赖 ZGDI.DLL
- 纯 CPU 绘制（戳图 + 纸纹采样 + 混合）
- 可选 **GPU 后端**（`feature = "gpu"`）：compute shader 离屏绘制，demo 可零 readback 直显
- 资源已内置在 `assets/`，可独立编译运行

## 作为库使用

`Cargo.toml`：

```toml
[dependencies]
paint_replica = { path = "../paint_replica" }
# 或发布后：paint_replica = "0.1"
```

最小示例（无窗口）：

```rust
use paint_replica::{Brush, Painter, Point, Rgb, ToolKind};

fn main() -> paint_replica::Result<()> {
    let mut painter = Painter::from_path("assets", 640, 480)?;

    painter.set_brush(Brush {
        tool: ToolKind::Brush,
        paper_index: 2,
        color: Rgb::new(200, 50, 50),
        scale: ToolKind::Brush.default_scale(),
    });

    painter.stroke(Point::new(20.0, 20.0), Point::new(400.0, 300.0));

    let rgba = painter.canvas().rgba_bytes(); // width * height * 4
    let _ = rgba;
    Ok(())
}
```

### 公开 API

| 类型 | 说明 |
|------|------|
| `Painter` | 高层入口：持有资源、离屏画布、当前笔刷 |
| `Brush` | 工具、纸纹索引、颜色、缩放 |
| `ToolKind` | `Pencil` / `Brush` / `Chalk` |
| `Rgb` | 笔色 |
| `Point` | 二维坐标 |
| `Canvas` | 底层 RGBA 缓冲区 |
| `AssetLibrary` | 加载 `paper/` + `grnd/` |
| `BgrTexture` | 解码后的 BGR 纹理 |
| `decompress_cvid_file` | 解码单个 cvid 文件 |

常用方法：

```rust
// 创建
Painter::from_path("assets", width, height)?;
Painter::new(asset_library, width, height);

// 绘制
painter.set_brush(brush);
painter.dot(x, y);
painter.stroke(from, to);
painter.clear();

// 纸纹
painter.set_paper_index(0);
painter.next_paper();
painter.paper_count();
painter.paper_preview_rgba(strip_w, strip_h);           // 当前纸纹
painter.paper_preview_rgba_at(index, strip_w, strip_h); // 指定纸纹，不改笔刷

// 读取像素
painter.canvas().rgba_bytes();
painter.canvas().width();
painter.canvas().height();
```

运行自带离屏示例（输出 PPM 到 `target/offscreen_demo.ppm`）：

```powershell
cargo run --example offscreen
```

### 纸质预览图

纸纹资源（`paper1.dat` … `paper15.dat`）解码后为可平铺的小块 BGR 纹理（常见 128×128）。UI 里展示的「纸张预览条」并不是单独的图片文件，而是运行时把纸纹**按 `(x % tex_w, y % tex_h)` 平铺**到指定尺寸，再输出 **RGBA 字节**供上传纹理。

**获取方式（CPU / GPU 相同）：**

| 方法 | 说明 |
|------|------|
| `paper_preview_rgba(w, h)` | 当前选中纸纹（`brush.paper_index`） |
| `paper_preview_rgba_at(index, w, h)` | 指定 index，**不切换**当前笔刷 |
| `assets().paper(index).tiled_rgba_strip(w, h)` | 仅 CPU `Painter`，底层等价 |

返回值：`Vec<u8>`，长度 = `w * h * 4`，行优先 RGBA，alpha 恒为 255。

**推荐尺寸：**

| 用途 | 尺寸 | 说明 |
|------|------|------|
| 侧栏扁长预览条（demo） | **200 × 28** | 接近原版画王比例 |
| 网格缩略图 | **64 × 64** | 15 种纸纹选择器 |
| 大图预览 | 128 × 128 | 接近原始纸纹分辨率 |

**侧栏预览条（当前纸纹，纸纹切换时刷新）：**

```rust
const PREVIEW_W: u32 = 200;
const PREVIEW_H: u32 = 28;

let index = painter.brush().paper_index;
let rgba = painter.paper_preview_rgba(PREVIEW_W, PREVIEW_H);
// rgba.len() == (PREVIEW_W * PREVIEW_H * 4) as usize
// → 上传到你的 UI（egui::ColorImage、wgpu 纹理、Skia …）
```

**15 格纸纹选择器（预生成全部缩略图，无需切换笔刷）：**

```rust
let thumbs: Vec<Vec<u8>> = (0..painter.paper_count())
    .map(|i| painter.paper_preview_rgba_at(i, 64, 64))
    .collect();
```

**GpuPainter** 同样提供 `paper_preview_rgba` / `paper_preview_rgba_at`（CPU 端平铺，无 GPU readback）。绘制仍用 GPU 纸纹采样；预览只是给 UI 看的缩略图。

demo 中的实现见 `src/bin/demo.rs`：`refresh_paper_preview` 在 `paper_index` 变化时调用 `paper_preview_rgba(200, 28)`，点击预览条调用 `next_paper()`。

### GPU 后端（可选）

启用 `gpu` feature 后，可使用 [`GpuPainter`] 在 GPU 离屏纹理上绘制，API 与 CPU 版基本一致：

```rust
use paint_replica::{Brush, GpuPainter, Point, Rgb, ToolKind};

fn main() -> paint_replica::Result<()> {
    let mut gpu = GpuPainter::new(640, 480)?;

    gpu.set_brush(Brush::pencil(0));
    gpu.begin_batch();
    gpu.stroke(Point::new(20.0, 20.0), Point::new(400.0, 300.0));
    gpu.end_batch();

    let rgba = gpu.read_rgba()?; // 可选 readback
    let _ = rgba;
    Ok(())
}
```

| 类型 | 说明 |
|------|------|
| `GpuPainter` | GPU 离屏绘制入口 |
| `GpuContext` | 共享 wgpu device / queue |
| `GpuCanvas` | GPU RGBA storage 纹理 |

额外方法：`begin_batch()` / `end_batch()`、`flush()`、`canvas_texture_view()`（供 egui 原生纹理注册）、`pending_dispatch_count()`、`paper_preview_rgba_at()`。

GPU 离屏示例与 benchmark：

```powershell
cargo run --example gpu_offscreen --features gpu
cargo run --example gpu_benchmark --features gpu --release
# 或使用根目录脚本
gpu_benchmark.cmd
```

[`GpuPainter`]: https://docs.rs/paint_replica/latest/paint_replica/struct.GpuPainter.html

## 交互演示（可选）

启用 `demo` feature 运行 egui 窗口：

```powershell
cargo run --features demo --release
# GPU 后端（复用 eframe wgpu，画布零 readback 直显）
cargo run --features "demo,gpu" --release
# 或使用根目录脚本
gpu_demo.cmd
# 指定磁盘资源目录（仅 CPU 模式有效）
cargo run --features demo --release -- "D:\path\to\assets"
```

![Paint Replica 交互演示](ScreenShot.png)

GPU 模式下侧栏会显示实际显卡名称（如 `NVIDIA GeForce RTX 4060 Laptop GPU`）。

## GPU 性能参考

在 **640×480** 画布、**粉笔**工具、`scale = 0.32` 下，对 **10,000 条**长短不一的笔画（约 **648,576** 个 stamp）批量绘制：

**测试环境**：NVIDIA GeForce RTX 4060 Laptop GPU，`cargo run --example gpu_benchmark --features gpu --release`

| 阶段 | Dispatch 数 | GPU flush |
|------|-------------|-----------|
| 每 stamp 一次 pass（早期） | ~648,576 | ~9,262 ms |
| 每笔一次 pass | 10,000 | ~350 ms |
| 短笔画合并 + shader 优化（当前） | **2,231** | **~80 ms** |

当前 benchmark 典型输出：

```
Stamps (estimated): 648576
Planned dispatches: 2231
GPU flush: ~80 ms
Total draw (queue + flush): ~82 ms
Readback: ~1300 ms   ← 仅 read_rgba() 时发生，demo GPU 模式不走此路径
```

说明：

- **绘制**（queue + flush）与 **readback** 分离；交互 demo 注册原生 GPU 纹理，实时绘制不触发 readback。
- 短笔画通过 bbox 贪心合并为 batch dispatch（最多 64 笔 / 256×256 像素块）；批内仍串行 stamp，保证混合顺序正确。
- shader 内每像素只采样一次 paper，grnd 双线性插值复用 4 次 `textureLoad`。

## 功能概览（demo）

| 功能 | 说明 |
|------|------|
| 绘制工具 | 铅笔、画笔、粉笔 |
| 纸张材质 | 15 种纸纹，点击扁长预览条切换 |
| 画布 | 640×480 白色背景 |
| 中文界面 | 自动加载系统 CJK 字体 |

### 工具与笔刷颗粒映射

| 工具 | 资源文件 | 说明 |
|------|----------|------|
| 铅笔 | `grnd/A-06.pcx` | 40×28 |
| 画笔 | `grnd/A-01.pcx` | 128×128 |
| 粉笔 | `grnd/A-03.pcx` | 128×128 |

## 项目结构

```
paint_replica/
├── assets/                 # 材质资源
│   ├── paper/              # paper1.dat … paper15.dat
│   └── grnd/               # A-01.pcx … A-11.pcx
├── examples/
│   ├── offscreen.rs        # 无 GUI 离屏绘制（CPU）
│   ├── gpu_offscreen.rs    # GPU 离屏绘制（feature gpu）
│   └── gpu_benchmark.rs    # GPU 批量绘制 benchmark
├── src/
│   ├── lib.rs              # 库入口
│   ├── painter.rs          # Painter / Brush / Rgb
│   ├── assets.rs           # AssetLibrary / ToolKind
│   ├── canvas.rs           # 离屏 Canvas / Point
│   ├── cvid.rs             # cvid 解码
│   ├── gpu/                # GPU 后端（feature gpu）
│   │   ├── painter.rs      # GpuPainter
│   │   ├── stroke.wgsl     # compute shader
│   │   └── ...
│   └── bin/
│       └── demo.rs         # egui 演示（feature demo）
├── gpu_demo.cmd            # demo + gpu 快捷启动
├── gpu_benchmark.cmd       # GPU benchmark 快捷启动
├── Cargo.toml
└── README.md
```

## 绘制原理

```
paperN.dat ──► 平铺采样，调制 opacity
grnd/A-XX    ──► 颗粒戳图，决定笔触形状
鼠标/坐标轨迹 ──► stamp + stroke_line ──► RGBA Canvas
```

- **混合**：source-over，`(src×opacity + dst×(255−opacity)) / 255`
- **CPU**：逐 stamp 在 `canvas.rs` 中 read-modify-write
- **GPU**：compute shader 按 batch 并行像素、串行 stamp；demo 通过 egui/wgpu 原生纹理直显

---

## assets 资源目录

所有纹理文件共用 **cvid** 格式（带 `"cvid"` 标记的 24-bit BMP + Cinepak 载荷）。扩展名 `.dat` / `.pcx` 仅为原版命名习惯。

```
assets/
├── paper/          # 15 种纸张材质（paper1.dat … paper15.dat）
└── grnd/           # 11 种笔刷颗粒（A-01.pcx … A-11.pcx）
```

### paper/ — 纸张材质纹理

共 15 个文件，按 `%spaper%d.dat` 编号加载。无官方文字名称，仅纹理不同。

| 文件 | 解码尺寸 | 备注 |
|------|----------|------|
| paper1–10, 14 | 128×128 | 主要 UI 可选纸纹 |
| paper11 | 26×26 | 小尺寸 |
| paper12 | 97×97 | |
| paper13 | 8×8 | 极小（可能供内部采样） |
| paper15 | 120×120 | 高对比 |

### grnd/ — 笔刷颗粒纹理

共 11 个文件，按 `%sa-%02d.pcx` 加载。解码后为 **BGR 24-bit** 逐行像素。

| 文件 | 解码尺寸 |
|------|----------|
| A-01 … A-04, A-07, A-10 | 128×128 |
| A-05 | 145×104 |
| A-06 | 40×28 |
| A-08 | 65×66 |
| A-09 | 66×65 |
| A-11 | 170×170 |

---

## cvid 文件格式

```
┌─────────────────────────────────────┐
│ BMP 头 54 字节，压缩字段 = "cvid"     │
├─────────────────────────────────────┤
│ Cinepak 压缩载荷 → BGR 像素          │
└─────────────────────────────────────┘
```

解码：`decompress_cvid_file(&bytes)` 或 `AssetLibrary::load(dir)`。

## 从原版更新资源

```powershell
Copy-Item "D:\金山画王\paper\*.dat"  "paint_replica\assets\paper\"
Copy-Item "D:\金山画王\grnd\A-*.pcx" "paint_replica\assets\grnd\"
```

## 依赖

| 用途 | 依赖 |
|------|------|
| 库（默认） | 仅 `std` |
| demo | `eframe` / `egui` 0.31（optional） |
| gpu | `wgpu` 24、`pollster`、`bytemuck`（optional） |

## License

MIT
