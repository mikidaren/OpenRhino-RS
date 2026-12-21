# Rhino 9 命令交互逻辑与状态机规范（Agent 权威执行字典）

> **用途与定位**：本文档基于 McNeel Rhino 8/9 官方命令指南核验撰写，规定 TOMO3D **Rhino 9 模式**下高频命令的**严格选物顺序、交互步骤、多模式分支、实时预览与命令行选项**。所有前端与命令层 Agent（DOT1 / DOT3 等）在实现或修改任何命令前**必须逐条对齐本规范**，严禁自行臆造弹窗、颠倒选物顺序或省略中间参考点。
>
> - **配套 UI 规格**：[TOMO3D-RHINO9-UI-PRD.md](./TOMO3D-RHINO9-UI-PRD.md)
> - **配套菜单与 268 图标目录**：[RHINO9-MENUS-AND-TOOLBARS-CATALOG.md](./RHINO9-MENUS-AND-TOOLBARS-CATALOG.md)
> - **配套快捷键与手势规范**：[RHINO9-SHORTCUTS-AND-HOTKEYS.md](./RHINO9-SHORTCUTS-AND-HOTKEYS.md)

---

## §0 全局 Rhino 交互铁律（所有命令默认继承）

1. **先选后命（Pre-select）与先命后选（Post-select）双模式等价**：启动命令时若已有选中物件，直接沿用当前选择进入下一步；若无选择，则提示「选取物件」，支持 `Shift` 加选、`Ctrl` 减选、左→右窗选 / 右→左交叉框选，按 `Enter / Space / 右键` 确认。
2. **键鼠统一语义**：左键落点或选取；`Enter / Space / 右键` 在命令中确认当前步骤，在空闲态重复上一命令；`Esc` 立即取消并清空全部临时预览与高亮。
3. **实时橡皮筋动态预览（Live Ghost Preview）**：所有变换、挤出、偏移、推拉、阵列、圆角命令在鼠标移动阶段**必须**实时渲染目标幽灵几何、辅助虚线向量与实时数值读数；严禁静默黑箱。
4. **命令行直接输数字覆盖**：在等待距离、长度、角度、半径或比例因子时，直接键入数值并按 `Enter` 即精准完成（无需弹出模态输入框）。
5. **命令行选项随时切换**：如 `Copy`、`BothSides`、`Solid`、`ThroughPoint`、`3Point`、`Center`、`Vertical`、`Rigid` 等，既可点击也可输入下划线首字母切换。
6. **通用约束与坐标热键**：`Tab` 锁定当前方向射线；`Shift` 临时正交；`Alt` 临时关闭 OSnap 或在拖拽时触发复制；`rX,Y,Z` 输入相对坐标；`wX,Y,Z` 输入世界坐标。
7. **严禁一步瞬爆或反逻辑弹窗**：`Array*`、`Scale1D`、`Move`、`Rotate`、`Mirror`、`ExtrudeCrv`、`Offset`、`Dot` 等**必须**严格按状态机分步推进，禁止一点工具按钮立刻在默认原点生成成品。
8. **原子撤销**：`Ctrl+Z` 整体撤销一条已完成命令；在 `Polyline`、`Curve` 等连续落点命令进行中，按 `Ctrl+Z` 或输入 `U` 仅回退上一个点。

---

## §1 变换与阵列（17 条）

| 命令（别名） | 严格交互步骤（含多模式分支） | 核心命令行选项 | 预览与验收要点 |
| :--- | :--- | :--- | :--- |
| **`Move` (`M`)** | 1. 选物件（或沿用预选）+ `Enter` → 2. 点选**基准点 1**（`Enter` 默认包围盒中心）→ 3. 点选**目标点 2**（或输入距离/坐标） | `Vertical`, `Normal`, `SubCrv` | 移动鼠标时实时渲染目标半透明幽灵体 + `1→2` 虚线向量 |
| **`Copy` (`CO`)** | 1. 选物件 + `Enter` → 2. 点选**基准点 1** → 3. **循环**点选目标点放置多份 → `Enter` 结束 | `Vertical`, `InPlace`, `FromLastPoint`, `UseLastDistance`, `UseLastDirection` | 每点一次落一份副本，结束前可连续复制 |
| **`Rotate` (`RO`)** | 1. 选物件 + `Enter` → 2. 点选**旋转中心 1** → 3. 输入旋转角度，**或**点选参考方向点 2 → 目标方向点 3 | `Copy`, `UseLastCenter` | 围绕当前 CPlane 法线轴旋转；预览随角度实时转动 |
| **`Rotate3D`** | 1. 选物件 + `Enter` → 2. 轴起点 1 → 3. 轴终点 2 → 4. 输入角度，或点选参考点 3 → 目标点 4 | `SurfaceNormal`, `UseLastAxis`, `Copy` | 高亮 3D 旋转轴线，禁止退化为 CPlane 2D 旋转 |
| **`Scale` (`SC`)** | 1. 选物件 + `Enter` → 2. 点选**基准点 1**（`Enter` 默认包围盒中心）→ 3. **分支 A**：输比例因子 + `Enter`；**分支 B**：点选参考点 2 → 目标点 3（或输目标长度） | `Copy`, `Rigid` | X/Y/Z 等比三维缩放，实时渲染缩放结果 |
| **`Scale1D` (`SC1`)** | 1. 选物件（或沿用预选）+ `Enter` → 2. 点选**基准点 1**（不动锚点，`Enter` 默认包围盒中心）→ 3. 点选**参考点 2**（定义唯一缩放轴向与原始长度 `L0`）→ 4. **三选一完成**：<br>　• **模式 A（三点图形缩放）**：点选**目标点 3**（缩放比 = `dist(1,3)/dist(1,2)`）<br>　• **模式 B（目标长度）**：直接输入新长度数字 `L1` + `Enter`<br>　• **模式 C（比例因子）**：在第 3 步直接输比例因子（如 `2` / `0.5`）或按 `Reference` 切换 | `Copy`, `Rigid` | **严禁跳过第 3 点或直接弹比例弹窗**；拖动第 3 点时实时显示 `基准→参考` 与 `基准→目标` 两段尺寸及单轴拉伸预览 |
| **`Scale2D` (`SC2`)** | 同 `Scale1D`，但仅在当前工作平面 XY 两轴等比缩放，Z 轴高度保持不变 | `Copy`, `Rigid` | 适合只调平面尺寸而不改层高 |
| **`ScaleNU`** | 选物件 → 基准点 1 → 分别指定 X / Y / Z 轴向参考与目标比例或因子 | `Copy` | 三轴独立缩放 |
| **`Mirror` (`MI`)** | 1. 选物件 + `Enter` → 2. 点选镜像轴起点 1 → 3. 点选镜像轴终点 2（定义垂直于 CPlane 的镜像面） | `3Point`, `Copy`, `XAxis`, `YAxis`, `ZAxis`, `Object` | 实时显示镜像虚线与对称幽灵预览 |
| **`Array`**（矩形阵列） | 1. 选物件 + `Enter` → 2. 输 X 方向份数 + `Enter` → 3. 输 Y 方向份数 + `Enter` → 4. 输 Z 方向份数 + `Enter` → 5. 点选单元格对角点定义 XY 间距（或输数字）→ 6. 指定 Z 间距（若 Z>1）→ **`Enter` 确认预览** | `XSpacing`, `YSpacing`, `ZSpacing` | **严禁一点按钮立刻爆出默认阵列**；最终 `Enter` 前实时显示全部幽灵副本 |
| **`ArrayLinear`**（线性阵列） | 1. 选物件（或沿用预选）+ `Enter` → 2. 输入总份数（≥2）+ `Enter` → 3. 点选**参考点 1** → 4. 点选**参考点 2**（`1→2` 向量定义方向与间距）→ `Enter`/左键确认 | `Number` | 拖动第 2 点时实时预览全部线性副本与间距向量 |
| **`ArrayPolar`**（环形阵列） | 1. 选物件 + `Enter` → 2. 点选**阵列中心** → 3. 输入总份数（≥2）+ `Enter` → 4. 输入填充角度（如 `360`）+ `Enter` → 预览确认 | `Rotate`, `ZOffset`, `StepAngle` | 实时渲染圆周分布预览 |
| **`ArrayCrv`**（曲线阵列） | 1. 选物件 + `Enter` → 2. 选取路径曲线（**靠近阵列起始端**）→ 3. 输入总份数或间距距离 + `Enter` | `Items`, `Distance`, `BasePoint`, `Orientation` | 曲线切向跟随预览 |
| **`Orient`** | 1. 选物件 + `Enter` → 2. 参考点 1 → 参考点 2 → 3. 目标点 1 → 目标点 2 | `Copy`, `Scale=No/1D/3D` | 两点对位同时完成平移+旋转+可选缩放 |
| **`Orient3Pt`** | 1. 选物件 + `Enter` → 2. 参考点 1 / 2 / 3 → 3. 目标点 1 / 2 / 3 | `Copy`, `Scale` | 三点空间共面对齐（屋面构件/幕墙单元常用） |
| **`Align`** | 选物件 + `Enter` → 选对齐方式（底/顶/左/右/中心）→ 点选目标参考位置 | `Bottom`, `Top`, `Left`, `Right`, `HorizCenter`, `VertCenter`, `Concentrate` | 实时对齐辅助参考线 |
| **`SetPt`** | 选物件 + `Enter` → 勾选 X / Y / Z 分量 → 点选目标坐标点 | `AlignToCPlane`, `AlignToWorld` | 建筑拍平线条到 Z=0 高频 |

---

## §2 二维绘图（11 条）

| 命令（别名） | 严格交互步骤（含多模式分支） | 核心命令行选项 |
| :--- | :--- | :--- |
| **`Point`** | 左键连续点击放置点物件（`Enter` 结束） | — |
| **`Line` (`L`)** | 点选起点 → 点选终点（或输长度） | `BothSides`, `Normal`, `Vertical`, `Angled`, `Bisector`, `Perpendicular`, `Tangent`, `FourPoint` |
| **`Polyline` (`PL`)** | 起点 → 连续点选顶点 → `Enter` 结束；输入 `C` 闭合、`U` 回退一点 | `Mode=Line/Arc`, `Close`, `PersistentClose`, `Length`, `Undo`, `Offset` |
| **`Curve`** | 连续放置控制点 → `Enter` 结束（至少 2 点） | `Degree`, `PersistentClose`, `Undo` |
| **`InterpCrv` (`IC`)** | 连续点击曲线**严格穿过**的途经点 → `Enter` 结束 | `Degree`, `Knots`, `StartTangent`, `EndTangent`, `PersistentClose`, `Undo` |
| **`Circle` (`C`)** | 默认：中心点 → 半径（或点圆周点） | `Diameter`, `2Point`, `3Point`, `AroundCurve`, `Tangent`, `Vertical`, `FitPoints`, `Circumference`, `Area` |
| **`Arc` (`A`)** | 默认：中心点 → 起点 → 扫描角度（或终点） | `StartPoint`（起点/终点/弧上点 或 方向 或 半径）, `Tangent`, `Deformable` |
| **`Ellipse`** | 默认：中心点 → 轴 1 端点 → 轴 2 端点 | `Diameter`, `FromFoci`, `Corner`, `AroundCurve`, `Deformable` |
| **`Rectangle` (`REC`)** | 默认：对角点 1 → 对角点 2（按 `Shift` 锁正方形） | `Center`, `3Point`, `Vertical`, `Rounded` |
| **`Polygon`** | 默认：输边数 → 中心点 → 顶点半径（内接） | `NumSides`, `Circumscribed`, `Edge`, `Star` |
| **`Helix` / `Spiral`** | 轴起点 → 轴终点（或平面中心）→ 起点半径（+ 圈数 / 螺距） | `Turns`, `Pitch`, `Vertical`, `ReverseTwist`, `Flat` |

---

## §3 曲线编辑（14 条）

| 命令（别名） | 严格交互步骤（**严禁写反选物次序**） | 核心命令行选项 |
| :--- | :--- | :--- |
| **`Offset` (`O`)** | 1. 选曲线 → 2. 设 `Distance`（或点选 `ThroughPoint`）→ 3. **鼠标点击要偏移的一侧**（实时预览单/双侧结果） | `Distance`, `ThroughPoint`, `Corner=Sharp/Round/Smooth`, `BothSides`, `Cap` |
| **`Fillet` (`F`)** | 1. 设半径 `Radius` → 2. 点选第 1 条曲线靠近保留侧 → 3. 点选第 2 条曲线靠近保留侧 | `Radius`, `Join`, `Trim`, `ExtendArcsBy` |
| **`Chamfer`** | 1. 设距离 `Distances=d1,d2` → 2. 点选第 1 条曲线 → 3. 点选第 2 条曲线 | `Distances`, `Join`, `Trim` |
| **`FilletCorners`** | 选多重直线 + `Enter` → 输入圆角半径 + `Enter` | — |
| **`Trim` (`TR`)** | **1. 先选「切割物件」+ `Enter`** → **2. 逐个点击「要被剪掉删除的部分」** → `Enter` 结束 *(按住 `Shift` 点击曲线近端可临时切换为延伸)* | `ExtendCuttingLines`, `ApparentIntersections` |
| **`Split` (`SP`)** | **1. 先选「要被分割的物件」+ `Enter`** → **2. 再选「切割物件」+ `Enter`**（保留全部被分割段，不删除） | `Point`（曲线按点分）, `IsoCurve`（曲面按等参线分）, `Shrink` |
| **`Extend` (`EXD`)** | 1. 选边界物件 + `Enter`（直接 `Enter` 则进入动态拖曳延伸）→ 2. 点击要延长的曲线**靠近目标端点一侧** | `Type=Line/Arc/Smooth`, `Join=Yes/No/Merge` |
| **`Join` (`J`)** | 选多条首尾容差内曲线或共边曲面 + `Enter` → 合并为单一物件 | — |
| **`Explode` (`X`)** | 选多重曲线/多重曲面/实体/图块 + `Enter` → 炸开为独立子元素 | — |
| **`CloseCrv`** | 选开放曲线 + `Enter` → 闭合首尾缺口 | — |
| **`CurveBoolean`** | 选相交曲线组 + `Enter` → 逐个点击要保留的闭合区域（实时高亮）→ `Enter` | `DeleteInput=None/Used/All`, `CombineRegions` |
| **`Project` / `Pull`** | 1. 选要投影/拉回的曲线 + `Enter` → 2. 选目标曲面/实体 + `Enter` | `Loose`, `DeleteInput`, `Direction` |
| **`DupEdge` / `DupBorder`** | 选曲面边缘 / 选曲面或实体 + `Enter` → 生成独立轮廓曲线 | — |
| **`Rebuild` / `Divide`** | `Rebuild`：选物 → 输点数/阶数；`Divide`：选曲线 → 输等分段数或间距 `Length` | `Split`, `MarkEnds`, `GroupOutput` |

---

## §4 曲面与实体创建（13 条）

| 命令（别名） | 严格交互步骤 | 核心命令行选项 |
| :--- | :--- | :--- |
| **`Plane`** | 角点 1 → 对角点 2 | `Center`, `3Point`, `Vertical`, `Deformable` |
| **`SrfPt`** | 依次点击 3 个或 4 个角点 | — |
| **`PlanarSrf`** | 选一条或多条闭合共面曲线（可含内洞）+ `Enter` | — |
| **`EdgeSrf`** | 选取 2、3 或 4 条首尾相接边界曲线 + `Enter` | — |
| **`Loft`** | **按顺序**点选 2+ 条截面曲线 + `Enter` → 检查接缝/方向箭头（防扭曲）→ 确认样式 | `Normal`, `Loose`, `Tight`, `StraightSections`, `ClosedLoft` |
| **`Sweep1`** | 1. 选 1 条轨道曲线 → 2. **按顺序**选截面曲线 + `Enter` → 调整接缝并确认 | `ChainEdges`, `Point`, `Roadlike`, `Freeform` |
| **`Sweep2`** | 1. 选轨道 1 → 2. 选轨道 2 → 3. 选截面曲线 + `Enter` → 调整接缝并确认 | `MaintainHeight`, `SimpleSweep`, `ChainEdges` |
| **`Revolve`** | 1. 选轮廓曲线 + `Enter` → 2. 轴起点 → 3. 轴终点（`Enter` 默认 CPlane Z 轴）→ 4. 起始角（默认 `0`）→ 终止角（默认 `360`） | `Output=Surface/SubD`, `Solid`, `DeleteInput`, `FullCircle` |
| **`NetworkSrf` / `Patch`** | `NetworkSrf`：选双向交叉曲线网 + `Enter`；`Patch`：选边界曲线/点 + `Enter` | `Spans`, `Stiffness`, `AutomaticTrim` |
| **`ExtrudeCrv` (`EX`)** | 1. 选曲线 + `Enter` → 2. 鼠标拖曳指定高度或直接输距离 + `Enter` | `Solid=Yes/No`, `BothSides`, `Direction`, `ToBoundary`, `DeleteInput`, `SetBasePoint` |
| **`Box`** | 默认：底面角点 1 → 底面对角点 2（`Shift` 正方形）→ 拖曳/输高度（`Enter` 同宽） | `Cube`, `3Point`, `Center`, `Vertical`, `EdgeMidpoint` |
| **`Cylinder`** | 底圆中心 → 半径 → 高度 | `Diameter`, `3Point`, `Vertical`, `BothSides`, `Solid` |
| **`Sphere` / `Cone` / `Pipe`** | `Sphere`：中心 → 半径；`Cone`：中心 → 半径 → 顶点高度；`Pipe`：选路径 → 起点半径 → 终点半径 | `Cap=Flat/Round/None` (`Pipe`), `Solid` |

---

## §5 实体直接建模与布尔（12 条）

| 命令（别名） | 严格交互步骤 | 核心命令行选项 |
| :--- | :--- | :--- |
| **`PushPull`** | 1. 选实体表面（若面内有曲线可点选独立分区）→ 2. 拖曳鼠标或输入距离（**常规色加体积，红色预览减体积**）→ 左键/`Enter` 确认 | `Mode=Extrude/Extend`, `Direction`, `SetBasePoint`, `Invert`, `Loose` |
| **`Inset`** | 1. 选网格 / SubD / 多重曲面面 → 2. 向内拖曳或输入内缩距离 + `Enter` | `Mode=Group/Single`, `ThroughPoint`, `Split=Yes/No`, `JoinOutputs`, `CreaseCorners` |
| **`BooleanUnion` (`BU`)** | 选 2+ 个相交闭合实体 + `Enter` → 合并为单一闭体 | `DeleteInput` |
| **`BooleanDifference` (`BD`)** | **1. 先选「要保留的主实体」+ `Enter`** → **2. 再选「要减去挖空他的工具实体」+ `Enter`** | `DeleteInput=Yes/No` |
| **`BooleanIntersection` (`BI`)** | 选第 1 组实体 + `Enter` → 选第 2 组实体 + `Enter` → 仅保留重叠体积 | `DeleteInput` |
| **`BooleanSplit`** | 选被切割实体 + `Enter` → 选切割实体 + `Enter` → 保留全部闭合块 | `DeleteInput` |
| **`FilletEdge`** | 1. 设半径 `Radius` → 2. 点选棱边（**双击选中相切连续边链**）+ `Enter` → 3. 拖动半径手柄或输值 → `Enter` 生成 | `NextRadius`, `SetAllRadius`, `Handle`, `ShowRadius`, `ChainEdges` |
| **`ChamferEdge`** | 同 `FilletEdge`，以斜角距离生成平坦倒角面与三棱切角 | `NextDistance`, `SetAllDistance`, `ChainEdges` |
| **`Shell`** | 1. 选要**移除打开的面**（至少 1 个）+ `Enter` → 2. 输壁厚（正数向内抽壳，负数向外）+ `Enter` | `Thickness` |
| **`OffsetSrf`** | 选曲面/实体 + `Enter` → 检查法向箭头（点击翻转）→ 输偏移距离 + `Enter` | `Solid=Yes/No`, `BothSides`, `FlipAll`, `Loose` |
| **`Cap`** | 选有平面开口洞的多重曲面/实体 + `Enter` → 自动平面加盖封闭 | — |
| **`WireCut` / `MergeAllCoplanarFaces`** | `WireCut`：选切割曲线 → 选实体 → 指定穿透方向与深度；`MergeAllCoplanarFaces`：选实体一键合并共面碎面 | `KeepAll`, `BothSides` |

---

## §6 细分 SubD 基础（5 条）

| 命令 | 严格交互步骤 | 说明 |
| :--- | :--- | :--- |
| **`SubDBox`** | 同 `Box`，可设 `XCount / YCount / ZCount` 分段数 | 默认 8 个 valence-3 奇异角点 |
| **`SubDLoft`** | 按顺序选 2+ 条截面曲线 + `Enter` | 实时预览四边平滑极限面 |
| **`MultiPipe`** | 选相交骨架曲线 + `Enter` → 输管半径与 `Cap` 选项 | 建筑空间桁架/树形柱高频 |
| **`Bridge`** | 选第 1 组边界边 + `Enter` → 选第 2 组边界边 + `Enter` → 调分段与平顺度 | 严禁连接非配对非法拓扑 |
| **`SubDCrease` / `ToNURBS` / `ToSubD`** | 选边设折痕权重（0=平滑，1=锐边）；`ToNURBS` 将精确 SubD 转为 `BrepBodyV2` | 必须保留拓扑与体积一致性 |

---

## §7 出图、剖切与标注（10 条）

| 命令 | 严格交互步骤（**重点关注 `Dot` 与 `Dim`**） | 验收要求 |
| :--- | :--- | :--- |
| **`Dim`**（直线标注） | 1. 点选测量点 1 → 2. 点选测量点 2 → 3. 点选标注线落位点 3（支持水平/垂直自动判断） | `Continue`, `Baseline`, `Object`, `Style`；生成后可被直接选中、拖点与移动 |
| **`DimAligned`** | 同 `Dim`，标注线平行于 `1→2` 连线 | 适合斜墙/斜屋面净长 |
| **`DimAngle`** | 选第 1 条线 → 选第 2 条线 → 点选角度弧线落位 | — |
| **`DimRadius`** | 选圆/圆弧 → 点选半径文字引出位置 | — |
| **`Leader`** | 1. 点选箭头起点 → 2. 连续点击折点 + `Enter` → 3. 输入文字确定 | 生成后可被选中、移动与改字 |
| **`Text`** | 点选放置点 → 输入文本内容、字高与字体确定 | — |
| **`Dot`**（注解点） | **1. 输入显示文字 → 2. 鼠标在视口内点击任意 3D 落点放置**（或先选点再输字，支持 `OSnap` 吸附）；双击可改文本 | **严禁强制锁死在原点 `(0,0,0)`**；生成后必须可被点击选中、高亮并用 `Move`/Gumball 自由移动 |
| **`Hatch`** | 选闭合边界曲线 + `Enter` → 选择图案、角度、比例、基点确定 | 图案严禁越界或穿透内洞 |
| **`Make2D`** | 选 3D 物件 + `Enter` → 设置投影视图（当前视图 / 四视图）、隐藏线、切线、保留源图层 → 确定 | 输出分层 2D 线稿至 `Make2D` 图层组 |
| **`ClippingPlane` / `ClippingSections` / `ClippingDrawings`** | `ClippingSections`：选被剖物件（`Enter` 全选）→ 放置剖切面（支持命名/方向手柄拖曳）；`ClippingDrawings`：选剖切面生成分层 `SECTION_CUT / HATCH / VISIBLE / HIDDEN` 施工图 | 支持导出分层 DXF / SVG |

---

## §8 选择、子物体、编组、图块与组织（10 条）

| 操作 / 命令 | 严格交互行为 | 验收要点 |
| :--- | :--- | :--- |
| **`Ctrl+Shift` 子物体选择** | Rhino 模式下 `Ctrl+Shift+左键` 点选面/边，或 `Ctrl+Shift+拖拽` 框选子面/子边 | **只局部高亮被选中的面/边**（橙黄覆面+轮廓+法向箭头 / 亮黄边），**严禁把整块体块染黄**；并弹出子物体 Gumball 联动 `OffsetFace / MoveFace / PushPull`；棱角处按最近边消歧，不吞点击 |
| **`Group` / `Ungroup`** | `Group`：选 2+ 物件合并为组；**单击组内任意物件选整组，右上角/属性栏明确显示 `Group`**；**双击进组编辑单个子物件**；`Esc`/双击空白退组 | 绝不能默认单击只拖走单个成员 |
| **`Block`** | 选物件 + `Enter` → 点选插入基点 → 输入图块名称确定 | 定义与实例分离 |
| **`Insert`** | 选择已有图块名 → 点选插入点 → 设缩放与旋转确定 | 新实例与原定义实时绑定 |
| **`BlockEdit`** | **双击图块实例**（或执行 `BlockEdit`）进入原位编辑，其余模型变暗锁定；增删改保存后**所有已复制/插入的同名实例同步更新** | 修复 `Ctrl+C/V` 复制后不同步更新的 Bug |
| **`PointsOn` (`F10`) / `PointsOff` (`F11`)** | 选曲线/曲面/标注按 `F10` 开启控制点夹点，拖拽实时变形 | `Esc` 可快捷退出 |
| **`Hide` / `Show` / `Isolate` / `Lock` / `Unlock`** | 对应快速隐藏/全部显示/孤立选中/锁定/解锁 | 锁定的前台物件必须阻挡后方误选，但仍可参与 OSnap 吸附 |
| **`Distance` / `Length` / `Area` / `Volume`** | 测量结果直接输出至命令行与复制友好文本 | 精确体走 Rust `BrepBodyV2` 数值积分 |
| **`ZoomExtents` (`ZE`) / `ZoomSelected` (`ZS`) / `4View`** | 一键适配全部 / 选中物件包围盒 / 恢复四分视窗 | 严禁裁切或丢失网格 |
| **`Alt+拖曳复制`** | 使用 Gumball 或直接拖曳物件时按住 **`Alt`**（光标出现 `+`），松手即保留原物件并在新位置生成副本 | 支持与 `Ctrl+Z` 原子撤销联动 |

---

## §9 Agent 防发昏十大高频混淆红线速查表

| # | 高频混淆对 | 唯一正确逻辑（违者视为严重交互 Bug） |
| :-: | :--- | :--- |
| 1 | **`Trim` vs `Split`** | `Trim` = **先选刀 + Enter → 点要删的部分**；`Split` = **先选被切物体 + Enter → 选刀 + Enter**（顺序正好相反！） |
| 2 | **`Scale1D` 多模式** | 必须支持 **基点 1 → 参考点 2 → 目标点 3** 图形三点缩放，同时兼容输比例因子与输目标长度；严禁弹出比例输入框了事 |
| 3 | **`Array` vs `ArrayLinear` vs `ArrayPolar`** | `Array` = X/Y/Z 份数+单元对角距；`ArrayLinear` = 份数+两点向量间距；`ArrayPolar` = 中心+份数+角度。**全部必须等预览确认，严禁一点按钮瞬爆** |
| 4 | **`Move` vs `Copy`** | `Move` 落第 2 点即结束并移动原物；`Copy` 循环落点连续复制直到 `Enter` |
| 5 | **`BooleanDifference` 顺序** | **先选保留主实体 + Enter → 再选减去工具实体 + Enter**（禁止倒置） |
| 6 | **`PushPull` vs `ExtrudeCrv`** | `PushPull` 直接推拉已有实体表面（自动加/减体积，红色=减）；`ExtrudeCrv` 从曲线拉伸出新曲面/实体 |
| 7 | **`Dot` 放置交互** | 必须让用户**鼠标点击任意 3D 落点**放置，且生成后可被直接选中和移动 |
| 8 | **`Group` vs `Block`** | `Group` 仅同步选择（双击进组改个体）；`Block` 共享几何定义（双击编辑后**全部实例同步更新**） |
| 9 | **`Ctrl+Shift` 选中反馈** | 必须是**单面/单边局部高亮 + 子物体操作轴**；把整块实体染黄或吞棱角点击均属严重缺陷 |
| 10 | **`Offset` 方向** | 必须允许鼠标点击目标偏移侧并实时预览（`Corner=Sharp/Round`、`ThroughPoint`）；严禁盲目固定向一侧偏移 |
