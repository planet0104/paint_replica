# paint_replica

Rust 库：复刻金山画王（NEWPAINT.EXE）的铅笔 / 画笔 / 粉笔绘制与纸张材质效果。

**核心库零 GUI 依赖**，提供离屏 RGBA 画板；可选 `demo` feature 附带 egui 交互演示程序。

- 直接加载原版 `paper/*.dat` 与 `grnd/A-*.pcx` 资源
- 内置 cvid (Cinepak) 解码器，不依赖 ZGDI.DLL
- 纯 CPU 绘制（戳图 + 纸纹采样 + 混合）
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
painter.paper_preview_rgba(strip_w, strip_h); // 预览条 RGBA

// 读取像素
painter.canvas().rgba_bytes();
painter.canvas().width();
painter.canvas().height();
```

运行自带离屏示例（输出 PPM 到 `target/offscreen_demo.ppm`）：

```powershell
cargo run --example offscreen
```

## 交互演示（可选）

启用 `demo` feature 运行 egui 窗口：

```powershell
cargo run --features demo --release
# 或指定磁盘资源目录（可选）
cargo run --features demo --release -- "D:\path\to\assets"
```

![Paint Replica 交互演示](ScreenShot.png)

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
│   └── offscreen.rs        # 无 GUI 离屏绘制示例
├── src/
│   ├── lib.rs              # 库入口
│   ├── painter.rs          # Painter / Brush / Rgb
│   ├── assets.rs           # AssetLibrary / ToolKind
│   ├── canvas.rs           # 离屏 Canvas / Point
│   ├── cvid.rs             # cvid 解码
│   └── bin/
│       └── demo.rs         # egui 演示（feature demo）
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
- **显示**：库本身不上屏；demo 通过 egui/wgpu 贴图显示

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

## License

MIT
