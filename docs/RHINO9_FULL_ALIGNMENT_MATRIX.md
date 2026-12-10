# Rhino 9.0 (`9.0.26300.09401`) vs OpenRhino-RS 全量功能 1:1 专项对齐矩阵

> **数据来源（机器实测）**：本地安装的 `Rhinoceros 9.0 (9.0.26300.09401)` 官方 UI 定义文件 `default.rui`（125 个工具栏、2,274 个宏、962 条去重主命令）与 `E:\WORK\Rhino9\Plug-ins`（177 个插件），交叉比对 `OpenRhino-RS` 源码（`crates/*` + `apps/desktop/src/*`）。

## 0. 总体对齐仪表盘 (Executive Alignment Dashboard)

| 维度 | Rhino 9.0 实测基线 | OpenRhino-RS 现状 | 覆盖率 / 差距说明 |
| :--- | :---: | :---: | :--- |
| **UI 主命令总数** | **962** 条 (`default.rui`) | **✅ 88** / **🟡 26** / **❌ 848** | 直接对齐 **9.1%**（含内核/蓝图部分对齐 **11.9%**） |
| **工具栏 & 功能区** | **125** 工具栏 / **16** Ribbon Tab + **6** 边栏 | **8** Ribbon Tab / **14** 菜单 | 缺少 Drafting/Layout/Mesh/Render/V9 等 8 个完整功能区 |
| **V9 专属新功能** | **51** 项 (`New in V9` 工具栏) | **2** ✅ / **1** 🟡 / **48** ❌ | 缺 `Patch`、`Knife`、`MatchSubD`、`SoftTransform`、`ClippingDrawings`、`GlobalEdgeContinuity` 等 |
| **参数化蓝图节点** | **GH1 + GH2** 完整生态 | **133** Rust 节点 / **79** 前端 TS 节点 | **⚠️ 54 个 Rust 节点未同步到 Web UI**；缺 DataTree/Cluster |
| **文件导入 / 导出** | **30** 导入 / **39** 导出格式 | **4** 导入 / **5** 导出格式 | 缺原生 `.3dm` (openNURBS)、DWG/DXF、glTF、USD、FBX、PDF、SVG |
| **视窗显示模式** | **12** 种（含 V9 `Concept`） | **8** 种 (`Shaded`..`Pen`) | 缺 `Concept` (V9)、`Artistic`、`Monochrome`、`Raytraced` |
| **物件锁点 (OSnap)** | **12** 种 | **4** 实装 (`End/Mid/Cen/Grid`) + **6** 仅 UI 开关 | `Near/Point/Int/Perp/Tan/Quad` 为空壳开关，缺 `Knot/Vertex` |
| **前端 vs 内核架构** | 统一 `openNURBS` B-Rep/SubD/Mesh | 前端 JS `TriMesh` vs Rust `openrhino-nurbs` | **核心断层**：前端交互建模仍以 JS 网格为主，未通过 WASM 统一走 Rust NURBS |

## 1. Rhino 9.0 全部 125 个工具栏覆盖率总表

| # | 工具栏 (EN) | 工具栏 (ZH) | 归属域 | 按钮数 | 主命令 | ✅ | 🟡 | ❌ | 覆盖率 | 目标波次 |
| :---: | :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | `3-D Digitizing` | 3D 量测 | 09. 网格、QuadRemesh与点云 | 10 | 13 | 2 | 0 | 11 | 15% | W9 |
| 2 | `Align and Distribute` | 对齐与分布 | 10. 变动、UDT变形与阵列 | 8 | 2 | 0 | 0 | 2 | 0% | W6 |
| 3 | `Analyze` | 分析 | 13. 几何分析、连续性与诊断修复 | 25 | 34 | 1 | 1 | 32 | 6% | W10 |
| 4 | `Animation` | 动画 | 14. 渲染、灯光、贴图与动画 | 3 | 2 | 0 | 0 | 2 | 0% | W11 |
| 5 | `Animation Preview` | 动画预览 | 14. 渲染、灯光、贴图与动画 | 6 | 6 | 0 | 0 | 6 | 0% | W11 |
| 6 | `Animation Setup` | 动画设置 | 14. 渲染、灯光、贴图与动画 | 4 | 5 | 0 | 0 | 5 | 0% | W11 |
| 7 | `Annotate` | 注解点 | 11. 工程出图、标注与图纸配置 | 13 | 3 | 0 | 0 | 3 | 0% | W8 |
| 8 | `Arc` | 圆弧 | 05. 曲线绘制与编辑 | 7 | 3 | 2 | 0 | 1 | 67% | W2 |
| 9 | `Array` | 阵列 | 10. 变动、UDT变形与阵列 | 6 | 7 | 2 | 0 | 5 | 29% | W6 |
| 10 | `Background Bitmap` | 背景图 | 02. 工作视窗、CPlane与显示模式 | 6 | 1 | 0 | 0 | 1 | 0% | W1 |
| 11 | `Block` | 图块 | 12. 图层、图块、群组与建构历史 | 15 | 16 | 0 | 2 | 14 | 12% | W7 |
| 12 | `Box` | 立方体 | 01. 界面、文件与基础工具 | 4 | 2 | 2 | 0 | 0 | 100% | W1 |
| 13 | `CPlane View` | 工作平面视图 | 02. 工作视窗、CPlane与显示模式 | 6 | 1 | 1 | 0 | 0 | 100% | W1 |
| 14 | `CPlanes` | 工作平面 | 02. 工作视窗、CPlane与显示模式 | 28 | 9 | 2 | 0 | 7 | 22% | W1 |
| 15 | `Cage` | 变形控制器 | 10. 变动、UDT变形与阵列 | 5 | 6 | 0 | 0 | 6 | 0% | W6 |
| 16 | `Circle` | 圆 | 05. 曲线绘制与编辑 | 10 | 1 | 1 | 0 | 0 | 100% | W2 |
| 17 | `Clipboard Actions` | 剪贴板操作 | 01. 界面、文件与基础工具 | 7 | 7 | 0 | 0 | 7 | 0% | W1 |
| 18 | `Clipping section creation` | 创建截平面剖面 | 11. 工程出图、标注与图纸配置 | 6 | 1 | 0 | 0 | 1 | 0% | W8 |
| 19 | `Collapse Mesh` | 折叠网格 | 09. 网格、QuadRemesh与点云 | 8 | 9 | 2 | 0 | 7 | 22% | W9 |
| 20 | `Curve` | 曲线 | 05. 曲线绘制与编辑 | 17 | 17 | 3 | 0 | 14 | 18% | W2 |
| 21 | `Curve Drawing` | 绘制曲线 | 05. 曲线绘制与编辑 | 40 | 28 | 14 | 1 | 13 | 54% | W2 |
| 22 | `Curve From Object` | 从物件建立曲线 | 05. 曲线绘制与编辑 | 20 | 23 | 0 | 3 | 20 | 13% | W2 |
| 23 | `Curve Tools` | 曲线工具 | 01. 界面、文件与基础工具 | 47 | 52 | 2 | 6 | 44 | 15% | W1 |
| 24 | `Deformation Tools` | 变形工具 | 01. 界面、文件与基础工具 | 9 | 10 | 1 | 0 | 9 | 10% | W1 |
| 25 | `Diagnostics` | 检测 | 13. 几何分析、连续性与诊断修复 | 9 | 14 | 1 | 0 | 13 | 7% | W10 |
| 26 | `Dimension` | 尺寸标注 | 11. 工程出图、标注与图纸配置 | 30 | 29 | 0 | 0 | 29 | 0% | W8 |
| 27 | `Display` | 显示 | 02. 工作视窗、CPlane与显示模式 | 26 | 17 | 3 | 0 | 14 | 18% | W1 |
| 28 | `Drafting` | 出图 | 11. 工程出图、标注与图纸配置 | 47 | 42 | 0 | 0 | 42 | 0% | W8 |
| 29 | `Drag Mode` | 拖拽模式 | 03. 物件锁点、操作轴与建模辅助 | 6 | 1 | 0 | 0 | 1 | 0% | W1 |
| 30 | `Draw Order` | 显示顺序 | 11. 工程出图、标注与图纸配置 | 5 | 5 | 0 | 0 | 5 | 0% | W8 |
| 31 | `Edge Tools` | 边缘工具 | 01. 界面、文件与基础工具 | 12 | 11 | 0 | 0 | 11 | 0% | W1 |
| 32 | `Ellipse` | 椭圆 | 05. 曲线绘制与编辑 | 7 | 1 | 0 | 0 | 1 | 0% | W2 |
| 33 | `Ellipsoid` | 椭圆体 | 01. 界面、文件与基础工具 | 5 | 1 | 0 | 0 | 1 | 0% | W1 |
| 34 | `Extend` | 延伸 | 01. 界面、文件与基础工具 | 9 | 4 | 0 | 0 | 4 | 0% | W1 |
| 35 | `Extract Mesh` | 抽离网格 | 09. 网格、QuadRemesh与点云 | 11 | 12 | 2 | 0 | 10 | 17% | W9 |
| 36 | `Extrude` | 挤出 | 07. 实体建模、布尔与推拉 | 6 | 6 | 1 | 0 | 5 | 17% | W4 |
| 37 | `Extrude Solid` | 挤出建立实体 | 07. 实体建模、布尔与推拉 | 11 | 11 | 1 | 0 | 10 | 9% | W4 |
| 38 | `File` | 文件 | 01. 界面、文件与基础工具 | 17 | 21 | 4 | 1 | 16 | 24% | W1 |
| 39 | `Geometry Fix` | 几何图形修正 | 13. 几何分析、连续性与诊断修复 | 18 | 27 | 11 | 1 | 15 | 44% | W10 |
| 40 | `Grasshopper` |  | 15. 参数化可视化编程 (GH1/GH2) | 5 | 4 | 1 | 1 | 2 | 50% | W1 |
| 41 | `Grouping` | 群组 | 12. 图层、图块、群组与建构历史 | 6 | 6 | 0 | 0 | 6 | 0% | W7 |
| 42 | `Guides` | 辅助线 | 03. 物件锁点、操作轴与建模辅助 | 3 | 3 | 0 | 0 | 3 | 0% | W1 |
| 43 | `Gumball` | 操作轴 | 03. 物件锁点、操作轴与建模辅助 | 7 | 5 | 1 | 0 | 4 | 20% | W1 |
| 44 | `HTML` |  | 01. 界面、文件与基础工具 | 2 | 1 | 0 | 0 | 1 | 0% | W1 |
| 45 | `Help` | 说明 | 01. 界面、文件与基础工具 | 2 | 3 | 1 | 0 | 2 | 33% | W1 |
| 46 | `Hide Clusters` | 隐藏物件组 | 04. 选取与可见性管理 | 4 | 1 | 0 | 0 | 1 | 0% | W7 |
| 47 | `History` | 建构历史 | 12. 图层、图块、群组与建构历史 | 9 | 6 | 0 | 0 | 6 | 0% | W7 |
| 48 | `Holes` | 洞 | 07. 实体建模、布尔与推拉 | 8 | 10 | 0 | 0 | 10 | 0% | W4 |
| 49 | `Isometric` | 等角视图 | 02. 工作视窗、CPlane与显示模式 | 4 | 1 | 0 | 0 | 1 | 0% | W1 |
| 50 | `Join` | 组合 | 07. 实体建模、布尔与推拉 | 2 | 2 | 1 | 0 | 1 | 50% | W4 |
| 51 | `Layer` | 图层 | 12. 图层、图块、群组与建构历史 | 12 | 15 | 1 | 0 | 14 | 7% | W7 |
| 52 | `LayerBook` | 图层册 | 12. 图层、图块、群组与建构历史 | 4 | 3 | 0 | 0 | 3 | 0% | W7 |
| 53 | `LayerBook Advanced` | 图层册高级设置 | 12. 图层、图块、群组与建构历史 | 3 | 2 | 0 | 0 | 2 | 0% | W7 |
| 54 | `Layout` | 图纸配置 | 11. 工程出图、标注与图纸配置 | 14 | 20 | 0 | 0 | 20 | 0% | W8 |
| 55 | `Lens Length` | 镜头长度 | 02. 工作视窗、CPlane与显示模式 | 6 | 3 | 0 | 0 | 3 | 0% | W1 |
| 56 | `Light Tools` | 灯光工具 | 01. 界面、文件与基础工具 | 3 | 3 | 0 | 0 | 3 | 0% | W1 |
| 57 | `Lights` | 灯光 | 14. 渲染、灯光、贴图与动画 | 7 | 7 | 0 | 0 | 7 | 0% | W11 |
| 58 | `Lines` | 直线 | 05. 曲线绘制与编辑 | 17 | 8 | 3 | 0 | 5 | 38% | W2 |
| 59 | `Lock` | 锁定 | 01. 界面、文件与基础工具 | 5 | 5 | 2 | 0 | 3 | 40% | W1 |
| 60 | `LookAbout` | 环视 | 02. 工作视窗、CPlane与显示模式 | 5 | 2 | 1 | 0 | 1 | 50% | W1 |
| 61 | `Main` | 主要 | 01. 界面、文件与基础工具 | 40 | 53 | 23 | 4 | 26 | 51% | W1 |
| 62 | `Main1` | 主要 1 | 01. 界面、文件与基础工具 | 18 | 22 | 9 | 3 | 10 | 55% | W1 |
| 63 | `Main2` | 主要 2 | 01. 界面、文件与基础工具 | 18 | 25 | 12 | 1 | 12 | 52% | W1 |
| 64 | `Mass Properties` | 质量属性 | 12. 图层、图块、群组与建构历史 | 7 | 7 | 2 | 0 | 5 | 29% | W7 |
| 65 | `Mesh Booleans` | 网格布尔运算 | 09. 网格、QuadRemesh与点云 | 4 | 4 | 0 | 0 | 4 | 0% | W9 |
| 66 | `Mesh Creation` | 建立网格 | 09. 网格、QuadRemesh与点云 | 17 | 17 | 1 | 0 | 16 | 6% | W9 |
| 67 | `Mesh Sidebar` | 网格边栏 | 09. 网格、QuadRemesh与点云 | 21 | 24 | 5 | 0 | 19 | 21% | W9 |
| 68 | `Mesh Tools` | 网格工具 | 01. 界面、文件与基础工具 | 60 | 56 | 4 | 3 | 49 | 12% | W1 |
| 69 | `Move` | 移动 | 10. 变动、UDT变形与阵列 | 7 | 9 | 1 | 0 | 8 | 11% | W6 |
| 70 | `New in V9` | V9 新功能 | 16. Rhino 9.0 专属新功能 | 45 | 51 | 1 | 2 | 48 | 6% | W5 |
| 71 | `Object Snap` | 物件锁点 | 03. 物件锁点、操作轴与建模辅助 | 32 | 38 | 3 | 0 | 35 | 8% | W1 |
| 72 | `Organic` | 有机 | 06. NURBS曲面建模与编辑 | 22 | 15 | 8 | 0 | 7 | 53% | W3 |
| 73 | `Planar Booleans` | 平面布尔运算 | 01. 界面、文件与基础工具 | 3 | 3 | 0 | 0 | 3 | 0% | W1 |
| 74 | `Plane` | 平面 | 01. 界面、文件与基础工具 | 7 | 5 | 1 | 0 | 4 | 20% | W1 |
| 75 | `Point` | 点 | 05. 曲线绘制与编辑 | 14 | 13 | 2 | 0 | 11 | 15% | W2 |
| 76 | `Point Edit` | 点的编辑 | 05. 曲线绘制与编辑 | 17 | 16 | 2 | 0 | 14 | 12% | W2 |
| 77 | `Polygon` | 多边形 | 05. 曲线绘制与编辑 | 7 | 1 | 1 | 0 | 0 | 100% | W2 |
| 78 | `Popup` | 弹出 | 01. 界面、文件与基础工具 | 9 | 13 | 10 | 0 | 3 | 77% | W1 |
| 79 | `Properties` | 属性 | 12. 图层、图块、群组与建构历史 | 8 | 7 | 1 | 0 | 6 | 14% | W7 |
| 80 | `PushPull` | 推拉 | 07. 实体建模、布尔与推拉 | 6 | 6 | 2 | 0 | 4 | 33% | W4 |
| 81 | `Recently Used` | 最近使用 | 01. 界面、文件与基础工具 | 7 | 7 | 2 | 1 | 4 | 43% | W1 |
| 82 | `Rectangle` | 矩形 | 05. 曲线绘制与编辑 | 5 | 1 | 1 | 0 | 0 | 100% | W2 |
| 83 | `Render Sidebar` | 渲染边栏 | 14. 渲染、灯光、贴图与动画 | 26 | 17 | 5 | 0 | 12 | 29% | W11 |
| 84 | `Render Tools` | 渲染工具 | 01. 界面、文件与基础工具 | 46 | 27 | 1 | 0 | 26 | 4% | W1 |
| 85 | `STL Tools` | STL 工具 | 01. 界面、文件与基础工具 | 13 | 19 | 8 | 0 | 11 | 42% | W1 |
| 86 | `Scale` | 缩放 | 10. 变动、UDT变形与阵列 | 7 | 7 | 2 | 0 | 5 | 29% | W6 |
| 87 | `Sections` | 剖面 | 11. 工程出图、标注与图纸配置 | 14 | 16 | 0 | 0 | 16 | 0% | W8 |
| 88 | `Select` | 选取 | 04. 选取与可见性管理 | 48 | 53 | 7 | 0 | 46 | 13% | W7 |
| 89 | `Select Chain` | 连锁选取 | 04. 选取与可见性管理 | 3 | 1 | 0 | 0 | 1 | 0% | W7 |
| 90 | `Select Curves` | 选取曲线 | 04. 选取与可见性管理 | 11 | 11 | 1 | 0 | 10 | 9% | W7 |
| 91 | `Select Dimensions` | 选取尺寸标注 | 04. 选取与可见性管理 | 8 | 8 | 0 | 0 | 8 | 0% | W7 |
| 92 | `Select History` | 选取建构历史 | 04. 选取与可见性管理 | 3 | 3 | 0 | 0 | 3 | 0% | W7 |
| 93 | `Select Meshes` | 选取网格 | 04. 选取与可见性管理 | 7 | 7 | 0 | 0 | 7 | 0% | W7 |
| 94 | `Select Points` | 选取点 | 04. 选取与可见性管理 | 13 | 19 | 1 | 0 | 18 | 5% | W7 |
| 95 | `Select Polysurfaces` | 选取多重曲面 | 04. 选取与可见性管理 | 5 | 5 | 1 | 0 | 4 | 20% | W7 |
| 96 | `Select SubD` | 选取细分物件 | 04. 选取与可见性管理 | 12 | 12 | 0 | 0 | 12 | 0% | W7 |
| 97 | `Select Surfaces` | 选取曲面 | 04. 选取与可见性管理 | 8 | 8 | 1 | 0 | 7 | 12% | W7 |
| 98 | `Set View` | 设置视图 | 02. 工作视窗、CPlane与显示模式 | 42 | 25 | 5 | 0 | 20 | 20% | W1 |
| 99 | `Solid Creation` | 建立实体 | 07. 实体建模、布尔与推拉 | 17 | 15 | 7 | 0 | 8 | 47% | W4 |
| 100 | `Solid Editing` | 编辑实体 | 07. 实体建模、布尔与推拉 | 11 | 14 | 1 | 0 | 13 | 7% | W4 |
| 101 | `Solid Tools` | 实体工具 | 01. 界面、文件与基础工具 | 38 | 38 | 5 | 0 | 33 | 13% | W1 |
| 102 | `Solids Sidebar` | 实体边栏 | 07. 实体建模、布尔与推拉 | 26 | 27 | 12 | 1 | 14 | 48% | W4 |
| 103 | `Sphere` | 球体 | 01. 界面、文件与基础工具 | 7 | 1 | 1 | 0 | 0 | 100% | W1 |
| 104 | `Standard` | 标准 | 01. 界面、文件与基础工具 | 34 | 42 | 20 | 2 | 20 | 52% | W1 |
| 105 | `Step Size` | 步伐大小 | 03. 物件锁点、操作轴与建模辅助 | 6 | 1 | 0 | 0 | 1 | 0% | W1 |
| 106 | `SubD Creation` | 创建细分物件 | 08. 细分曲面 SubD 全套 | 21 | 22 | 6 | 1 | 15 | 32% | W5 |
| 107 | `SubD Sidebar` | 细分边栏 | 08. 细分曲面 SubD 全套 | 29 | 33 | 11 | 2 | 20 | 39% | W5 |
| 108 | `SubD Tools` | 细分工具 | 01. 界面、文件与基础工具 | 50 | 51 | 5 | 5 | 41 | 20% | W1 |
| 109 | `Surface Analysis` | 曲面分析 | 06. NURBS曲面建模与编辑 | 11 | 19 | 1 | 0 | 18 | 5% | W3 |
| 110 | `Surface Creation` | 建立曲面 | 06. NURBS曲面建模与编辑 | 26 | 26 | 4 | 4 | 18 | 31% | W3 |
| 111 | `Surface Fillets` | 曲面圆角 | 06. NURBS曲面建模与编辑 | 4 | 4 | 0 | 0 | 4 | 0% | W3 |
| 112 | `Surface Sidebar` | 曲面边栏 | 06. NURBS曲面建模与编辑 | 32 | 36 | 9 | 5 | 22 | 39% | W3 |
| 113 | `Surface Tools` | 曲面工具 | 01. 界面、文件与基础工具 | 50 | 56 | 2 | 3 | 51 | 9% | W1 |
| 114 | `Texture Mapping` | 贴图轴 | 14. 渲染、灯光、贴图与动画 | 14 | 15 | 0 | 0 | 15 | 0% | W11 |
| 115 | `Texture Tools` | 贴图工具 | 01. 界面、文件与基础工具 | 9 | 6 | 1 | 0 | 5 | 17% | W1 |
| 116 | `Toolbars` | 工具列 | 01. 界面、文件与基础工具 | 3 | 3 | 0 | 0 | 3 | 0% | W1 |
| 117 | `Tools` | 工具 | 01. 界面、文件与基础工具 | 35 | 42 | 1 | 1 | 40 | 5% | W1 |
| 118 | `Transform` | 变动 | 10. 变动、UDT变形与阵列 | 30 | 33 | 7 | 2 | 24 | 27% | W6 |
| 119 | `Undo` | 复原 | 01. 界面、文件与基础工具 | 7 | 10 | 2 | 0 | 8 | 20% | W1 |
| 120 | `View` | 视图 | 01. 界面、文件与基础工具 | 15 | 15 | 3 | 0 | 12 | 20% | W1 |
| 121 | `Viewport Layout` | 工作视窗配置 | 02. 工作视窗、CPlane与显示模式 | 25 | 22 | 2 | 0 | 20 | 9% | W1 |
| 122 | `Visibility` | 可见性 | 04. 选取与可见性管理 | 28 | 30 | 7 | 0 | 23 | 23% | W7 |
| 123 | `WalkAbout` | 导览 | 02. 工作视窗、CPlane与显示模式 | 9 | 1 | 0 | 0 | 1 | 0% | W1 |
| 124 | `Welding` | 熔接 | 09. 网格、QuadRemesh与点云 | 3 | 6 | 0 | 0 | 6 | 0% | W9 |
| 125 | `Worksession` | 分工工作 | 12. 图层、图块、群组与建构历史 | 2 | 3 | 0 | 0 | 3 | 0% | W7 |

## 2. Rhino 9.0 `New in V9 / V9 新功能` 全量 51 项 1:1 对齐表

| # | 命令 | 英文名 | 中文名 | 状态 | OpenRhino-RS 现状 | 1:1 补齐方案 | 波次 |
| :---: | :--- | :--- | :--- | :---: | :--- | :--- | :---: |
| 1 | `ExportBlockAttributes` | Export block attributes | 导出图块属性 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 2 | `CopyToClipboardAt` | Copy with base point | 以基点复制 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 3 | `CutAt` | Cut with base point | 以基点剪切 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 4 | `PasteAt` | Paste with base point | 以基点粘贴 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 5 | `PasteAsBlock` | Paste as block | 作为图块粘贴 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 6 | `NextDetail` | Next detail | 下一个子视图 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 7 | `PrevDetail` | Previous detail | 预览子视图 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 8 | `SetDetailBorder` | Set Detail Border | 设置子视图边界 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 9 | `Layouts` | Use Panel to Group and Manage Layouts | 使用面板分组并管理图纸配置 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 10 | `ExportLayout` | Export layout to file | 将图纸配置导出至文件 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 11 | `StretchCrv` | Stretch curve | 拉伸曲线 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 12 | `SplitPointCloud` | Split Point Cloud | 分割点云 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 13 | `Patch` | Patch | 嵌面 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 14 | `GeometricTolerance` | Geometric tolerance | 几何公差 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 15 | `BlockContent` | Drafting Symbols | 制图符号 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 16 | `DimUserText` | Leader with user text | 带自定义文本的引线 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 17 | `HatchPattern` | Add Hatch Pattern | 添加剖面线图案 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 18 | `Markup` | Markup | 标记 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 19 | `Knife` | Knife | 分割工具 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 20 | `SoftTransform` | Soft Transform | 柔性变动 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 21 | `MatchSubD` | Match SubD edges to other objects | 将细分物件边缘与其它物件边缘衔接 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 22 | `InflateCrv` | Inflate curves | 扩张曲线 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 23 | `IsolateInViewports` | Isolate in viewports | 限定到工作视窗显示 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 24 | `UnisolateInViewports` | Unisolate in viewports | 取消限定到工作视窗显示 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 25 | `HideInViewports` | Hide in viewports | 在工作视窗中隐藏 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 26 | `ShowInViewports` |  |  | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 27 | `GlobalEdgeContinuity` | Global Edge Continuity | 整体边缘连续性 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 28 | `Audit3dmFile` | New Audit 3dm File | 新建核对 3dm 文件 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 29 | `ScaleEach` | Scale multiple objects | 缩放多个物件 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 30 | `ArrayCrv` | Array along curve | 沿着曲线阵列 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 31 | `UndoSelection` | Undo selection | 复原选取 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 32 | `RedoSelection` |  |  | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 33 | `ClearUndoSelection` | Clear undo selection | 清除复原选取 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 34 | `Overlap` | Overlap | 重叠 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 35 | `OptionsExport` | Export options | 导出选项 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 36 | `OptionsImport` |  |  | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 37 | `OptionsMigrate` | Migrate options | 迁移选项 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 38 | `PurgeOrphanDrawings` | Purge orphan drawings | 清除孤立图纸 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 39 | `SelOrphanDrawings` |  |  | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 40 | `ZoomClippingDrawings` | ZoomClippingDrawings |  | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 41 | `ClippingDrawings` | Create clipping drawings | 创建截平面图纸 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 42 | `CreateClippingDrawingTemplate` | Create clipping drawing template | 创建截平面图纸模板 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 43 | `EditClippingDrawings` | Edit Clipping Drawings | 编辑截平面图纸 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 44 | `AlignClippingDrawings` | Align clipping drawings | 对齐截平面图纸 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 45 | `ClippingSections` | Create clipping sections in the world direction | 在世界平面中创建截平面剖面 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 46 | `AddGuide` | Toggle guide visibility | 切换辅助线可见性 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 47 | `ImportGuides` | Import guides | 导入辅助线 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 48 | `Attach` | Attach | 附加 | ❌ 缺失 | 未实现 | 纳入对应波次 1:1 实现 | W5/W8 |
| 49 | `GH2` | Grasshopper 2 | 载入 Grasshopper 2 | 🟡 部分对齐 | Blueprint (133 Rust nodes) | 纳入对应波次 1:1 实现 | W5/W8 |
| 50 | `SetDisplayMode` | Concept viewport | 概念工作视窗 | ✅ 已对齐 | 8 DisplayModes | 纳入对应波次 1:1 实现 | W5/W8 |
| 51 | `AI` | RhinoAI | 切换 RhinoAI 面板 | 🟡 部分对齐 | CLI + MCP (18 tools) | 纳入对应波次 1:1 实现 | W5/W8 |

## 3. 54 个 Rust 后端已实现但前端 Web UI 缺失的蓝图节点清单

以下 54 个节点已在 `crates/openrhino-blueprint/src/catalog.rs`（共 133 个）实现，但尚未同步至 `apps/desktop/src/core/blueprint/catalog.ts`（仅 79 个）：

`arch.extrude_profile`, `arch.level_stack`, `arch.stair_flight`, `arch.wall_openings`, `list.beams_between`, `list.collect_curves`, `list.collect_curves_dynamic`, `list.copy_to_points`, `list.curve_divide`, `list.eval_expr`, `list.get_float`, `list.length`, `list.loft_curve_list`, `list.make_vec3`, `list.nurbs_from_points`, `list.polyline_from_points`, `list.range`, `list.remap`, `list.series`, `math.graph_mapper`, `nurbs.blend_curves`, `nurbs.blend_srf`, `nurbs.crv_2view`, `nurbs.curve_high_degree`, `nurbs.cylinder`, `nurbs.extrude`, `nurbs.loft`, `nurbs.network_srf`, `nurbs.offset_shell`, `nurbs.perp_frames`, `nurbs.planar_trimmed`, `nurbs.project_curve`, `nurbs.rebuild_curve`, `nurbs.revolve`, `nurbs.sphere`, `nurbs.sweep1`, `nurbs.sweep2`, `nurbs.torus`, `nurbs.trim_srf`, `output.nurbs_brep`, `panel.diagrid`, `panel.diagrid_brep`, `panel.hex_grid`, `panel.quad_grid`, `panel.shell`, `solid.chamfer_box`, `subd.box`, `subd.cylinder`, `subd.extrude_box`, `subd.sphere`, `subd.to_nurbs_box`, `subd.torus`, `transform.color_pattern`, `transform.orient`

## 4. 文件 I/O 与行业互操作 1:1 对齐表 (30 导入 / 39 导出)

- **Rhino 9.0 导入插件 (29 + 原生 `.3dm` = 30)**: `Import_FBX`, `Import_PDF`, `Import_glTF`, `import_3MF`, `import_ACAD`, `import_AMF`, `import_DGN`, `import_DST`, `import_E57`, `import_GHS`, `import_GTS`, `import_IGES`, `import_LWO`, `import_M`, `import_OBJ`, `import_OFF`, `import_PLY`, `import_RAW`, `import_SKP`, `import_SLC`, `import_STEP`, `import_STL`, `import_SVG`, `import_Solidworks`, `import_VDA`, `import_VRML`, `import_WAMIT`, `import_X`, `import_points`
- **Rhino 9.0 导出插件 (38 + 原生 `.3dm` = 39)**: `ExportNavisWorks`, `Export_FBX`, `Export_glTF`, `export_3DS`, `export_3MF`, `export_ACAD`, `export_AI`, `export_AMF`, `export_CD`, `export_CSV`, `export_DAE`, `export_GHS`, `export_GTS`, `export_IGES`, `export_LWO`, `export_OBJ`, `export_PDF`, `export_PLY`, `export_POV`, `export_RAW`, `export_RIB`, `export_SAT`, `export_SKP`, `export_SLC`, `export_STEP`, `export_STL`, `export_SVG`, `export_UDO`, `export_USD`, `export_VDA`, `export_VRML`, `export_WMF`, `export_X`, `export_XAML`, `export_XGL`, `export_X_T`, `export_points`, `export_wamit`
- **OpenRhino-RS 现状**: 导入支持 `OBJ / STEP(基础) / JSON / FreeCAD桥接`；导出支持 `STEP(真NURBS B-Rep) / IGES / OBJ+MTL / STL / JSON`。

## 5. 12 波次模块化 1:1 对齐实施路线图 (`W1`–`W12`)

| 波次 | 优先级 | 核心交付范围 | 负责模块 |
| :---: | :---: | :--- | :--- |
| **W1** | P0 | 前端-Rust WASM 内核统一 + 54 蓝图节点同步 + 完整 12 OSnap + `Concept` 显示模式 + OptionsMigrate | `openrhino-nurbs`, `apps/desktop` |
| **W2** | P0 | 曲线绘制与编辑全量（`BlendCrv`, `Fillet`, `Offset`, `Extend`, `Trim`, `Split`, `StretchCrv`, `InflateCrv`, `PointsOn`） | `openrhino-nurbs`, `commands.ts` |
| **W3** | P0 | NURBS 曲面全量（`Sweep1/2`, `NetworkSrf`, `BlendSrf`, `Patch` V9, `FilletSrf`, `MatchSrf`, `OffsetSrf`, `Trim/Split`） | `openrhino-nurbs` |
| **W4** | P0 | 实体建模与编辑（`FilletEdge`, `ChamferEdge`, `Shell`, `Cap`, `Holes`, `PushPull`, 多线程容错布尔） | `openrhino-nurbs`, `openrhino-geom` |
| **W5** | P0 | SubD 细分曲面全套 + V9 `Knife`, `MatchSubD`, `SoftTransform`, `Bridge`, `InsertEdge` | `openrhino-subd`, `Viewport3D.tsx` |
| **W6** | P1 | 变动、UDT 空间变形（`CageEdit`, `FlowAlongSrf`, `Bend`, `Taper`, `Twist`）与 `ArrayCrv` / `ScaleEach` | `openrhino-geom`, `openrhino-nurbs` |
| **W7** | P1 | 选取（53 `Sel*` + `UndoSelection`）、可见性（`IsolateInViewports`）、CPlane、History、BlockEdit、Worksession | `apps/desktop` |
| **W8** | P1 | 工程出图、尺寸标注、剖面线、图纸配置 `Layout`、`Make2D` 与 V9 `ClippingDrawings` | 新建 `openrhino-drafting` |
| **W9** | P2 | 网格工具、`QuadRemesh`、`ShrinkWrap`、STL 修复与点云（`SplitPointCloud`） | `openrhino-geom` |
| **W10** | P2 | 几何分析（`Zebra`, `EMap`, `CurvatureGraph`, `DraftAngle`, `ShowEdges`）与 V9 `GlobalEdgeContinuity` | `openrhino-nurbs`, `Viewport3D.tsx` |
| **W11** | P2 | 渲染、灯光、贴图轴、Cycles/PBR、动画、`RhinoAI` 面板与 `RhinoCode` 脚本编辑器 | `openrhino-cli`, `apps/desktop` |
| **W12** | P3 | 原生 `.3dm` (openNURBS) + DWG/DXF/glTF/USD/FBX/SKP/PDF/SVG/IFC 全格式 I/O | `openrhino-geom`, `openrhino-freecad` |

## 6. 全部 962 条 Rhino 9.0 命令完整索引（按 18 大功能域）

> 完整可筛选电子表格见：[rhino9_command_matrix.csv](file:///E:/Code/OpenRhino-RS/docs/rhino9_command_matrix.csv)

### 01. 界面、文件与基础工具 (293 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 1 | `AddGuide` | 新增参考线 | YES | ❌ 缺失 | - | W1 |
| 5 | `AddNgonsToMesh` | 加入 Ngon 到网格 | NO | ❌ 缺失 | - | W1 |
| 11 | `AI` | 切换 RhinoAI 面板 | YES | 🟡 部分对齐 | CLI + MCP (18 tools) | W11 |
| 14 | `AlignVertices` | 以公差对齐顶点 | NO | ❌ 缺失 | - | W1 |
| 22 | `ApplyMesh` | 对应网格至 NURBS 曲面 | NO | ❌ 缺失 | - | W1 |
| 23 | `ApplyMeshUVN` | 对应网格 UVN | NO | ❌ 缺失 | - | W1 |
| 28 | `Arc` | 圆弧: 中心点、起点、角度 | NO | ✅ 已对齐 | Arc | W1 |
| 29 | `ArcBlend` | 弧形混接 | NO | ❌ 缺失 | - | W1 |
| 33 | `Array` | 矩形阵列 | NO | ❌ 缺失 | - | W1 |
| 44 | `AttachGHSData` | 附加 GHS 数据 | NO | ❌ 缺失 | - | W1 |
| 48 | `AutoSave` | 自动保存 | NO | ❌ 缺失 | - | W1 |
| 51 | `BatchRenderNamedViews` |  | NO | ❌ 缺失 | - | W1 |
| 54 | `Bevel` | 斜角 | NO | ✅ 已对齐 | SubDBevel | W5 |
| 56 | `BlendEdge` |  | NO | ❌ 缺失 | - | W1 |
| 57 | `BlendSrf` | 混接曲面 | NO | 🟡 部分对齐 | BP:nurbs.blend_srf | W3 |
| 58 | `Block` | 定义图块 | NO | 🟡 部分对齐 | BP:block.instance_array | W7 |
| 63 | `Boolean2Objects` |  | NO | ❌ 缺失 | - | W1 |
| 64 | `BooleanDifference` | 布尔运算差集 | NO | ✅ 已对齐 | BooleanDifference | W1 |
| 65 | `BooleanIntersection` | 布尔运算相交 | NO | ✅ 已对齐 | BooleanIntersection | W1 |
| 66 | `BooleanSplit` | 布尔运算分割 | NO | ❌ 缺失 | - | W1 |
| 67 | `BooleanUnion` | 布尔运算联集 | NO | ✅ 已对齐 | BooleanUnion | W1 |
| 70 | `BoundingBox` | 边框方块 | NO | ✅ 已对齐 | BoundingBox | W1 |
| 71 | `Box` | 立方体: 角对角、高度 | NO | ✅ 已对齐 | Box | W1 |
| 73 | `Bridge` | 桥接 | NO | 🟡 部分对齐 | Kernel:subd::bridge_faces | W5 |
| 78 | `Calc` | 计算器 | NO | ❌ 缺失 | - | W1 |
| 79 | `CalcRPN` |  | NO | ❌ 缺失 | - | W1 |
| 82 | `Cap` | 将平面洞加盖 | NO | ❌ 缺失 | - | W1 |
| 86 | `Chamfer` | 曲线斜角 | NO | ❌ 缺失 | - | W1 |
| 87 | `ChamferEdge` | 边缘斜角 | NO | ❌ 缺失 | - | W1 |
| 88 | `ChamferSrf` | 曲面斜角 | NO | ❌ 缺失 | - | W1 |
| 89 | `ChangeDegree` | 更改曲面阶数 | NO | ❌ 缺失 | - | W1 |
| 97 | `ClearAllMeshes` | 清除渲染与分析网格 | NO | ❌ 缺失 | - | W1 |
| 98 | `ClearAnalysisMeshes` | 清除分析网格 | NO | ❌ 缺失 | - | W1 |
| 101 | `ClearUndo` | 清除复原缓冲区 | NO | ❌ 缺失 | - | W1 |
| 102 | `ClearUndoSelection` | 清除复原选取 | YES | ❌ 缺失 | - | W1 |
| 106 | `CloseCrv` | 封闭开放的曲线 | NO | ❌ 缺失 | - | W1 |
| 115 | `CommandHelp` | 即时联机说明 | NO | ❌ 缺失 | - | W1 |
| 116 | `CommandHistory` | 指令历史 | NO | ❌ 缺失 | - | W1 |
| 117 | `Commands` |  | NO | ❌ 缺失 | - | W1 |
| 120 | `Connect` | 连接 | NO | ❌ 缺失 | - | W1 |
| 121 | `ConnectSrf` | 连接曲面 | NO | ❌ 缺失 | - | W1 |
| 122 | `Containers` | 容器 | NO | ❌ 缺失 | - | W1 |
| 123 | `ContinueCurve` | 续画曲线 | NO | ❌ 缺失 | - | W1 |
| 124 | `ContinueInterpCrv` |  | NO | ❌ 缺失 | - | W1 |
| 129 | `ConvertToSingleSpans` |  | NO | ❌ 缺失 | - | W1 |
| 130 | `Copy` | 复制 | NO | ✅ 已对齐 | Copy | W1 |
| 134 | `CopyToClipBoard` | 复制至剪贴板 | NO | ❌ 缺失 | - | W1 |
| 135 | `CopyToClipboardAt` | 以基点复制 | YES | ❌ 缺失 | - | W1 |
| 138 | `CPlane` | 还原工作平面 | NO | ❌ 缺失 | - | W1 |
| 139 | `Crease` | 锐边 | NO | 🟡 部分对齐 | CLI/Kernel:subd.crease | W5 |
| 140 | `CreaseSubDEdge` | 向细分物件边缘添加柔化锐边 | NO | ❌ 缺失 | - | W1 |
| 142 | `CreateSolid` | 自动建立实体 | NO | ❌ 缺失 | - | W1 |
| 145 | `Crv2View` | 从两个视图的曲线 | NO | 🟡 部分对齐 | BP:nurbs.crv_2view | W2 |
| 148 | `CrvSeam` | 调整封闭曲线的接缝 | NO | ❌ 缺失 | - | W1 |
| 150 | `CSec` | 从断面轮廓线建立曲线 | NO | ❌ 缺失 | - | W1 |
| 152 | `CullDegenerateMeshFaces` | 剔除退化的网格面 | NO | ❌ 缺失 | - | W1 |
| 157 | `CurvatureGraph` | 打开曲率图形 | NO | ❌ 缺失 | - | W1 |
| 158 | `CurvatureGraphOff` |  | NO | ❌ 缺失 | - | W1 |
| 159 | `Curve` | 控制点曲线 | NO | ✅ 已对齐 | InterpCrv | W2 |
| 160 | `CurveBoolean` | 曲线布尔运算 | NO | ❌ 缺失 | - | W1 |
| 163 | `Cut` | 剪切 | NO | ❌ 缺失 | - | W1 |
| 164 | `CutAt` | 以基点剪切 | YES | ❌ 缺失 | - | W1 |
| 165 | `CutPlane` | 切割用平面 | NO | ❌ 缺失 | - | W1 |
| 167 | `DeleteFaces` | 删除网格面 | NO | ❌ 缺失 | - | W1 |
| 168 | `DeleteMeshNgons` | 删除网格中的 Ngon | NO | ❌ 缺失 | - | W1 |
| 169 | `DeleteSubCrv` | 截断曲线 | NO | ❌ 缺失 | - | W1 |
| 182 | `Dim` | 直线尺寸标注 | NO | ❌ 缺失 | - | W1 |
| 195 | `Dir` | 分析方向 | NO | ❌ 缺失 | - | W1 |
| 202 | `DivideAlongCreases` | 沿着锐边分割 | NO | ❌ 缺失 | - | W1 |
| 220 | `DupMeshHoleBoundary` | 复制网格洞的边界 | NO | ❌ 缺失 | - | W1 |
| 221 | `EarthAnchorPoint` | 放置 GIS 地球定位锚点 | NO | ❌ 缺失 | - | W1 |
| 226 | `EditLightByLooking` | 以视图编辑灯光 | NO | ❌ 缺失 | - | W1 |
| 227 | `EditPtOn` | 打开编辑点 | NO | ❌ 缺失 | - | W1 |
| 228 | `EditScript` | 编辑 RhinoScript | NO | ❌ 缺失 | - | W1 |
| 230 | `Ellipsoid` | 椭圆体: 从中心点 | NO | ❌ 缺失 | - | W1 |
| 237 | `Enter` | 四个工作视窗 | NO | ❌ 缺失 | - | W1 |
| 240 | `ExpandSubDEdges` | 扩展边缘 | NO | ❌ 缺失 | - | W1 |
| 243 | `Export` | 导出选取的物件 | NO | ✅ 已对齐 | ExportSTEP/IGES/OBJ/STL | W12 |
| 244 | `ExportBitmaps` | 导出图片 | NO | ❌ 缺失 | - | W1 |
| 248 | `ExportRUIFile` | 导出 RUI 文件 | NO | ❌ 缺失 | - | W1 |
| 249 | `ExportWithOrigin` | 以原点导出... | NO | ❌ 缺失 | - | W1 |
| 250 | `Extend` | 延伸到边界 | NO | ❌ 缺失 | - | W1 |
| 251 | `ExtendCrvOnSrf` | 延伸曲面上的曲线 | NO | ❌ 缺失 | - | W1 |
| 252 | `ExtendDynamic` | 延伸曲线 | NO | ❌ 缺失 | - | W1 |
| 253 | `ExtendSrf` | 延伸曲面 | NO | ❌ 缺失 | - | W1 |
| 272 | `ExtractRenderMesh` | 提取渲染网格 | NO | ❌ 缺失 | - | W1 |
| 274 | `ExtractSubCrv` | 抽离子线段 | NO | ❌ 缺失 | - | W1 |
| 280 | `ExtrudeMesh` | 挤出网格 | NO | ❌ 缺失 | - | W1 |
| 285 | `ExtrudeSubD` | 挤出细分物件 | NO | ✅ 已对齐 | SubDExtrude | W5 |
| 286 | `Fair` | 整平曲线 | NO | ❌ 缺失 | - | W1 |
| 287 | `File` |  | NO | ❌ 缺失 | - | W1 |
| 288 | `FileExplorer` | 文件管理器 | NO | ❌ 缺失 | - | W1 |
| 289 | `Fill` | 填补 | NO | ❌ 缺失 | - | W1 |
| 290 | `Fillet` | 曲线圆角 | NO | 🟡 部分对齐 | BP:nurbs.fillet_corner | W2 |
| 291 | `FilletCorners` | 全部圆角 | NO | ❌ 缺失 | - | W1 |
| 292 | `FilletEdge` | 编辑斜角/圆角/混接边缘 | NO | ❌ 缺失 | - | W1 |
| 293 | `FilletSrf` | 曲面圆角 | NO | ❌ 缺失 | - | W1 |
| 296 | `FillMeshHole` | 填补网格洞 | NO | ❌ 缺失 | - | W1 |
| 297 | `FillMeshHoles` |  | NO | ❌ 缺失 | - | W1 |
| 300 | `FitCrv` | 重新逼近曲线 | NO | ❌ 缺失 | - | W1 |
| 302 | `FitSrf` | 以公差重新逼近曲面 | NO | ❌ 缺失 | - | W1 |
| 305 | `FlatShade` | 切换平坦着色模式 | NO | ❌ 缺失 | - | W1 |
| 306 | `FlattenSrf` |  | NO | ❌ 缺失 | - | W1 |
| 307 | `Flip` |  | NO | ❌ 缺失 | - | W1 |
| 309 | `FlowAlongSrf` | 沿着曲面流动 | NO | ❌ 缺失 | - | W1 |
| 320 | `Group` | 群组 | NO | ❌ 缺失 | - | W1 |
| 333 | `Help` | 说明主题 | NO | ✅ 已对齐 | Help | W1 |
| 338 | `HidePt` | 隐藏控制点 | NO | ❌ 缺失 | - | W1 |
| 346 | `Hyperlink` | 超连结工具 | NO | ❌ 缺失 | - | W1 |
| 347 | `Import` | 导入... | NO | ✅ 已对齐 | Import | W1 |
| 351 | `IncrementalSave` | 递增保存 | NO | ❌ 缺失 | - | W1 |
| 352 | `InfinitePlane` | 无限平面 | NO | ❌ 缺失 | - | W1 |
| 353 | `InflateCrv` | 扩张曲线 | YES | ❌ 缺失 | - | W1 |
| 354 | `Insert` | 插入 | NO | 🟡 部分对齐 | BP:block.instance_array | W7 |
| 356 | `InsertEdge` | 插入边缘 (循环) | NO | 🟡 部分对齐 | Kernel:subd::insert_edge_loop | W5 |
| 360 | `InsertLineIntoCrv` | 在曲线上插入直线 | NO | ❌ 缺失 | - | W1 |
| 361 | `InsertPoint` | 插入点 | NO | ❌ 缺失 | - | W1 |
| 373 | `IsolateLock` | 隔离锁定 | NO | ❌ 缺失 | - | W1 |
| 378 | `Knife` | 分割工具 | YES | ❌ 缺失 | - | W1 |
| 398 | `Lock` | 锁定 | NO | ✅ 已对齐 | Lock | W1 |
| 399 | `LockSwap` | 对调锁定与未锁定的物件 | NO | ❌ 缺失 | - | W1 |
| 403 | `MacroEditor` | 打开巨集编辑器 | NO | ❌ 缺失 | - | W1 |
| 404 | `Macros` | 巨集 | NO | ❌ 缺失 | - | W1 |
| 405 | `Maelstrom` | 绕转 | NO | ❌ 缺失 | - | W1 |
| 408 | `MakeNonPeriodic` |  | NO | ❌ 缺失 | - | W1 |
| 409 | `MakePeriodic` | 使曲面周期化 | NO | ❌ 缺失 | - | W1 |
| 410 | `MakeUniform` | 参数均匀化 | NO | ❌ 缺失 | - | W1 |
| 411 | `MakeUniformUV` |  | NO | ❌ 缺失 | - | W1 |
| 416 | `Match` | 衔接曲线 | NO | ❌ 缺失 | - | W1 |
| 417 | `MatchCrvDir` | 符合曲线方向 | NO | ❌ 缺失 | - | W1 |
| 420 | `MatchMeshEdge` | 衔接网格边缘 | NO | ❌ 缺失 | - | W1 |
| 422 | `MatchSrf` | 衔接曲面 | NO | ❌ 缺失 | - | W1 |
| 423 | `MatchSubD` | 将细分物件边缘与其它物件边缘衔接 | YES | ❌ 缺失 | - | W1 |
| 426 | `MergeAllEdges` |  | NO | ❌ 缺失 | - | W1 |
| 428 | `MergeEdge` |  | NO | ❌ 缺失 | - | W1 |
| 429 | `MergeFaces` | 合并网格面 | NO | ❌ 缺失 | - | W1 |
| 430 | `MergeSrf` | 合并曲面 | NO | ❌ 缺失 | - | W1 |
| 431 | `Mesh` | 转换曲面/多重曲面为网格 | NO | ✅ 已对齐 | ToMesh | W9 |
| 441 | `MeshFromPoints` | 从点建立网格 | NO | ❌ 缺失 | - | W1 |
| 442 | `MeshIntersect` | 网格相交 | NO | ❌ 缺失 | - | W1 |
| 447 | `MeshRepair` | 网格修复 | NO | ❌ 缺失 | - | W1 |
| 454 | `MikiRhino` | 显示或隐藏 MikiRhino 面板 | NO | ❌ 缺失 | - | W1 |
| 477 | `New` | 新建文件 | NO | ❌ 缺失 | - | W1 |
| 486 | `Notes` | 附注 | NO | ❌ 缺失 | - | W1 |
| 487 | `Offset` | 偏移曲线 | NO | 🟡 部分对齐 | BP:nurbs.offset_curve | W2 |
| 488 | `OffsetCrvOnSrf` | 偏移曲面上的曲线 | NO | ❌ 缺失 | - | W1 |
| 489 | `OffsetMesh` | 偏移网格 | NO | ❌ 缺失 | - | W1 |
| 490 | `OffsetMultiple` |  | NO | ❌ 缺失 | - | W1 |
| 491 | `OffsetNormal` | 往曲面法线方向偏移曲线 | NO | ❌ 缺失 | - | W1 |
| 492 | `OffsetSrf` | 偏移曲面 | NO | 🟡 部分对齐 | BP:nurbs.offset_shell | W3 |
| 493 | `OffsetSubD` | 偏移细分 | NO | ❌ 缺失 | - | W1 |
| 498 | `OneView` | 单一视图 | NO | ❌ 缺失 | - | W1 |
| 501 | `Open` | 打开文件 | NO | ✅ 已对齐 | ImportOBJ/STEP/JSON | W12 |
| 503 | `OptionsExport` | 导出选项 | YES | ❌ 缺失 | - | W1 |
| 504 | `OptionsImport` |  | YES | ❌ 缺失 | - | W1 |
| 505 | `OptionsMigrate` | 迁移选项 | YES | ❌ 缺失 | - | W1 |
| 516 | `Output` | 单一网格面 | NO | ❌ 缺失 | - | W1 |
| 518 | `PackageManager` | 程序包管理器 | NO | ❌ 缺失 | - | W1 |
| 519 | `PackSubDFaces` | 细分面分组 | NO | ❌ 缺失 | - | W1 |
| 520 | `PackTextures` | 使贴图座标不重叠 | NO | ❌ 缺失 | - | W1 |
| 521 | `Pan` | 平移 | NO | ❌ 缺失 | - | W1 |
| 525 | `Paste` | 粘贴 | NO | ❌ 缺失 | - | W1 |
| 526 | `PasteAsBlock` | 作为图块粘贴 | YES | ❌ 缺失 | - | W1 |
| 527 | `PasteAt` | 以基点粘贴 | YES | ❌ 缺失 | - | W1 |
| 529 | `PatchSingleFace` | 嵌入单一网格面 | NO | ❌ 缺失 | - | W1 |
| 538 | `Picture` | 图像 | NO | ❌ 缺失 | - | W1 |
| 542 | `PlanarDifference` | 平面差集 | NO | ❌ 缺失 | - | W1 |
| 543 | `PlanarIntersection` | 平面交集 | NO | ❌ 缺失 | - | W1 |
| 545 | `PlanarUnion` | 平面并集 | NO | ❌ 缺失 | - | W1 |
| 546 | `Plane` | 平面: 角对角 | NO | ✅ 已对齐 | Plane | W1 |
| 547 | `PlaneThroughPt` | 逼近数个点的平面 | NO | ❌ 缺失 | - | W1 |
| 549 | `Plugin` | 插件程序管理员 | NO | ❌ 缺失 | - | W1 |
| 550 | `Point` | 单点 | NO | ✅ 已对齐 | Point | W1 |
| 561 | `Polygon` | 多边形: 中心点、半径 | NO | ✅ 已对齐 | Polygon | W1 |
| 562 | `PolygonCount` | 计算网格面数 | NO | ❌ 缺失 | - | W1 |
| 569 | `Print` | 打印 | NO | ❌ 缺失 | - | W1 |
| 571 | `Project` | 投影 | NO | 🟡 部分对齐 | BP:nurbs.project_curve | W2 |
| 579 | `Purge` | 清除未使用的图块定义和图层 | NO | ❌ 缺失 | - | W1 |
| 581 | `PushPull` | 推拉 | NO | ✅ 已对齐 | PushPull | W1 |
| 583 | `QuadrangulateMesh` | 四角化网格 | NO | ❌ 缺失 | - | W1 |
| 585 | `QuadRemesh` | 用四边面重构网格 | NO | ❌ 缺失 | - | W1 |
| 586 | `Radiate` | 径向对称 | NO | ❌ 缺失 | - | W1 |
| 587 | `RadiateFind` | 查找细分径向对称图案 | NO | ❌ 缺失 | - | W1 |
| 590 | `ReadCommandFile` | 读取指令文件 | NO | ❌ 缺失 | - | W1 |
| 592 | `Rebuild` | 重建曲面 | NO | 🟡 部分对齐 | BP:nurbs.rebuild_curve | W2 |
| 593 | `RebuildCrvNonUniform` | 非一致性的重建曲线 | NO | ❌ 缺失 | - | W1 |
| 594 | `RebuildEdges` | 重建边缘 | NO | ❌ 缺失 | - | W1 |
| 595 | `RebuildMesh` | 重建网格 | NO | ❌ 缺失 | - | W1 |
| 596 | `RebuildMeshNormals` | 重建网格法线 | NO | ❌ 缺失 | - | W1 |
| 597 | `RebuildUV` | 重建 U 或 V 方向 | NO | ❌ 缺失 | - | W1 |
| 599 | `Rectangle` | 矩形: 角对角 | NO | ✅ 已对齐 | Rectangle | W1 |
| 602 | `RedoMultiple` | 多次重做... | NO | ❌ 缺失 | - | W1 |
| 603 | `RedoSelection` |  | YES | ❌ 缺失 | - | W1 |
| 604 | `RedoView` | 重做视图更改 | NO | ❌ 缺失 | - | W1 |
| 605 | `ReduceMesh` | 缩减网格面数 | NO | ❌ 缺失 | - | W1 |
| 606 | `ReducePointCloud` | 缩减点云 | NO | ❌ 缺失 | - | W1 |
| 607 | `RefitTrim` | 重新逼近已修剪曲面 | NO | ❌ 缺失 | - | W1 |
| 608 | `Reflect` | 镜面对称 | NO | ❌ 缺失 | - | W1 |
| 609 | `RefreshAllTextures` | 更新所有贴图 | NO | ❌ 缺失 | - | W1 |
| 614 | `RemoveCrease` | 移除细分物件或网格的锐边 | NO | 🟡 部分对齐 | CLI/Kernel:subd.remove_crease | W5 |
| 616 | `RemoveGuide` |  | NO | ❌ 缺失 | - | W1 |
| 619 | `RemoveMultiKnot` | 移除重数节点 | NO | ❌ 缺失 | - | W1 |
| 621 | `RemoveSymmetry` |  | NO | ❌ 缺失 | - | W1 |
| 622 | `Render` | 渲染 | NO | ❌ 缺失 | - | W1 |
| 623 | `RenderedViewport` | 渲染模式工作视窗 | NO | ❌ 缺失 | - | W1 |
| 624 | `RenderInWindow` | 在窗口中渲染 | NO | ❌ 缺失 | - | W1 |
| 625 | `RenderMergeIdenticalMaterials` | 合并材质 | NO | ❌ 缺失 | - | W1 |
| 626 | `RenderPreview` | 预览渲染 | NO | ❌ 缺失 | - | W1 |
| 627 | `RenderWindow` | 渲染窗口 | NO | ❌ 缺失 | - | W1 |
| 628 | `RepairSubD` | 修复细分 | NO | ❌ 缺失 | - | W1 |
| 629 | `Repeat` | 重复执行 | NO | ❌ 缺失 | - | W1 |
| 631 | `ReplaceEdge` | 替换曲面边缘 | NO | ❌ 缺失 | - | W1 |
| 632 | `Rescue3dmFile` | 修复 3DM 文件 | NO | ❌ 缺失 | - | W1 |
| 633 | `Reset` | 重置 | NO | ❌ 缺失 | - | W1 |
| 636 | `Revert` | 恢复 | NO | ❌ 缺失 | - | W1 |
| 642 | `Rotate` | 2D 旋转 | NO | ✅ 已对齐 | Rotate | W1 |
| 643 | `Rotate3D` |  | NO | ❌ 缺失 | - | W1 |
| 646 | `RotateView` | 旋转视图 | NO | ❌ 缺失 | - | W1 |
| 649 | `Save` | 储存文件 | NO | ✅ 已对齐 | ExportJSON/STEP/OBJ/STL | W12 |
| 650 | `SaveACopy` | 保存当前文件的副本 | NO | ❌ 缺失 | - | W1 |
| 651 | `SaveAs` | 另存文件... | NO | ❌ 缺失 | - | W1 |
| 652 | `SaveAsTemplate` | 另存模板... | NO | ❌ 缺失 | - | W1 |
| 655 | `SaveRenderWindowAs` | 另存渲染 | NO | ❌ 缺失 | - | W1 |
| 656 | `SaveSmall` | 最小化保存 | NO | ❌ 缺失 | - | W1 |
| 657 | `SaveWindowLayout` |  | NO | ❌ 缺失 | - | W1 |
| 658 | `Scale` | 三轴缩放 | NO | ✅ 已对齐 | Scale | W1 |
| 660 | `Scale2D` |  | NO | ❌ 缺失 | - | W1 |
| 666 | `ScriptEditor` | 脚本编辑器 | NO | ❌ 缺失 | - | W1 |
| 668 | `SelAll` | 全部选取 | NO | ✅ 已对齐 | SelAll | W1 |
| 729 | `SelNakedMeshEdgePt` | 显示并选取未熔接的网格边缘点 | NO | ❌ 缺失 | - | W1 |
| 731 | `SelNone` |  | NO | ✅ 已对齐 | SelNone | W1 |
| 755 | `SelSubDEdges` | 选取细分物件边缘 | NO | ❌ 缺失 | - | W1 |
| 781 | `SetRedrawOff` | 关闭画面重绘 | NO | ❌ 缺失 | - | W1 |
| 782 | `SetRedrawOn` |  | NO | ❌ 缺失 | - | W1 |
| 784 | `SetSpotlightToView` | 设置聚光灯至视图 | NO | ❌ 缺失 | - | W1 |
| 785 | `SetSurfaceTangent` | 曲面的正切方向 | NO | ❌ 缺失 | - | W1 |
| 788 | `SetViewToSpotlight` | 设置视图至聚光灯 | NO | ❌ 缺失 | - | W1 |
| 789 | `SetWorkingFolder` | 文件夹 | NO | ❌ 缺失 | - | W1 |
| 793 | `Shell` | 薄壳 | NO | ❌ 缺失 | - | W1 |
| 806 | `ShowPanel` | 贴图 | NO | ❌ 缺失 | - | W1 |
| 813 | `ShrinkWrap` |  | NO | ❌ 缺失 | - | W1 |
| 815 | `SimplifyCrv` | 简化直线与圆弧 | NO | ❌ 缺失 | - | W1 |
| 820 | `Smash` | 压平 | NO | ❌ 缺失 | - | W1 |
| 830 | `SolidPtOn` | 打开实体点 | NO | ❌ 缺失 | - | W1 |
| 831 | `Sphere` | 球体: 中心点、半径 | NO | ✅ 已对齐 | Sphere | W1 |
| 832 | `SpinSubDEdge` |  | NO | ❌ 缺失 | - | W1 |
| 835 | `SplitDisjointMesh` | 分割未相接的网格 | NO | ❌ 缺失 | - | W1 |
| 836 | `SplitEdge` | 分割边缘 | NO | ❌ 缺失 | - | W1 |
| 838 | `SplitMeshEdge` | 分割网格边缘 | NO | ❌ 缺失 | - | W1 |
| 840 | `SplitRefitSurface` |  | NO | ❌ 缺失 | - | W1 |
| 843 | `Splop` | 球形对变 | NO | ❌ 缺失 | - | W1 |
| 845 | `Squish` | 压平 | NO | ❌ 缺失 | - | W1 |
| 846 | `SquishBack` |  | NO | ❌ 缺失 | - | W1 |
| 848 | `SrfPt` | 指定三或四个角建立曲面 | NO | ❌ 缺失 | - | W1 |
| 850 | `SrfSeam` | 调整封闭曲面的接缝 | NO | ❌ 缺失 | - | W1 |
| 851 | `Stitch` | 缝合 | NO | ❌ 缺失 | - | W1 |
| 852 | `Stretch` | 延展 | NO | ❌ 缺失 | - | W1 |
| 859 | `Subdivide` | 细分 | NO | 🟡 部分对齐 | CLI/Kernel:subd.subdivide | W5 |
| 864 | `SwapMeshEdge` | 对调网格边缘 | NO | ❌ 缺失 | - | W1 |
| 869 | `Symmetry` | 对称 | NO | ❌ 缺失 | - | W1 |
| 870 | `SynchronizeRenderColors` | 套用至材质颜色 | NO | ❌ 缺失 | - | W1 |
| 872 | `SystemInfo` | 系统信息 | NO | ❌ 缺失 | - | W1 |
| 878 | `TextObject` | 文字物件 | NO | ❌ 缺失 | - | W1 |
| 881 | `TiltView` | 倾斜视图 | NO | ❌ 缺失 | - | W1 |
| 886 | `ToNurbsCrv` | 将细分曲线转换为 NURBS 曲线 | NO | ❌ 缺失 | - | W1 |
| 887 | `Toolbar` | 显示或隐藏工具列 | NO | ❌ 缺失 | - | W1 |
| 890 | `ToSubDCrv` | 将曲线转换为细分曲线 | NO | ❌ 缺失 | - | W1 |
| 891 | `TriangulateMesh` |  | NO | ❌ 缺失 | - | W1 |
| 892 | `TriangulateNonPlanarQuads` |  | NO | ❌ 缺失 | - | W1 |
| 897 | `TurnTable` | 旋转盘 | NO | ✅ 已对齐 | Turntable | W1 |
| 899 | `TweenSurfaces` | 均分曲面 | NO | ❌ 缺失 | - | W1 |
| 902 | `UndoMultiple` | 多次复原 | NO | ❌ 缺失 | - | W1 |
| 903 | `UndoSelected` | 复原选取的物件 | NO | ❌ 缺失 | - | W1 |
| 904 | `UndoSelection` | 复原选取 | YES | ❌ 缺失 | - | W1 |
| 905 | `UndoView` | 复原视图更改 | NO | ❌ 缺失 | - | W1 |
| 906 | `Ungroup` | 解散群组 | NO | ❌ 缺失 | - | W1 |
| 908 | `UnifyMeshNormals` | 统一网格法线 | NO | ❌ 缺失 | - | W1 |
| 913 | `Unlock` |  | NO | ✅ 已对齐 | Unlock | W1 |
| 914 | `UnlockSelected` | 解除锁定选取的物件 | NO | ❌ 缺失 | - | W1 |
| 915 | `UnpackTextures` | 使贴图座标重叠 | NO | ❌ 缺失 | - | W1 |
| 916 | `UnrollSrf` | 摊平可展开的曲面 | NO | ❌ 缺失 | - | W1 |
| 918 | `UntrimAll` |  | NO | ❌ 缺失 | - | W1 |
| 927 | `VariableBlendSrf` |  | NO | ❌ 缺失 | - | W1 |
| 928 | `VariableChamferSrf` | 不等距曲面斜角 | NO | ❌ 缺失 | - | W1 |
| 929 | `VariableFilletSrf` | 不等距曲面圆角 | NO | ❌ 缺失 | - | W1 |
| 930 | `VariableOffsetSrf` | 不等距偏移曲面 | NO | ❌ 缺失 | - | W1 |
| 943 | `Visible` | 网页浏览器 | NO | ❌ 缺失 | - | W1 |
| 949 | `Weld` | 熔接网格 | NO | ❌ 缺失 | - | W1 |
| 953 | `WindowLayout` | 管理 UI 视窗布局 | NO | ❌ 缺失 | - | W1 |
| 958 | `Zoom` | 动态缩放 | NO | ✅ 已对齐 | ZoomExtents/ZoomSelected | W7 |
| 959 | `Zoom1To1Calibrate` |  | NO | ❌ 缺失 | - | W1 |
| 961 | `ZoomLens` |  | NO | ❌ 缺失 | - | W1 |
| 962 | `ZoomNaked` | 缩放至外露边缘 | NO | ❌ 缺失 | - | W1 |

### 02. 工作视窗、CPlane与显示模式 (37 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 47 | `AutoAlignCPlane` |  | NO | ❌ 缺失 | - | W1 |
| 49 | `BackgroundBitmap` | 放置背景图 | NO | ❌ 缺失 | - | W1 |
| 104 | `ClippingPlane` | 截平面 | NO | ✅ 已对齐 | ClippingPlane | W1 |
| 108 | `CloseViewport` | 关闭工作视窗 | NO | ❌ 缺失 | - | W1 |
| 197 | `DisableClippingPlane` | 停用截平面 | NO | ❌ 缺失 | - | W1 |
| 205 | `DollyZoom` | 推移缩放 | NO | ❌ 缺失 | - | W1 |
| 234 | `EnableClippingPlane` |  | NO | ❌ 缺失 | - | W1 |
| 374 | `IsoMetric` | 西北 | NO | ❌ 缺失 | - | W1 |
| 389 | `Lens` | 设置镜头长度 | NO | ❌ 缺失 | - | W1 |
| 400 | `LockViewport` | 锁定工作视窗 | NO | ❌ 缺失 | - | W1 |
| 424 | `MaxViewport` | 最大化/还原工作视窗 | NO | ❌ 缺失 | - | W1 |
| 457 | `ModelingAids` | 设置同步工作平面模式 | NO | ❌ 缺失 | - | W1 |
| 469 | `MPlane` | 动态工作平面 | NO | ❌ 缺失 | - | W1 |
| 471 | `NamedCPlane` | 选取已储存的工作平面 | NO | ❌ 缺失 | - | W1 |
| 478 | `NewFloatingViewport` | 新增浮动工作视窗 | NO | ❌ 缺失 | - | W1 |
| 479 | `NewViewport` | 新增工作视窗 | NO | ❌ 缺失 | - | W1 |
| 502 | `Options` | 设置旋转递增 | NO | ✅ 已对齐 | Options | W1 |
| 509 | `OrientCameraToSrf` | 正对曲面 | NO | ❌ 缺失 | - | W1 |
| 541 | `Plan` | 正对工作平面 | NO | ❌ 缺失 | - | W1 |
| 570 | `PrintDisplay` | 打印显示 | NO | ❌ 缺失 | - | W1 |
| 591 | `ReadViewportsFromFile` | 从文件读取工作视窗配置 | NO | ❌ 缺失 | - | W1 |
| 644 | `RotateCamera` | 往上看 | NO | ❌ 缺失 | - | W1 |
| 776 | `SetObjectDisplayMode` | 设置物件的显示属性 | NO | ❌ 缺失 | - | W1 |
| 779 | `SetPerFaceColorByFacePack` | 为细分面分组分别设置颜色 | NO | ❌ 缺失 | - | W1 |
| 787 | `SetView` | 工作平面 Top | NO | ✅ 已对齐 | Top/Front/Right/Perspective | W7 |
| 790 | `Shade` | 着色 | NO | ❌ 缺失 | - | W1 |
| 791 | `ShadeSelected` | 切换仅着色选取的物件模式 | NO | ❌ 缺失 | - | W1 |
| 841 | `SplitViewportHorizontal` | 水平分割工作视窗 | NO | ❌ 缺失 | - | W1 |
| 842 | `SplitViewportVertical` | 垂直分割工作视窗 | NO | ❌ 缺失 | - | W1 |
| 871 | `SynchronizeViews` | 视图同步化 | NO | ❌ 缺失 | - | W1 |
| 873 | `TabVisibility` | 视图 | NO | ❌ 缺失 | - | W1 |
| 882 | `ToggleFloatingViewport` | 切换工作视窗的浮动状态 | NO | ❌ 缺失 | - | W1 |
| 883 | `ToggleSubDDisplay` | 细分显示 | NO | ❌ 缺失 | - | W1 |
| 932 | `View` |  | NO | ❌ 缺失 | - | W1 |
| 940 | `ViewportProperties` | 17 毫米摄影机 | NO | ❌ 缺失 | - | W1 |
| 941 | `ViewportTabs` | 工作视窗标签控制列 | NO | ❌ 缺失 | - | W1 |
| 947 | `WalkAbout` | 导览 | NO | ❌ 缺失 | - | W1 |

### 03. 物件锁点、操作轴与建模辅助 (43 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 15 | `AlongLine` | 轨迹直线上 | NO | ❌ 缺失 | - | W1 |
| 16 | `AlongParallel` | 平行线上 | NO | ❌ 缺失 | - | W1 |
| 53 | `Between` | 两点间 | NO | ❌ 缺失 | - | W1 |
| 85 | `CenterSnap` | 中心点 | NO | ❌ 缺失 | - | W1 |
| 198 | `DisableOsnap` | 启用/停用物件锁点 | NO | ❌ 缺失 | - | W1 |
| 236 | `EndSnap` | 端点 | NO | ❌ 缺失 | - | W1 |
| 311 | `From` | 基准点 | NO | ❌ 缺失 | - | W1 |
| 319 | `Grid` | 格线间距 | NO | ✅ 已对齐 | Grid | W1 |
| 322 | `GumballAlignment` | 至工作平面 | NO | ❌ 缺失 | - | W1 |
| 323 | `GumballAutoReset` | 自动重置操作轴 | NO | ❌ 缺失 | - | W1 |
| 324 | `GumballRelocate` | 重新定位操作轴 | NO | ❌ 缺失 | - | W1 |
| 349 | `ImportGuides` | 导入辅助线 | YES | ❌ 缺失 | - | W1 |
| 366 | `IntersectionSnap` | 交点物件锁点 | NO | ❌ 缺失 | - | W1 |
| 379 | `KnotSnap` | 节点 | NO | ❌ 缺失 | - | W1 |
| 453 | `MidPoint` | 中点 | NO | ❌ 缺失 | - | W1 |
| 474 | `NearSnap` | 最近点 | NO | ❌ 缺失 | - | W1 |
| 484 | `NoEcho` | 端点、点、中点、中心点、交点、切点、垂直点、四分点 | NO | ❌ 缺失 | - | W1 |
| 485 | `NoSnap` | 无物件锁点 | NO | ❌ 缺失 | - | W1 |
| 495 | `OnCurve` | 曲线上 | NO | ❌ 缺失 | - | W1 |
| 499 | `OnPOlySurface` | 多重曲面上 | NO | ❌ 缺失 | - | W1 |
| 500 | `OnSurface` | 曲面上 | NO | ❌ 缺失 | - | W1 |
| 506 | `OptionsPage` | 智慧轨迹选项 | NO | ❌ 缺失 | - | W1 |
| 513 | `Ortho` | 切换正交 | NO | ✅ 已对齐 | Ortho | W1 |
| 514 | `OrthoAngle` |  | NO | ❌ 缺失 | - | W1 |
| 515 | `Osnap` |  | NO | ✅ 已对齐 | Osnap | W1 |
| 531 | `Perpendicular` | 垂直点 | NO | ❌ 缺失 | - | W1 |
| 532 | `PerpendicularFrom` | 垂直起点 | NO | ❌ 缺失 | - | W1 |
| 533 | `PersistentOnCurve` |  | NO | ❌ 缺失 | - | W1 |
| 534 | `PersistentOnPolysurface` |  | NO | ❌ 缺失 | - | W1 |
| 535 | `PersistentOnSurface` |  | NO | ❌ 缺失 | - | W1 |
| 558 | `PointSnap` | 点物件锁点 | NO | ❌ 缺失 | - | W1 |
| 573 | `ProjectOSnap` | 切换投影至工作平面 | NO | ❌ 缺失 | - | W1 |
| 584 | `QuadrantSnap` | 四分点 | NO | ❌ 缺失 | - | W1 |
| 648 | `RunPythonScript` | 小步伐 | NO | ❌ 缺失 | - | W1 |
| 805 | `ShowOsnap` | 显示物件锁点面板 | NO | ❌ 缺失 | - | W1 |
| 819 | `SmartTrack` | 打开智慧轨迹 | NO | ❌ 缺失 | - | W1 |
| 822 | `SnapSize` |  | NO | ❌ 缺失 | - | W1 |
| 823 | `SnapToLocked` | 锁点于锁定的物件 | NO | ❌ 缺失 | - | W1 |
| 824 | `SnapToMeshObject` | 锁点到网格物件 | NO | ❌ 缺失 | - | W1 |
| 825 | `SnapToSubDObject` |  | NO | ❌ 缺失 | - | W1 |
| 874 | `Tan` | 切点 | NO | ❌ 缺失 | - | W1 |
| 875 | `TangentFrom` | 正切起点 | NO | ❌ 缺失 | - | W1 |
| 931 | `Vertex` | 顶点 | NO | ❌ 缺失 | - | W1 |

### 04. 选取与可见性管理 (108 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 3 | `AddNextU` | 加选 U 方向的下一点 | NO | ❌ 缺失 | - | W7 |
| 4 | `AddNextV` | 加选 V 方向的下一点 | NO | ❌ 缺失 | - | W7 |
| 7 | `AddPrevU` |  | NO | ❌ 缺失 | - | W7 |
| 8 | `AddPrevV` |  | NO | ❌ 缺失 | - | W7 |
| 336 | `HideInViewports` | 在工作视窗中隐藏 | YES | ❌ 缺失 | - | W7 |
| 339 | `HideSwap` | 对调隐藏与显示的物件 | NO | ❌ 缺失 | - | W7 |
| 370 | `InvertPt` | 反选点选取集合 | NO | ❌ 缺失 | - | W7 |
| 371 | `Isolate` | 隔离 | NO | ✅ 已对齐 | Isolate | W7 |
| 472 | `NamedSelections` | 已命名选集 | NO | ❌ 缺失 | - | W7 |
| 482 | `NextU` | U 方向的下一点 | NO | ❌ 缺失 | - | W7 |
| 483 | `NextV` | V 方向的下一点 | NO | ❌ 缺失 | - | W7 |
| 517 | `Overlap` | 重叠 | YES | ❌ 缺失 | - | W7 |
| 530 | `Pause` | 物件组 A | NO | ❌ 缺失 | - | W7 |
| 567 | `PrevU` |  | NO | ❌ 缺失 | - | W7 |
| 568 | `PrevV` |  | NO | ❌ 缺失 | - | W7 |
| 669 | `SelAnnotationStyle` | 以注解样式选取 | NO | ❌ 缺失 | - | W7 |
| 671 | `SelBlockInstance` | 选取全部图块引例 | NO | ❌ 缺失 | - | W7 |
| 672 | `SelBlockInstanceNamed` |  | NO | ❌ 缺失 | - | W7 |
| 673 | `SelBoundary` | 以边界曲线选取 | NO | ❌ 缺失 | - | W7 |
| 674 | `SelBox` | 以立方体选取 | NO | ❌ 缺失 | - | W7 |
| 675 | `SelBrush` | 以笔刷选取 | NO | ❌ 缺失 | - | W7 |
| 676 | `SelBrushPoints` | 以笔刷选取点 | NO | ❌ 缺失 | - | W7 |
| 678 | `SelChain` | 以 G0 连续性连锁选取 | NO | ❌ 缺失 | - | W7 |
| 680 | `SelCircular` | 以圆形选取 | NO | ❌ 缺失 | - | W7 |
| 681 | `SelClippingPlane` | 选取截平面 | NO | ❌ 缺失 | - | W7 |
| 682 | `SelClippingPlaneInViewport` | 选取工作视窗中的截平面 | NO | ❌ 缺失 | - | W7 |
| 683 | `SelClosedCrv` | 选取封闭的曲线 | NO | ❌ 缺失 | - | W7 |
| 684 | `SelClosedMesh` | 选取封闭的网格 | NO | ❌ 缺失 | - | W7 |
| 685 | `SelClosedPolysrf` | 选取封闭的多重曲面 | NO | ❌ 缺失 | - | W7 |
| 686 | `SelClosedSrf` | 选取封闭的曲面 | NO | ❌ 缺失 | - | W7 |
| 687 | `SelColor` | 以颜色选取 | NO | ❌ 缺失 | - | W7 |
| 688 | `SelConnected` | 选取相邻的点 | NO | ❌ 缺失 | - | W7 |
| 689 | `SelControlPoint` | 选取控制点 | NO | ❌ 缺失 | - | W7 |
| 690 | `SelControlPointRegion` | 选取控制点范围 | NO | ❌ 缺失 | - | W7 |
| 692 | `SelCrv` | 选取曲线 | NO | ✅ 已对齐 | SelCrv | W7 |
| 694 | `SelDimAngular` |  | NO | ❌ 缺失 | - | W7 |
| 695 | `SelDimCentermark` |  | NO | ❌ 缺失 | - | W7 |
| 696 | `SelDimLinear` | 选取线性尺寸标注 | NO | ❌ 缺失 | - | W7 |
| 697 | `SelDimOrdinate` |  | NO | ❌ 缺失 | - | W7 |
| 698 | `SelDimOverride` | 选取具有属性覆盖的尺寸标注 | NO | ❌ 缺失 | - | W7 |
| 699 | `SelDimRadial` |  | NO | ❌ 缺失 | - | W7 |
| 700 | `SelDimTextOverride` | 选取具有文本覆盖的尺寸标注 | NO | ❌ 缺失 | - | W7 |
| 701 | `SelDot` | 选取注解点 | NO | ❌ 缺失 | - | W7 |
| 702 | `SelDup` | 选取重复的物件 | NO | ❌ 缺失 | - | W7 |
| 703 | `SelDupAll` |  | NO | ❌ 缺失 | - | W7 |
| 704 | `SelectionFilter` | 选取过滤器 | NO | ❌ 缺失 | - | W7 |
| 705 | `SelectionFilterEdges` | 选取过滤器：边缘 | NO | ❌ 缺失 | - | W7 |
| 706 | `SelectionFilterFaces` | 选取过滤器：网格面 | NO | ❌ 缺失 | - | W7 |
| 707 | `SelectionFilterNone` | 选取过滤器：无 | NO | ❌ 缺失 | - | W7 |
| 708 | `SelectionFilterVertices` | 选取过滤器：顶点 | NO | ❌ 缺失 | - | W7 |
| 709 | `SelEdgeLoop` | 选取边缘循环 | NO | ❌ 缺失 | - | W7 |
| 710 | `SelEdgeRing` | 选取环形边缘 | NO | ❌ 缺失 | - | W7 |
| 711 | `SelExtrusion` | 选取挤出物件 | NO | ❌ 缺失 | - | W7 |
| 712 | `SelFaceLoop` | 选取面循环 | NO | ❌ 缺失 | - | W7 |
| 713 | `SelFacesToBoundary` |  | NO | ❌ 缺失 | - | W7 |
| 714 | `SelFence` | 篱选 | NO | ❌ 缺失 | - | W7 |
| 715 | `SelFontUse` | 按字体选择文本 | NO | ❌ 缺失 | - | W7 |
| 716 | `SelGroup` | 以群组名称选取 | NO | ❌ 缺失 | - | W7 |
| 717 | `SelHatch` | 选取剖面线 | NO | ❌ 缺失 | - | W7 |
| 718 | `SelID` | 以物件 ID 选取 | NO | ❌ 缺失 | - | W7 |
| 719 | `SelKey` | 以索引选取 | NO | ❌ 缺失 | - | W7 |
| 720 | `SelKeyValue` | 以索引和值选取 | NO | ❌ 缺失 | - | W7 |
| 721 | `SelLast` | 最后建立的物件 | NO | ✅ 已对齐 | SelLast | W7 |
| 722 | `SelLayer` | 以图层选取 | NO | ❌ 缺失 | - | W7 |
| 723 | `SelLayerNumber` |  | NO | ❌ 缺失 | - | W7 |
| 724 | `SelLight` | 选取灯光 | NO | ❌ 缺失 | - | W7 |
| 725 | `SelLine` | 选取直线 | NO | ❌ 缺失 | - | W7 |
| 726 | `SelLineType` | 以线型选取 | NO | ❌ 缺失 | - | W7 |
| 727 | `SelMesh` | 选取网格 | NO | ❌ 缺失 | - | W7 |
| 728 | `SelMirroredBlocks` |  | NO | ❌ 缺失 | - | W7 |
| 730 | `SelName` | 以物件名称选取 | NO | ❌ 缺失 | - | W7 |
| 732 | `SelNonManifold` | 选取有非流形边缘的物件 | NO | ❌ 缺失 | - | W7 |
| 734 | `SelOpenCrv` | 选取开放的曲线 | NO | ❌ 缺失 | - | W7 |
| 735 | `SelOpenMesh` | 选取开放的网格 | NO | ❌ 缺失 | - | W7 |
| 736 | `SelOpenPolySrf` | 选取开放的多重曲面 | NO | ❌ 缺失 | - | W7 |
| 737 | `SelOpenSrf` | 选取开放的曲面 | NO | ❌ 缺失 | - | W7 |
| 740 | `SelPicture` | 选取图像 | NO | ❌ 缺失 | - | W7 |
| 741 | `SelPlanarCrv` | 选取平面曲线 | NO | ❌ 缺失 | - | W7 |
| 742 | `SelPlanarSrf` | 选取平面曲面 | NO | ❌ 缺失 | - | W7 |
| 743 | `SelPolyline` | 选取多重直线 | NO | ❌ 缺失 | - | W7 |
| 744 | `SelPolySrf` | 选取多重曲面 | NO | ✅ 已对齐 | SelPolysrf | W7 |
| 745 | `SelPrev` | 上一个 | NO | ❌ 缺失 | - | W7 |
| 746 | `SelPt` | 选取点 | NO | ❌ 缺失 | - | W7 |
| 747 | `SelPtCloud` | 选取点云 | NO | ❌ 缺失 | - | W7 |
| 748 | `SelRectangular` | 选取一个矩形区域 | NO | ❌ 缺失 | - | W7 |
| 749 | `SelSelfIntersectingCrv` | 选取自相交曲线 | NO | ❌ 缺失 | - | W7 |
| 750 | `SelShortCrv` | 选取过短的曲线 | NO | ❌ 缺失 | - | W7 |
| 751 | `SelSmall` |  | NO | ❌ 缺失 | - | W7 |
| 752 | `SelSrf` | 选取曲面 | NO | ✅ 已对齐 | SelSrf | W7 |
| 753 | `SelSubD` | 选取细分物件 | NO | ❌ 缺失 | - | W7 |
| 754 | `SelSubDCrv` | 选取细分曲线 | NO | ❌ 缺失 | - | W7 |
| 756 | `SelText` |  | NO | ❌ 缺失 | - | W7 |
| 757 | `SelTrimmedSrf` | 选取修剪过的曲面 | NO | ❌ 缺失 | - | W7 |
| 758 | `SelU` | 选取 U 方向 | NO | ❌ 缺失 | - | W7 |
| 759 | `SelUntrimmedSrf` | 选取未修剪的曲面 | NO | ❌ 缺失 | - | W7 |
| 760 | `SelUV` | 选取 UV 方向 | NO | ❌ 缺失 | - | W7 |
| 761 | `SelV` | 选取 V 方向 | NO | ❌ 缺失 | - | W7 |
| 762 | `SelValue` | 以值选取 | NO | ❌ 缺失 | - | W7 |
| 763 | `SelVisible` | 选取可见的物件 | NO | ❌ 缺失 | - | W7 |
| 764 | `SelVolumeObject` | 以体积选取物件 | NO | ❌ 缺失 | - | W7 |
| 765 | `SelVolumeSphere` | 以球体选取 | NO | ❌ 缺失 | - | W7 |
| 803 | `ShowInViewports` |  | YES | ❌ 缺失 | - | W7 |
| 807 | `ShowPt` |  | NO | ❌ 缺失 | - | W7 |
| 810 | `ShowSelectedInViewport` | 在工作视窗中显示选定物件 | NO | ❌ 缺失 | - | W7 |
| 854 | `SubCrv` | 选取子曲线 | NO | ❌ 缺失 | - | W7 |
| 884 | `ToggleSubDFaceEdgeVertex` | 边缘顶点开关 | NO | ❌ 缺失 | - | W7 |
| 909 | `Unisolate` |  | NO | ❌ 缺失 | - | W7 |
| 911 | `UnisolateLock` |  | NO | ❌ 缺失 | - | W7 |

### 05. 曲线绘制与编辑 (60 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 19 | `ApplyCrv` |  | NO | ❌ 缺失 | - | W2 |
| 55 | `BlendCrv` | 垂直混接 | NO | 🟡 部分对齐 | BP:nurbs.blend_curves | W2 |
| 83 | `Catenary` | 悬链线 | NO | ❌ 缺失 | - | W2 |
| 95 | `Circle` | 圆: 中心点、半径 | NO | ✅ 已对齐 | Circle | W2 |
| 119 | `Conic` | 圆锥线 | NO | ❌ 缺失 | - | W2 |
| 125 | `Contour` | 等距断面线 | NO | ❌ 缺失 | - | W2 |
| 126 | `Convert` | 将曲线转换为多重直线 | NO | ❌ 缺失 | - | W2 |
| 144 | `CreateUVCrv` | 建立 UV 曲线 | NO | ❌ 缺失 | - | W2 |
| 147 | `CrvEnd` |  | NO | ❌ 缺失 | - | W2 |
| 149 | `CrvStart` | 标示曲线起点 | NO | ❌ 缺失 | - | W2 |
| 151 | `CullControlPolygon` | 隐藏背面控制点连线 | NO | ❌ 缺失 | - | W2 |
| 161 | `CurveThroughPolyline` | 从多重直线建立控制点曲线 | NO | ❌ 缺失 | - | W2 |
| 162 | `CurveThroughPt` | 多重直线: 通过数个点 | NO | ❌ 缺失 | - | W2 |
| 201 | `Divide` | 依线段数目分段曲线 | NO | ❌ 缺失 | - | W2 |
| 213 | `DrapePt` | 在物件上产生布帘点 | NO | ❌ 缺失 | - | W2 |
| 215 | `DupBorder` | 复制边框 | NO | ❌ 缺失 | - | W2 |
| 216 | `DupEdge` | 复制边缘 | NO | ❌ 缺失 | - | W2 |
| 217 | `DupFaceBorder` | 复制面的边框 | NO | ❌ 缺失 | - | W2 |
| 219 | `DupMeshEdge` |  | NO | ❌ 缺失 | - | W2 |
| 229 | `Ellipse` | 椭圆: 从中心点 | NO | ❌ 缺失 | - | W2 |
| 235 | `EndBulge` | 调整曲线端点转折 | NO | ❌ 缺失 | - | W2 |
| 261 | `ExtractIsoCurve` | 抽离结构线 | NO | 🟡 部分对齐 | BP:nurbs.iso_curve | W2 |
| 271 | `ExtractPt` | 抽离点 | NO | ❌ 缺失 | - | W2 |
| 275 | `ExtractWireframe` | 抽离线框 | NO | ❌ 缺失 | - | W2 |
| 301 | `FitCurveToSurface` |  | NO | ❌ 缺失 | - | W2 |
| 304 | `Flat` |  | NO | ❌ 缺失 | - | W2 |
| 325 | `HandleCurve` |  | NO | ❌ 缺失 | - | W2 |
| 330 | `HBar` | 控制杆编辑器 | NO | ❌ 缺失 | - | W2 |
| 332 | `Helix` | 弹簧线 | NO | ✅ 已对齐 | Helix | W2 |
| 345 | `Hyperbola` | 双曲线 | NO | ❌ 缺失 | - | W2 |
| 355 | `InsertControlPoint` | 插入一个控制点 | NO | ❌ 缺失 | - | W2 |
| 358 | `InsertKink` | 插入锐角点 | NO | ❌ 缺失 | - | W2 |
| 365 | `Intersect` | 物件相交 | NO | ❌ 缺失 | - | W2 |
| 368 | `IntersectTwoSets` | 以两组物件计算相交 | NO | ❌ 缺失 | - | W2 |
| 391 | `Line` | 直线 | NO | ✅ 已对齐 | Line | W2 |
| 393 | `Lines` | 线段 | NO | ❌ 缺失 | - | W2 |
| 394 | `LineThroughPt` | 逼近数个点的直线 | NO | ❌ 缺失 | - | W2 |
| 414 | `MarkFoci` | 标示焦点 | NO | ❌ 缺失 | - | W2 |
| 443 | `MeshOutline` | 网格轮廓线 | NO | ❌ 缺失 | - | W2 |
| 461 | `MoveExtractedIsocurve` |  | NO | ❌ 缺失 | - | W2 |
| 467 | `MoveUVN` | UVN 移动 | NO | ❌ 缺失 | - | W2 |
| 468 | `MoveUVNOff` |  | NO | ❌ 缺失 | - | W2 |
| 522 | `Parabola` | 从焦点建立抛物线 | NO | ❌ 缺失 | - | W2 |
| 523 | `Parabola3Pt` | 抛物线 - 三点 | NO | ❌ 缺失 | - | W2 |
| 551 | `PointCloud` | 点云 | NO | ❌ 缺失 | - | W2 |
| 552 | `PointCloudSection` | 点云断面线 | NO | ❌ 缺失 | - | W2 |
| 554 | `PointGrid` | 点格 | NO | ❌ 缺失 | - | W2 |
| 563 | `Polyline` | 多重直线 | NO | ✅ 已对齐 | Polyline | W2 |
| 564 | `PolylineOnMesh` | 多重直线: 网格上 | NO | ❌ 缺失 | - | W2 |
| 577 | `PtOffSelected` | 关闭选取物件的点 | NO | ❌ 缺失 | - | W2 |
| 578 | `Pull` | 拉回 | NO | ❌ 缺失 | - | W2 |
| 613 | `RemoveControlPoint` | 移除一个控制点 | NO | ❌ 缺失 | - | W2 |
| 667 | `Section` | 断面线 | NO | ❌ 缺失 | - | W2 |
| 794 | `ShortPath` | 测地线 (最短路径) | NO | ❌ 缺失 | - | W2 |
| 814 | `Silhouette` | 轮廓线 | NO | ❌ 缺失 | - | W2 |
| 816 | `Sketch` | 描绘 | NO | ❌ 缺失 | - | W2 |
| 833 | `Spiral` | 螺旋线 | NO | ❌ 缺失 | - | W2 |
| 839 | `SplitPointCloud` | 分割点云 | YES | ❌ 缺失 | - | W2 |
| 898 | `TweenCurves` | 均分曲线 | NO | ❌ 缺失 | - | W2 |
| 948 | `Weight` | 编辑控制点权值 | NO | ❌ 缺失 | - | W2 |

### 06. NURBS曲面建模与编辑 (44 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 155 | `CurvatureAnalysis` | 曲率分析 | NO | ❌ 缺失 | - | W3 |
| 156 | `CurvatureAnalysisOff` |  | NO | ❌ 缺失 | - | W3 |
| 171 | `DevLoft` | 可展开放样 | NO | ❌ 缺失 | - | W3 |
| 208 | `DraftAngleAnalysis` | 拔模角度分析 | NO | ❌ 缺失 | - | W3 |
| 209 | `DraftAngleAnalysisOff` |  | NO | ❌ 缺失 | - | W3 |
| 210 | `DragMode` | 设置拖拽模式 | NO | ❌ 缺失 | - | W3 |
| 211 | `DragStrength` | 拖拽强度 | NO | ❌ 缺失 | - | W3 |
| 212 | `Drape` | 在物件上产生布帘曲面 | NO | ❌ 缺失 | - | W3 |
| 222 | `EdgeContinuity` | 边缘连续性 | NO | ❌ 缺失 | - | W3 |
| 223 | `EdgeSrf` | 以二、三或四个边缘曲线建立曲面 | NO | ❌ 缺失 | - | W3 |
| 231 | `EMap` | 环境贴图 | NO | ❌ 缺失 | - | W3 |
| 232 | `EMapOff` |  | NO | ❌ 缺失 | - | W3 |
| 239 | `EvaluateUVPt` |  | NO | ❌ 缺失 | - | W3 |
| 294 | `FilletSrfCrv` |  | NO | ❌ 缺失 | - | W3 |
| 295 | `FilletSrfToRail` |  | NO | ❌ 缺失 | - | W3 |
| 315 | `GlobalEdgeContinuity` | 整体边缘连续性 | YES | ❌ 缺失 | - | W3 |
| 321 | `Gumball` | 操作轴 | NO | ✅ 已对齐 | Gumball | W3 |
| 357 | `InsertEditPoint` |  | NO | ❌ 缺失 | - | W3 |
| 359 | `InsertKnot` | 插入节点 | NO | ❌ 缺失 | - | W3 |
| 380 | `Lasso` | 以套索圈选点 | NO | ❌ 缺失 | - | W3 |
| 401 | `Loft` | 放样 | NO | ✅ 已对齐 | Loft | W3 |
| 476 | `NetworkSrf` | 从网线建立曲面 | NO | 🟡 部分对齐 | BP:nurbs.network_srf | W3 |
| 528 | `Patch` | 嵌面 | YES | ❌ 缺失 | - | W3 |
| 544 | `PlanarSrf` | 以平面曲线建立曲面 | NO | 🟡 部分对齐 | BP:nurbs.planar_trimmed | W3 |
| 553 | `PointDeviation` | 点集合偏差值 | NO | ❌ 缺失 | - | W3 |
| 557 | `PointsFromUV` | 以 UV 座标建立点 | NO | ❌ 缺失 | - | W3 |
| 589 | `RailRevolve` |  | NO | ❌ 缺失 | - | W3 |
| 617 | `RemoveKnot` | 移除节点 | NO | ❌ 缺失 | - | W3 |
| 637 | `Revolve` | 旋转成形 | NO | ✅ 已对齐 | Revolve | W3 |
| 641 | `RibbonOffset` | 彩带偏移 | NO | ❌ 缺失 | - | W3 |
| 659 | `Scale1D` | 沿着 X 展开 | NO | ✅ 已对齐 | Scale1D | W3 |
| 771 | `SetDisplayMode` | 着色模式工作视窗 | YES | ✅ 已对齐 | 8 DisplayModes | W1 |
| 796 | `ShowDir` | 显示方向 | NO | ❌ 缺失 | - | W3 |
| 797 | `ShowDirOff` |  | NO | ❌ 缺失 | - | W3 |
| 847 | `SrfControlPtGrid` |  | NO | ❌ 缺失 | - | W3 |
| 849 | `SrfPtGrid` | 从点格建立曲面 | NO | ❌ 缺失 | - | W3 |
| 865 | `Sweep1` | 单轨扫掠 | NO | 🟡 部分对齐 | BP:nurbs.sweep1 | W3 |
| 867 | `Sweep2` | 双轨扫掠 | NO | 🟡 部分对齐 | BP:nurbs.sweep2 | W3 |
| 879 | `ThicknessAnalysis` | 厚度分析 | NO | ❌ 缺失 | - | W3 |
| 880 | `ThicknessAnalysisOff` |  | NO | ❌ 缺失 | - | W3 |
| 933 | `ViewCaptureToClipboard` |  | NO | ❌ 缺失 | - | W3 |
| 934 | `ViewCaptureToFile` | 捕捉工作视窗至文件 | NO | ✅ 已对齐 | ViewCaptureToFile | W3 |
| 956 | `Zebra` | 斑马纹分析 | NO | ❌ 缺失 | - | W3 |
| 957 | `ZebraOff` |  | NO | ❌ 缺失 | - | W3 |

### 07. 实体建模、布尔与推拉 (43 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 37 | `ArrayHole` | 以洞做阵列 | NO | ❌ 缺失 | - | W4 |
| 38 | `ArrayHolePolar` | 以洞做环形阵列 | NO | ❌ 缺失 | - | W4 |
| 68 | `Boss` | 凸毂 | NO | ❌ 缺失 | - | W4 |
| 118 | `Cone` | 圆锥体 | NO | ✅ 已对齐 | Cone | W4 |
| 132 | `CopyHole` | 复制一个平面上的洞 | NO | ❌ 缺失 | - | W4 |
| 166 | `Cylinder` | 圆柱体 | NO | ✅ 已对齐 | Cylinder | W4 |
| 276 | `ExtrudeCrv` | 直线挤出 | NO | ✅ 已对齐 | ExtrudeCrv | W4 |
| 277 | `ExtrudeCrvAlongCrv` | 沿着曲线挤出 | NO | ❌ 缺失 | - | W4 |
| 278 | `ExtrudeCrvTapered` | 挤出曲线成锥状 | NO | ❌ 缺失 | - | W4 |
| 279 | `ExtrudeCrvToPoint` | 挤出至点 | NO | ❌ 缺失 | - | W4 |
| 281 | `ExtrudeSrf` | 挤出曲面 | NO | ❌ 缺失 | - | W4 |
| 282 | `ExtrudeSrfAlongCrv` | 沿着曲线挤出曲面 | NO | ❌ 缺失 | - | W4 |
| 283 | `ExtrudeSrfTapered` | 挤出曲面成锥状 | NO | ❌ 缺失 | - | W4 |
| 284 | `ExtrudeSrfToPoint` | 挤出曲面至点 | NO | ❌ 缺失 | - | W4 |
| 298 | `Fin` | 往曲面法线方向挤出曲线 | NO | ❌ 缺失 | - | W4 |
| 310 | `FoldFace` | 将面折叠 | NO | ❌ 缺失 | - | W4 |
| 362 | `Inset` | 插入 | NO | ✅ 已对齐 | Inset | W4 |
| 407 | `MakeHole` | 建立洞 | NO | ❌ 缺失 | - | W4 |
| 425 | `MergeAllCoplanarFaces` |  | NO | ❌ 缺失 | - | W4 |
| 427 | `MergeCoplanarFace` | 合并两个共平面的面 | NO | ❌ 缺失 | - | W4 |
| 460 | `MoveEdge` | 移动边缘 | NO | ❌ 缺失 | - | W4 |
| 462 | `MoveFace` | 将面移动 | NO | ❌ 缺失 | - | W4 |
| 463 | `MoveHole` | 将洞移动 | NO | ❌ 缺失 | - | W4 |
| 465 | `MoveUntrimmedEdge` |  | NO | ❌ 缺失 | - | W4 |
| 466 | `MoveUntrimmedFace` |  | NO | ❌ 缺失 | - | W4 |
| 524 | `Paraboloid` | 抛物面锥体 | NO | ❌ 缺失 | - | W4 |
| 539 | `Pipe` | 圆管 (平头盖) | NO | ✅ 已对齐 | Pipe | W4 |
| 540 | `PlaceHole` |  | NO | ❌ 缺失 | - | W4 |
| 582 | `Pyramid` | 棱锥 | NO | ❌ 缺失 | - | W4 |
| 638 | `RevolvedHole` | 旋转成洞 | NO | ❌ 缺失 | - | W4 |
| 639 | `Rib` | 肋 | NO | ❌ 缺失 | - | W4 |
| 640 | `Ribbon` | 彩带 | NO | ❌ 缺失 | - | W4 |
| 645 | `RotateHole` | 将洞旋转 | NO | ❌ 缺失 | - | W4 |
| 647 | `RoundHole` | 建立圆洞 | NO | ❌ 缺失 | - | W4 |
| 817 | `Slab` | 以多重直线挤出成厚片 | NO | ❌ 缺失 | - | W4 |
| 837 | `SplitFace` | 将面分割 | NO | ❌ 缺失 | - | W4 |
| 888 | `Torus` | 环状体 | NO | ✅ 已对齐 | Torus | W4 |
| 894 | `TruncatedCone` | 平顶锥体 | NO | ❌ 缺失 | - | W4 |
| 895 | `TruncatedPyramid` | 平顶棱锥 | NO | ❌ 缺失 | - | W4 |
| 896 | `Tube` | 圆柱管 | NO | ❌ 缺失 | - | W4 |
| 912 | `UnjoinEdge` | 取消边缘的组合状态 | NO | ❌ 缺失 | - | W4 |
| 919 | `UntrimHoles` | 将洞删除 | NO | ❌ 缺失 | - | W4 |
| 954 | `WireCut` | 线切割 | NO | ❌ 缺失 | - | W4 |

### 08. 细分曲面 SubD 全套 (12 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 402 | `LoftSubD` | 细分放样 | NO | ❌ 缺失 | - | W5 |
| 470 | `MultiPipe` | 细分多管相交 | NO | ❌ 缺失 | - | W5 |
| 855 | `SubDBox` | 细分立方体 | NO | ✅ 已对齐 | SubDBox | W5 |
| 856 | `SubDCone` | 细分圆锥体 | NO | ❌ 缺失 | - | W5 |
| 857 | `SubDCylinder` | 细分圆柱体 | NO | ✅ 已对齐 | SubDCylinder | W5 |
| 858 | `SubDEllipsoid` | 细分椭球体 | NO | ❌ 缺失 | - | W5 |
| 860 | `SubDPlane` | 细分平面 | NO | ✅ 已对齐 | SubDPlane | W5 |
| 861 | `SubDSphere` | 细分球体 | NO | ✅ 已对齐 | SubDSphere | W5 |
| 862 | `SubDTorus` | 细分环状体 | NO | ✅ 已对齐 | SubDTorus | W5 |
| 863 | `SubDTruncatedCone` | 细分平顶锥体 | NO | ❌ 缺失 | - | W5 |
| 866 | `Sweep1SubD` | 细分单轨扫掠 | NO | ❌ 缺失 | - | W5 |
| 868 | `Sweep2SubD` | 细分双轨扫掠 | NO | ❌ 缺失 | - | W5 |

### 09. 网格、QuadRemesh与点云 (56 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 80 | `CameraTarget` | 放置目标点 | NO | ❌ 缺失 | - | W9 |
| 81 | `Cancel` | 取消 | NO | ❌ 缺失 | - | W9 |
| 109 | `CollapseMeshEdge` | 折叠网格边缘 | NO | ❌ 缺失 | - | W9 |
| 110 | `CollapseMeshFace` | 折叠网格面 | NO | ❌ 缺失 | - | W9 |
| 111 | `CollapseMeshFacesByArea` | 以面积 | NO | ❌ 缺失 | - | W9 |
| 112 | `CollapseMeshFacesByAspectRatio` | 以长宽比 | NO | ❌ 缺失 | - | W9 |
| 113 | `CollapseMeshFacesByEdgeLength` | 以边缘长度 | NO | ❌ 缺失 | - | W9 |
| 114 | `CollapseMeshVertex` | 折叠网格顶点 | NO | ❌ 缺失 | - | W9 |
| 173 | `DigCalibrate` | 校正测量手臂 | NO | ❌ 缺失 | - | W9 |
| 174 | `DigClick` |  | NO | ❌ 缺失 | - | W9 |
| 175 | `DigDisconnect` |  | NO | ❌ 缺失 | - | W9 |
| 176 | `Digitize` | 连接测量手臂 | NO | ❌ 缺失 | - | W9 |
| 177 | `DigLine` | 量测手臂 - 法线 | NO | ❌ 缺失 | - | W9 |
| 178 | `DigPause` | 暂停测量手臂 | NO | ❌ 缺失 | - | W9 |
| 179 | `DigScale` | 设置测量手臂缩放比 | NO | ❌ 缺失 | - | W9 |
| 180 | `DigSection` | 建立平面断面曲线 | NO | ❌ 缺失 | - | W9 |
| 181 | `DigSketch` | 以测量手臂描绘曲线 | NO | ❌ 缺失 | - | W9 |
| 257 | `ExtractConnectedMeshFaces` | 抽离相接的网格面 | NO | ❌ 缺失 | - | W9 |
| 258 | `ExtractControlPolygon` | 以控制点连线建立网格 | NO | ❌ 缺失 | - | W9 |
| 260 | `ExtractDuplicateMeshFaces` | 抽离重复的网格面 | NO | ❌ 缺失 | - | W9 |
| 263 | `ExtractMeshEdges` | 抽离网格边缘 | NO | ❌ 缺失 | - | W9 |
| 264 | `ExtractMeshFaces` | 抽离网格面 | NO | ❌ 缺失 | - | W9 |
| 265 | `ExtractMeshFacesByArea` | 以面积抽离网格面 | NO | ❌ 缺失 | - | W9 |
| 266 | `ExtractMeshFacesByAspectRatio` | 以长宽比抽离网格面 | NO | ❌ 缺失 | - | W9 |
| 267 | `ExtractMeshFacesByDraftAngle` | 以拔模角度抽离网格面 | NO | ❌ 缺失 | - | W9 |
| 268 | `ExtractmeshFacesByEdgeLength` | 以边缘长度抽离网格面 | NO | ❌ 缺失 | - | W9 |
| 269 | `ExtractMeshPart` | 抽离个别的网格 | NO | ❌ 缺失 | - | W9 |
| 331 | `Heightfield` | 以图片灰阶高度 | NO | ❌ 缺失 | - | W9 |
| 363 | `InterpCrv` | 内插点曲线 | NO | ✅ 已对齐 | InterpCrv | W9 |
| 364 | `InterpcrvOnSrf` |  | NO | ❌ 缺失 | - | W9 |
| 376 | `JoinCopy` |  | NO | ❌ 缺失 | - | W9 |
| 432 | `MeshBooleanDifference` | 网格布尔运算差集 | NO | ❌ 缺失 | - | W9 |
| 433 | `MeshBooleanIntersection` | 网格布尔运算相交 | NO | ❌ 缺失 | - | W9 |
| 434 | `MeshBooleanSplit` | 网格布尔运算分割 | NO | ❌ 缺失 | - | W9 |
| 435 | `MeshBooleanUnion` | 网格布尔运算联集 | NO | ❌ 缺失 | - | W9 |
| 436 | `MeshBox` | 网格立方体 | NO | ❌ 缺失 | - | W9 |
| 437 | `MeshCone` | 网格圆锥体 | NO | ❌ 缺失 | - | W9 |
| 438 | `MeshCylinder` | 网格圆柱体 | NO | ❌ 缺失 | - | W9 |
| 439 | `MeshEllipsoid` | 网格椭圆体: 从中心点 | NO | ❌ 缺失 | - | W9 |
| 440 | `MeshFromLines` | 从直线建立网格 | NO | ❌ 缺失 | - | W9 |
| 444 | `MeshPatch` | 网格嵌面 | NO | ❌ 缺失 | - | W9 |
| 445 | `MeshPlane` | 网格平面 | NO | ❌ 缺失 | - | W9 |
| 446 | `MeshPolyline` | 以封闭的多重直线建立网格 | NO | ❌ 缺失 | - | W9 |
| 448 | `MeshSphere` | 网格球体 | NO | ❌ 缺失 | - | W9 |
| 449 | `MeshSplit` | 分割网格 | NO | ❌ 缺失 | - | W9 |
| 450 | `MeshTorus` | 网格环状体 | NO | ❌ 缺失 | - | W9 |
| 451 | `MeshTrim` | 修剪网格 | NO | ❌ 缺失 | - | W9 |
| 452 | `MeshTruncatedCone` | 网格平顶锥体 | NO | ❌ 缺失 | - | W9 |
| 458 | `Move` | 移动 | NO | ✅ 已对齐 | Move | W9 |
| 556 | `Points` | 多点 | NO | ✅ 已对齐 | Points | W9 |
| 559 | `PointsOff` |  | NO | ✅ 已对齐 | PointsOff | W9 |
| 920 | `Unweld` |  | NO | ❌ 缺失 | - | W9 |
| 921 | `UnweldEdge` |  | NO | ❌ 缺失 | - | W9 |
| 922 | `UnweldVertex` |  | NO | ❌ 缺失 | - | W9 |
| 950 | `WeldEdge` | 熔接网格边缘 | NO | ❌ 缺失 | - | W9 |
| 951 | `WeldVertices` | 熔接网格顶点 | NO | ❌ 缺失 | - | W9 |

### 10. 变动、UDT变形与阵列 (42 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 12 | `Align` | 向上对齐 | NO | ❌ 缺失 | - | W6 |
| 34 | `ArrayCrv` | 沿着曲线阵列 | YES | ❌ 缺失 | - | W6 |
| 35 | `ArrayCrvOld` |  | NO | ❌ 缺失 | - | W6 |
| 36 | `ArrayCrvOnSrf` | 沿着曲面上的曲线阵列 | NO | ❌ 缺失 | - | W6 |
| 39 | `ArrayLinear` | 直线阵列 | NO | ✅ 已对齐 | ArrayLinear | W6 |
| 40 | `ArrayPolar` | 环形阵列 | NO | ✅ 已对齐 | ArrayPolar | W6 |
| 41 | `ArraySrf` | 在曲面上阵列 | NO | ❌ 缺失 | - | W6 |
| 52 | `Bend` | 弯曲 | NO | ❌ 缺失 | - | W6 |
| 72 | `BoxEdit` | 方块编辑 | NO | ❌ 缺失 | - | W6 |
| 76 | `Cage` |  | NO | ❌ 缺失 | - | W6 |
| 77 | `CageEdit` | 变形控制器编辑 | NO | ❌ 缺失 | - | W6 |
| 200 | `Distribute` | 平均分布 | NO | ❌ 缺失 | - | W6 |
| 233 | `Enable` |  | NO | ❌ 缺失 | - | W6 |
| 270 | `ExtractOriginalCaptives` | 抽离受控物件 | NO | ❌ 缺失 | - | W6 |
| 303 | `FixedLengthCrvEdit` | 编辑曲线但不改变长度 | NO | ❌ 缺失 | - | W6 |
| 308 | `Flow` | 沿着曲线流动 | NO | ❌ 缺失 | - | W6 |
| 455 | `Mirror` | 镜像 | NO | ✅ 已对齐 | Mirror | W6 |
| 459 | `MoveCrv` | 移动副曲线 | NO | ❌ 缺失 | - | W6 |
| 507 | `Orient` | 定位: 两点 | NO | 🟡 部分对齐 | BP:transform.orient | W6 |
| 508 | `Orient3Pt` |  | NO | 🟡 部分对齐 | BP:transform.orient | W6 |
| 510 | `OrientCrvToEdge` | 定位曲线至边缘 | NO | ❌ 缺失 | - | W6 |
| 511 | `OrientOncrv` | 垂直定位至曲线 | NO | ❌ 缺失 | - | W6 |
| 512 | `OrientOnSrf` | 定位至曲面 | NO | ❌ 缺失 | - | W6 |
| 574 | `ProjectToCPlane` | 投影至工作平面 | NO | ❌ 缺失 | - | W6 |
| 610 | `ReleaseFromCage` | 从变形控制器中释放物件 | NO | ❌ 缺失 | - | W6 |
| 611 | `RemapCPlane` | 重新对应至工作平面 | NO | ❌ 缺失 | - | W6 |
| 661 | `ScaleByPlane` | 在定义的平面上缩放 | NO | ❌ 缺失 | - | W6 |
| 662 | `ScaleEach` | 缩放多个物件 | YES | ❌ 缺失 | - | W6 |
| 663 | `ScaleNU` | 不等比缩放 | NO | ❌ 缺失 | - | W6 |
| 664 | `ScalePositions` | 缩放位置 | NO | ❌ 缺失 | - | W6 |
| 677 | `SelCaptives` | 选取受控制物件 | NO | ❌ 缺失 | - | W6 |
| 691 | `SelControls` | 选取控制物件 | NO | ❌ 缺失 | - | W6 |
| 780 | `SetPt` | 设置点 | NO | ❌ 缺失 | - | W6 |
| 792 | `Shear` | 倾斜 | NO | ❌ 缺失 | - | W6 |
| 818 | `Slide` | 滑动 | NO | ❌ 缺失 | - | W6 |
| 826 | `SoftEditCrv` | 不等量编辑曲线 | NO | ❌ 缺失 | - | W6 |
| 827 | `SoftEditSrf` |  | NO | ❌ 缺失 | - | W6 |
| 828 | `SoftMove` | 不等量移动 | NO | ❌ 缺失 | - | W6 |
| 829 | `SoftTransform` | 柔性变动 | YES | ❌ 缺失 | - | W6 |
| 853 | `StretchCrv` | 拉伸曲线 | YES | ❌ 缺失 | - | W6 |
| 876 | `Taper` | 锥状化 | NO | ❌ 缺失 | - | W6 |
| 900 | `Twist` | 扭转 | NO | ✅ 已对齐 | Twist | W6 |

### 11. 工程出图、标注与图纸配置 (77 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 13 | `AlignClippingDrawings` | 对齐截平面图纸 | YES | ❌ 缺失 | - | W8 |
| 42 | `Arrowhead` | 加入/移除曲线箭头 | NO | ❌ 缺失 | - | W8 |
| 59 | `BlockContent` | 制图符号 | YES | ❌ 缺失 | - | W8 |
| 74 | `BringForward` | 向前 | NO | ❌ 缺失 | - | W8 |
| 75 | `BringtoFront` | 最前面 | NO | ❌ 缺失 | - | W8 |
| 84 | `Centermark` | 标注圆心 | NO | ❌ 缺失 | - | W8 |
| 91 | `ChangeSpace` | 更改空间 | NO | ❌ 缺失 | - | W8 |
| 99 | `ClearClippingSections` | 清除截平面剖面 | NO | ❌ 缺失 | - | W8 |
| 100 | `ClearDrawOrder` | 清除显示顺序 | NO | ❌ 缺失 | - | W8 |
| 103 | `ClippingDrawings` | 创建截平面图纸 | YES | ❌ 缺失 | - | W8 |
| 105 | `ClippingSections` |  | YES | ❌ 缺失 | - | W8 |
| 127 | `ConvertDots` | 转换注解点 | NO | ❌ 缺失 | - | W8 |
| 131 | `CopyDetailToViewport` |  | NO | ❌ 缺失 | - | W8 |
| 133 | `CopyLayout` | 复制图纸配置 | NO | ❌ 缺失 | - | W8 |
| 137 | `CopyViewportToDetail` | 将工作视窗复制为子视图 | NO | ❌ 缺失 | - | W8 |
| 141 | `CreateClippingDrawingTemplate` | 创建截平面图纸模板 | YES | ❌ 缺失 | - | W8 |
| 170 | `Detail` | 新增子视图 | NO | ❌ 缺失 | - | W8 |
| 183 | `DimAligned` | 对齐尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 184 | `DimAngle` | 角度尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 185 | `DimArea` | 面积尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 186 | `DimCreaseAngle` | 平面夹角 | NO | ❌ 缺失 | - | W8 |
| 187 | `DimCurveLength` | 曲线长度尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 188 | `DimDiameter` | 直径尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 189 | `DimOrdinate` | 纵座标尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 190 | `DimRadius` | 半径尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 191 | `DimRecenterText` | 置中尺寸标注文字 | NO | ❌ 缺失 | - | W8 |
| 192 | `DimRotated` | 旋转尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 193 | `DimUserText` |  | YES | ❌ 缺失 | - | W8 |
| 194 | `DimVolume` |  | NO | ❌ 缺失 | - | W8 |
| 207 | `Dot` | 注解点 | NO | ❌ 缺失 | - | W8 |
| 214 | `DupAnnotationStyle` | 建立注解样式副本 | NO | ❌ 缺失 | - | W8 |
| 224 | `EditClippingDrawings` |  | YES | ❌ 缺失 | - | W8 |
| 246 | `ExportLayout` |  | YES | ❌ 缺失 | - | W8 |
| 255 | `ExtractClippingSections` | 抽离截平面剖面 | NO | ❌ 缺失 | - | W8 |
| 256 | `ExtractClippingSlices` |  | NO | ❌ 缺失 | - | W8 |
| 262 | `ExtractLineTypeSegments` |  | NO | ❌ 缺失 | - | W8 |
| 299 | `FindText` | 搜索文字 | NO | ❌ 缺失 | - | W8 |
| 313 | `GeometricTolerance` | 几何公差 | YES | ❌ 缺失 | - | W8 |
| 326 | `Hatch` | 剖面线 | NO | ❌ 缺失 | - | W8 |
| 327 | `HatchBase` | 剖面线基准点 | NO | ❌ 缺失 | - | W8 |
| 328 | `HatchPattern` | 添加剖面线图案 | YES | ❌ 缺失 | - | W8 |
| 329 | `HatchScale` | 缩放剖面线 | NO | ❌ 缺失 | - | W8 |
| 335 | `HideInDetail` | 在子视图里隐藏 | NO | ❌ 缺失 | - | W8 |
| 337 | `HideLayersInDetail` |  | NO | ❌ 缺失 | - | W8 |
| 348 | `ImportAnnotationStyles` | 导入注解样式 | NO | ❌ 缺失 | - | W8 |
| 350 | `ImportLayout` | 导入图纸配置 | NO | ❌ 缺失 | - | W8 |
| 372 | `IsolateInViewports` | 限定到工作视窗显示 | YES | ❌ 缺失 | - | W8 |
| 384 | `Layout` | 新增图纸配置 | NO | ❌ 缺失 | - | W8 |
| 385 | `LayoutProperties` | 图纸配置属性 | NO | ❌ 缺失 | - | W8 |
| 386 | `Layouts` | 图纸配置 | YES | ❌ 缺失 | - | W8 |
| 387 | `Leader` | 标注引线 | NO | ❌ 缺失 | - | W8 |
| 395 | `LinetypeDisplay` | 线型显示开关 | NO | ❌ 缺失 | - | W8 |
| 396 | `LineTypes` | 文件属性页面: 线型 | NO | ❌ 缺失 | - | W8 |
| 406 | `Make2D` | 建立 2D 图面 | NO | ❌ 缺失 | - | W8 |
| 475 | `NestedClippingDrawing` |  | NO | ❌ 缺失 | - | W8 |
| 481 | `NextDetail` | 下一个子视图 | YES | ❌ 缺失 | - | W8 |
| 565 | `PrevDetail` | 预览子视图 | YES | ❌ 缺失 | - | W8 |
| 580 | `PurgeOrphanDrawings` | 清除孤立图纸 | YES | ❌ 缺失 | - | W8 |
| 635 | `RevCloud` | 修订云形 | NO | ❌ 缺失 | - | W8 |
| 653 | `SaveClippingSectionCPlanes` |  | NO | ❌ 缺失 | - | W8 |
| 654 | `SaveClippingSectionViews` |  | NO | ❌ 缺失 | - | W8 |
| 665 | `ScaleTextHeight` | 缩放文本高度 | NO | ❌ 缺失 | - | W8 |
| 693 | `SelDim` | 选取尺寸标注 | NO | ❌ 缺失 | - | W8 |
| 738 | `SelOrphanDrawings` |  | YES | ❌ 缺失 | - | W8 |
| 766 | `SendBackward` | 向后 | NO | ❌ 缺失 | - | W8 |
| 767 | `SendToback` | 最后面 | NO | ❌ 缺失 | - | W8 |
| 768 | `SetCurrentAnnotationStyle` | 设置注解型式 | NO | ❌ 缺失 | - | W8 |
| 769 | `SetDetailBorder` | 设置子视图边界 | YES | ❌ 缺失 | - | W8 |
| 775 | `SetLineType` | 设置线型 | NO | ❌ 缺失 | - | W8 |
| 802 | `ShowInDetail` |  | NO | ❌ 缺失 | - | W8 |
| 804 | `ShowLayersInDetail` | 将图层在子视图里隐藏 | NO | ❌ 缺失 | - | W8 |
| 809 | `ShowSelectedInDetail` | 将选取的物件在子视图里显示 | NO | ❌ 缺失 | - | W8 |
| 877 | `Text` | 文字 | NO | ❌ 缺失 | - | W8 |
| 910 | `UnisolateInViewports` | 取消限定到工作视窗显示 | YES | ❌ 缺失 | - | W8 |
| 925 | `UpdateClippingDrawings` | 更新截平面图纸 | NO | ❌ 缺失 | - | W8 |
| 935 | `ViewClippingSections` |  | NO | ❌ 缺失 | - | W8 |
| 960 | `ZoomClippingDrawings` |  | YES | ❌ 缺失 | - | W8 |

### 12. 图层、图块、群组与建构历史 (56 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 2 | `AddMissingBlockAttributeKeys` | 添加缺失的图块属性键 | NO | ❌ 缺失 | - | W7 |
| 6 | `AddObjectsToBlock` | 将物件添加到现有图块中 | NO | ❌ 缺失 | - | W7 |
| 9 | `AddToGroup` | 加入至群组 | NO | ❌ 缺失 | - | W7 |
| 10 | `Advanced` | 图层册视图 | NO | ❌ 缺失 | - | W7 |
| 30 | `Area` | 面积 | NO | ✅ 已对齐 | Area | W7 |
| 31 | `AreaCentroid` | 面积重心 | NO | ❌ 缺失 | - | W7 |
| 32 | `AreaMoments` | 面积力矩 | NO | ❌ 缺失 | - | W7 |
| 43 | `Attach` | 附加 | YES | ❌ 缺失 | - | W7 |
| 60 | `BlockEdit` | 编辑图块定义 | NO | ❌ 缺失 | - | W7 |
| 61 | `BlockManager` | 图块管理员 | NO | ❌ 缺失 | - | W7 |
| 62 | `BlockResetScale` | 图块比例重置 | NO | ❌ 缺失 | - | W7 |
| 90 | `ChangeLayer` | 更改物件图层 | NO | ❌ 缺失 | - | W7 |
| 92 | `ChangeToCurrentLayer` | 更改至目前的图层 | NO | ❌ 缺失 | - | W7 |
| 128 | `ConvertTextToBlockAttribute` | 将文字转换为图块属性 | NO | ❌ 缺失 | - | W7 |
| 136 | `CopyToLayer` | 复制物件至图层 | NO | ❌ 缺失 | - | W7 |
| 143 | `CreateUniqueBlock` | 创建唯一图块 | NO | ❌ 缺失 | - | W7 |
| 153 | `Current` | 目前的图层 | NO | ❌ 缺失 | - | W7 |
| 203 | `DocumentProperties` | 文件属性 | NO | ❌ 缺失 | - | W7 |
| 204 | `DocumentPropertiesPage` | 注解样式 | NO | ❌ 缺失 | - | W7 |
| 218 | `DupLayer` | 复制图层 | NO | ❌ 缺失 | - | W7 |
| 242 | `ExplodeBlock` | 炸开图块 | NO | ❌ 缺失 | - | W7 |
| 245 | `ExportBlockAttributes` | 导出图块属性 | YES | ❌ 缺失 | - | W7 |
| 247 | `ExportLinkedBlocks` |  | NO | ❌ 缺失 | - | W7 |
| 340 | `HighlightObjectLayers` | 高亮显示物件图层 | NO | ❌ 缺失 | - | W7 |
| 341 | `History` | 建构历史设置 | NO | ❌ 缺失 | - | W7 |
| 342 | `HistoryPurge` | 清除建构历史 | NO | ❌ 缺失 | - | W7 |
| 343 | `HistoryUpdate` | 更新选取物件的建构历史 | NO | ❌ 缺失 | - | W7 |
| 344 | `Hydrostatics` | 流体静力 | NO | ❌ 缺失 | - | W7 |
| 381 | `Layer` | 图层 | NO | ✅ 已对齐 | RhinoLayerPanel | W7 |
| 382 | `Layerbook` |  | NO | ❌ 缺失 | - | W7 |
| 383 | `LayerStateManager` | 图层状态管理员 | NO | ❌ 缺失 | - | W7 |
| 390 | `LimitReferenceModel` | 限制 | NO | ❌ 缺失 | - | W7 |
| 418 | `MatchLayer` |  | NO | ❌ 缺失 | - | W7 |
| 421 | `MatchProperties` | 匹配属性 | NO | ❌ 缺失 | - | W7 |
| 456 | `ModelBasePoint` | 设置模型基准点 | NO | ❌ 缺失 | - | W7 |
| 480 | `Next` | 下一个 | NO | ❌ 缺失 | - | W7 |
| 494 | `On` | 打开全部图层 | NO | ❌ 缺失 | - | W7 |
| 496 | `OneLayerOff` | 只关闭一个图层 | NO | ❌ 缺失 | - | W7 |
| 497 | `OneLayerOn` | 只打开一个图层 | NO | ❌ 缺失 | - | W7 |
| 566 | `Previous` | 上一个 | NO | ❌ 缺失 | - | W7 |
| 575 | `Properties` | 显示属性面板 | NO | ✅ 已对齐 | ArchInspector | W1 |
| 615 | `RemoveFromGroup` | 从群组去除 | NO | ❌ 缺失 | - | W7 |
| 620 | `RemovePerFaceColors` | 移除子面颜色 | NO | ❌ 缺失 | - | W7 |
| 630 | `ReplaceBlock` | 取代图块 | NO | ❌ 缺失 | - | W7 |
| 679 | `SelChildren` | 选取建构历史子物件 | NO | ❌ 缺失 | - | W7 |
| 733 | `SelObjectsWithHistory` | 选取有建构历史的物件 | NO | ❌ 缺失 | - | W7 |
| 739 | `SelParents` | 选取建构历史父物件 | NO | ❌ 缺失 | - | W7 |
| 770 | `SetDimensionLayer` |  | NO | ❌ 缺失 | - | W7 |
| 773 | `SetGroupName` | 设置群组名称 | NO | ❌ 缺失 | - | W7 |
| 774 | `SetLayerToObject` |  | NO | ❌ 缺失 | - | W7 |
| 907 | `UngroupAll` | 取消全部群组 | NO | ❌ 缺失 | - | W7 |
| 924 | `Update` | 更新图块 | NO | ❌ 缺失 | - | W7 |
| 944 | `Volume` | 体积 | NO | ✅ 已对齐 | Volume | W7 |
| 945 | `VolumeCentroid` | 体积重心 | NO | ❌ 缺失 | - | W7 |
| 946 | `VolumeMoments` | 体积力矩 | NO | ❌ 缺失 | - | W7 |
| 955 | `Worksession` |  | NO | ❌ 缺失 | - | W7 |

### 13. 几何分析、连续性与诊断修复 (46 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 17 | `Angle` | 角度 | NO | ❌ 缺失 | - | W10 |
| 45 | `Audit` | 核对 | NO | ❌ 缺失 | - | W10 |
| 46 | `Audit3dmFile` |  | YES | ❌ 缺失 | - | W10 |
| 69 | `Bounce` | 反弹 | NO | ❌ 缺失 | - | W10 |
| 93 | `Check` | 检查物件 | NO | ❌ 缺失 | - | W10 |
| 94 | `CheckNewObjects` |  | NO | ❌ 缺失 | - | W10 |
| 96 | `Clash` | 碰撞 | NO | ❌ 缺失 | - | W10 |
| 107 | `ClosestPt` | 数个物件的最接近点 | NO | ❌ 缺失 | - | W10 |
| 146 | `CrvDeviation` | 分析曲线偏差值 | NO | ❌ 缺失 | - | W10 |
| 154 | `Curvature` | 曲率 | NO | 🟡 部分对齐 | BP:nurbs.curvature_sample | W10 |
| 172 | `Diameter` | 直径 | NO | ❌ 缺失 | - | W10 |
| 199 | `Distance` | 距离显示 | NO | ✅ 已对齐 | Distance | W10 |
| 206 | `Domain` |  | NO | ❌ 缺失 | - | W10 |
| 238 | `EvaluatePt` | 点的座标 | NO | ❌ 缺失 | - | W10 |
| 241 | `Explode` | 炸开 | NO | ✅ 已对齐 | Explode | W10 |
| 254 | `ExtractBadSrf` |  | NO | ❌ 缺失 | - | W10 |
| 273 | `ExtractSrf` |  | NO | ❌ 缺失 | - | W10 |
| 312 | `GCon` | 两条曲线的几何连续性 | NO | ❌ 缺失 | - | W10 |
| 334 | `Hide` | 隐藏物件 | NO | ✅ 已对齐 | Hide | W10 |
| 367 | `IntersectSelf` | 自相交 | NO | ❌ 缺失 | - | W10 |
| 369 | `Invert` | 隐藏其它物件 | NO | ✅ 已对齐 | Invert | W10 |
| 375 | `Join` | 组合 | NO | ✅ 已对齐 | Join | W10 |
| 377 | `JoinEdge` | 组合两个外露边缘 | NO | ❌ 缺失 | - | W10 |
| 388 | `Length` | 长度 | NO | ❌ 缺失 | - | W10 |
| 397 | `List` | 列出物件数据 | NO | ❌ 缺失 | - | W10 |
| 560 | `PointsOn` | 打开控制点 | NO | ✅ 已对齐 | PointsOn | W10 |
| 588 | `Radius` | 半径 | NO | ❌ 缺失 | - | W10 |
| 601 | `Redo` |  | NO | ✅ 已对齐 | Redo | W10 |
| 612 | `RemoveAllNakedMicroEdges` | 移除所有点状外露边缘 | NO | ❌ 缺失 | - | W10 |
| 670 | `SelBadObjects` | 选取损坏的物件 | NO | ❌ 缺失 | - | W10 |
| 795 | `Show` |  | NO | ✅ 已对齐 | Show | W10 |
| 798 | `ShowEdges` | 显示边缘 | NO | ❌ 缺失 | - | W10 |
| 799 | `ShowEdgesOff` |  | NO | ❌ 缺失 | - | W10 |
| 800 | `ShowEnds` | 显示端点 | NO | ❌ 缺失 | - | W10 |
| 801 | `ShowEndsOff` | 关闭曲线端点显示 | NO | ❌ 缺失 | - | W10 |
| 808 | `ShowSelected` |  | NO | ❌ 缺失 | - | W10 |
| 811 | `ShrinkTrimmedSrf` | 缩回已修剪曲面 | NO | ❌ 缺失 | - | W10 |
| 812 | `ShrinkTrimmedSrfToEdge` |  | NO | ❌ 缺失 | - | W10 |
| 821 | `Smooth` | 使平滑 | NO | ❌ 缺失 | - | W10 |
| 834 | `Split` | 分割 | NO | ❌ 缺失 | - | W10 |
| 885 | `ToNurbs` | 转换为Nurbs | NO | ✅ 已对齐 | ToNURBS | W10 |
| 889 | `ToSubD` | 转换为细分物件 | NO | ✅ 已对齐 | ToSubD | W10 |
| 893 | `Trim` | 修剪 | NO | 🟡 部分对齐 | BP:nurbs.trim_srf | W3 |
| 901 | `Undo` | 复原 | NO | ✅ 已对齐 | Undo | W10 |
| 917 | `Untrim` |  | NO | ❌ 缺失 | - | W10 |
| 952 | `What` |  | NO | ✅ 已对齐 | What | W10 |

### 14. 渲染、灯光、贴图与动画 (40 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 18 | `ApplyBoxMapping` | 立方体贴图轴 | NO | ❌ 缺失 | - | W11 |
| 20 | `ApplyCustomMapping` | 自定义贴图轴 | NO | ❌ 缺失 | - | W11 |
| 21 | `ApplyCylindricalMapping` | 赋予圆柱体贴图轴 | NO | ❌ 缺失 | - | W11 |
| 24 | `ApplyOCSMapping` | 应用 OCS 贴图轴 | NO | ❌ 缺失 | - | W11 |
| 25 | `ApplyPlanarMapping` | 赋予平面贴图轴 | NO | ❌ 缺失 | - | W11 |
| 26 | `ApplySphericalMapping` | 赋予球体贴图轴 | NO | ❌ 缺失 | - | W11 |
| 27 | `ApplySurfaceMapping` | 赋予曲面 UV 贴图轴 | NO | ❌ 缺失 | - | W11 |
| 50 | `BakeMapping` | 烘焙贴图轴 | NO | ❌ 缺失 | - | W11 |
| 196 | `DirectionalLight` | 建立平行光 | NO | ❌ 缺失 | - | W11 |
| 225 | `EditLightByHighlight` | 反光 | NO | ❌ 缺失 | - | W11 |
| 259 | `ExtractCustomMappingObject` | 贴图轴物件 | NO | ❌ 缺失 | - | W11 |
| 392 | `LinearLight` | 建立管状灯 | NO | ❌ 缺失 | - | W11 |
| 412 | `MappingWidget` | 显示贴图轴 | NO | ❌ 缺失 | - | W11 |
| 413 | `MappingWidgetOff` |  | NO | ❌ 缺失 | - | W11 |
| 419 | `MatchMapping` | 匹配贴图轴 | NO | ❌ 缺失 | - | W11 |
| 464 | `MoveTargetToObjects` | 目标点至物件 | NO | ❌ 缺失 | - | W11 |
| 473 | `NamedView` | 编辑已命名视图 | NO | ✅ 已对齐 | NamedView | W11 |
| 536 | `PerspectiveAngle` |  | NO | ❌ 缺失 | - | W11 |
| 537 | `PerspectiveMatch` | 匹配透视投影 | NO | ❌ 缺失 | - | W11 |
| 548 | `PlayAnimation` | 预览动画 | NO | ❌ 缺失 | - | W11 |
| 555 | `PointLight` | 建立点光源 | NO | ❌ 缺失 | - | W11 |
| 572 | `Projection` | 切换视图投影模式 | NO | ❌ 缺失 | - | W11 |
| 576 | `PropertiesPage` | 灯光属性 | NO | ❌ 缺失 | - | W11 |
| 598 | `RecordAnimation` | 录制动画 | NO | ❌ 缺失 | - | W11 |
| 600 | `RectangularLight` | 建立矩形灯光 | NO | ❌ 缺失 | - | W11 |
| 618 | `RemoveMappingChannel` | 移除贴图轴通道 | NO | ❌ 缺失 | - | W11 |
| 634 | `Restore` |  | NO | ❌ 缺失 | - | W11 |
| 772 | `SetFlythroughAnimation` | 设置漫游动画 | NO | ❌ 缺失 | - | W11 |
| 777 | `SetOneDaySunAnimation` | 设置单日阳光动画 | NO | ❌ 缺失 | - | W11 |
| 778 | `SetPathAnimation` | 设置路径动画 | NO | ❌ 缺失 | - | W11 |
| 783 | `SetSeasonalSunAnimation` |  | NO | ❌ 缺失 | - | W11 |
| 786 | `SetTurnTableAnimation` | 设置 360 度旋转动画 | NO | ❌ 缺失 | - | W11 |
| 844 | `Spotlight` | 建立聚光灯 | NO | ❌ 缺失 | - | W11 |
| 923 | `Unwrap` | 拆解 UV | NO | ❌ 缺失 | - | W11 |
| 926 | `UVEditor` | UV 编辑器 | NO | ❌ 缺失 | - | W11 |
| 936 | `ViewFirstFrame` | 移至第一帧 | NO | ❌ 缺失 | - | W11 |
| 937 | `ViewFrameNumber` | 移至指定的帧 | NO | ❌ 缺失 | - | W11 |
| 938 | `ViewLastFrame` | 移至最后一帧 | NO | ❌ 缺失 | - | W11 |
| 939 | `ViewNextFrame` | 移至下一帧 | NO | ❌ 缺失 | - | W11 |
| 942 | `ViewPreviousFrame` | 移至上一帧 | NO | ❌ 缺失 | - | W11 |

### 15. 参数化可视化编程 (GH1/GH2) (4 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 314 | `GH2` | 载入 Grasshopper 2 | YES | 🟡 部分对齐 | Blueprint (133 Rust nodes) | W1 |
| 316 | `Grasshopper` | 载入 Grasshopper | NO | ✅ 已对齐 | Grasshopper | W1 |
| 317 | `GrasshopperPlayer` | GH 播放器 | NO | ❌ 缺失 | - | W1 |
| 318 | `GrasshopperPlugInList` | Grasshopper 插件列表 | NO | ❌ 缺失 | - | W1 |

### 16. Rhino 9.0 专属新功能 (1 条)

| # | 命令 | 中文名 | V9新 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :---: | :--- | :---: |
| 415 | `Markup` | 标记 | YES | ❌ 缺失 | - | W5 |
