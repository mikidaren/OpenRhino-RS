# TOMO3D Rhino 9 对齐主视口与 UI 产品规格（v3.0 已审定）

- **版本**：`v3.0 (Approved)`
- **范围**：Rhino 9 模式主视口、菜单栏、工具栏、右侧面板、状态栏与悬停/标灰交互规范
- **未覆盖项**：SketchUp 模式对齐规范后续单列独立文档；TOMO3D 专属创新界面留待未来作为可选工作区模式
- **配套命令目录**：见 [RHINO9-MENUS-AND-TOOLBARS-CATALOG.md](./RHINO9-MENUS-AND-TOOLBARS-CATALOG.md)
- **配套交互逻辑规范（Agent 必读）**：见 [RHINO9-COMMAND-INTERACTION-SPEC.md](./RHINO9-COMMAND-INTERACTION-SPEC.md)
- **配套快捷键与手势规范**：见 [RHINO9-SHORTCUTS-AND-HOTKEYS.md](./RHINO9-SHORTCUTS-AND-HOTKEYS.md)

![TOMO3D Rhino 9 对齐主视口规范 v3](./rhino9-main-viewport-v3.svg)

---

## 1. 产品定位与对齐原则

1. **零学习成本对齐真实 Rhino 9**：当前阶段 **Rhino 模式 1:1 复刻真实 Rhino 9 Commercial (zh-CN) 的界面分区、命令分类与操作手感**，不擅自改动建筑师的肌肉记忆。
2. **建筑师高频优先，低频原位标灰**：优先把建筑设计最常用的约 **65 条 P0 核心命令**做到 100% 原生手感与实时橡皮筋预览；未实现或建筑极少使用的 P2 命令保留在 Rhino 9 原位置不乱移，统一标灰显示。
3. **纯净默认态 + 可扩展面板**：默认右侧栏仅启用干净的 `属性 / 图层 / 说明`，彻底移除泄露的历史项目图层状态；蓝图（Grasshopper）、算量与建筑分析插件通过右侧栏底部的 `+` 自定义面板按需挂载。

---

## 2. 全局 `1.35×` (+35%) 尺寸与可调宽规格

默认以 Rhino 9 原生桌面像素的 **`1.35×`（+35%）** 作为 TOMO3D 初始比例，既保证高分屏下清晰易点，又为中央四视图留出充足画布。偏好设置提供 `100% / 120% / 135% (默认) / 150%` 四档缩放预设。

| 界面区域 | Rhino 9 原生 (`1.0×`) | **TOMO3D 默认 (`1.35×`)** | 交互 / 调节规则 |
| :--- | :---: | :---: | :--- |
| 顶部菜单栏高 / 字号 | `22px` / `9.5–10px` | **`30px` / `13px`** | 15 项完整菜单（第 9 项 `出图(D)`、第 14 项 `视窗(W)`） |
| 全宽命令行高 / 字号 | `40px` / `10px` | **`54px` / `13px`** | 置顶于菜单栏正下方，2 行命令历史 + `指令:` 输入框 |
| 顶部工具栏标签栏高 / 字号 | `22px` / `9px` | **`30px` / `12.5px`** | 15 个标签 + `+`（已合并 `V9 新功能`） |
| 顶部工具栏图标槽 / 栏高 | `24px` / `30px` | **`32×32px` / `40px`** | 单行紧凑排列 |
| **左侧主工具栏宽（可调）** | `56px` | **`76px`**（默认 2 列） | 右边缘 `4px` 拖拽热区：`76px(2列) ↔ 112px(3列) ↔ 148px(4列)` 自动重排 |
| 左侧展开浮动子栏图标槽 | `24–26px` | **`34×34px`** | 含顶部拖拽标题条，支持撕离独立浮动 |
| **右侧停靠面板宽（可调）** | `210px` | **`280px`** | 左边缘 `4px` 拖拽热区：**`220–520px`** 连续平滑调节 |
| **图层子操作栏按钮（额外 +15%）** | `20px` | **`32×32px`（图标 `18px`）** | 单独强化 `新建 / 子层 / 删除 / 上下移 / 过滤 / 工具` |
| **最右侧竖排图标栏宽** | `28px` | **`48px`** | 多色标志性图标 `22–24px` + `10px` 二字微标签 |
| 底部双行状态栏总高 / 字号 | `40px` (`2×20`) | **`52px` (`2×26px`) / `12px`** | OSnap 拖至左侧后，底部自动收缩为单行 `26px` |
| 视口左下角工作视窗标签条 | `19px` | **`26px`** | `Perspective | Top | Front | Right | +` |

### 图层面板纯净默认态要求
- 顶部仅保留单行 `32×32px` 图标工具栏 + `搜索图层...` 输入框 + `图层 | 材质` 表格。
- 新建文档默认仅显示 `Default`（当前勾选）与 `Layer 01–05`，底行显示 `共 6 个图层，已选择 0 个图层`。
- 彻底清理全局 `localStorage` 泄露的 24 个历史项目图层状态与顶部导出按钮；`图层状态` 迁至右侧栏 `+` 自定义面板按需启用。

---

## 3. 底部双行状态栏与 OSnap 自由拖拽停靠规范

### 3.1 双行默认结构
- **第 1 行（独立常驻物件锁点 OSnap 栏，`26px`）**：
  左侧 `⋮⋮` 拖拽把手 + 13 项内联复选框：`端点 | 最近点 | 点 | 中点 | 中心点 | 交点 | 垂点 | 切点 | 四分点 | 节点 | 顶点 | 投影 | 停用`
- **第 2 行（坐标与建模辅助栏，`26px`）**：
  `工作平面 | X / Y / Z | 公厘 | ■ Default | 格线捕捉 | 正交 | 平面模式 | 物件锁点 | 智慧轨迹 | 操作轴(工作平面) | 自动对齐工作平面 | 记录建构历史 | 过滤器 | 选取上锁的物件`

### 3.2 OSnap 拖拽停靠规则（对齐 Rhino 原生）
1. **触发方式**：鼠标左键按住 OSnap 栏最左侧的 **`⋮⋮` 拖拽把手**即可拖动。
2. **三个停靠位置**：
   - **底部停靠（默认）**：横向单行 `26px`，位于状态栏正上方。
   - **左侧主工具栏正下方**：拖入左侧工具栏底部热区时显示蓝色虚线框高亮；释放后收起底部第 1 行（归还 `26px` 垂直高度给四视图），并在左侧工具栏下方自动重排为**紧凑 2 列垂直勾选网格**（随左侧边栏调宽同步适配 2 / 3 / 4 列）。
   - **独立浮动小窗**：拖至视口中央释放，可自由摆放与折叠。
3. **偏好持久化**：停靠位置与左右边栏宽度写入本地偏好（`localStorage`），下次打开自动恢复。

---

## 4. 顶部工具栏 15 标签 + `+` 与「V9 新功能」归并映射

取消独立的 `V9 新功能` 标签，所有 V9 / 近年新增命令按所属类别归并至对应原生标签与顶部菜单。

**最终顶部工具栏标签序列（15 个 + `+`）**：
`标准` | `工作平面` | `设置视图` | `显示` | `选择` | `工作视窗配置` | `可见性` | `变动` | `曲线工具` | `曲面工具` | `实体工具` | `细分工具` | `网格工具` | `渲染工具` | `出图` | `+`

| V9 / 近年新增命令 | 归并目标工具栏标签 | 对应顶部主菜单 | 优先级 |
| :--- | :--- | :--- | :---: |
| `Elmo`（曲线重建）/ `InflateCrv` / `StretchCrv` | `曲线工具` | `曲线(C)` | P1 |
| `SoftTransformSrf`（曲面软变） | `曲面工具` | `曲面(S)` | P1 |
| `GlobalEdgeContinuity`（全局边缘连续） | `曲面工具` | `分析(A)` | P2 |
| `PushPull`（推拉）/ `Inset`（面内缩）/ `MergeAllCoplanarFaces` | `实体工具` | `实体(O)` | **P0** |
| `FillSubD`（SubD 补洞）/ `SubDCrease`（软折痕） | `细分工具` | `细分物件(U)` | P1 |
| `ShrinkWrap`（收缩包裹）/ `QuadRemesh`（四边重构） | `网格工具` | `网格(M)` | P1 |
| `ClippingSections` / `ClippingDrawings` / `ExtractClippingSections` / `ExtractClippingSlices` | `出图` | `出图(D)` | **P0** |
| `AutoAlignCPlane`（自动对齐工作平面） | `工作平面` + 底部状态栏第 2 行 | `查看(V)` | **P0** |
| `Concept`（概念模式）/ `Monochrome`（单色模式） | `显示` | `查看(V)` | **P0** |
| `BatchRenderNamedViews`（批量渲染已命名视图） | `渲染工具` | `渲染(R)` | P2 |

---

## 5. 最右侧竖排图标栏（`48px`）与「`+` 自定义面板」清单

### 5.1 标志性多色图标规范（底部含 `+` 与 `⚙`）
| 槽位 | 标签 | 标志性视觉意象 | 默认状态 |
| :---: | :---: | :--- | :---: |
| 1 | `属性` | 彩虹四色圆环 | ☑ 默认启用 |
| 2 | `图层` | 红 / 绿 / 蓝三层等轴叠片 | ☑ 默认启用（启动激活） |
| 3 | `材质` | 倾斜白色挤彩管 + 橙色色环 | ☐ 可按需勾选 |
| 4 | `太阳` | 暖橙色发光太阳 + 8 条射线 | ☐ 可按需勾选 |
| 5 | `方块` | 绿色等轴包围盒 + 白色角点（`BoxEdit`） | ☐ 可按需勾选 |
| 6 | `说明` | 蓝色圆角方块 + 粗体白色 `?` | ☑ 默认启用 |

点击底部 **`⚙`** 可一键切换：`图标 + 二字微标签` ↔ `纯图标紧凑模式`，或恢复默认面板集。

### 5.2 `+` 自定义面板完整清单（Rhino 9 原生 31 项）
| 面板名称 | 默认勾选 | 优先级 | 状态 | 备注 |
| :--- | :---: | :---: | :---: | :--- |
| 拔模角度 (`DraftAngle`) | ☐ | P2 | ⚪ 标灰 | 工业模具向 |
| 斑马纹 (`Zebra`) | ☐ | P1 | ⚪ 标灰 | 曲面连续性检查 |
| 边缘分析 (`EdgeAnalysis`) | ☐ | P1 | ⚪ 标灰 | 裸边检查 |
| 边缘连续性 (`EdgeContinuity`) | ☐ | P2 | ⚪ 标灰 | |
| 标记 (`Mark`) | ☐ | P2 | ⚪ 标灰 | |
| **材质 (`Materials`)** | ☐ | **P0** | 🟢 亮色 | 建筑渲染常用 |
| 灯光 (`Lights`) | ☐ | P1 | 🟡 亮色 | 配合灯光选取/移动修复 |
| 底平面 (`GroundPlane`) | ☐ | P1 | ⚪ 标灰 | 阴影地坪 |
| 点偏差值 (`PointDeviation`) | ☐ | P2 | ⚪ 标灰 | |
| **方块编辑 (`BoxEdit`)** | ☐ | **P0** | 🟢 亮色 | 精确输入长宽高/缩放/对齐 |
| 方向分析 (`Direction`) | ☐ | P2 | ⚪ 标灰 | |
| 分工工作 (`Worksession`) | ☐ | P2 | ⚪ 标灰 | |
| 附注 (`Notes`) | ☐ | P1 | 🟢 亮色 | 方案说明记录 |
| 厚度分析 (`Thickness`) | ☐ | P2 | ⚪ 标灰 | |
| 环境 (`Environments`) | ☐ | P1 | ⚪ 标灰 | |
| 环境贴图 (`EnvironmentMap`) | ☐ | P2 | ⚪ 标灰 | |
| 计算器 (`Calculator`) | ☐ | P2 | ⚪ 标灰 | |
| 教学 (`Tutorials`) | ☐ | P2 | ⚪ 标灰 | |
| 巨集编辑器 (`MacroEditor`) | ☐ | P2 | ⚪ 标灰 | |
| 库 (`Libraries`) | ☐ | P2 | ⚪ 标灰 | |
| 快照 (`Snapshots`) | ☐ | P1 | ⚪ 标灰 | 多方案对比 |
| 曲率分析 (`CurvatureAnalysis`) | ☐ | P1 | ⚪ 标灰 | |
| 曲率图形 (`CurvatureGraph`) | ☐ | P2 | ⚪ 标灰 | |
| 柔性变动 (`SoftTransform`) | ☐ | P2 | ⚪ 标灰 | |
| **属性 (`Properties`)** | **☑** | **P0** | 🟢 亮色 | 核心默认面板 |
| **说明 (`Help`)** | **☑** | **P0** | 🟢 亮色 | 随当前命令联动提示 |
| **太阳 (`Sun`)** | ☐ | **P0** | 🟢 亮色 | 建筑日照分析核心 |
| 贴图 (`Textures`) | ☐ | P1 | ⚪ 标灰 | |
| 通知 (`Notifications`) | ☐ | P2 | ⚪ 标灰 | |
| **图层 (`Layers`)** | **☑** | **P0** | 🟢 亮色 | 核心默认面板（+15% 子图标） |
| 图层状态 (`LayerStateManager`) | ☐ | P1 | ⚪ 标灰 | 独立面板收纳 |

### 5.3 `TOMO3D 扩展面板` 独立分区（挂载在 `+` 列表底部，默认不勾选）
- `☐ 蓝图参数 (GH)`：将蓝图/Grasshopper 滑杆参数投射至右侧面板，实现“左侧建模、右侧调参”。
- `☐ 算量与面积统计`：实时展示选定体块/楼层的建筑面积、体积与表皮面积。
- `☐ 插件扩展槽`：前沿建筑研究插件（日照、风环境、声学等）统一注册至此，不侵占默认工作区。

---

## 6. 两阶段悬停提示与 80% ASD-STE100 简化技术文本规范

### 6.1 交互时序与多语言格式
1. **Stage 1（即时悬停 `0–1000ms`）**：
   - 英文界面 (`en`)：仅显示英文命令名（如 `InterpCrv`、`PushPull`）。
   - 非英语界面（简体中文等）：严格单行 **`本地化名称 | EnglishCommand`**（如 `控制点曲线 | Curve`、`内插点曲线 | InterpCrv`）。
   - 标灰命令附加轻量后缀 `（规划中）`（英文：`(Planned)`）。
2. **Stage 2（深度悬停 `> 1000ms` 静止展开，移出延迟 `150ms` 关闭）**：
   - 保留 Stage 1 标题在卡片顶部，下方展开 80% ASD-STE100 三段式精简说明与底部元数据（别名 / 分类 / 状态）。

### 6.2 80% ASD-STE100 撰写铁律
1. **短句单一意图**：每句只说一件事，中文 **≤ 20 字**，英文 **≤ 18 词**。
2. **主动语态 + 祈使句**：步骤以动词开头（`点击 / 拖曳 / 输入 / 按 Enter`；`Pick / Drag / Type / Press Enter`）。
3. **一词一义**：固定使用建筑 CAD 标准词（`物件`、`控制点`、`工作平面`、`基准点`），删除模糊口语和营销形容词。
4. **固定三段结构**：`定义`（1 句）+ `适用`（1 短语）+ `步骤`（2–4 条编号命令句）。

### 6.3 15 条建筑高频命令 80% ASD-STE100 标准样板
| 命令 (`zh \| en`) | 定义 (`Definition`) | 适用 (`Use for`) | 步骤 (`Steps`) |
| :--- | :--- | :--- | :--- |
| `直线 \| Line` | 创建单一两端点直线段。<br>*Create one straight line segment.* | 绘制轴网线、墙体定位线。<br>*Draw grid lines or wall axes.* | 1. 点选起点。2. 点选终点或输入长度。<br>*1. Pick start point. 2. Pick end point or type length.* |
| `多重直线 \| Polyline` | 创建连续相连的直线或圆弧段。<br>*Create connected line or arc segments.* | 绘制建筑平面轮廓与折线路径。<br>*Trace plan outlines and paths.* | 1. 点选起点。2. 连续点击顶点。3. 按 Enter 结束。<br>*1. Pick start point. 2. Pick vertices. 3. Press Enter.* |
| `控制点曲线 \| Curve` | 由控制点定义自由平滑曲线。<br>*Create a smooth curve from control points.* | 概念草图与流线造型推敲。<br>*Sketch freeform massing profiles.* | 1. 点选起点。2. 放置控制点。3. 按 Enter 结束。<br>*1. Pick start point. 2. Place control points. 3. Press Enter.* |
| `内插点曲线 \| InterpCrv` | 创建严格穿过每个指定点的平滑曲线。<br>*Create a smooth curve through each picked point.* | 按测绘点或精确轮廓点放线。<br>*Pass a curve through exact coordinates.* | 1. 点选起点。2. 依次点击途经点。3. 按 Enter 结束。<br>*1. Pick start point. 2. Pick through points. 3. Press Enter.* |
| `偏移 \| Offset` | 沿指定距离生成平行曲线。<br>*Copy a curve parallel at a set distance.* | 绘制墙厚、退线与道路红线。<br>*Draw wall thickness and setbacks.* | 1. 选取曲线。2. 输入距离。3. 点击偏移方向。<br>*1. Select curve. 2. Type distance. 3. Pick offset side.* |
| `曲线圆角 \| Fillet` | 在两条曲线间建立指定半径圆弧。<br>*Add a tangent arc between two curves.* | 平滑道路转角与平面节点。<br>*Round road corners and joints.* | 1. 输入半径。2. 选取第一条曲线。3. 选取第二条曲线。<br>*1. Type radius. 2. Select first curve. 3. Select second curve.* |
| `修剪 \| Trim` | 使用切割物件删除目标多余部分。<br>*Remove object parts using cutting objects.* | 清理交叉墙线与多余曲面。<br>*Clean crossing lines and surfaces.* | 1. 选取切割物件。2. 按 Enter。3. 点击要删除的部分。<br>*1. Select cutters. 2. Press Enter. 3. Pick parts to remove.* |
| `立方体 \| Box` | 创建闭合长方体实体。<br>*Create a closed solid box.* | 快速生成体块与楼层盒体。<br>*Block out building masses.* | 1. 点选底面角点。2. 点选对角点。3. 指定高度。<br>*1. Pick base corner. 2. Pick opposite corner. 3. Set height.* |
| `挤出曲线 \| ExtrudeCrv` | 沿直线方向将曲线拉伸为曲面或实体。<br>*Extrude a curve along a straight path.* | 由平面轮廓生成墙体与楼板。<br>*Build walls and slabs from outlines.* | 1. 选取曲线。2. 按 Enter。3. 指定高度并按 Enter。<br>*1. Select curve. 2. Press Enter. 3. Set height and confirm.* |
| `推拉 \| PushPull` | 直接拉伸或压入实体平面。<br>*Move a planar face inward or outward.* | 体量推敲、开洞与女儿墙调整。<br>*Adjust massing heights and recesses.* | 1. 点击实体面。2. 拖曳或输入距离。3. 点击确认。<br>*1. Pick a face. 2. Drag or type distance. 3. Click to apply.* |
| `面向内偏移 \| Inset` | 将面边界按等距向内缩进生成新面。<br>*Offset face edges inward to split the face.* | 快速划定窗洞、幕墙分格边框。<br>*Frame window openings and mullions.* | 1. 选取面。2. 输入内缩距离。3. 按 Enter 确认。<br>*1. Select face. 2. Type distance. 3. Press Enter.* |
| `布尔差集 \| BooleanDifference` | 从第一组实体中减去第二组体积。<br>*Subtract one solid set from another.* | 建筑开洞、中庭掏空与体块切分。<br>*Cut atriums and openings into massing.* | 1. 选取保留实体。2. 按 Enter。3. 选取减去实体并按 Enter。<br>*1. Select base solids. 2. Enter. 3. Select cutters and Enter.* |
| `移动 \| Move` | 按基准点与目标点平移物件。<br>*Translate objects by base and target points.* | 精确对位构件与楼层标高。<br>*Align components and floor levels.* | 1. 选取物件。2. 点选基准点。3. 点选目标点（实时预览）。<br>*1. Select objects. 2. Pick base point. 3. Pick target point.* |
| `单轴缩放 \| Scale1D` | 仅沿一个方向按比例缩放物件。<br>*Scale objects along one direction only.* | 调整构件长度、柱高或幕墙跨度。<br>*Resize span, height, or bay width.* | 1. 选取物件。2. 点选基准点。3. 点选参考点。4. 指定新位置。<br>*1. Select objects. 2. Pick origin. 3. Pick reference. 4. Pick new end.* |
| `创建 2-D 图面 \| Make2D` | 将三维模型投影为当前视图的二维线稿。<br>*Project 3D geometry to 2D linework.* | 导出平立剖底图至 CAD/AI 排版。<br>*Export plan, elevation, and section lines.* | 1. 选取物件。2. 确认视图与隐藏线选项。3. 点击确定。<br>*1. Select objects. 2. Set view and hidden lines. 3. Confirm.* |

---

## 7. 标灰策略、P0 核心优先集与前端实施验收清单

### 7.1 标灰图标视觉与交互规则
- 保留在 Rhino 9 原位置不乱移，`opacity: 0.32–0.38`、去饱和灰度、`aria-disabled="true"`。
- 悬停 `> 1.0s` 仍显示 80% ASD-STE100 卡片并附加 `● 规划中`。
- 点击时在命令行输出温和提示（如 `此命令为 P2 规划项，当前版本暂未启用`），绝不抛错或黑屏。

### 7.2 建筑师 P0 核心优先集（第一批约 65 条）
- **二维绘图**：`Line` / `Polyline` / `Curve` / `InterpCrv` / `Circle` / `Arc` / `Rectangle` / `Polygon`
- **曲线编辑**：`Offset` / `Fillet` / `Chamfer` / `Trim` / `Split` / `Join` / `Explode` / `Extend` / `DupEdge` / `DupBorder` / `ExtractIsoCurve`
- **曲面与实体**：`Plane` / `SrfPt` / `PlanarSrf` / `Loft` / `Sweep1` / `Sweep2` / `Revolve` / `Box` / `Cylinder` / `Sphere` / `ExtrudeCrv` / `PushPull` / `Inset` / `Cap` / `Shell` / `BooleanUnion` / `BooleanDifference` / `BooleanIntersection` / `BooleanSplit`
- **变动与预览**：`Move` / `Copy` / `Rotate` / `Rotate3D` / `Scale` / `Scale1D` / `Scale2D` / `Mirror` / `Array*` / `Align` / `SetPt`
- **出图与标注**：`Make2D` / `ClippingSections` / `ClippingDrawings` / `Dim*` / `Leader` / `Dot` / `Hatch`
- **组织与视图**：`Layers` / `Group` / `Ungroup` / `Block` / `Insert` / `Hide` / `Show` / `Lock` / `Unlock` / `OSnap` / `ZoomExtents` / `ZoomSelected` / `4View`

### 7.3 前端实施与回归验收清单（供 DOT3 按阶段执行）
1. **实时橡皮筋预览**：修复 `Move`、`Copy`、`Rotate`、`Scale1D`、`Mirror`、`Array`、`ExtrudeCrv`、`Offset` 的悬停预览缺失；`Array` 严格对齐 Rhino（选中物体 → 点选两点向量 → 回车/空格确认）。
2. **标注 / 灯光 / Dot 交互**：修复标注、光源、Dot 无法选中/移动及 Dot 无法自选落点的问题。
3. **编组与图块**：单击选组、双击进入组内子物件；`Alt` 拖拽复制；图块编辑后所有实例同步更新。
4. **面板与历史污染清理**：默认右侧 `图层` 干净展示 `Default` + `Layer 01–05`，移除泄露的 24 个历史图层状态；`Options` 点击零黑屏。
5. **蓝图与插件收口**：修复 `BlueprintCanvas` 中 Research 节点前缀匹配问题；通过 `+` 面板的 `TOMO3D 扩展面板` 独立分区挂载，不污染默认 Rhino 9 布局。
