# Rhino 6.0 基础核心功能 1:1 专项对齐矩阵

> **基线范围**：从 Rhino 9.0 `default.rui` 中剔除 V7/V8/V9 专属功能（SubD、ShrinkWrap、QuadRemesh、PushPull、ClippingDrawings、GH2、RhinoAI、51 项 V9 新功能），提取 **Rhino 6.0 核心基础命令共 846 条**，划分为 **10 大核心支柱** 与 **6 个执行波次 (`R6-1`–`R6-6`)**。

## 0. Rhino 6.0 核心对齐仪表盘

| 指标 | 数值 | 说明 |
| :--- | :---: | :--- |
| **Rhino 6.0 核心命令总数** | **846** 条 | 覆盖 10 大基础建模、出图、分析与 I/O 支柱 |
| **✅ 已对齐** | **74** 条 (8.7%) | 前端命令 + 交互/内核均已可用 |
| **🟡 部分对齐 (仅内核/蓝图/CLI)** | **65** 条 (7.7%) | 已有 Rust 内核或蓝图节点，待接通前端命令/UI |
| **❌ 缺失** | **707** 条 (83.6%) | 按 `R6-1`–`R6-6` 6 个波次逐步 1:1 补齐 |

## 1. 10 大核心支柱覆盖率总表

| 支柱 | 命令数 | ✅ 已对齐 | 🟡 部分 | ❌ 缺失 | 覆盖率 | 主波次 |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| 1. 物件锁点、建模辅助、工作平面与操作轴 | 41 | 3 | 1 | 37 | 9.8% | R6-1 |
| 10. 渲染材质、Grasshopper 1 与核心 I/O | 299 | 29 | 27 | 243 | 18.7% | R6-6 |
| 2. 曲线绘制与编辑 | 59 | 4 | 7 | 48 | 18.6% | R6-1 |
| 3. NURBS 曲面建模与编辑 | 41 | 5 | 6 | 30 | 26.8% | R6-1 |
| 4. 实体建模、布尔与基础编辑 | 43 | 6 | 4 | 33 | 23.3% | R6-2 |
| 5. 变动、UDT 空间变形与阵列 | 38 | 4 | 11 | 23 | 39.5% | R6-1 |
| 6. 选取、可见性、图层、群组、图块与建构历史 | 147 | 9 | 2 | 136 | 7.5% | R6-3 |
| 7. 工作视窗、命名视图与显示模式 | 34 | 2 | 0 | 32 | 5.9% | R6-3 |
| 8. 几何分析与诊断修复 | 86 | 12 | 7 | 67 | 22.1% | R6-4 |
| 9. 工程出图、尺寸标注与图纸配置 | 58 | 0 | 0 | 58 | 0.0% | R6-5 |

## 2. 6 波次 `Miki免费` 并行实施计划 (`R6-1`–`R6-6`)

| 波次 | 核心目标 | 涉及模块 |
| :---: | :--- | :--- |
| **R6-1** | 10 项全量 OSnap 几何捕捉 + 54 蓝图节点前端同步 + 15 项 NURBS 曲线 + 15 项 NURBS 曲面/实体 + UDT 变形与网格诊断 | `osnap.ts`, `catalog.ts`, `openrhino-nurbs`, `openrhino-geom` |
| **R6-2** | 实体编辑 (`FilletEdge`/`ChamferEdge`/`Shell`/`WireCut`/`MakeHole`) + 强健布尔 | `openrhino-nurbs`, `openrhino-geom`, `commands.ts` |
| **R6-3** | 选取 (`Sel*` 53 项)、可见性、CPlane、NamedView、History、BlockEdit | `apps/desktop/src/` |
| **R6-4** | 几何分析 (`Zebra`/`EMap`/`CurvatureGraph`/`DraftAngle`/`ShowEdges`) | `openrhino-nurbs`, `Viewport3D.tsx` |
| **R6-5** | 工程出图 (`Dim*`/`Leader`/`Hatch`/`Layout`/`Make2D`) | `openrhino-drafting`, `apps/desktop/src/` |
| **R6-6** | 渲染灯光贴图 + `.3dm` / `DWG` / `DXF` / `PDF` / `SVG` 核心 I/O | `openrhino-geom`, `openrhino-cli` |

## 3. Rhino 6.0 核心命令完整清单

> 可筛选 CSV：[rhino6_core_matrix.csv](file:///E:/Code/OpenRhino-RS/docs/rhino6_core_matrix.csv)

### 1. 物件锁点、建模辅助、工作平面与操作轴 (41 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 11 | `AlongLine` | 轨迹直线上 | ❌ 缺失 | - | R6-1 |
| 12 | `AlongParallel` | 平行线上 | ❌ 缺失 | - | R6-1 |
| 46 | `Between` | 两点间 | ❌ 缺失 | - | R6-1 |
| 74 | `CenterSnap` | 中心点 | ❌ 缺失 | - | R6-1 |
| 170 | `DisableOsnap` | 启用/停用物件锁点 | ❌ 缺失 | - | R6-1 |
| 207 | `EndSnap` | 端点 | ❌ 缺失 | - | R6-1 |
| 277 | `From` | 基准点 | ❌ 缺失 | - | R6-1 |
| 282 | `Grid` | 格线间距 | ✅ 已对齐 | Grid | R6-1 |
| 285 | `GumballAlignment` | 至工作平面 | ❌ 缺失 | - | R6-1 |
| 286 | `GumballAutoReset` | 自动重置操作轴 | ❌ 缺失 | - | R6-1 |
| 287 | `GumballRelocate` | 重新定位操作轴 | ❌ 缺失 | - | R6-1 |
| 323 | `IntersectionSnap` | 交点物件锁点 | ❌ 缺失 | - | R6-1 |
| 334 | `KnotSnap` | 节点 | ❌ 缺失 | - | R6-1 |
| 403 | `MidPoint` | 中点 | ❌ 缺失 | - | R6-1 |
| 423 | `NearSnap` | 最近点 | ❌ 缺失 | - | R6-1 |
| 431 | `NoEcho` | 端点、点、中点、中心点、交点、切点、垂直点、四分点 | ❌ 缺失 | - | R6-1 |
| 432 | `NoSnap` | 无物件锁点 | ❌ 缺失 | - | R6-1 |
| 441 | `OnCurve` | 曲线上 | ❌ 缺失 | - | R6-1 |
| 445 | `OnPOlySurface` | 多重曲面上 | ❌ 缺失 | - | R6-1 |
| 446 | `OnSurface` | 曲面上 | ❌ 缺失 | - | R6-1 |
| 448 | `OptionsPage` | 智慧轨迹选项 | ❌ 缺失 | - | R6-1 |
| 455 | `Ortho` | 切换正交 | ✅ 已对齐 | Ortho | R6-1 |
| 456 | `OrthoAngle` |  | ❌ 缺失 | - | R6-1 |
| 457 | `Osnap` |  | ✅ 已对齐 | Osnap | R6-1 |
| 468 | `Perpendicular` | 垂直点 | ❌ 缺失 | - | R6-1 |
| 469 | `PerpendicularFrom` | 垂直起点 | ❌ 缺失 | - | R6-1 |
| 470 | `PersistentOnCurve` |  | ❌ 缺失 | - | R6-1 |
| 471 | `PersistentOnPolysurface` |  | ❌ 缺失 | - | R6-1 |
| 472 | `PersistentOnSurface` |  | ❌ 缺失 | - | R6-1 |
| 494 | `PointSnap` | 点物件锁点 | ❌ 缺失 | - | R6-1 |
| 507 | `ProjectOSnap` | 切换投影至工作平面 | ❌ 缺失 | - | R6-1 |
| 516 | `QuadrantSnap` | 四分点 | ❌ 缺失 | - | R6-1 |
| 572 | `RunPythonScript` | 小步伐 | ❌ 缺失 | - | R6-1 |
| 716 | `ShowOsnap` | 显示物件锁点面板 | ❌ 缺失 | - | R6-1 |
| 729 | `SmartTrack` | 打开智慧轨迹 | ❌ 缺失 | - | R6-1 |
| 732 | `SnapSize` |  | ❌ 缺失 | - | R6-1 |
| 733 | `SnapToLocked` | 锁点于锁定的物件 | ❌ 缺失 | - | R6-1 |
| 734 | `SnapToMeshObject` | 锁点到网格物件 | ❌ 缺失 | - | R6-1 |
| 768 | `Tan` | 切点 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 769 | `TangentFrom` | 正切起点 | ❌ 缺失 | - | R6-1 |
| 817 | `Vertex` | 顶点 | ❌ 缺失 | - | R6-1 |

### 10. 渲染材质、Grasshopper 1 与核心 I/O (299 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 4 | `AddNgonsToMesh` | 加入 Ngon 到网格 | ❌ 缺失 | - | R6-6 |
| 10 | `AlignVertices` | 以公差对齐顶点 | ❌ 缺失 | - | R6-6 |
| 14 | `ApplyBoxMapping` | 立方体贴图轴 | ❌ 缺失 | - | R6-6 |
| 16 | `ApplyCustomMapping` | 自定义贴图轴 | ❌ 缺失 | - | R6-6 |
| 17 | `ApplyCylindricalMapping` | 赋予圆柱体贴图轴 | ❌ 缺失 | - | R6-6 |
| 18 | `ApplyMesh` | 对应网格至 NURBS 曲面 | ❌ 缺失 | - | R6-6 |
| 19 | `ApplyMeshUVN` | 对应网格 UVN | ❌ 缺失 | - | R6-6 |
| 20 | `ApplyOCSMapping` | 应用 OCS 贴图轴 | ❌ 缺失 | - | R6-6 |
| 21 | `ApplyPlanarMapping` | 赋予平面贴图轴 | ❌ 缺失 | - | R6-6 |
| 22 | `ApplySphericalMapping` | 赋予球体贴图轴 | ❌ 缺失 | - | R6-6 |
| 23 | `ApplySurfaceMapping` | 赋予曲面 UV 贴图轴 | ❌ 缺失 | - | R6-6 |
| 24 | `Arc` | 圆弧: 中心点、起点、角度 | ✅ 已对齐 | Arc | R6-6 |
| 25 | `ArcBlend` | 弧形混接 | ❌ 缺失 | - | R6-6 |
| 29 | `Array` | 矩形阵列 | ❌ 缺失 | - | R6-6 |
| 38 | `AttachGHSData` | 附加 GHS 数据 | ❌ 缺失 | - | R6-6 |
| 41 | `AutoSave` | 自动保存 | ❌ 缺失 | - | R6-6 |
| 43 | `BakeMapping` | 烘焙贴图轴 | ❌ 缺失 | - | R6-6 |
| 44 | `BatchRenderNamedViews` |  | ❌ 缺失 | - | R6-6 |
| 48 | `BlendEdge` |  | ❌ 缺失 | - | R6-6 |
| 49 | `BlendSrf` | 混接曲面 | 🟡 部分对齐 | BP:nurbs.blend_srf | R6-6 |
| 50 | `Block` | 定义图块 | 🟡 部分对齐 | BP:block.instance_array | R6-6 |
| 54 | `Boolean2Objects` |  | ❌ 缺失 | - | R6-6 |
| 55 | `BooleanDifference` | 布尔运算差集 | ✅ 已对齐 | BooleanDifference | R6-6 |
| 56 | `BooleanIntersection` | 布尔运算相交 | ✅ 已对齐 | BooleanIntersection | R6-6 |
| 57 | `BooleanSplit` | 布尔运算分割 | ❌ 缺失 | - | R6-6 |
| 58 | `BooleanUnion` | 布尔运算联集 | ✅ 已对齐 | BooleanUnion | R6-6 |
| 61 | `BoundingBox` | 边框方块 | ✅ 已对齐 | BoundingBox | R6-6 |
| 62 | `Box` | 立方体: 角对角、高度 | ✅ 已对齐 | Box | R6-6 |
| 68 | `Calc` | 计算器 | ❌ 缺失 | - | R6-6 |
| 69 | `CalcRPN` |  | ❌ 缺失 | - | R6-6 |
| 71 | `Cap` | 将平面洞加盖 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 75 | `Chamfer` | 曲线斜角 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 76 | `ChamferEdge` | 边缘斜角 | ❌ 缺失 | - | R6-6 |
| 77 | `ChamferSrf` | 曲面斜角 | ❌ 缺失 | - | R6-6 |
| 78 | `ChangeDegree` | 更改曲面阶数 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 86 | `ClearAllMeshes` | 清除渲染与分析网格 | ❌ 缺失 | - | R6-6 |
| 87 | `ClearAnalysisMeshes` | 清除分析网格 | ❌ 缺失 | - | R6-6 |
| 90 | `ClearUndo` | 清除复原缓冲区 | ❌ 缺失 | - | R6-6 |
| 92 | `CloseCrv` | 封闭开放的曲线 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 101 | `CommandHelp` | 即时联机说明 | ❌ 缺失 | - | R6-6 |
| 102 | `CommandHistory` | 指令历史 | ❌ 缺失 | - | R6-6 |
| 103 | `Commands` |  | ❌ 缺失 | - | R6-6 |
| 106 | `Connect` | 连接 | ❌ 缺失 | - | R6-6 |
| 107 | `ConnectSrf` | 连接曲面 | ❌ 缺失 | - | R6-6 |
| 108 | `Containers` | 容器 | ❌ 缺失 | - | R6-6 |
| 109 | `ContinueCurve` | 续画曲线 | ❌ 缺失 | - | R6-6 |
| 110 | `ContinueInterpCrv` |  | ❌ 缺失 | - | R6-6 |
| 115 | `ConvertToSingleSpans` |  | ❌ 缺失 | - | R6-6 |
| 116 | `Copy` | 复制 | ✅ 已对齐 | Copy | R6-6 |
| 120 | `CopyToClipBoard` | 复制至剪贴板 | ❌ 缺失 | - | R6-6 |
| 123 | `CPlane` | 还原工作平面 | ❌ 缺失 | - | R6-6 |
| 124 | `Crease` | 锐边 | 🟡 部分对齐 | CLI/Kernel:subd.crease | R6-6 |
| 125 | `CreateSolid` | 自动建立实体 | ❌ 缺失 | - | R6-6 |
| 128 | `Crv2View` | 从两个视图的曲线 | 🟡 部分对齐 | BP:nurbs.crv_2view | R6-6 |
| 131 | `CrvSeam` | 调整封闭曲线的接缝 | ❌ 缺失 | - | R6-6 |
| 133 | `CSec` | 从断面轮廓线建立曲线 | ❌ 缺失 | - | R6-6 |
| 135 | `CullDegenerateMeshFaces` | 剔除退化的网格面 | ❌ 缺失 | - | R6-6 |
| 140 | `CurvatureGraph` | 打开曲率图形 | ❌ 缺失 | - | R6-6 |
| 141 | `CurvatureGraphOff` |  | ❌ 缺失 | - | R6-6 |
| 142 | `Curve` | 控制点曲线 | ✅ 已对齐 | InterpCrv | R6-6 |
| 143 | `CurveBoolean` | 曲线布尔运算 | ❌ 缺失 | - | R6-6 |
| 146 | `Cut` | 剪切 | ❌ 缺失 | - | R6-6 |
| 147 | `CutPlane` | 切割用平面 | ❌ 缺失 | - | R6-6 |
| 149 | `DeleteFaces` | 删除网格面 | ❌ 缺失 | - | R6-6 |
| 150 | `DeleteMeshNgons` | 删除网格中的 Ngon | ❌ 缺失 | - | R6-6 |
| 151 | `DeleteSubCrv` | 截断曲线 | ❌ 缺失 | - | R6-6 |
| 155 | `Dim` | 直线尺寸标注 | ❌ 缺失 | - | R6-6 |
| 167 | `Dir` | 分析方向 | ❌ 缺失 | - | R6-6 |
| 168 | `DirectionalLight` | 建立平行光 | ❌ 缺失 | - | R6-6 |
| 174 | `DivideAlongCreases` | 沿着锐边分割 | ❌ 缺失 | - | R6-6 |
| 192 | `DupMeshHoleBoundary` | 复制网格洞的边界 | ❌ 缺失 | - | R6-6 |
| 193 | `EarthAnchorPoint` | 放置 GIS 地球定位锚点 | ❌ 缺失 | - | R6-6 |
| 196 | `EditLightByHighlight` | 反光 | ❌ 缺失 | - | R6-6 |
| 197 | `EditLightByLooking` | 以视图编辑灯光 | ❌ 缺失 | - | R6-6 |
| 198 | `EditPtOn` | 打开编辑点 | ❌ 缺失 | - | R6-6 |
| 199 | `EditScript` | 编辑 RhinoScript | ❌ 缺失 | - | R6-6 |
| 201 | `Ellipsoid` | 椭圆体: 从中心点 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 208 | `Enter` | 四个工作视窗 | ❌ 缺失 | - | R6-6 |
| 213 | `Export` | 导出选取的物件 | ✅ 已对齐 | ExportSTEP/IGES/OBJ/STL | R6-6 |
| 214 | `ExportBitmaps` | 导出图片 | ❌ 缺失 | - | R6-6 |
| 216 | `ExportRUIFile` | 导出 RUI 文件 | ❌ 缺失 | - | R6-6 |
| 217 | `ExportWithOrigin` | 以原点导出... | ❌ 缺失 | - | R6-6 |
| 218 | `Extend` | 延伸到边界 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 219 | `ExtendCrvOnSrf` | 延伸曲面上的曲线 | ❌ 缺失 | - | R6-6 |
| 220 | `ExtendDynamic` | 延伸曲线 | ❌ 缺失 | - | R6-6 |
| 221 | `ExtendSrf` | 延伸曲面 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 227 | `ExtractCustomMappingObject` | 贴图轴物件 | ❌ 缺失 | - | R6-6 |
| 240 | `ExtractRenderMesh` | 提取渲染网格 | ❌ 缺失 | - | R6-6 |
| 242 | `ExtractSubCrv` | 抽离子线段 | ❌ 缺失 | - | R6-6 |
| 248 | `ExtrudeMesh` | 挤出网格 | ❌ 缺失 | - | R6-6 |
| 253 | `Fair` | 整平曲线 | ❌ 缺失 | - | R6-6 |
| 254 | `File` |  | ❌ 缺失 | - | R6-6 |
| 255 | `FileExplorer` | 文件管理器 | ❌ 缺失 | - | R6-6 |
| 256 | `Fillet` | 曲线圆角 | 🟡 部分对齐 | BP:nurbs.fillet_corner | R6-6 |
| 257 | `FilletCorners` | 全部圆角 | ❌ 缺失 | - | R6-6 |
| 258 | `FilletEdge` | 编辑斜角/圆角/混接边缘 | ❌ 缺失 | - | R6-6 |
| 259 | `FilletSrf` | 曲面圆角 | ❌ 缺失 | - | R6-6 |
| 262 | `FillMeshHole` | 填补网格洞 | ❌ 缺失 | - | R6-6 |
| 263 | `FillMeshHoles` |  | ❌ 缺失 | - | R6-6 |
| 266 | `FitCrv` | 重新逼近曲线 | ❌ 缺失 | - | R6-6 |
| 268 | `FitSrf` | 以公差重新逼近曲面 | ❌ 缺失 | - | R6-6 |
| 271 | `FlatShade` | 切换平坦着色模式 | ❌ 缺失 | - | R6-6 |
| 272 | `FlattenSrf` |  | ❌ 缺失 | - | R6-6 |
| 273 | `Flip` |  | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 275 | `FlowAlongSrf` | 沿着曲面流动 | ❌ 缺失 | - | R6-6 |
| 279 | `Grasshopper` | 载入 Grasshopper | ✅ 已对齐 | Grasshopper | R6-1 |
| 280 | `GrasshopperPlayer` | GH 播放器 | ❌ 缺失 | - | R6-1 |
| 281 | `GrasshopperPlugInList` | Grasshopper 插件列表 | ❌ 缺失 | - | R6-1 |
| 283 | `Group` | 群组 | ❌ 缺失 | - | R6-6 |
| 295 | `Help` | 说明主题 | ✅ 已对齐 | Help | R6-6 |
| 299 | `HidePt` | 隐藏控制点 | ❌ 缺失 | - | R6-6 |
| 307 | `Hyperlink` | 超连结工具 | ❌ 缺失 | - | R6-6 |
| 308 | `Import` | 导入... | ✅ 已对齐 | Import | R6-6 |
| 311 | `IncrementalSave` | 递增保存 | ❌ 缺失 | - | R6-6 |
| 312 | `InfinitePlane` | 无限平面 | ❌ 缺失 | - | R6-6 |
| 313 | `Insert` | 插入 | 🟡 部分对齐 | BP:block.instance_array | R6-6 |
| 315 | `InsertEdge` | 插入边缘 (循环) | 🟡 部分对齐 | Kernel:subd::insert_edge_loop | R6-6 |
| 319 | `InsertLineIntoCrv` | 在曲线上插入直线 | ❌ 缺失 | - | R6-6 |
| 320 | `InsertPoint` | 插入点 | ❌ 缺失 | - | R6-6 |
| 329 | `IsolateLock` | 隔离锁定 | ❌ 缺失 | - | R6-6 |
| 345 | `LinearLight` | 建立管状灯 | ❌ 缺失 | - | R6-6 |
| 351 | `Lock` | 锁定 | ✅ 已对齐 | Lock | R6-6 |
| 352 | `LockSwap` | 对调锁定与未锁定的物件 | ❌ 缺失 | - | R6-6 |
| 355 | `MacroEditor` | 打开巨集编辑器 | ❌ 缺失 | - | R6-6 |
| 356 | `Macros` | 巨集 | ❌ 缺失 | - | R6-6 |
| 357 | `Maelstrom` | 绕转 | ❌ 缺失 | - | R6-6 |
| 360 | `MakeNonPeriodic` |  | ❌ 缺失 | - | R6-6 |
| 361 | `MakePeriodic` | 使曲面周期化 | ❌ 缺失 | - | R6-6 |
| 362 | `MakeUniform` | 参数均匀化 | ❌ 缺失 | - | R6-6 |
| 363 | `MakeUniformUV` |  | ❌ 缺失 | - | R6-6 |
| 364 | `MappingWidget` | 显示贴图轴 | ❌ 缺失 | - | R6-6 |
| 365 | `MappingWidgetOff` |  | ❌ 缺失 | - | R6-6 |
| 367 | `Match` | 衔接曲线 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 368 | `MatchCrvDir` | 符合曲线方向 | ❌ 缺失 | - | R6-6 |
| 370 | `MatchMapping` | 匹配贴图轴 | ❌ 缺失 | - | R6-6 |
| 371 | `MatchMeshEdge` | 衔接网格边缘 | ❌ 缺失 | - | R6-6 |
| 373 | `MatchSrf` | 衔接曲面 | ❌ 缺失 | - | R6-6 |
| 376 | `MergeAllEdges` |  | ❌ 缺失 | - | R6-6 |
| 378 | `MergeEdge` |  | ❌ 缺失 | - | R6-6 |
| 379 | `MergeFaces` | 合并网格面 | ❌ 缺失 | - | R6-6 |
| 380 | `MergeSrf` | 合并曲面 | ❌ 缺失 | - | R6-6 |
| 381 | `Mesh` | 转换曲面/多重曲面为网格 | ✅ 已对齐 | ToMesh | R6-6 |
| 391 | `MeshFromPoints` | 从点建立网格 | ❌ 缺失 | - | R6-6 |
| 392 | `MeshIntersect` | 网格相交 | ❌ 缺失 | - | R6-6 |
| 397 | `MeshRepair` | 网格修复 | ❌ 缺失 | - | R6-6 |
| 404 | `MikiRhino` | 显示或隐藏 MikiRhino 面板 | ❌ 缺失 | - | R6-6 |
| 414 | `MoveTargetToObjects` | 目标点至物件 | ❌ 缺失 | - | R6-6 |
| 422 | `NamedView` | 编辑已命名视图 | ✅ 已对齐 | NamedView | R6-6 |
| 426 | `New` | 新建文件 | ❌ 缺失 | - | R6-6 |
| 433 | `Notes` | 附注 | ❌ 缺失 | - | R6-6 |
| 434 | `Offset` | 偏移曲线 | 🟡 部分对齐 | BP:nurbs.offset_curve | R6-6 |
| 435 | `OffsetCrvOnSrf` | 偏移曲面上的曲线 | ❌ 缺失 | - | R6-6 |
| 436 | `OffsetMesh` | 偏移网格 | ❌ 缺失 | - | R6-6 |
| 437 | `OffsetMultiple` |  | ❌ 缺失 | - | R6-6 |
| 438 | `OffsetNormal` | 往曲面法线方向偏移曲线 | ❌ 缺失 | - | R6-6 |
| 439 | `OffsetSrf` | 偏移曲面 | 🟡 部分对齐 | BP:nurbs.offset_shell | R6-6 |
| 444 | `OneView` | 单一视图 | ❌ 缺失 | - | R6-6 |
| 447 | `Open` | 打开文件 | ✅ 已对齐 | ImportOBJ/STEP/JSON | R6-6 |
| 458 | `Output` | 单一网格面 | ❌ 缺失 | - | R6-6 |
| 459 | `PackageManager` | 程序包管理器 | ❌ 缺失 | - | R6-6 |
| 460 | `PackTextures` | 使贴图座标不重叠 | ❌ 缺失 | - | R6-6 |
| 461 | `Pan` | 平移 | ❌ 缺失 | - | R6-6 |
| 465 | `Paste` | 粘贴 | ❌ 缺失 | - | R6-6 |
| 466 | `PatchSingleFace` | 嵌入单一网格面 | ❌ 缺失 | - | R6-6 |
| 473 | `PerspectiveAngle` |  | ❌ 缺失 | - | R6-6 |
| 474 | `PerspectiveMatch` | 匹配透视投影 | ❌ 缺失 | - | R6-6 |
| 475 | `Picture` | 图像 | ❌ 缺失 | - | R6-6 |
| 479 | `PlanarDifference` | 平面差集 | ❌ 缺失 | - | R6-6 |
| 480 | `PlanarIntersection` | 平面交集 | ❌ 缺失 | - | R6-6 |
| 482 | `PlanarUnion` | 平面并集 | ❌ 缺失 | - | R6-6 |
| 483 | `Plane` | 平面: 角对角 | ✅ 已对齐 | Plane | R6-6 |
| 484 | `PlaneThroughPt` | 逼近数个点的平面 | ❌ 缺失 | - | R6-6 |
| 485 | `PlayAnimation` | 预览动画 | ❌ 缺失 | - | R6-6 |
| 486 | `Plugin` | 插件程序管理员 | ❌ 缺失 | - | R6-6 |
| 487 | `Point` | 单点 | ✅ 已对齐 | Point | R6-6 |
| 492 | `PointLight` | 建立点光源 | ❌ 缺失 | - | R6-6 |
| 497 | `Polygon` | 多边形: 中心点、半径 | ✅ 已对齐 | Polygon | R6-6 |
| 498 | `PolygonCount` | 计算网格面数 | ❌ 缺失 | - | R6-6 |
| 503 | `Print` | 打印 | ❌ 缺失 | - | R6-6 |
| 505 | `Project` | 投影 | 🟡 部分对齐 | BP:nurbs.project_curve | R6-6 |
| 506 | `Projection` | 切换视图投影模式 | ❌ 缺失 | - | R6-6 |
| 510 | `PropertiesPage` | 灯光属性 | ❌ 缺失 | - | R6-6 |
| 513 | `Purge` | 清除未使用的图块定义和图层 | ❌ 缺失 | - | R6-6 |
| 515 | `QuadrangulateMesh` | 四角化网格 | ❌ 缺失 | - | R6-6 |
| 519 | `ReadCommandFile` | 读取指令文件 | ❌ 缺失 | - | R6-6 |
| 521 | `Rebuild` | 重建曲面 | 🟡 部分对齐 | BP:nurbs.rebuild_curve | R6-6 |
| 522 | `RebuildCrvNonUniform` | 非一致性的重建曲线 | ❌ 缺失 | - | R6-6 |
| 523 | `RebuildEdges` | 重建边缘 | ❌ 缺失 | - | R6-6 |
| 524 | `RebuildMesh` | 重建网格 | ❌ 缺失 | - | R6-6 |
| 525 | `RebuildMeshNormals` | 重建网格法线 | ❌ 缺失 | - | R6-6 |
| 526 | `RebuildUV` | 重建 U 或 V 方向 | ❌ 缺失 | - | R6-6 |
| 527 | `RecordAnimation` | 录制动画 | ❌ 缺失 | - | R6-6 |
| 528 | `Rectangle` | 矩形: 角对角 | ✅ 已对齐 | Rectangle | R6-6 |
| 529 | `RectangularLight` | 建立矩形灯光 | ❌ 缺失 | - | R6-6 |
| 531 | `RedoMultiple` | 多次重做... | ❌ 缺失 | - | R6-6 |
| 532 | `RedoView` | 重做视图更改 | ❌ 缺失 | - | R6-6 |
| 533 | `ReduceMesh` | 缩减网格面数 | ❌ 缺失 | - | R6-6 |
| 534 | `ReducePointCloud` | 缩减点云 | ❌ 缺失 | - | R6-6 |
| 535 | `RefitTrim` | 重新逼近已修剪曲面 | ❌ 缺失 | - | R6-6 |
| 536 | `RefreshAllTextures` | 更新所有贴图 | ❌ 缺失 | - | R6-6 |
| 541 | `RemoveCrease` | 移除细分物件或网格的锐边 | 🟡 部分对齐 | CLI/Kernel:subd.remove_crease | R6-6 |
| 543 | `RemoveGuide` |  | ❌ 缺失 | - | R6-6 |
| 545 | `RemoveMappingChannel` | 移除贴图轴通道 | ❌ 缺失 | - | R6-6 |
| 546 | `RemoveMultiKnot` | 移除重数节点 | ❌ 缺失 | - | R6-6 |
| 548 | `Render` | 渲染 | ❌ 缺失 | - | R6-6 |
| 549 | `RenderedViewport` | 渲染模式工作视窗 | ❌ 缺失 | - | R6-6 |
| 550 | `RenderInWindow` | 在窗口中渲染 | ❌ 缺失 | - | R6-6 |
| 551 | `RenderMergeIdenticalMaterials` | 合并材质 | ❌ 缺失 | - | R6-6 |
| 552 | `RenderPreview` | 预览渲染 | ❌ 缺失 | - | R6-6 |
| 553 | `RenderWindow` | 渲染窗口 | ❌ 缺失 | - | R6-6 |
| 554 | `Repeat` | 重复执行 | ❌ 缺失 | - | R6-6 |
| 556 | `ReplaceEdge` | 替换曲面边缘 | ❌ 缺失 | - | R6-6 |
| 557 | `Rescue3dmFile` | 修复 3DM 文件 | ❌ 缺失 | - | R6-6 |
| 558 | `Reset` | 重置 | ❌ 缺失 | - | R6-6 |
| 559 | `Restore` |  | ❌ 缺失 | - | R6-6 |
| 561 | `Revert` | 恢复 | ❌ 缺失 | - | R6-6 |
| 567 | `Rotate` | 2D 旋转 | ✅ 已对齐 | Rotate | R6-6 |
| 568 | `Rotate3D` |  | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 570 | `RotateView` | 旋转视图 | ❌ 缺失 | - | R6-6 |
| 573 | `Save` | 储存文件 | ✅ 已对齐 | ExportJSON/STEP/OBJ/STL | R6-6 |
| 574 | `SaveACopy` | 保存当前文件的副本 | ❌ 缺失 | - | R6-6 |
| 575 | `SaveAs` | 另存文件... | ❌ 缺失 | - | R6-6 |
| 576 | `SaveAsTemplate` | 另存模板... | ❌ 缺失 | - | R6-6 |
| 579 | `SaveRenderWindowAs` | 另存渲染 | ❌ 缺失 | - | R6-6 |
| 580 | `SaveSmall` | 最小化保存 | ❌ 缺失 | - | R6-6 |
| 581 | `SaveWindowLayout` |  | ❌ 缺失 | - | R6-6 |
| 582 | `Scale` | 三轴缩放 | ✅ 已对齐 | Scale | R6-6 |
| 584 | `Scale2D` |  | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 589 | `ScriptEditor` | 脚本编辑器 | ❌ 缺失 | - | R6-6 |
| 591 | `SelAll` | 全部选取 | ✅ 已对齐 | SelAll | R6-6 |
| 647 | `SelNakedMeshEdgePt` | 显示并选取未熔接的网格边缘点 | ❌ 缺失 | - | R6-6 |
| 649 | `SelNone` |  | ✅ 已对齐 | SelNone | R6-6 |
| 684 | `SetFlythroughAnimation` | 设置漫游动画 | ❌ 缺失 | - | R6-6 |
| 689 | `SetOneDaySunAnimation` | 设置单日阳光动画 | ❌ 缺失 | - | R6-6 |
| 690 | `SetPathAnimation` | 设置路径动画 | ❌ 缺失 | - | R6-6 |
| 693 | `SetRedrawOff` | 关闭画面重绘 | ❌ 缺失 | - | R6-6 |
| 694 | `SetRedrawOn` |  | ❌ 缺失 | - | R6-6 |
| 695 | `SetSeasonalSunAnimation` |  | ❌ 缺失 | - | R6-6 |
| 696 | `SetSpotlightToView` | 设置聚光灯至视图 | ❌ 缺失 | - | R6-6 |
| 697 | `SetSurfaceTangent` | 曲面的正切方向 | ❌ 缺失 | - | R6-6 |
| 698 | `SetTurnTableAnimation` | 设置 360 度旋转动画 | ❌ 缺失 | - | R6-6 |
| 700 | `SetViewToSpotlight` | 设置视图至聚光灯 | ❌ 缺失 | - | R6-6 |
| 701 | `SetWorkingFolder` | 文件夹 | ❌ 缺失 | - | R6-6 |
| 705 | `Shell` | 薄壳 | ❌ 缺失 | - | R6-6 |
| 717 | `ShowPanel` | 贴图 | ❌ 缺失 | - | R6-6 |
| 725 | `SimplifyCrv` | 简化直线与圆弧 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 730 | `Smash` | 压平 | ❌ 缺失 | - | R6-6 |
| 738 | `SolidPtOn` | 打开实体点 | ❌ 缺失 | - | R6-6 |
| 739 | `Sphere` | 球体: 中心点、半径 | ✅ 已对齐 | Sphere | R6-6 |
| 742 | `SplitDisjointMesh` | 分割未相接的网格 | ❌ 缺失 | - | R6-6 |
| 743 | `SplitEdge` | 分割边缘 | ❌ 缺失 | - | R6-6 |
| 745 | `SplitMeshEdge` | 分割网格边缘 | ❌ 缺失 | - | R6-6 |
| 746 | `SplitRefitSurface` |  | ❌ 缺失 | - | R6-6 |
| 749 | `Splop` | 球形对变 | ❌ 缺失 | - | R6-6 |
| 750 | `Spotlight` | 建立聚光灯 | ❌ 缺失 | - | R6-6 |
| 751 | `Squish` | 压平 | ❌ 缺失 | - | R6-6 |
| 752 | `SquishBack` |  | ❌ 缺失 | - | R6-6 |
| 754 | `SrfPt` | 指定三或四个角建立曲面 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 756 | `SrfSeam` | 调整封闭曲面的接缝 | ❌ 缺失 | - | R6-6 |
| 757 | `Stitch` | 缝合 | ❌ 缺失 | - | R6-6 |
| 758 | `Stretch` | 延展 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 760 | `SwapMeshEdge` | 对调网格边缘 | ❌ 缺失 | - | R6-6 |
| 763 | `Symmetry` | 对称 | ❌ 缺失 | - | R6-6 |
| 764 | `SynchronizeRenderColors` | 套用至材质颜色 | ❌ 缺失 | - | R6-6 |
| 766 | `SystemInfo` | 系统信息 | ❌ 缺失 | - | R6-6 |
| 772 | `TextObject` | 文字物件 | ❌ 缺失 | - | R6-6 |
| 775 | `TiltView` | 倾斜视图 | ❌ 缺失 | - | R6-6 |
| 777 | `Toolbar` | 显示或隐藏工具列 | ❌ 缺失 | - | R6-6 |
| 779 | `TriangulateMesh` |  | ❌ 缺失 | - | R6-6 |
| 780 | `TriangulateNonPlanarQuads` |  | ❌ 缺失 | - | R6-6 |
| 785 | `TurnTable` | 旋转盘 | ✅ 已对齐 | Turntable | R6-6 |
| 787 | `TweenSurfaces` | 均分曲面 | ❌ 缺失 | - | R6-6 |
| 790 | `UndoMultiple` | 多次复原 | ❌ 缺失 | - | R6-6 |
| 791 | `UndoSelected` | 复原选取的物件 | ❌ 缺失 | - | R6-6 |
| 792 | `UndoView` | 复原视图更改 | ❌ 缺失 | - | R6-6 |
| 793 | `Ungroup` | 解散群组 | ❌ 缺失 | - | R6-6 |
| 795 | `UnifyMeshNormals` | 统一网格法线 | ❌ 缺失 | - | R6-6 |
| 799 | `Unlock` |  | ✅ 已对齐 | Unlock | R6-6 |
| 800 | `UnlockSelected` | 解除锁定选取的物件 | ❌ 缺失 | - | R6-6 |
| 801 | `UnpackTextures` | 使贴图座标重叠 | ❌ 缺失 | - | R6-6 |
| 802 | `UnrollSrf` | 摊平可展开的曲面 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-6 |
| 804 | `UntrimAll` |  | ❌ 缺失 | - | R6-6 |
| 809 | `Unwrap` | 拆解 UV | ❌ 缺失 | - | R6-6 |
| 812 | `UVEditor` | UV 编辑器 | ❌ 缺失 | - | R6-6 |
| 813 | `VariableBlendSrf` |  | ❌ 缺失 | - | R6-6 |
| 814 | `VariableChamferSrf` | 不等距曲面斜角 | ❌ 缺失 | - | R6-6 |
| 815 | `VariableFilletSrf` | 不等距曲面圆角 | ❌ 缺失 | - | R6-6 |
| 816 | `VariableOffsetSrf` | 不等距偏移曲面 | ❌ 缺失 | - | R6-6 |
| 822 | `ViewFirstFrame` | 移至第一帧 | ❌ 缺失 | - | R6-6 |
| 823 | `ViewFrameNumber` | 移至指定的帧 | ❌ 缺失 | - | R6-6 |
| 824 | `ViewLastFrame` | 移至最后一帧 | ❌ 缺失 | - | R6-6 |
| 825 | `ViewNextFrame` | 移至下一帧 | ❌ 缺失 | - | R6-6 |
| 828 | `ViewPreviousFrame` | 移至上一帧 | ❌ 缺失 | - | R6-6 |
| 834 | `Weld` | 熔接网格 | ❌ 缺失 | - | R6-6 |
| 838 | `WindowLayout` | 管理 UI 视窗布局 | ❌ 缺失 | - | R6-6 |
| 843 | `Zoom` | 动态缩放 | ✅ 已对齐 | ZoomExtents/ZoomSelected | R6-6 |
| 844 | `Zoom1To1Calibrate` |  | ❌ 缺失 | - | R6-6 |
| 845 | `ZoomLens` |  | ❌ 缺失 | - | R6-6 |
| 846 | `ZoomNaked` | 缩放至外露边缘 | ❌ 缺失 | - | R6-6 |

### 2. 曲线绘制与编辑 (59 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 15 | `ApplyCrv` |  | ❌ 缺失 | - | R6-1 |
| 47 | `BlendCrv` | 垂直混接 | 🟡 部分对齐 | BP:nurbs.blend_curves | R6-1 |
| 72 | `Catenary` | 悬链线 | ❌ 缺失 | - | R6-1 |
| 84 | `Circle` | 圆: 中心点、半径 | ✅ 已对齐 | Circle | R6-1 |
| 105 | `Conic` | 圆锥线 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 111 | `Contour` | 等距断面线 | ❌ 缺失 | - | R6-1 |
| 112 | `Convert` | 将曲线转换为多重直线 | ❌ 缺失 | - | R6-1 |
| 127 | `CreateUVCrv` | 建立 UV 曲线 | ❌ 缺失 | - | R6-1 |
| 130 | `CrvEnd` |  | ❌ 缺失 | - | R6-1 |
| 132 | `CrvStart` | 标示曲线起点 | ❌ 缺失 | - | R6-1 |
| 134 | `CullControlPolygon` | 隐藏背面控制点连线 | ❌ 缺失 | - | R6-1 |
| 144 | `CurveThroughPolyline` | 从多重直线建立控制点曲线 | ❌ 缺失 | - | R6-1 |
| 145 | `CurveThroughPt` | 多重直线: 通过数个点 | ❌ 缺失 | - | R6-1 |
| 173 | `Divide` | 依线段数目分段曲线 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 185 | `DrapePt` | 在物件上产生布帘点 | ❌ 缺失 | - | R6-1 |
| 187 | `DupBorder` | 复制边框 | ❌ 缺失 | - | R6-1 |
| 188 | `DupEdge` | 复制边缘 | ❌ 缺失 | - | R6-1 |
| 189 | `DupFaceBorder` | 复制面的边框 | ❌ 缺失 | - | R6-1 |
| 191 | `DupMeshEdge` |  | ❌ 缺失 | - | R6-1 |
| 200 | `Ellipse` | 椭圆: 从中心点 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 206 | `EndBulge` | 调整曲线端点转折 | ❌ 缺失 | - | R6-1 |
| 229 | `ExtractIsoCurve` | 抽离结构线 | 🟡 部分对齐 | BP:nurbs.iso_curve | R6-1 |
| 239 | `ExtractPt` | 抽离点 | ❌ 缺失 | - | R6-1 |
| 243 | `ExtractWireframe` | 抽离线框 | ❌ 缺失 | - | R6-1 |
| 267 | `FitCurveToSurface` |  | ❌ 缺失 | - | R6-1 |
| 270 | `Flat` |  | ❌ 缺失 | - | R6-1 |
| 288 | `HandleCurve` |  | ❌ 缺失 | - | R6-1 |
| 292 | `HBar` | 控制杆编辑器 | ❌ 缺失 | - | R6-1 |
| 294 | `Helix` | 弹簧线 | ✅ 已对齐 | Helix | R6-1 |
| 306 | `Hyperbola` | 双曲线 | ❌ 缺失 | - | R6-1 |
| 314 | `InsertControlPoint` | 插入一个控制点 | ❌ 缺失 | - | R6-1 |
| 317 | `InsertKink` | 插入锐角点 | ❌ 缺失 | - | R6-1 |
| 322 | `Intersect` | 物件相交 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 325 | `IntersectTwoSets` | 以两组物件计算相交 | ❌ 缺失 | - | R6-1 |
| 344 | `Line` | 直线 | ✅ 已对齐 | Line | R6-1 |
| 346 | `Lines` | 线段 | ❌ 缺失 | - | R6-1 |
| 347 | `LineThroughPt` | 逼近数个点的直线 | ❌ 缺失 | - | R6-1 |
| 366 | `MarkFoci` | 标示焦点 | ❌ 缺失 | - | R6-1 |
| 393 | `MeshOutline` | 网格轮廓线 | ❌ 缺失 | - | R6-1 |
| 411 | `MoveExtractedIsocurve` |  | ❌ 缺失 | - | R6-1 |
| 417 | `MoveUVN` | UVN 移动 | ❌ 缺失 | - | R6-1 |
| 418 | `MoveUVNOff` |  | ❌ 缺失 | - | R6-1 |
| 462 | `Parabola` | 从焦点建立抛物线 | ❌ 缺失 | - | R6-1 |
| 463 | `Parabola3Pt` | 抛物线 - 三点 | ❌ 缺失 | - | R6-1 |
| 488 | `PointCloud` | 点云 | ❌ 缺失 | - | R6-1 |
| 489 | `PointCloudSection` | 点云断面线 | ❌ 缺失 | - | R6-1 |
| 491 | `PointGrid` | 点格 | ❌ 缺失 | - | R6-1 |
| 499 | `Polyline` | 多重直线 | ✅ 已对齐 | Polyline | R6-1 |
| 500 | `PolylineOnMesh` | 多重直线: 网格上 | ❌ 缺失 | - | R6-1 |
| 511 | `PtOffSelected` | 关闭选取物件的点 | ❌ 缺失 | - | R6-1 |
| 512 | `Pull` | 拉回 | ❌ 缺失 | - | R6-1 |
| 540 | `RemoveControlPoint` | 移除一个控制点 | ❌ 缺失 | - | R6-1 |
| 590 | `Section` | 断面线 | ❌ 缺失 | - | R6-1 |
| 706 | `ShortPath` | 测地线 (最短路径) | ❌ 缺失 | - | R6-1 |
| 724 | `Silhouette` | 轮廓线 | ❌ 缺失 | - | R6-1 |
| 726 | `Sketch` | 描绘 | ❌ 缺失 | - | R6-1 |
| 740 | `Spiral` | 螺旋线 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 786 | `TweenCurves` | 均分曲线 | ❌ 缺失 | - | R6-1 |
| 833 | `Weight` | 编辑控制点权值 | ❌ 缺失 | - | R6-1 |

### 3. NURBS 曲面建模与编辑 (41 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 138 | `CurvatureAnalysis` | 曲率分析 | ❌ 缺失 | - | R6-1 |
| 139 | `CurvatureAnalysisOff` |  | ❌ 缺失 | - | R6-1 |
| 153 | `DevLoft` | 可展开放样 | ❌ 缺失 | - | R6-1 |
| 180 | `DraftAngleAnalysis` | 拔模角度分析 | ❌ 缺失 | - | R6-1 |
| 181 | `DraftAngleAnalysisOff` |  | ❌ 缺失 | - | R6-1 |
| 182 | `DragMode` | 设置拖拽模式 | ❌ 缺失 | - | R6-1 |
| 183 | `DragStrength` | 拖拽强度 | ❌ 缺失 | - | R6-1 |
| 184 | `Drape` | 在物件上产生布帘曲面 | ❌ 缺失 | - | R6-1 |
| 194 | `EdgeContinuity` | 边缘连续性 | ❌ 缺失 | - | R6-1 |
| 195 | `EdgeSrf` | 以二、三或四个边缘曲线建立曲面 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 202 | `EMap` | 环境贴图 | ❌ 缺失 | - | R6-1 |
| 203 | `EMapOff` |  | ❌ 缺失 | - | R6-1 |
| 210 | `EvaluateUVPt` |  | ❌ 缺失 | - | R6-1 |
| 260 | `FilletSrfCrv` |  | ❌ 缺失 | - | R6-1 |
| 261 | `FilletSrfToRail` |  | ❌ 缺失 | - | R6-1 |
| 284 | `Gumball` | 操作轴 | ✅ 已对齐 | Gumball | R6-1 |
| 316 | `InsertEditPoint` |  | ❌ 缺失 | - | R6-1 |
| 318 | `InsertKnot` | 插入节点 | ❌ 缺失 | - | R6-1 |
| 335 | `Lasso` | 以套索圈选点 | ❌ 缺失 | - | R6-1 |
| 354 | `Loft` | 放样 | ✅ 已对齐 | Loft | R6-1 |
| 425 | `NetworkSrf` | 从网线建立曲面 | 🟡 部分对齐 | BP:nurbs.network_srf | R6-1 |
| 481 | `PlanarSrf` | 以平面曲线建立曲面 | 🟡 部分对齐 | BP:nurbs.planar_trimmed | R6-1 |
| 490 | `PointDeviation` | 点集合偏差值 | ❌ 缺失 | - | R6-1 |
| 493 | `PointsFromUV` | 以 UV 座标建立点 | ❌ 缺失 | - | R6-1 |
| 518 | `RailRevolve` |  | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 544 | `RemoveKnot` | 移除节点 | ❌ 缺失 | - | R6-1 |
| 562 | `Revolve` | 旋转成形 | ✅ 已对齐 | Revolve | R6-1 |
| 566 | `RibbonOffset` | 彩带偏移 | ❌ 缺失 | - | R6-1 |
| 583 | `Scale1D` | 沿着 X 展开 | ✅ 已对齐 | Scale1D | R6-1 |
| 708 | `ShowDir` | 显示方向 | ❌ 缺失 | - | R6-1 |
| 709 | `ShowDirOff` |  | ❌ 缺失 | - | R6-1 |
| 753 | `SrfControlPtGrid` |  | ❌ 缺失 | - | R6-1 |
| 755 | `SrfPtGrid` | 从点格建立曲面 | ❌ 缺失 | - | R6-1 |
| 761 | `Sweep1` | 单轨扫掠 | 🟡 部分对齐 | BP:nurbs.sweep1 | R6-1 |
| 762 | `Sweep2` | 双轨扫掠 | 🟡 部分对齐 | BP:nurbs.sweep2 | R6-1 |
| 773 | `ThicknessAnalysis` | 厚度分析 | ❌ 缺失 | - | R6-1 |
| 774 | `ThicknessAnalysisOff` |  | ❌ 缺失 | - | R6-1 |
| 819 | `ViewCaptureToClipboard` |  | ❌ 缺失 | - | R6-1 |
| 820 | `ViewCaptureToFile` | 捕捉工作视窗至文件 | ✅ 已对齐 | ViewCaptureToFile | R6-1 |
| 841 | `Zebra` | 斑马纹分析 | ❌ 缺失 | - | R6-1 |
| 842 | `ZebraOff` |  | ❌ 缺失 | - | R6-1 |

### 4. 实体建模、布尔与基础编辑 (43 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 32 | `ArrayHole` | 以洞做阵列 | ❌ 缺失 | - | R6-2 |
| 33 | `ArrayHolePolar` | 以洞做环形阵列 | ❌ 缺失 | - | R6-2 |
| 59 | `Boss` | 凸毂 | ❌ 缺失 | - | R6-2 |
| 104 | `Cone` | 圆锥体 | ✅ 已对齐 | Cone | R6-2 |
| 118 | `CopyHole` | 复制一个平面上的洞 | ❌ 缺失 | - | R6-2 |
| 148 | `Cylinder` | 圆柱体 | ✅ 已对齐 | Cylinder | R6-2 |
| 244 | `ExtrudeCrv` | 直线挤出 | ✅ 已对齐 | ExtrudeCrv | R6-2 |
| 245 | `ExtrudeCrvAlongCrv` | 沿着曲线挤出 | ❌ 缺失 | - | R6-2 |
| 246 | `ExtrudeCrvTapered` | 挤出曲线成锥状 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-2 |
| 247 | `ExtrudeCrvToPoint` | 挤出至点 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-2 |
| 249 | `ExtrudeSrf` | 挤出曲面 | ❌ 缺失 | - | R6-2 |
| 250 | `ExtrudeSrfAlongCrv` | 沿着曲线挤出曲面 | ❌ 缺失 | - | R6-2 |
| 251 | `ExtrudeSrfTapered` | 挤出曲面成锥状 | ❌ 缺失 | - | R6-2 |
| 252 | `ExtrudeSrfToPoint` | 挤出曲面至点 | ❌ 缺失 | - | R6-2 |
| 264 | `Fin` | 往曲面法线方向挤出曲线 | ❌ 缺失 | - | R6-2 |
| 276 | `FoldFace` | 将面折叠 | ❌ 缺失 | - | R6-2 |
| 321 | `Inset` | 插入 | ✅ 已对齐 | Inset | R6-2 |
| 359 | `MakeHole` | 建立洞 | ❌ 缺失 | - | R6-2 |
| 375 | `MergeAllCoplanarFaces` |  | ❌ 缺失 | - | R6-2 |
| 377 | `MergeCoplanarFace` | 合并两个共平面的面 | ❌ 缺失 | - | R6-2 |
| 410 | `MoveEdge` | 移动边缘 | ❌ 缺失 | - | R6-2 |
| 412 | `MoveFace` | 将面移动 | ❌ 缺失 | - | R6-2 |
| 413 | `MoveHole` | 将洞移动 | ❌ 缺失 | - | R6-2 |
| 415 | `MoveUntrimmedEdge` |  | ❌ 缺失 | - | R6-2 |
| 416 | `MoveUntrimmedFace` |  | ❌ 缺失 | - | R6-2 |
| 464 | `Paraboloid` | 抛物面锥体 | ❌ 缺失 | - | R6-2 |
| 476 | `Pipe` | 圆管 (平头盖) | ✅ 已对齐 | Pipe | R6-2 |
| 477 | `PlaceHole` |  | ❌ 缺失 | - | R6-2 |
| 514 | `Pyramid` | 棱锥 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-2 |
| 563 | `RevolvedHole` | 旋转成洞 | ❌ 缺失 | - | R6-2 |
| 564 | `Rib` | 肋 | ❌ 缺失 | - | R6-2 |
| 565 | `Ribbon` | 彩带 | ❌ 缺失 | - | R6-2 |
| 569 | `RotateHole` | 将洞旋转 | ❌ 缺失 | - | R6-2 |
| 571 | `RoundHole` | 建立圆洞 | ❌ 缺失 | - | R6-2 |
| 727 | `Slab` | 以多重直线挤出成厚片 | ❌ 缺失 | - | R6-2 |
| 744 | `SplitFace` | 将面分割 | ❌ 缺失 | - | R6-2 |
| 778 | `Torus` | 环状体 | ✅ 已对齐 | Torus | R6-2 |
| 782 | `TruncatedCone` | 平顶锥体 | ❌ 缺失 | - | R6-2 |
| 783 | `TruncatedPyramid` | 平顶棱锥 | ❌ 缺失 | - | R6-2 |
| 784 | `Tube` | 圆柱管 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-2 |
| 798 | `UnjoinEdge` | 取消边缘的组合状态 | ❌ 缺失 | - | R6-2 |
| 805 | `UntrimHoles` | 将洞删除 | ❌ 缺失 | - | R6-2 |
| 839 | `WireCut` | 线切割 | ❌ 缺失 | - | R6-2 |

### 5. 变动、UDT 空间变形与阵列 (38 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 9 | `Align` | 向上对齐 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 30 | `ArrayCrvOld` |  | ❌ 缺失 | - | R6-1 |
| 31 | `ArrayCrvOnSrf` | 沿着曲面上的曲线阵列 | ❌ 缺失 | - | R6-1 |
| 34 | `ArrayLinear` | 直线阵列 | ✅ 已对齐 | ArrayLinear | R6-1 |
| 35 | `ArrayPolar` | 环形阵列 | ✅ 已对齐 | ArrayPolar | R6-1 |
| 36 | `ArraySrf` | 在曲面上阵列 | ❌ 缺失 | - | R6-1 |
| 45 | `Bend` | 弯曲 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 63 | `BoxEdit` | 方块编辑 | ❌ 缺失 | - | R6-1 |
| 66 | `Cage` |  | ❌ 缺失 | - | R6-1 |
| 67 | `CageEdit` | 变形控制器编辑 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 172 | `Distribute` | 平均分布 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 204 | `Enable` |  | ❌ 缺失 | - | R6-1 |
| 238 | `ExtractOriginalCaptives` | 抽离受控物件 | ❌ 缺失 | - | R6-1 |
| 269 | `FixedLengthCrvEdit` | 编辑曲线但不改变长度 | ❌ 缺失 | - | R6-1 |
| 274 | `Flow` | 沿着曲线流动 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 405 | `Mirror` | 镜像 | ✅ 已对齐 | Mirror | R6-1 |
| 409 | `MoveCrv` | 移动副曲线 | ❌ 缺失 | - | R6-1 |
| 449 | `Orient` | 定位: 两点 | 🟡 部分对齐 | BP:transform.orient | R6-1 |
| 450 | `Orient3Pt` |  | 🟡 部分对齐 | BP:transform.orient | R6-1 |
| 452 | `OrientCrvToEdge` | 定位曲线至边缘 | ❌ 缺失 | - | R6-1 |
| 453 | `OrientOncrv` | 垂直定位至曲线 | ❌ 缺失 | - | R6-1 |
| 454 | `OrientOnSrf` | 定位至曲面 | ❌ 缺失 | - | R6-1 |
| 508 | `ProjectToCPlane` | 投影至工作平面 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 537 | `ReleaseFromCage` | 从变形控制器中释放物件 | ❌ 缺失 | - | R6-1 |
| 538 | `RemapCPlane` | 重新对应至工作平面 | ❌ 缺失 | - | R6-1 |
| 585 | `ScaleByPlane` | 在定义的平面上缩放 | ❌ 缺失 | - | R6-1 |
| 586 | `ScaleNU` | 不等比缩放 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 587 | `ScalePositions` | 缩放位置 | ❌ 缺失 | - | R6-1 |
| 600 | `SelCaptives` | 选取受控制物件 | ❌ 缺失 | - | R6-1 |
| 614 | `SelControls` | 选取控制物件 | ❌ 缺失 | - | R6-1 |
| 692 | `SetPt` | 设置点 | ❌ 缺失 | - | R6-1 |
| 704 | `Shear` | 倾斜 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 728 | `Slide` | 滑动 | ❌ 缺失 | - | R6-1 |
| 735 | `SoftEditCrv` | 不等量编辑曲线 | ❌ 缺失 | - | R6-1 |
| 736 | `SoftEditSrf` |  | ❌ 缺失 | - | R6-1 |
| 737 | `SoftMove` | 不等量移动 | ❌ 缺失 | - | R6-1 |
| 770 | `Taper` | 锥状化 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-1 |
| 788 | `Twist` | 扭转 | ✅ 已对齐 | Twist | R6-1 |

### 6. 选取、可见性、图层、群组、图块与建构历史 (147 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 1 | `AddMissingBlockAttributeKeys` | 添加缺失的图块属性键 | ❌ 缺失 | - | R6-3 |
| 2 | `AddNextU` | 加选 U 方向的下一点 | ❌ 缺失 | - | R6-3 |
| 3 | `AddNextV` | 加选 V 方向的下一点 | ❌ 缺失 | - | R6-3 |
| 5 | `AddObjectsToBlock` | 将物件添加到现有图块中 | ❌ 缺失 | - | R6-3 |
| 6 | `AddPrevU` |  | ❌ 缺失 | - | R6-3 |
| 7 | `AddPrevV` |  | ❌ 缺失 | - | R6-3 |
| 8 | `AddToGroup` | 加入至群组 | ❌ 缺失 | - | R6-3 |
| 26 | `Area` | 面积 | ✅ 已对齐 | Area | R6-3 |
| 27 | `AreaCentroid` | 面积重心 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-3 |
| 28 | `AreaMoments` | 面积力矩 | ❌ 缺失 | - | R6-3 |
| 51 | `BlockEdit` | 编辑图块定义 | ❌ 缺失 | - | R6-3 |
| 52 | `BlockManager` | 图块管理员 | ❌ 缺失 | - | R6-3 |
| 53 | `BlockResetScale` | 图块比例重置 | ❌ 缺失 | - | R6-3 |
| 79 | `ChangeLayer` | 更改物件图层 | ❌ 缺失 | - | R6-3 |
| 81 | `ChangeToCurrentLayer` | 更改至目前的图层 | ❌ 缺失 | - | R6-3 |
| 114 | `ConvertTextToBlockAttribute` | 将文字转换为图块属性 | ❌ 缺失 | - | R6-3 |
| 121 | `CopyToLayer` | 复制物件至图层 | ❌ 缺失 | - | R6-3 |
| 126 | `CreateUniqueBlock` | 创建唯一图块 | ❌ 缺失 | - | R6-3 |
| 136 | `Current` | 目前的图层 | ❌ 缺失 | - | R6-3 |
| 175 | `DocumentProperties` | 文件属性 | ❌ 缺失 | - | R6-3 |
| 176 | `DocumentPropertiesPage` | 注解样式 | ❌ 缺失 | - | R6-3 |
| 190 | `DupLayer` | 复制图层 | ❌ 缺失 | - | R6-3 |
| 212 | `ExplodeBlock` | 炸开图块 | ❌ 缺失 | - | R6-3 |
| 215 | `ExportLinkedBlocks` |  | ❌ 缺失 | - | R6-3 |
| 300 | `HideSwap` | 对调隐藏与显示的物件 | ❌ 缺失 | - | R6-3 |
| 301 | `HighlightObjectLayers` | 高亮显示物件图层 | ❌ 缺失 | - | R6-3 |
| 302 | `History` | 建构历史设置 | ❌ 缺失 | - | R6-3 |
| 303 | `HistoryPurge` | 清除建构历史 | ❌ 缺失 | - | R6-3 |
| 304 | `HistoryUpdate` | 更新选取物件的建构历史 | ❌ 缺失 | - | R6-3 |
| 305 | `Hydrostatics` | 流体静力 | ❌ 缺失 | - | R6-3 |
| 327 | `InvertPt` | 反选点选取集合 | ❌ 缺失 | - | R6-3 |
| 328 | `Isolate` | 隔离 | ✅ 已对齐 | Isolate | R6-3 |
| 336 | `Layer` | 图层 | ✅ 已对齐 | RhinoLayerPanel | R6-3 |
| 337 | `LayerStateManager` | 图层状态管理员 | ❌ 缺失 | - | R6-3 |
| 343 | `LimitReferenceModel` | 限制 | ❌ 缺失 | - | R6-3 |
| 369 | `MatchLayer` |  | ❌ 缺失 | - | R6-3 |
| 372 | `MatchProperties` | 匹配属性 | ❌ 缺失 | - | R6-3 |
| 406 | `ModelBasePoint` | 设置模型基准点 | ❌ 缺失 | - | R6-3 |
| 421 | `NamedSelections` | 已命名选集 | ❌ 缺失 | - | R6-3 |
| 429 | `NextU` | U 方向的下一点 | ❌ 缺失 | - | R6-3 |
| 430 | `NextV` | V 方向的下一点 | ❌ 缺失 | - | R6-3 |
| 440 | `On` | 打开全部图层 | ❌ 缺失 | - | R6-3 |
| 442 | `OneLayerOff` | 只关闭一个图层 | ❌ 缺失 | - | R6-3 |
| 443 | `OneLayerOn` | 只打开一个图层 | ❌ 缺失 | - | R6-3 |
| 467 | `Pause` | 物件组 A | ❌ 缺失 | - | R6-3 |
| 501 | `PrevU` |  | ❌ 缺失 | - | R6-3 |
| 502 | `PrevV` |  | ❌ 缺失 | - | R6-3 |
| 509 | `Properties` | 显示属性面板 | ✅ 已对齐 | ArchInspector | R6-3 |
| 542 | `RemoveFromGroup` | 从群组去除 | ❌ 缺失 | - | R6-3 |
| 547 | `RemovePerFaceColors` | 移除子面颜色 | ❌ 缺失 | - | R6-3 |
| 555 | `ReplaceBlock` | 取代图块 | ❌ 缺失 | - | R6-3 |
| 592 | `SelAnnotationStyle` | 以注解样式选取 | ❌ 缺失 | - | R6-3 |
| 594 | `SelBlockInstance` | 选取全部图块引例 | ❌ 缺失 | - | R6-3 |
| 595 | `SelBlockInstanceNamed` |  | ❌ 缺失 | - | R6-3 |
| 596 | `SelBoundary` | 以边界曲线选取 | ❌ 缺失 | - | R6-3 |
| 597 | `SelBox` | 以立方体选取 | ❌ 缺失 | - | R6-3 |
| 598 | `SelBrush` | 以笔刷选取 | ❌ 缺失 | - | R6-3 |
| 599 | `SelBrushPoints` | 以笔刷选取点 | ❌ 缺失 | - | R6-3 |
| 601 | `SelChain` | 以 G0 连续性连锁选取 | ❌ 缺失 | - | R6-3 |
| 602 | `SelChildren` | 选取建构历史子物件 | ❌ 缺失 | - | R6-3 |
| 603 | `SelCircular` | 以圆形选取 | ❌ 缺失 | - | R6-3 |
| 604 | `SelClippingPlane` | 选取截平面 | ❌ 缺失 | - | R6-3 |
| 605 | `SelClippingPlaneInViewport` | 选取工作视窗中的截平面 | ❌ 缺失 | - | R6-3 |
| 606 | `SelClosedCrv` | 选取封闭的曲线 | ❌ 缺失 | - | R6-3 |
| 607 | `SelClosedMesh` | 选取封闭的网格 | ❌ 缺失 | - | R6-3 |
| 608 | `SelClosedPolysrf` | 选取封闭的多重曲面 | ❌ 缺失 | - | R6-3 |
| 609 | `SelClosedSrf` | 选取封闭的曲面 | ❌ 缺失 | - | R6-3 |
| 610 | `SelColor` | 以颜色选取 | ❌ 缺失 | - | R6-3 |
| 611 | `SelConnected` | 选取相邻的点 | ❌ 缺失 | - | R6-3 |
| 612 | `SelControlPoint` | 选取控制点 | ❌ 缺失 | - | R6-3 |
| 613 | `SelControlPointRegion` | 选取控制点范围 | ❌ 缺失 | - | R6-3 |
| 615 | `SelCrv` | 选取曲线 | ✅ 已对齐 | SelCrv | R6-3 |
| 617 | `SelDimAngular` |  | ❌ 缺失 | - | R6-3 |
| 618 | `SelDimCentermark` |  | ❌ 缺失 | - | R6-3 |
| 619 | `SelDimLinear` | 选取线性尺寸标注 | ❌ 缺失 | - | R6-3 |
| 620 | `SelDimOrdinate` |  | ❌ 缺失 | - | R6-3 |
| 621 | `SelDimOverride` | 选取具有属性覆盖的尺寸标注 | ❌ 缺失 | - | R6-3 |
| 622 | `SelDimRadial` |  | ❌ 缺失 | - | R6-3 |
| 623 | `SelDimTextOverride` | 选取具有文本覆盖的尺寸标注 | ❌ 缺失 | - | R6-3 |
| 624 | `SelDot` | 选取注解点 | ❌ 缺失 | - | R6-3 |
| 625 | `SelDup` | 选取重复的物件 | ❌ 缺失 | - | R6-3 |
| 626 | `SelDupAll` |  | ❌ 缺失 | - | R6-3 |
| 627 | `SelectionFilter` | 选取过滤器 | ❌ 缺失 | - | R6-3 |
| 628 | `SelEdgeLoop` | 选取边缘循环 | ❌ 缺失 | - | R6-3 |
| 629 | `SelEdgeRing` | 选取环形边缘 | ❌ 缺失 | - | R6-3 |
| 630 | `SelExtrusion` | 选取挤出物件 | ❌ 缺失 | - | R6-3 |
| 631 | `SelFaceLoop` | 选取面循环 | ❌ 缺失 | - | R6-3 |
| 632 | `SelFence` | 篱选 | ❌ 缺失 | - | R6-3 |
| 633 | `SelFontUse` | 按字体选择文本 | ❌ 缺失 | - | R6-3 |
| 634 | `SelGroup` | 以群组名称选取 | ❌ 缺失 | - | R6-3 |
| 635 | `SelHatch` | 选取剖面线 | ❌ 缺失 | - | R6-3 |
| 636 | `SelID` | 以物件 ID 选取 | ❌ 缺失 | - | R6-3 |
| 637 | `SelKey` | 以索引选取 | ❌ 缺失 | - | R6-3 |
| 638 | `SelKeyValue` | 以索引和值选取 | ❌ 缺失 | - | R6-3 |
| 639 | `SelLast` | 最后建立的物件 | ✅ 已对齐 | SelLast | R6-3 |
| 640 | `SelLayer` | 以图层选取 | ❌ 缺失 | - | R6-3 |
| 641 | `SelLayerNumber` |  | ❌ 缺失 | - | R6-3 |
| 642 | `SelLight` | 选取灯光 | ❌ 缺失 | - | R6-3 |
| 643 | `SelLine` | 选取直线 | ❌ 缺失 | - | R6-3 |
| 644 | `SelLineType` | 以线型选取 | ❌ 缺失 | - | R6-3 |
| 645 | `SelMesh` | 选取网格 | ❌ 缺失 | - | R6-3 |
| 646 | `SelMirroredBlocks` |  | ❌ 缺失 | - | R6-3 |
| 648 | `SelName` | 以物件名称选取 | ❌ 缺失 | - | R6-3 |
| 650 | `SelNonManifold` | 选取有非流形边缘的物件 | ❌ 缺失 | - | R6-3 |
| 651 | `SelObjectsWithHistory` | 选取有建构历史的物件 | ❌ 缺失 | - | R6-3 |
| 652 | `SelOpenCrv` | 选取开放的曲线 | ❌ 缺失 | - | R6-3 |
| 653 | `SelOpenMesh` | 选取开放的网格 | ❌ 缺失 | - | R6-3 |
| 654 | `SelOpenPolySrf` | 选取开放的多重曲面 | ❌ 缺失 | - | R6-3 |
| 655 | `SelOpenSrf` | 选取开放的曲面 | ❌ 缺失 | - | R6-3 |
| 656 | `SelParents` | 选取建构历史父物件 | ❌ 缺失 | - | R6-3 |
| 657 | `SelPicture` | 选取图像 | ❌ 缺失 | - | R6-3 |
| 658 | `SelPlanarCrv` | 选取平面曲线 | ❌ 缺失 | - | R6-3 |
| 659 | `SelPlanarSrf` | 选取平面曲面 | ❌ 缺失 | - | R6-3 |
| 660 | `SelPolyline` | 选取多重直线 | ❌ 缺失 | - | R6-3 |
| 661 | `SelPolySrf` | 选取多重曲面 | ✅ 已对齐 | SelPolysrf | R6-3 |
| 662 | `SelPrev` | 上一个 | ❌ 缺失 | - | R6-3 |
| 663 | `SelPt` | 选取点 | ❌ 缺失 | - | R6-3 |
| 664 | `SelPtCloud` | 选取点云 | ❌ 缺失 | - | R6-3 |
| 665 | `SelRectangular` | 选取一个矩形区域 | ❌ 缺失 | - | R6-3 |
| 666 | `SelSelfIntersectingCrv` | 选取自相交曲线 | ❌ 缺失 | - | R6-3 |
| 667 | `SelShortCrv` | 选取过短的曲线 | ❌ 缺失 | - | R6-3 |
| 668 | `SelSmall` |  | ❌ 缺失 | - | R6-3 |
| 669 | `SelSrf` | 选取曲面 | ✅ 已对齐 | SelSrf | R6-3 |
| 670 | `SelText` |  | ❌ 缺失 | - | R6-3 |
| 671 | `SelTrimmedSrf` | 选取修剪过的曲面 | ❌ 缺失 | - | R6-3 |
| 672 | `SelU` | 选取 U 方向 | ❌ 缺失 | - | R6-3 |
| 673 | `SelUntrimmedSrf` | 选取未修剪的曲面 | ❌ 缺失 | - | R6-3 |
| 674 | `SelUV` | 选取 UV 方向 | ❌ 缺失 | - | R6-3 |
| 675 | `SelV` | 选取 V 方向 | ❌ 缺失 | - | R6-3 |
| 676 | `SelValue` | 以值选取 | ❌ 缺失 | - | R6-3 |
| 677 | `SelVisible` | 选取可见的物件 | ❌ 缺失 | - | R6-3 |
| 678 | `SelVolumeObject` | 以体积选取物件 | ❌ 缺失 | - | R6-3 |
| 679 | `SelVolumeSphere` | 以球体选取 | ❌ 缺失 | - | R6-3 |
| 683 | `SetDimensionLayer` |  | ❌ 缺失 | - | R6-3 |
| 685 | `SetGroupName` | 设置群组名称 | ❌ 缺失 | - | R6-3 |
| 686 | `SetLayerToObject` |  | ❌ 缺失 | - | R6-3 |
| 718 | `ShowPt` |  | ❌ 缺失 | - | R6-3 |
| 721 | `ShowSelectedInViewport` | 在工作视窗中显示选定物件 | ❌ 缺失 | - | R6-3 |
| 759 | `SubCrv` | 选取子曲线 | ❌ 缺失 | - | R6-3 |
| 794 | `UngroupAll` | 取消全部群组 | ❌ 缺失 | - | R6-3 |
| 796 | `Unisolate` |  | ❌ 缺失 | - | R6-3 |
| 797 | `UnisolateLock` |  | ❌ 缺失 | - | R6-3 |
| 810 | `Update` | 更新图块 | ❌ 缺失 | - | R6-3 |
| 829 | `Volume` | 体积 | ✅ 已对齐 | Volume | R6-3 |
| 830 | `VolumeCentroid` | 体积重心 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-3 |
| 831 | `VolumeMoments` | 体积力矩 | ❌ 缺失 | - | R6-3 |
| 840 | `Worksession` |  | ❌ 缺失 | - | R6-3 |

### 7. 工作视窗、命名视图与显示模式 (34 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 40 | `AutoAlignCPlane` |  | ❌ 缺失 | - | R6-3 |
| 42 | `BackgroundBitmap` | 放置背景图 | ❌ 缺失 | - | R6-3 |
| 91 | `ClippingPlane` | 截平面 | ✅ 已对齐 | ClippingPlane | R6-3 |
| 94 | `CloseViewport` | 关闭工作视窗 | ❌ 缺失 | - | R6-3 |
| 169 | `DisableClippingPlane` | 停用截平面 | ❌ 缺失 | - | R6-3 |
| 177 | `DollyZoom` | 推移缩放 | ❌ 缺失 | - | R6-3 |
| 205 | `EnableClippingPlane` |  | ❌ 缺失 | - | R6-3 |
| 330 | `IsoMetric` | 西北 | ❌ 缺失 | - | R6-3 |
| 342 | `Lens` | 设置镜头长度 | ❌ 缺失 | - | R6-3 |
| 353 | `LockViewport` | 锁定工作视窗 | ❌ 缺失 | - | R6-3 |
| 374 | `MaxViewport` | 最大化/还原工作视窗 | ❌ 缺失 | - | R6-3 |
| 407 | `ModelingAids` | 设置同步工作平面模式 | ❌ 缺失 | - | R6-3 |
| 419 | `MPlane` | 动态工作平面 | ❌ 缺失 | - | R6-3 |
| 420 | `NamedCPlane` | 选取已储存的工作平面 | ❌ 缺失 | - | R6-3 |
| 427 | `NewFloatingViewport` | 新增浮动工作视窗 | ❌ 缺失 | - | R6-3 |
| 428 | `NewViewport` | 新增工作视窗 | ❌ 缺失 | - | R6-3 |
| 451 | `OrientCameraToSrf` | 正对曲面 | ❌ 缺失 | - | R6-3 |
| 478 | `Plan` | 正对工作平面 | ❌ 缺失 | - | R6-3 |
| 504 | `PrintDisplay` | 打印显示 | ❌ 缺失 | - | R6-3 |
| 520 | `ReadViewportsFromFile` | 从文件读取工作视窗配置 | ❌ 缺失 | - | R6-3 |
| 688 | `SetObjectDisplayMode` | 设置物件的显示属性 | ❌ 缺失 | - | R6-3 |
| 691 | `SetPerFaceColorByFacePack` | 为细分面分组分别设置颜色 | ❌ 缺失 | - | R6-3 |
| 699 | `SetView` | 工作平面 Top | ✅ 已对齐 | Top/Front/Right/Perspective | R6-3 |
| 702 | `Shade` | 着色 | ❌ 缺失 | - | R6-3 |
| 703 | `ShadeSelected` | 切换仅着色选取的物件模式 | ❌ 缺失 | - | R6-3 |
| 747 | `SplitViewportHorizontal` | 水平分割工作视窗 | ❌ 缺失 | - | R6-3 |
| 748 | `SplitViewportVertical` | 垂直分割工作视窗 | ❌ 缺失 | - | R6-3 |
| 765 | `SynchronizeViews` | 视图同步化 | ❌ 缺失 | - | R6-3 |
| 767 | `TabVisibility` | 视图 | ❌ 缺失 | - | R6-3 |
| 776 | `ToggleFloatingViewport` | 切换工作视窗的浮动状态 | ❌ 缺失 | - | R6-3 |
| 818 | `View` |  | ❌ 缺失 | - | R6-3 |
| 826 | `ViewportProperties` | 17 毫米摄影机 | ❌ 缺失 | - | R6-3 |
| 827 | `ViewportTabs` | 工作视窗标签控制列 | ❌ 缺失 | - | R6-3 |
| 832 | `WalkAbout` | 导览 | ❌ 缺失 | - | R6-3 |

### 8. 几何分析与诊断修复 (86 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 13 | `Angle` | 角度 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-4 |
| 39 | `Audit` | 核对 | ❌ 缺失 | - | R6-4 |
| 60 | `Bounce` | 反弹 | ❌ 缺失 | - | R6-4 |
| 70 | `Cancel` | 取消 | ❌ 缺失 | - | R6-4 |
| 82 | `Check` | 检查物件 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-4 |
| 83 | `CheckNewObjects` |  | ❌ 缺失 | - | R6-4 |
| 85 | `Clash` | 碰撞 | ❌ 缺失 | - | R6-4 |
| 93 | `ClosestPt` | 数个物件的最接近点 | ❌ 缺失 | - | R6-4 |
| 95 | `CollapseMeshEdge` | 折叠网格边缘 | ❌ 缺失 | - | R6-4 |
| 96 | `CollapseMeshFace` | 折叠网格面 | ❌ 缺失 | - | R6-4 |
| 97 | `CollapseMeshFacesByArea` | 以面积 | ❌ 缺失 | - | R6-4 |
| 98 | `CollapseMeshFacesByAspectRatio` | 以长宽比 | ❌ 缺失 | - | R6-4 |
| 99 | `CollapseMeshFacesByEdgeLength` | 以边缘长度 | ❌ 缺失 | - | R6-4 |
| 100 | `CollapseMeshVertex` | 折叠网格顶点 | ❌ 缺失 | - | R6-4 |
| 129 | `CrvDeviation` | 分析曲线偏差值 | ❌ 缺失 | - | R6-4 |
| 137 | `Curvature` | 曲率 | 🟡 部分对齐 | BP:nurbs.curvature_sample | R6-4 |
| 154 | `Diameter` | 直径 | ❌ 缺失 | - | R6-4 |
| 171 | `Distance` | 距离显示 | ✅ 已对齐 | Distance | R6-4 |
| 178 | `Domain` |  | ❌ 缺失 | - | R6-4 |
| 209 | `EvaluatePt` | 点的座标 | ❌ 缺失 | - | R6-4 |
| 211 | `Explode` | 炸开 | ✅ 已对齐 | Explode | R6-4 |
| 222 | `ExtractBadSrf` |  | ❌ 缺失 | - | R6-4 |
| 225 | `ExtractConnectedMeshFaces` | 抽离相接的网格面 | ❌ 缺失 | - | R6-4 |
| 226 | `ExtractControlPolygon` | 以控制点连线建立网格 | ❌ 缺失 | - | R6-4 |
| 228 | `ExtractDuplicateMeshFaces` | 抽离重复的网格面 | ❌ 缺失 | - | R6-4 |
| 231 | `ExtractMeshEdges` | 抽离网格边缘 | ❌ 缺失 | - | R6-4 |
| 232 | `ExtractMeshFaces` | 抽离网格面 | ❌ 缺失 | - | R6-4 |
| 233 | `ExtractMeshFacesByArea` | 以面积抽离网格面 | ❌ 缺失 | - | R6-4 |
| 234 | `ExtractMeshFacesByAspectRatio` | 以长宽比抽离网格面 | ❌ 缺失 | - | R6-4 |
| 235 | `ExtractMeshFacesByDraftAngle` | 以拔模角度抽离网格面 | ❌ 缺失 | - | R6-4 |
| 236 | `ExtractmeshFacesByEdgeLength` | 以边缘长度抽离网格面 | ❌ 缺失 | - | R6-4 |
| 237 | `ExtractMeshPart` | 抽离个别的网格 | ❌ 缺失 | - | R6-4 |
| 241 | `ExtractSrf` |  | ❌ 缺失 | - | R6-4 |
| 278 | `GCon` | 两条曲线的几何连续性 | ❌ 缺失 | - | R6-4 |
| 293 | `Heightfield` | 以图片灰阶高度 | ❌ 缺失 | - | R6-4 |
| 296 | `Hide` | 隐藏物件 | ✅ 已对齐 | Hide | R6-4 |
| 324 | `IntersectSelf` | 自相交 | ❌ 缺失 | - | R6-4 |
| 326 | `Invert` | 隐藏其它物件 | ✅ 已对齐 | Invert | R6-4 |
| 331 | `Join` | 组合 | ✅ 已对齐 | Join | R6-4 |
| 332 | `JoinCopy` |  | ❌ 缺失 | - | R6-4 |
| 333 | `JoinEdge` | 组合两个外露边缘 | ❌ 缺失 | - | R6-4 |
| 341 | `Length` | 长度 | ❌ 缺失 | - | R6-4 |
| 350 | `List` | 列出物件数据 | ❌ 缺失 | - | R6-4 |
| 382 | `MeshBooleanDifference` | 网格布尔运算差集 | ❌ 缺失 | - | R6-4 |
| 383 | `MeshBooleanIntersection` | 网格布尔运算相交 | ❌ 缺失 | - | R6-4 |
| 384 | `MeshBooleanSplit` | 网格布尔运算分割 | ❌ 缺失 | - | R6-4 |
| 385 | `MeshBooleanUnion` | 网格布尔运算联集 | ❌ 缺失 | - | R6-4 |
| 386 | `MeshBox` | 网格立方体 | ❌ 缺失 | - | R6-4 |
| 387 | `MeshCone` | 网格圆锥体 | ❌ 缺失 | - | R6-4 |
| 388 | `MeshCylinder` | 网格圆柱体 | ❌ 缺失 | - | R6-4 |
| 389 | `MeshEllipsoid` | 网格椭圆体: 从中心点 | ❌ 缺失 | - | R6-4 |
| 390 | `MeshFromLines` | 从直线建立网格 | ❌ 缺失 | - | R6-4 |
| 394 | `MeshPatch` | 网格嵌面 | ❌ 缺失 | - | R6-4 |
| 395 | `MeshPlane` | 网格平面 | ❌ 缺失 | - | R6-4 |
| 396 | `MeshPolyline` | 以封闭的多重直线建立网格 | ❌ 缺失 | - | R6-4 |
| 398 | `MeshSphere` | 网格球体 | ❌ 缺失 | - | R6-4 |
| 399 | `MeshSplit` | 分割网格 | ❌ 缺失 | - | R6-4 |
| 400 | `MeshTorus` | 网格环状体 | ❌ 缺失 | - | R6-4 |
| 401 | `MeshTrim` | 修剪网格 | ❌ 缺失 | - | R6-4 |
| 402 | `MeshTruncatedCone` | 网格平顶锥体 | ❌ 缺失 | - | R6-4 |
| 408 | `Move` | 移动 | ✅ 已对齐 | Move | R6-4 |
| 495 | `PointsOff` |  | ✅ 已对齐 | PointsOff | R6-4 |
| 496 | `PointsOn` | 打开控制点 | ✅ 已对齐 | PointsOn | R6-4 |
| 517 | `Radius` | 半径 | ❌ 缺失 | - | R6-4 |
| 530 | `Redo` |  | ✅ 已对齐 | Redo | R6-4 |
| 539 | `RemoveAllNakedMicroEdges` | 移除所有点状外露边缘 | ❌ 缺失 | - | R6-4 |
| 593 | `SelBadObjects` | 选取损坏的物件 | ❌ 缺失 | - | R6-4 |
| 707 | `Show` |  | ✅ 已对齐 | Show | R6-4 |
| 710 | `ShowEdges` | 显示边缘 | ❌ 缺失 | - | R6-4 |
| 711 | `ShowEdgesOff` |  | ❌ 缺失 | - | R6-4 |
| 712 | `ShowEnds` | 显示端点 | ❌ 缺失 | - | R6-4 |
| 713 | `ShowEndsOff` | 关闭曲线端点显示 | ❌ 缺失 | - | R6-4 |
| 719 | `ShowSelected` |  | ❌ 缺失 | - | R6-4 |
| 722 | `ShrinkTrimmedSrf` | 缩回已修剪曲面 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-4 |
| 723 | `ShrinkTrimmedSrfToEdge` |  | ❌ 缺失 | - | R6-4 |
| 731 | `Smooth` | 使平滑 | ❌ 缺失 | - | R6-4 |
| 741 | `Split` | 分割 | 🟡 部分对齐 | R6-1 Kernel/UI | R6-4 |
| 781 | `Trim` | 修剪 | 🟡 部分对齐 | BP:nurbs.trim_srf | R6-4 |
| 789 | `Undo` | 复原 | ✅ 已对齐 | Undo | R6-4 |
| 803 | `Untrim` |  | 🟡 部分对齐 | R6-1 Kernel/UI | R6-4 |
| 806 | `Unweld` |  | ❌ 缺失 | - | R6-4 |
| 807 | `UnweldEdge` |  | ❌ 缺失 | - | R6-4 |
| 808 | `UnweldVertex` |  | ❌ 缺失 | - | R6-4 |
| 835 | `WeldEdge` | 熔接网格边缘 | ❌ 缺失 | - | R6-4 |
| 836 | `WeldVertices` | 熔接网格顶点 | ❌ 缺失 | - | R6-4 |
| 837 | `What` |  | ✅ 已对齐 | What | R6-4 |

### 9. 工程出图、尺寸标注与图纸配置 (58 条)

| # | 命令 | 中文名 | 状态 | OpenRhino 对应 | 波次 |
| :---: | :--- | :--- | :---: | :--- | :---: |
| 37 | `Arrowhead` | 加入/移除曲线箭头 | ❌ 缺失 | - | R6-5 |
| 64 | `BringForward` | 向前 | ❌ 缺失 | - | R6-5 |
| 65 | `BringtoFront` | 最前面 | ❌ 缺失 | - | R6-5 |
| 73 | `Centermark` | 标注圆心 | ❌ 缺失 | - | R6-5 |
| 80 | `ChangeSpace` | 更改空间 | ❌ 缺失 | - | R6-5 |
| 88 | `ClearClippingSections` | 清除截平面剖面 | ❌ 缺失 | - | R6-5 |
| 89 | `ClearDrawOrder` | 清除显示顺序 | ❌ 缺失 | - | R6-5 |
| 113 | `ConvertDots` | 转换注解点 | ❌ 缺失 | - | R6-5 |
| 117 | `CopyDetailToViewport` |  | ❌ 缺失 | - | R6-5 |
| 119 | `CopyLayout` | 复制图纸配置 | ❌ 缺失 | - | R6-5 |
| 122 | `CopyViewportToDetail` | 将工作视窗复制为子视图 | ❌ 缺失 | - | R6-5 |
| 152 | `Detail` | 新增子视图 | ❌ 缺失 | - | R6-5 |
| 156 | `DimAligned` | 对齐尺寸标注 | ❌ 缺失 | - | R6-5 |
| 157 | `DimAngle` | 角度尺寸标注 | ❌ 缺失 | - | R6-5 |
| 158 | `DimArea` | 面积尺寸标注 | ❌ 缺失 | - | R6-5 |
| 159 | `DimCreaseAngle` | 平面夹角 | ❌ 缺失 | - | R6-5 |
| 160 | `DimCurveLength` | 曲线长度尺寸标注 | ❌ 缺失 | - | R6-5 |
| 161 | `DimDiameter` | 直径尺寸标注 | ❌ 缺失 | - | R6-5 |
| 162 | `DimOrdinate` | 纵座标尺寸标注 | ❌ 缺失 | - | R6-5 |
| 163 | `DimRadius` | 半径尺寸标注 | ❌ 缺失 | - | R6-5 |
| 164 | `DimRecenterText` | 置中尺寸标注文字 | ❌ 缺失 | - | R6-5 |
| 165 | `DimRotated` | 旋转尺寸标注 | ❌ 缺失 | - | R6-5 |
| 166 | `DimVolume` |  | ❌ 缺失 | - | R6-5 |
| 179 | `Dot` | 注解点 | ❌ 缺失 | - | R6-5 |
| 186 | `DupAnnotationStyle` | 建立注解样式副本 | ❌ 缺失 | - | R6-5 |
| 223 | `ExtractClippingSections` | 抽离截平面剖面 | ❌ 缺失 | - | R6-5 |
| 224 | `ExtractClippingSlices` |  | ❌ 缺失 | - | R6-5 |
| 230 | `ExtractLineTypeSegments` |  | ❌ 缺失 | - | R6-5 |
| 265 | `FindText` | 搜索文字 | ❌ 缺失 | - | R6-5 |
| 289 | `Hatch` | 剖面线 | ❌ 缺失 | - | R6-5 |
| 290 | `HatchBase` | 剖面线基准点 | ❌ 缺失 | - | R6-5 |
| 291 | `HatchScale` | 缩放剖面线 | ❌ 缺失 | - | R6-5 |
| 297 | `HideInDetail` | 在子视图里隐藏 | ❌ 缺失 | - | R6-5 |
| 298 | `HideLayersInDetail` |  | ❌ 缺失 | - | R6-5 |
| 309 | `ImportAnnotationStyles` | 导入注解样式 | ❌ 缺失 | - | R6-5 |
| 310 | `ImportLayout` | 导入图纸配置 | ❌ 缺失 | - | R6-5 |
| 338 | `Layout` | 新增图纸配置 | ❌ 缺失 | - | R6-5 |
| 339 | `LayoutProperties` | 图纸配置属性 | ❌ 缺失 | - | R6-5 |
| 340 | `Leader` | 标注引线 | ❌ 缺失 | - | R6-5 |
| 348 | `LinetypeDisplay` | 线型显示开关 | ❌ 缺失 | - | R6-5 |
| 349 | `LineTypes` | 文件属性页面: 线型 | ❌ 缺失 | - | R6-5 |
| 358 | `Make2D` | 建立 2D 图面 | ❌ 缺失 | - | R6-5 |
| 424 | `NestedClippingDrawing` |  | ❌ 缺失 | - | R6-5 |
| 560 | `RevCloud` | 修订云形 | ❌ 缺失 | - | R6-5 |
| 577 | `SaveClippingSectionCPlanes` |  | ❌ 缺失 | - | R6-5 |
| 578 | `SaveClippingSectionViews` |  | ❌ 缺失 | - | R6-5 |
| 588 | `ScaleTextHeight` | 缩放文本高度 | ❌ 缺失 | - | R6-5 |
| 616 | `SelDim` | 选取尺寸标注 | ❌ 缺失 | - | R6-5 |
| 680 | `SendBackward` | 向后 | ❌ 缺失 | - | R6-5 |
| 681 | `SendToback` | 最后面 | ❌ 缺失 | - | R6-5 |
| 682 | `SetCurrentAnnotationStyle` | 设置注解型式 | ❌ 缺失 | - | R6-5 |
| 687 | `SetLineType` | 设置线型 | ❌ 缺失 | - | R6-5 |
| 714 | `ShowInDetail` |  | ❌ 缺失 | - | R6-5 |
| 715 | `ShowLayersInDetail` | 将图层在子视图里隐藏 | ❌ 缺失 | - | R6-5 |
| 720 | `ShowSelectedInDetail` | 将选取的物件在子视图里显示 | ❌ 缺失 | - | R6-5 |
| 771 | `Text` | 文字 | ❌ 缺失 | - | R6-5 |
| 811 | `UpdateClippingDrawings` | 更新截平面图纸 | ❌ 缺失 | - | R6-5 |
| 821 | `ViewClippingSections` |  | ❌ 缺失 | - | R6-5 |
