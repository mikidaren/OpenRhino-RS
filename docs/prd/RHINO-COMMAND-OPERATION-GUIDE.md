# Rhino × TOMO3D 命令操作参考指南（Production Edition）

> **文档定位**：面向建筑师、方案建模师与 CAD 规格工程团队的 Rhino 8/9 × TOMO3D 命令级操作手册。严格依据 TOMO3D 主干代码 `main`（`c8d212b`）核验撰写，零占位符、零 TBD。  
> **核验基线**：`apps/desktop/src/rhino/commands.ts`（注册 **1,089** 条命令 / 19 个原始分类）、`interactive.ts`（真实交互状态机）、`toolbarConfig.ts`（18 槽左侧栏与 Ribbon 映射）、`viewport/osnap.ts`、`viewport/marqueeSelect.ts`、`viewport/smartTrack.ts`、`viewport/rhinoGumball.ts`。  
> **状态图例**：
> - `✅ Rust v2 精确`：已在 `exactCatalog` / `exactPrimitiveV2` / `exactDetails` 中具备精确 B-Rep、解析几何或认证导出路径。
> - `🟡 接线中`：已在命令目录或交互状态机接线，但存在选项子集限制、混合桥接逻辑，或正从普通目录向 Rust v2 迁移。
> - `⚙️ 网格兼容`：当前基于三角网格（`TriMesh`）、离散曲线采样、视图/文档层或工作台面板执行。

---

## 第 1 篇：Rhino × TOMO3D 全局通用操作法则

### 1.1 鼠标三键与修饰键总表

| 按键 / 组合键 | 透视视图（Perspective） | 正交视图（Top / Front / Right） | 备注与代码语义 |
| :--- | :--- | :--- | :--- |
| **左键单击** | 拾取对象 / 确认交互点 | 拾取对象 / 确认交互点 | 交互会话中提交当前步 `applyInteractivePoint` |
| **左键拖拽（左→右）** | Window 实线框选（全包含） | Window 实线框选（全包含） | `marqueeSelect.ts`：`curX >= startX` |
| **左键拖拽（右→左）** | Crossing 虚线框选（相交即选） | Crossing 虚线框选（相交即选） | `marqueeSelect.ts`：`curX < startX` |
| **右键单击（空闲）** | 重复上一条已执行命令 | 重复上一条已执行命令 | 等价于空 `Enter` / `Space` |
| **右键单击（命令中）** | 完成当前步 / 确认选物 / 结束多点曲线 | 同左 | 触发 `finishInteractiveSession` |
| **右键拖拽** | 环绕旋转相机（Orbit） | 视图平移（Pan） | 拖拽超过阈值时不触发“重复上一命令” |
| **中键单击** | 弹出常用工具浮窗（Popup） | 弹出常用工具浮窗（Popup） | 读取 `popupCommands.ts` 与收藏项 |
| **中键拖拽 / Shift+右键** | 平移视图（Pan） | 平移视图（Pan） | 正交与透视统一平移手势 |
| **滚轮滚动** | 以光标为中心推拉缩放 | 以光标为中心缩放 | 支持与 `ZoomSelected` / `ZoomExtents` 联用 |
| **Shift + 左键单击** | 加选对象 | 加选对象 | 在 `SELECTING_COMMANDS` 选物期追加目标 |
| **Shift + 拖拽 / 移动** | 临时正交锁定（Ortho） | 临时正交锁定（Ortho） | 亦用于 Gumball 缩放手柄 **3D 等比缩放** |
| **Ctrl + 左键单击** | 减选对象 | 减选对象 | 交互选物期移出已选集合 |
| **Ctrl + Shift + 左键** | **子对象选择**（面 / 边 / 顶点 / 独立体） | **子对象选择** | `PushPull` / `FilletEdge` / `CutOpening` / `MoveEdge` 必用 |
| **Alt + 拖拽（Gumball / 对象）** | 拖拽复制（生成副本，保留原体） | 拖拽复制（生成副本，保留原体） | 注：Rhino 原生为 `Alt` 拖拽复制；TOMO3D `rhinoGumball.ts` 兼容 `Ctrl` 拖拽复制（提交时读取修饰键） |
| **Alt + 移动指针（绘图中）** | 临时暂停 OSnap 捕捉 | 临时暂停 OSnap 捕捉 | 适合靠近密集交点时自由落点 |

### 1.2 `Space` / `Enter` / `Esc` / 右键重复上一命令语义

| 按键 | 空闲状态 | 选物阶段（`__selecting=Yes`） | 参数输入 / 拾取阶段 | 连续绘制 / 特殊会话 |
| :--- | :--- | :--- | :--- | :--- |
| **`Enter` / `Space`** | 重复上一条命令 | 若已选对象 ≥ 1：锁定目标进入拾取阶段；若为 0：提示先选物并保持等待 | ① `canFinishWithEnter=true`：确认提交；② 空回车且属于默认体元（`Box/Sphere/Cylinder/Cone/Torus/Plane/Circle/Rectangle`，非 `exactPrimitiveV2`）且未拾点：提交默认尺寸体元；③ 否则取消 | `Polyline` / `InterpCrv`（≥ 2 点）：结束绘制；`Copy`（≥ 2 点）：结束会话且**不重复**落最后一个副本；`ArrayPolar`（≥ 1 点）：按当前 `Count/Angle` 预览直接提交 |
| **右键单击** | 同 `Enter`（重复上一命令） | 同 `Enter` | 同 `Enter` | `Dim/DimAligned`（≥ 2 点）：直接落标注线并提交 |
| **`Esc`** | 清空当前选择集（`SelNone`） | 取消命令，不修改场景 | 立即终止当前交互会话，丢弃预览 Ghost，**零脏写** | `SuperLine` 铅笔态：仅重置未完成笔画或退出；Gumball 拖拽中：还原至拖拽前姿态 |
| **`U` / `Undo`（命令内）** | 执行全局撤销（`Ctrl+Z`） | 无作用 | 回退上一个已拾取点 | `Copy` 放置副本后提示“已落副本，结束 Copy 后再执行全局 Undo” |

> **关键规则**：在 **Rust v2 精确模式（`exactV2`）** 下，`Box`、`Cylinder`、`Sphere`、`Cone` 的裸命令名被视为“交互拾点意图”，**禁止**空回车静默生成猜测尺寸的默认体元（`shouldCommitDefaultOnEmptyEnter` 显式拦截 `exactPrimitiveOwner`）。

### 1.3 选择框语义：Window（实框）vs Crossing（虚框）

| 框选方向 | 框线样式 | 命中判据 | 裁剪平面保护 | 适用场景 |
| :--- | :--- | :--- | :--- | :--- |
| **左 → 右** | **实线边框（Window）** | 对象全部几何必须**完全落入**选框投影范围内 | 通过裁剪视锥体（cropped frustum）排除被 `ClippingPlane` 切掉的隐藏几何 | 精准抓取局部窗框、柱头、内部构件 |
| **右 → 左** | **虚线边框（Crossing）** | 对象包围盒或任意可见面/边**接触或穿过**选框即命中 | 同上；网格局部相交按实际可见三角面精确复核 | 批量选中跨界墙体、轴网线、梁系 |

### 1.4 先选（Noun-Verb）vs 后选（Verb-Noun）规则

- **先选（Noun-Verb）**：先选中一个或多个对象（支持 `Ctrl+Shift` 子对象预选），再启动命令。对于 `Move`、`Copy`、`Rotate`、`Scale`、`Scale1D`、`Scale2D`、`Mirror`、`ArrayLinear`、`ArrayPolar`、`Array` 等 10 个核心变换命令，会直接跳过选物提示进入基点拾取。
- **后选（Verb-Noun）**：无预选时启动上述命令，状态机自动设置 `__selecting = "Yes"`，提示 `Select objects for <Cmd> (Shift+click add, Ctrl+click remove), press Enter/Space when done`。选好后按 `Enter`/`Space`/右键锁定目标进入拾点。
- **必须按顺序选物的命令**：
  - `BooleanDifference`：先选**被减体**，再选**切割体**（`exactV2` 为单击第一体，`Shift+click` 第二体）。
  - `CutOpening`：`Ctrl+Shift` 依次拾取弧墙**外表面**与**内表面**。
  - `Fillet2D` / `Chamfer2D` / `JoinCurves`：按顺序拾取参与圆角/斜角/连接的平面精确曲线。
  - `FilletEdgeChain`：`Ctrl+Shift` 按拓扑顺序逐条拾取相连棱边。
  - `SplitHeightfieldByPlane`：`Ctrl+Shift` 先选屋面，再选平面切割面。
- **必须预选（或仅接受整体验证）的命令**：`MassProperties`（仅选一个完整精确体）、`Length`（仅选一条受支持的独立精确曲线）、`ExtrudeCrv`（需已有源曲线 `sourceCurve`）、`PushPull`（精确模式下先选单个精确面）。

### 1.5 命令行括号选项 `(Key=Val)` 点击/首字母输入规则

1. **标准语法**：`Cmd Key=Value`，支持多选项空格分隔（如 `Box Width=12m Depth=8m Height=3.6m`）。
2. **布尔选项切换与首字母**：
   - 在 `Scale1D`、`Scale2D`、`Scale`、`Rotate`、`Mirror` 中，输入 `c` 或 `copy` 翻转 `Copy=Yes/No`。
   - 在 `Rectangle`、`Circle`、`Box`、`Plane` 中，输入 `c` 或 `center` 翻转 `Center=Yes/No`。
   - `Polygon` 中 `NumSides` 与 `Sides` 双向联动（范围 3–128，默认 6）。
   - `ArcCenter` 中实时输入 `CW`、`CCW` 或 `Direction=CW|CCW`。
   - `Polyline` / `InterpCrv` 中 ≥ 3 点时输入 `close` 闭合曲线。
   - 选项名大小写不敏感，值两端多余括号会自动剥离（如 `Copy=(Yes)`）。
3. **精确模式 `explicitOnly` 守则**：`exactV2` 下所有选项标注为 `explicitOnly: true`，命令行**仅展示参数提示，绝不静默填入默认值**，用户必须显式提供完整坐标、角度、半径或厚度。
4. **单值直输语义**：
   - `Scale` 第 2 步（已拾取基点与第一参考点）输入正长度表示**目标长度**（自动计算 `targetLength / originalLength`），而非缩放倍率；若仅拾取基点（第 1 步）则输入值表示**缩放倍率**。
   - `Scale1D` 第 1 步输入数值或 `Factor=` 表示**缩放倍率**并提示拾取方向；第 2 步输入带单位长度则按目标长度求解。
   - `Scale2D` 仅接受 `Copy=Yes|No` 命名选项，拒绝其他未知键值。
   - `ArrayLinear` 第 0 步直输整数（2–1000）或 `Items=` 实时更新份数。
   - `ArrayPolar` 实时仅支持 `Count/Items` 与 `Angle`；`Axis=CPlane|WorldZ` 需在启动命令时指定。

### 1.6 绝对 / 相对 / 极坐标与距离锁定语法

| 语法格式 | 含义 | 示例与行为 |
| :--- | :--- | :--- |
| `x,y` 或 `x,y,z` | **绝对世界坐标**（逗号或空格分隔） | `10,20,3.5`；省略 `z` 时继承上一拾取点或当前工作平面高程 |
| `@dx,dy` 或 `@dx,dy,dz` | **相对上一拾取点增量** | `@5,0`、`@-2.4,3.6,3.0`（无前点时以 `0,0,0` 为基准） |
| `d<angle` | **极坐标输入**（Rhino 标准） | `12<30`（距前点 12、方位角 30°）。注：TOMO3D 当前 `interactive.ts` 主解析器优先支持 `x,y[,z]`、`@dx,dy[,dz]` 与单值距离锁定，`d<angle` 在部分命令中仍处于接线阶段 |
| `d`（单数字 / 带单位） | **距离锁定（Direct Distance Entry）** | 移动鼠标预览方向后输入 `4500mm` / `4.5m` / `15ft` / `12in` / `4.5`，沿当前光标方向精确落点；`Move`/`Copy`/`Distance` 从第 0 点起算，折线等从末点起算 |
| `W D`（双数） | **矩形/体元宽深直输** | 仅在 `Rectangle` / `Box` / `Plane` 第 1 步（已定首角点）生效，如 `12 8` 生成相对首角宽 12 × 深 8 的底面（局部 CPlane 下按 `xAxis`/`yAxis` 展开） |
| **带单位长度解析** | 支持 `mm`、`cm`、`m`、`ft`、`in` | 未写后缀时使用文档当前单位（`units`），如 `ExtrudeCrv Height=3600mm` |

### 1.7 建模辅助系统：OSnap 12 捕捉点、Ortho、Planar、SmartTrack、Gumball

#### A. OSnap 对象捕捉（12 捕捉点对照表）

| # | 捕捉点（英文 / 中文） | 快捷键/选项 | 捕获几何特征 | TOMO3D `osnap.ts` 状态 |
| :---: | :--- | :--- | :--- | :--- |
| 1 | **End**（端点） | `EndSnap` | 线段、多段线、圆弧、实体边的起终点 | ✅ 默认启用 |
| 2 | **Near**（最近点） | `NearSnap` | 曲线/边线上距光标最近的任意点 | ✅ 默认启用 |
| 3 | **Point**（点） | `PointSnap` | 独立点对象、点云点、图元参考点 | ✅ 默认启用 |
| 4 | **Mid**（中点） | `MidPoint` | 直线段、圆弧或边的几何中点 | ✅ 默认启用 |
| 5 | **Cen**（圆心/中心） | `CenterSnap` | 圆、圆弧、椭圆、多边形及圆形边的中心 | ✅ 默认启用 |
| 6 | **Int**（交点） | `IntSnap` | 两条曲线或边缘在空间/投影下的交点 | ✅ 支持（默认关，按需勾选） |
| 7 | **Perp**（垂足） | `PerpSnap` | 由上一拾取点向目标曲线/边作垂线的交点 | ✅ 支持（默认关，按需勾选） |
| 8 | **Tan**（切点） | `TanSnap` | 由上一拾取点向圆/闭合环引切线的切点 | ✅ 支持（默认关，按需勾选） |
| 9 | **Quad**（象限点） | `QuadSnap` | 圆/圆弧沿当前 CPlane X/Y 轴的 0°/90°/180°/270° 点 | ✅ 支持（默认关，按需勾选） |
| 10 | **Knot**（节点） | `KnotSnap` | NURBS 曲线/曲面参数节点位置 | 🟡 接线中 |
| 11 | **Vertex**（网格顶点） | `VertexSnap` | TriMesh / SubD 控制网格拓扑顶点 | 🟡 接线中 |
| 12 | **Grid**（栅格捕捉） | `Snap` | 工作平面 CPlane 网格交叉点 | ✅ 默认启用（与 `Grid` 联动） |

#### B. Ortho（正交）· Planar（平面）· SmartTrack（智能轨迹）

- **Ortho（正交）**：命令 `Ortho`（或状态栏开关 / 按住 `Shift` 临时切换），将光标方向约束至当前工作平面轴向或指定角度步长（默认 90°）。
- **Planar（平面锁定）**：连续拾点绘制或编辑时，后续点自动继承上一拾取点在当前 CPlane 法向上的高程，防止在透视视图中意外产生 Z 轴跳变。
- **SmartTrack（智能轨迹）**：依据 `viewport/smartTrack.ts`，悬停捕获最多 **8 个**临时 SmartPoint（`MAX_SMART_POINTS = 8`），自动发射三类辅助射线：
  1. 工作平面正交射线（`0° / 90° / 180° / 270°`）与法向射线（`Z`）；
  2. 极轴追踪射线（可配 `15° / 30° / 45°`）；
  3. 成对 SmartPoint 连线延伸射线及任意两射线交点，HUD 实时显示如 `SmartTrack X 0°`、`SmartTrack ∩ 45° / 90°`。

#### C. Gumball 操作轴（`rhinoGumball.ts`）

- **恒定屏幕尺寸**：`root.scale = cameraDistance * 0.14 * sizeMultiplier`（正交视图按视锥高度），始终置顶渲染（`depthTest: false`, `renderOrder: 999`），无需切换 M/R/S 模式。
- **手柄构成**：
  - 3 根移动箭头（`+X` 红 / `+Y` 绿 / `+Z` 蓝）；
  - 3 条四分之一圆旋转弧（红 YZ / 绿 XZ / 蓝 XY）；
  - 3 个空心缩放方块（沿 `-X / -Y / -Z` 虚线杆；按住 `Shift` 拖拽实现 **3D 等比缩放**）；
  - 3 个平面移动 2×2 网格小方块（`XY / YZ / ZX`）；
  - 中心白环（自由 3D 移动）；
  - 挤出球（Extrude Ball，外环+实心内点，沿合法挤出轴居中，独立于移动箭头）。
- **高效手势**：**单击手柄弹出数值框直接输值**（移动距离、旋转角度、缩放倍率/长度）；**`Alt` 拖拽复制**（TOMO3D 同样兼容 `Ctrl` 拖拽生成副本）；**`Esc` 立即取消当前拖拽并回滚姿态（零脏写）**。

---

## 第 2 篇：12 大类 × 38 二级小类核心命令逐条操作指南

> 下列 12 个标准工作台页签（共 **38 个二级小类**，逐条详解 **200+ 条**建筑设计高频核心命令）与工作台信息架构（IA）一一对应。左侧栏入口标注 `18 槽主图标 > 子菜单`；未入左侧栏的命令注明 `Ribbon` 或 `命令行直输`。

---

### 1. `Standard 标准与编辑`（5 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 1.1 | 文件与工程 | 新建、保存、导入 CAD/3DM、导出 STEP/3DM/SKP/DXF/OBJ/STL/IGES/PLY | `Ribbon: Standard > File & Options` | `New`, `Save`, `SaveAs`, `Import`, `ImportCAD`, `ExportSTEP`, `Export3DM`, `ExportSKP`, `ExportDXF`, `ExportOBJ`, `ExportSTL`, `ExportIGES`, `ExportPLY` |
| 1.2 | 选择与过滤 | 全选、框选、套索、反选、按几何类型/图层/重复项过滤 | `Select > …` | `SelAll`, `SelNone`, `SelLast`, `SelPrev`, `Invert`, `SelWindow`, `Lasso`, `SelCrv`, `SelSrf`, `SelPolysrf`, `SelMesh`, `SelSubD`, `SelLayer`, `SelDup` |
| 1.3 | 可见性与锁定 | 隐藏、显示、孤立、锁定与解锁对象 | `Visibility > …` | `Hide`, `Show`, `Isolate`, `Lock`, `Unlock` |
| 1.4 | 基础编辑与撤销 | 撤销、重做、删除、剪贴板操作 | `Edit/Join > …` / `Ribbon: Standard > Edit` | `Undo`, `Redo`, `Delete`, `Cut`, `CopyToClipBoard`, `Paste` |
| 1.5 | 组织与图块 | 编组/解组、图块定义/插入及组与块选择 | `Edit/Join > …` / `Select > …` | `Group`, `Ungroup`, `SelGroup`, `Block`, `Insert`, `SelBlockInstance` |

#### 1.1 文件与工程

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`New`** / 新建工程 / — | `Standard > 文件与工程 > Ribbon: File` | 无需选物；无必需选项 | Step 1：输入 `New` → Step 2：确认放弃或保存未保存修改 → Step 3：重置文档、图层与默认工作平面，完成。 | 视图重置为默认空场景与四视图/透视栅格 | 不可跨新建 Undo；⚙️ 网格兼容 |
| **`Save`** / 保存工程 / `SaveProject` | `Standard > 文件与工程 > Ribbon: File` | 无需选物；无选项 | Step 1：执行 `Save` → Step 2：若已关联路径直接写入，否则转 `SaveAs` 对话框 → Step 3：状态栏回显保存成功，完成。 | 无视口预览；状态栏提示写入进度 | 取消对话框不改动文件；⚙️ 网格兼容 |
| **`SaveAs`** / 另存为 / — | `Standard > 文件与工程 > Ribbon: File` | 无需选物；`(File=untitled.3dm)` | Step 1：输入 `SaveAs` → Step 2：选择目标路径与文件名（`File=`）→ Step 3：确认覆盖/创建文件，完成。 | 无视口预览 | `Esc` 或取消关闭对话框；⚙️ 网格兼容 |
| **`Import`** / 导入文件 / `Imp` | `Standard > 文件与工程 > Ribbon: Standard > File & Options` | 无需选物；无必需选项 | Step 1：点击导入或输入 `Import` → Step 2：在文件选择器选中 `.3dm/.step/.obj/.stl/.dxf` 等 → Step 3：解析合并到当前场景并自动缩放/定位，完成。 | 导入后视口刷新显示新对象与图层 | 支持 `Undo` 回退导入结果；🟡 接线中（`.3dm` 原生导入 + 多格式并存） |
| **`ImportCAD`** / 导入 CAD 图纸 / `ImportDXF, CADImport, DXFImport, 导入CAD` | `Standard > 文件与工程 > Ribbon: Standard > File & Options` | 无需选物；支持图层/单位校准 | Step 1：运行 `ImportCAD` → Step 2：选择 `.dxf` / CAD 文件 → Step 3：校准比例单位（mm/m）与参考原点 → Step 4：载入曲线、文字与图层，完成。 | 视口叠加 CAD 线稿与捕捉索引 | `Esc` 取消对话框；支持 `Undo`；🟡 接线中 |
| **`ExportSTEP`** / 导出 STEP / `Export` | `Standard > 文件与工程 > Ribbon: Standard > File & Options` | 先选一个精确体/片体；`exactV2`: `(Schema=AP242\|AP214)` | Step 1：选中一个精确实体或曲面 → Step 2：运行 `ExportSTEP`（可选 `Schema=AP214`）→ Step 3：指定输出路径写出 AP242/AP214 文件，完成。 | 无几何变更预览；命令行校验拓扑合法性 | 未选或非精确体时拒绝导出；✅ Rust v2 精确 |
| **`Export3DM`** / 导出 Rhino 3DM / `Export3dm` | `Standard > 文件与工程 > Ribbon: File` | 无需选物（整档导出）；`exactV2`: `(Version=7\|8)` | Step 1：运行 `Export3DM`（可选 `Version=7` 或 `8`）→ Step 2：选择保存路径 → Step 3：连同图层、材质与图块元数据写入 `.3dm`，完成。 | 控制台报告导出对象与元数据计数 | `Esc` 取消保存框；✅ Rust v2 精确（另有 `ExportNative3DM` 专用于原生 `.3dm` 文档） |
| **`ExportSKP`** / 导出 SketchUp / `ExportSketchUp, SKPExport, 导出SKP` | `Standard > 文件与工程 > Ribbon: File` | 可选预选；`(Format=vff, SelectedOnly=false, TessellateExact=false)` | Step 1：按需选中局部模型 → Step 2：输入 `ExportSKP` 并设定 `SelectedOnly=true` 或 `TessellateExact=true` → Step 3：选择目标 `.skp` 路径写出，完成。 | 控制台统计导出面数与图元 | 取消不写盘；🟡 接线中 |
| **`ExportDXF`** / 导出 DXF / `ExportDxf` | `Standard > 文件与工程 > Ribbon: File` | 可选预选曲线/模型；无强制选项 | Step 1：运行 `ExportDXF` → Step 2：选择导出路径 → Step 3：输出 2D/3D 图层线稿至 `.dxf`，完成。 | 无几何修改 | 取消不写盘；⚙️ 网格兼容（精确 2D 剖投影请用 `Make2DDXF`） |
| **`ExportOBJ`** / 导出 OBJ / — | `Standard > 文件与工程 > Ribbon: Mesh > Export` | 可选预选网格/实体 | Step 1：运行 `ExportOBJ` → Step 2：选定保存路径 → Step 3：写出三角/四边网格顶点、法线与材质引用，完成。 | 无视口变化 | 取消不写盘；⚙️ 网格兼容 |
| **`ExportSTL`** / 导出 STL / — | `Standard > 文件与工程 > Ribbon: Mesh > Export` | 选中待打印闭合体/网格 | Step 1：建议先 `Check` 确认水密 → Step 2：运行 `ExportSTL` → Step 3：指定文件名导出二进制/ASCII STL，完成。 | 无视口变化 | 取消不写盘；⚙️ 网格兼容 |
| **`ExportIGES`** / 导出 IGES / `ExportIges` | `Standard > 文件与工程 > Ribbon: File` | 可选预选曲面/实体 | Step 1：运行 `ExportIGES` → Step 2：指定输出路径 → Step 3：写出 `.igs` 交换文件，完成。 | 无视口变化 | 取消不写盘；🟡 接线中 |
| **`ExportPLY`** / 导出 PLY / `ExportPly` | `Standard > 文件与工程 > Ribbon: Mesh > Export` | 选中网格/点云 | Step 1：运行 `ExportPLY` → Step 2：指定路径 → Step 3：写出点云或三角网格 `.ply`，完成。 | 无视口变化 | 取消不写盘；⚙️ 网格兼容 |

#### 1.2 选择与过滤

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SelAll`** / 全选 / `Sel` | `Standard > 选择与过滤 > Select > SelAll` | 无需选物 | Step 1：点击 `Select` 主图标或按 `Ctrl+A` / 输入 `SelAll` → Step 2：选中当前所有可见且未锁定对象，完成。 | 所有命中对象高亮并显示 Gumball | `Esc` / `SelNone` 清空；⚙️ 网格兼容 |
| **`SelNone`** / 取消全选 / — | `Standard > 选择与过滤 > Select > SelNone` | 无需选物 | Step 1：执行 `SelNone` 或在空白处单击 / 按 `Esc` → Step 2：清空选择集并隐藏 Gumball，完成。 | 高亮立即清除 | 即时生效；⚙️ 网格兼容 |
| **`SelLast`** / 选上次生成 / `ss` | `Standard > 选择与过滤 > Select > SelLast` | 无需选物 | Step 1：执行 `SelLast`（别名 `ss`）→ Step 2：选中上一条建模/复制命令新建的对象，完成。 | 上次创建对象高亮 | 可接续 `Move` / `Delete`；⚙️ 网格兼容 |
| **`SelPrev`** / 选上次选择 / `SelPrevious` | `Standard > 选择与过滤 > Select > SelPrev` | 无需选物 | Step 1：执行 `SelPrev` → Step 2：恢复前一次非空选择集，完成。 | 原先对象重新高亮 | 适合反复调整同一批构件；⚙️ 网格兼容 |
| **`Invert`** / 反选 / `Inv` | `Standard > 选择与过滤 > Select > Invert` | 建议已有部分选择 | Step 1：执行 `Invert` → Step 2：将可见且未锁定的未选对象变为选中，原选中变为未选，完成。 | 高亮集合即时反转 | 可与 `Hide` 配合快速孤立；⚙️ 网格兼容 |
| **`SelWindow`** / 窗选 / `W` | `Standard > 选择与过滤 > Select > SelWindow` | 无需选物 | Step 1：运行 `SelWindow` → Step 2：指定第一角点 → Step 3：拖拽至对角点（左→右全包含）→ Step 4：松手确认选择，完成。 | 蓝色/白色实线框预览包围范围 | `Esc` 取消窗选；⚙️ 网格兼容 |
| **`Lasso`** / 套索选择 / — | `Standard > 选择与过滤 > Select > Lasso` | `(Points=, Size=20)` | Step 1：运行 `Lasso` → Step 2：按住左键沿不规则区域绘出闭合套索轮廓 → Step 3：松手选中区域内对象，完成。 | 屏幕空间自由闭合虚线轮廓 | `Esc` 取消当前套索；⚙️ 网格兼容 |
| **`SelCrv`** / 选全部曲线 / — | `Standard > 选择与过滤 > Select > SelCrv` | 无需选物 | Step 1：执行 `SelCrv` → Step 2：选中所有可见未锁定的直线、多段线、圆、弧、样条曲线，完成。 | 全部曲线高亮 | `SelNone` 取消；⚙️ 网格兼容 |
| **`SelSrf`** / 选全部单一曲面 / — | `Standard > 选择与过滤 > Select > SelSrf` | 无需选物 | Step 1：执行 `SelSrf` → Step 2：过滤选中所有单张曲面，完成。 | 单一曲面高亮 | `SelNone` 取消；⚙️ 网格兼容 |
| **`SelPolysrf`** / 选多重曲面/实体 / `SelPsrf, 选取多重曲面` | `Standard > 选择与过滤 > Select > SelPolysrf` | 无需选物 | Step 1：执行 `SelPolysrf`（或 `SelPsrf`）→ Step 2：选中所有多重曲面与闭合实体，完成。 | 实体/多重曲面高亮 | `SelNone` 取消；⚙️ 网格兼容 |
| **`SelMesh`** / 选全部网格 / — | `Standard > 选择与过滤 > Select > SelMesh` | 无需选物 | Step 1：执行 `SelMesh` → Step 2：过滤选中所有 `TriMesh` 网格对象，完成。 | 网格线框/面片高亮 | `SelNone` 取消；⚙️ 网格兼容 |
| **`SelSubD`** / 选全部细分 / `SelectSubD, SelSubDs` | `Standard > 选择与过滤 > Select > SelSubD` | 无需选物 | Step 1：执行 `SelSubD` → Step 2：选中场景中所有 SubD 细分对象，完成。 | SubD 对象高亮 | `SelNone` 取消；⚙️ 网格兼容 |
| **`SelLayer`** / 按图层选择 / `选择图层` | `Standard > 选择与过滤 > Select > SelLayer` | `(Layer=Default)` | Step 1：输入 `SelLayer Layer=图层名` 或在弹窗勾选目标图层 → Step 2：确认选中该层全部可见未锁对象，完成。 | 目标图层全部对象高亮 | 取消不改选集；⚙️ 网格兼容 |
| **`SelDup`** / 选重复对象 / `SelDuplicate` | `Standard > 选择与过滤 > Select > SelDup` | 无需选物 | Step 1：运行 `SelDup` → Step 2：系统比对几何坐标与类型，选中冗余副本（保留一份）→ Step 3：可直接按 `Delete` 清理，完成。 | 重复对象高亮并报告数量 | 不自动删除，需确认；⚙️ 网格兼容 |

#### 1.3 可见性与锁定

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Hide`** / 隐藏对象 / `H` | `Standard > 可见性与锁定 > Visibility > Hide` | 先选或后选 | Step 1：选中目标构件 → Step 2：点击 `Hide`（别名 `H`）→ Step 3：对象从所有视口隐藏，完成。 | 对象立即消失 | 可 `Show` 恢复或 `Undo` 撤销；⚙️ 网格兼容 |
| **`Show`** / 显示全部隐藏 / — | `Standard > 可见性与锁定 > Visibility > Show` | 无需选物 | Step 1：点击 `Visibility > Show` 或输入 `Show` → Step 2：恢复所有被 `Hide` 的对象（不含关闭图层），完成。 | 隐藏对象重新出现并处于高亮待确认态 | 可 `Undo`；⚙️ 网格兼容 |
| **`Isolate`** / 孤立显示 / `Iso` | `Standard > 可见性与锁定 > Visibility > Isolate` | 先选待专注构件 | Step 1：选中目标构件 → Step 2：运行 `Isolate`（`Iso`）→ Step 3：自动隐藏其余全部对象，完成。 | 视口仅保留选中对象 | 运行 `Unisolate` 或 `Show` 恢复；⚙️ 网格兼容 |
| **`Lock`** / 锁定对象 / — | `Standard > 可见性与锁定 > Visibility > Lock` | 先选或后选 | Step 1：选中底图或基准体 → Step 2：执行 `Lock` → Step 3：对象仍可见且可捕捉（视设置），但无法编辑/移动/删除，完成。 | 对象变为锁定暗灰显示 | 运行 `Unlock` 解除锁定；⚙️ 网格兼容 |
| **`Unlock`** / 解锁全部 / — | `Standard > 可见性与锁定 > Visibility > Unlock` | 无需选物 | Step 1：执行 `Unlock` → Step 2：解除所有已锁定对象的保护状态（局部解锁请用 `UnlockSelected`），完成。 | 恢复正常着色显示 | 可 `Undo`；⚙️ 网格兼容 |

#### 1.4 基础编辑与撤销

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Undo`** / 撤销 / `U` | `Standard > 基础编辑与撤销 > Ribbon: Standard > Edit` | 无需选物；快捷键 `Ctrl+Z` | Step 1：按 `Ctrl+Z` 或输入 `Undo` → Step 2：回退最近一次场景提交操作（含几何与变换），完成。 | 视图回滚至上一步状态 | 对应 `Redo` 恢复；⚙️ 网格兼容 |
| **`Redo`** / 重做 / — | `Standard > 基础编辑与撤销 > Ribbon: Standard > Edit` | 无需选物；快捷键 `Ctrl+Y` | Step 1：按 `Ctrl+Y` 或输入 `Redo` → Step 2：重新应用刚被撤销的操作，完成。 | 视图恢复到撤销前状态 | 有新编辑写入后清空重做栈；⚙️ 网格兼容 |
| **`Delete`** / 删除 / `Del` | `Standard > 基础编辑与撤销 > Edit/Join > Delete` | 先选对象 | Step 1：选中对象或子对象 → Step 2：按 `Delete` 键或输入 `Del` → Step 3：从文档移除对象，完成。 | 对象立即消失 | `Ctrl+Z` 可完整撤销；🟡 接线中（精确体删除与历史栈联动） |
| **`Cut`** / 剪切 / — | `Standard > 基础编辑与撤销 > Ribbon: Edit` | 先选对象 | Step 1：选中对象 → Step 2：运行 `Cut`（或 `Ctrl+X`）→ Step 3：复制至剪贴板并从当前文档移除，完成。 | 对象消失 | `Ctrl+Z` 恢复原位；⚙️ 网格兼容 |
| **`CopyToClipBoard`** / 复制到剪贴板 / — | `Standard > 基础编辑与撤销 > Ribbon: Edit` | 先选对象（注：源码驼峰为 `CopyToClipBoard`） | Step 1：选中对象 → Step 2：执行 `CopyToClipBoard`（或 `Ctrl+C`）→ Step 3：对象保留在原位并写入剪贴板，完成。 | 无视口变动 | 后续配合 `Paste`；⚙️ 网格兼容 |
| **`Paste`** / 粘贴 / — | `Standard > 基础编辑与撤销 > Ribbon: Edit` | `(Offset=10,0,0)` | Step 1：执行 `Paste`（或 `Ctrl+V`）→ Step 2：可选指定偏移量 `Offset=` → Step 3：生成剪贴板对象副本并自动选中，完成。 | 粘贴后副本高亮以便继续移动 | `Ctrl+Z` 撤销粘贴；⚙️ 网格兼容 |

#### 1.5 组织与图块

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Group`** / 编组 / `G, gg` | `Standard > 组织与图块 > Edit/Join > Group` | 先选 ≥ 2 个对象；`(Name=)` | Step 1：选中多个相关构件（如门窗框+玻璃）→ Step 2：输入 `Group`（别名 `G`）或填 `Name=` → Step 3：创建组关系，单击其一即全选，完成。 | 控制台报告编组对象数 | 可 `Ungroup` 或 `Undo`；⚙️ 网格兼容 |
| **`Ungroup`** / 解组 / `UG` | `Standard > 组织与图块 > Edit/Join > Ungroup` | 选中已编组对象 | Step 1：选中组内任意构件 → Step 2：输入 `Ungroup`（`UG`）→ Step 3：解除组绑定，恢复独立选择，完成。 | 控制台报告已解除编组 | 可 `Undo`；⚙️ 网格兼容 |
| **`SelGroup`** / 选择指定组 / — | `Standard > 组织与过滤 > Select > SelGroup` | `(Name=)` | Step 1：输入 `SelGroup Name=组名` 或直接点选组成员 → Step 2：选中整个同名组，完成。 | 整组构件高亮 | `SelNone` 取消；⚙️ 网格兼容 |
| **`Block`** / 定义图块 / `BlockDefine` | `Standard > 组织与图块 > Edit/Join > Block` | 先选构成构件；`(Name=, BasePoint=0,0,0)` | Step 1：选中标准单元（如幕墙板块、家具）→ Step 2：运行 `Block` → Step 3：拾取或输入 `BasePoint=` 插入基点 → Step 4：输入图块 `Name=` 确认，完成。 | 选中对象转为单一图块实例 | `Esc` 取消；`ExplodeBlock` 可还原；⚙️ 网格兼容 |
| **`Insert`** / 插入图块 / `InsertBlock` | `Standard > 组织与图块 > Edit/Join > Insert` | `(Name=, Point=0,0,0, Scale=1, Members=Merged, Angle=0)` | Step 1：运行 `Insert` → Step 2：选择已定义图块名 `Name=`，设置 `Scale`/`Angle` → Step 3：视口点击插入点 `Point=` → Step 4：落位实例，完成。 | 随光标显示图块放置锚点预览 | `Esc` 取消；`Undo` 移除新实例；⚙️ 网格兼容 |
| **`SelBlockInstance`** / 选全部图块实例 / `SelBlock` | `Standard > 组织与图块 > Select > SelBlockInstance` | 无需选物 | Step 1：执行 `SelBlockInstance`（别名 `SelBlock`）→ Step 2：选中所有图块引用实例，完成。 | 图块实例全部高亮 | `SelNone` 取消；⚙️ 网格兼容 |

---

### 2. `Curve 曲线`（4 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 2.1 | 基础绘制 | 点、直线、多段线、圆、圆弧、矩形、多边形 | `Point / Line / Circle / Arc / Rectangle / Polygon` | `Point`, `Line`, `Polyline`, `Circle`, `Arc`, `ArcCenter`, `Rectangle`, `Polygon` |
| 2.2 | 自由与参数曲线 | 插值样条、椭圆、螺旋线、等分点、闭合与混接曲线 | `Curve > …` | `InterpCrv`, `Ellipse`, `Helix`, `Divide`, `CloseCrv`, `BlendCrv` |
| 2.3 | 曲线编辑与提取 | 偏移、圆角、斜角、延伸、修剪、分割、投影、拉回、提取边与重建 | `Curve > …` / `Edit/Join > …` | `Offset`, `Fillet`, `Chamfer`, `Extend`, `Trim`, `Split`, `Project`, `Pull`, `DupEdge`, `DupBorder`, `ExtractIsoCurve`, `Rebuild`, `Elmo`, `InflateCrv`, `StretchCrv` |
| 2.4 | 由线生成体 | 曲线挤出与圆管扫掠（同时与 Solid / Surface 互通） | `Ribbon: Curve > Solid From Curve` | `ExtrudeCrv`, `Pipe`（详见第 3、4 类） |

#### 2.1 基础绘制

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Point`** / 单点 / `Pt` | `Curve > 基础绘制 > Point > Point` | 无需选物；`(Center=0,0,0)` | Step 1：运行 `Point`（别名 `Pt`）→ Step 2：在视口点击或输入 `x,y,z` 坐标 → Step 3：生成基准点，完成。 | 十字/圆点随光标对齐 OSnap | `Esc` 取消；`Undo` 移除点；⚙️ 网格兼容 |
| **`Line`** / 直线 / `L` | `Curve > 基础绘制 > Line > Line` | 无需选物；`ordinary`: `(From, To)`；`exactV2`: 必须显式指定 `From=` 与 `To=` | Step 1：输入 `Line`（`L`）→ Step 2：提示 `Start point of line:` 拾取起点（或输坐标）→ Step 3：提示 `End point of line:` 拾取终点或移动方向后输长度（如 `4500mm`），完成。 | 橡皮筋直线 + 虚线辅助 + HUD `L <len> ∠ <deg>°` | 零长终点拒绝提交；`Esc` 取消；✅ Rust v2 精确（`exactV2` 下需显式 `From/To`） |
| **`Polyline`** / 多段线 / `PL` | `Curve > 基础绘制 > Line > Polyline` | 无需选物；支持 `Close` / `Undo`；`exactV2`: `(Points=x,y,z\|..., Closed=true\|false)` | Step 1：启动 `Polyline`（`PL`）→ Step 2：拾取起点 → Step 3：连续拾取折点（支持 `OnFace` 锁面模式）→ Step 4：输入 `close` 闭合，或 ≥ 2 点按 `Enter`/右键结束。 | 实时折线预览 + 末段 HUD `L / ∠` | 输入 `u` 回退一点；`Esc` 取消整线；✅ Rust v2 精确 |
| **`Circle`** / 圆 / `Ci, Cir` | `Curve > 基础绘制 > Circle > Circle` | 无需选物；`(Radius=5, Center=0,0,0)` | Step 1：启动 `Circle`（`Ci`）→ Step 2：拾取圆心 `Center of circle:` → Step 3：拾取圆周点或直接输入半径数值（如 `5`），完成。 | 实时圆环 + 径向虚线 + HUD `R <val>` | 空回车在普通模式提交 R=5 默认圆；`Esc` 取消；✅ Rust v2 精确 |
| **`Arc`** / 三点/中心圆弧 / — | `Curve > 基础绘制 > Arc > Arc` | 无需选物；`Center=No`（默认三点弧）/ `Center=Yes`；`exactV2`: `(Radius=, Start=, End=, Center=)` | Step 1：启动 `Arc` → Step 2：默认三点模式依次拾取 `Start` → `End` → `Point on arc`；若切换 `Center=Yes` 则拾取 `Center` → `Start` → `End` → Step 3：提交圆弧。 | 实时圆弧曲率预览 + HUD `R <val>` | `Esc` 取消；`Undo` 移除弧线；✅ Rust v2 精确（`exactV2` 解析弧） |
| **`ArcCenter`** / 中心圆弧（指定方向） / `CenterArc` | `Curve > 基础绘制 > Arc > ArcCenter` | 无需选物；`(Direction=CCW\|CW)` | Step 1：在目标 CPlane 上运行 `ArcCenter` → Step 2：依次拾取 `Center of arc:` → `Arc start point:` → `Arc end direction:`（期间可输入 `CW` / `CCW` 翻转方向）→ Step 3：生成精确平面圆弧。 | 实时圆弧 + HUD `R <r> · <deg>° CCW/CW` | 强制校验三点共面；`Esc` 取消；🟡 接线中 |
| **`Rectangle`** / 矩形 / `Rec, Rect` | `Curve > 基础绘制 > Rectangle > Rectangle` | 无需选物；`(Center=No\|Yes, Width=10, Height=10)`；`exactV2`: `(Width=, Height=, Origin=)` | Step 1：运行 `Rectangle`（`Rec`）→ Step 2：拾取首角点（或输入 `c` 改为中心模式）→ Step 3：拾取对角点，或直接输入双数 `W D`（如 `12 8`），完成。 | 实时矩形线框 + 对角虚线 + HUD `W × D` | 空回车（普通模式）创建 10×10 默认矩形；支持当前 CPlane；✅ Rust v2 精确 |
| **`Polygon`** / 正多边形 / `Pol` | `Curve > 基础绘制 > Polygon > Polygon` | 无需选物；`(NumSides/Sides=6, Radius=5, Center=0,0,0)` | Step 1：运行 `Polygon`（`Pol`）→ Step 2：输入边数（3–128，如 `Sides=8`）→ Step 3：拾取中心点 → Step 4：拾取顶点或输入外接半径，完成。 | 实时正多边形预览 + HUD `R <val>` | `Esc` 取消；⚙️ 网格兼容（折线环） |

#### 2.2 自由与参数曲线

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`InterpCrv`** / 插值点曲线 / `Curve, Crv, InterpCurve` | `Curve > 自由与参数曲线 > Curve > InterpCrv` | 无需选物；支持 `Close` / `Undo` | Step 1：运行 `InterpCrv`（`Crv`）→ Step 2：连续拾取通过点（自动 Catmull-Rom/样条平滑插值）→ Step 3：输 `close` 闭合或 ≥ 2 点按 `Enter` 结束。 | 实时光滑曲线 + 末段辅助线 `L / ∠` | `u` 退回上一控制点；`Esc` 取消；🟡 接线中（精确加权样条可用 `NurbsCurve`） |
| **`Ellipse`** / 椭圆 / — | `Curve > 自由与参数曲线 > Circle > Ellipse` | `(RadiusU=8, RadiusV=5, Rotation=0, Center=0,0,0)` | Step 1：运行 `Ellipse` → Step 2：指定中心点 `Center=` → Step 3：输入长/短半轴 `RadiusU=`、`RadiusV=` 及旋转角 `Rotation=`，完成。 | 命令行创建后视口渲染闭合椭圆曲线 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Helix`** / 螺旋线 / — | `Curve > 自由与参数曲线 > Curve > Helix` | `(Radius=5, Height=20, Turns=3, Center=0,0,0)` | Step 1：运行 `Helix` → Step 2：输入 `Center`、`Radius`、`Height` 与圈数 `Turns`（如坡道/旋梯轴线）→ Step 3：生成 3D 螺旋曲线。 | 视口生成连续 3D 螺旋线 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Divide`** / 等分曲线 / `DivideCrv` | `Curve > 自由与参数曲线 > Point > Divide` | 先选目标曲线；`(Count=4, SegmentLength=0)` | Step 1：选中曲线 → Step 2：运行 `Divide` → Step 3：指定等分段数 `Count=`（或按定长 `SegmentLength=`）→ Step 4：在曲线上生成均分参考点。 | 曲线上生成等距标记点 | 不破坏原曲线；`Undo` 可撤销；⚙️ 网格兼容 |
| **`CloseCrv`** / 闭合曲线 / — | `Curve > 自由与参数曲线 > Curve > CloseCrv` | 先选开放曲线 | Step 1：选中开放折线或样条曲线 → Step 2：执行 `CloseCrv` → Step 3：首尾连线并标记为闭合轮廓，完成。 | 缺口自动连合为闭合环 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`BlendCrv`** / 混接曲线 / — | `Curve > 自由与参数曲线 > Curve > BlendCrv` | 先选两条相邻开放曲线；`(Radius=2)` | Step 1：选中两条曲线 → Step 2：运行 `BlendCrv` 并设 `Radius=` → Step 3：在端点间生成平滑过渡曲线段，完成。 | 视口显示过渡衔接曲线 | `Undo` 可撤销；⚙️ 网格兼容 |

#### 2.3 曲线编辑与提取

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Offset`** / 偏移曲线 / `OffsetCrv` | `Curve > 曲线编辑与提取 > Curve > Offset` | 选曲线；`(Distance=)` | Step 1：选中一条曲线 → Step 2：运行 `Offset`（如 `Offset Distance=0.25`）→ Step 3：指定偏移距离（带符号区分内外侧）→ Step 4：生成平行偏移曲线（墙线/幕墙退线）。 | 视口实时生成偏移副本曲线 | 精确平面偏移可用 `Offset2D`；`Undo` 可撤销；🟡 接线中 |
| **`Fillet`** / 曲线圆角 / `FilletCrv` | `Curve > 曲线编辑与提取 > Arc > Fillet` | 逐条拾取两条相交/共面直线；`(Radius=2m, Trim=Yes\|No)` | Step 1：运行 `Fillet` → Step 2：按提示依次点击两条直线（可在期间输 `Radius=1.5m` 或 `Trim=No`）→ Step 3：预览圆弧与裁剪效果 → Step 4：按 `Enter`/单击确认提交。 | 实时预览圆角弧 + 裁剪后两臂 + HUD `R <val>` | 无法求解时 HUD 提示错误；`Esc` 零脏写；🟡 接线中（精确版 `Fillet2D`） |
| **`Chamfer`** / 曲线斜角 / `ChamferCrv` | `Curve > 曲线编辑与提取 > Arc > Chamfer` | 逐条拾取两条相交直线；`(DistanceA=2m, DistanceB=2m, Trim=Yes\|No)` | Step 1：运行 `Chamfer` → Step 2：依次点击两条线 → Step 3：输入 `DistanceA=`、`DistanceB=`（不对称倒角）及 `Trim=` → Step 4：预览确认后提交。 | 实时斜切线段 + HUD `A <dA> / B <dB>` | `Esc` 零脏写；🟡 接线中（精确版 `Chamfer2D`） |
| **`Extend`** / 延伸曲线 / `ExtendCrv, et` | `Curve > 曲线编辑与提取 > Curve > Extend` | 先选待延伸曲线；`(Length=5, AtEnd=true)` | Step 1：选中开放曲线 → Step 2：运行 `Extend`（别名 `et`）并设定 `Length=` 与 `AtEnd=true/false`（终点/起点）→ Step 3：沿切向延伸曲线。 | 视口更新延伸后端点位置 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Trim`** / 修剪 / — | `Curve > 曲线编辑与提取 > Edit/Join > Trim` | 选目标曲线/体；`(Axis=z, Point=0,0,0, Keep=Positive)` | Step 1：选中对象 → Step 2：运行 `Trim` 并指定切割平面 `Axis=`、`Point=` 与保留侧 `Keep=` → Step 3：剔除切割平面另一侧几何，完成。 | 视口仅保留选定半空间几何 | `Undo` 恢复；🟡 接线中（精确参数裁剪用 `Trim2D`） |
| **`Split`** / 分割 / — | `Curve > 曲线编辑与提取 > Edit/Join > Split` | 选目标对象；`exactV2`: 选单一精确体并显式给 `Point=` 与 `Normal=` | Step 1：选中要切开的体/曲线 → Step 2：运行 `Split` → Step 3：指定分割平面 `Point=1000mm,0,0 Normal=1,0,0`（普通模式可用 `Axis=z Point=`）→ Step 4：生成两部分独立对象。 | 双方独立高亮可选 | `Undo` 合并还原；✅ Rust v2 精确（平面分割精确体） |
| **`Join`** / 组合 / `J` | `Curve > 曲线编辑与提取 > Edit/Join > Join` | 选 ≥ 2 条相连曲线或曲面 | Step 1：框选或逐选首尾相接的曲线/曲面 → Step 2：运行 `Join`（别名 `J`）→ Step 3：拓扑缝合为单条闭合多段线或多重曲面。 | 控制台报告合并结果并高亮新整体 | 精确曲线顺序合并用 `JoinCurves`；`Undo` 撤销；🟡 接线中 |
| **`Explode`** / 炸开 / `Expl, ex` | `Curve > 曲线编辑与提取 > Edit/Join > Explode` | 先选多段线/多重曲面/组合体 | Step 1：选中复合对象 → Step 2：输入 `Explode`（`ex`）→ Step 3：分解为独立直线段或单一面片。 | 各子元素独立可选 | `Undo` 重新组合；⚙️ 网格兼容 |
| **`Project`** / 投影曲线 / — | `Curve > 曲线编辑与提取 > Curve > Project` | 选曲线与目标曲面/体；`(View=, Direction=)` | Step 1：选中待投影曲线及目标面 → Step 2：运行 `Project`（可选 `Direction=0,0,-1` 或按当前 `View=`）→ Step 3：在目标面上生成投影线。 | 目标表面新增贴合投影线 | 原曲线保留；`Undo` 撤销；⚙️ 网格兼容 |
| **`Pull`** / 拉回曲线 / — | `Curve > 曲线编辑与提取 > Curve > Pull` | 选曲线与目标曲面/网格 | Step 1：选中空间曲线与目标曲面 → Step 2：运行 `Pull` → Step 3：沿最近法线方向将曲线拉回到曲面表面。 | 目标表面生成贴合曲线 | 原曲线保留；`Undo` 撤销；⚙️ 网格兼容 |
| **`DupEdge`** / 复制边缘 / — | `Curve > 曲线编辑与提取 > Curve > DupEdge` | 选实体/曲面；`(EdgeIndex=0)` | Step 1：选中对象（或子对象边）→ Step 2：运行 `DupEdge` → Step 3：复制该边缘为独立曲线对象，供挤出或放样复用。 | 新增独立高亮边缘线 | 不影响原体；`Undo` 撤销；⚙️ 网格兼容 |
| **`DupBorder`** / 复制边框 / — | `Curve > 曲线编辑与提取 > Curve > DupBorder` | 选曲面/开口网格 | Step 1：选中开放曲面或屋面 → Step 2：运行 `DupBorder` → Step 3：提取所有外露边界与洞口轮廓线。 | 新增闭合/开放边框曲线 | `Undo` 撤销；⚙️ 网格兼容 |
| **`ExtractIsoCurve`** / 提取等参线 / — | `Curve > 曲线编辑与提取 > Curve > ExtractIsoCurve` | 选曲面；`(U=0.5)` | Step 1：选中曲面 → Step 2：运行 `ExtractIsoCurve U=0.5` → Step 3：提取对应 UV 参数位置的剖线（如屋架龙骨线）。 | 新增曲面贴合结构线 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Rebuild`** / 重建曲线 / — | `Curve > 曲线编辑与提取 > Curve > Rebuild` | 先选曲线；`(Count=16)` | Step 1：选中杂乱或节点过多的曲线 → Step 2：运行 `Rebuild Count=16` → Step 3：重采样并均匀化控制点数量，完成。 | 曲线光顺度与控制点分布更新 | `Undo` 可还原原曲线；⚙️ 网格兼容 |
| **`Elmo`** / 智能曲线重建（V9） / `ElmoEdgeLoop` | `Curve > 曲线编辑与提取 > Curve > Elmo` | 选曲线或边环；`(FaceIndex=-1, Delta=0,0,1, Distance=1)` | Step 1：选中目标曲线或网格边环 → Step 2：运行 `Elmo` 并按需指定参数 → Step 3：在保证形状误差最小前提下优化控制点与拓扑走向。 | 视口显示优化后曲线/边环 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`InflateCrv`** / 曲线膨胀（V9） / `InflateCurve` | `Curve > 曲线编辑与提取 > Curve > InflateCrv` | 选闭合平面曲线；`(Distance=1, Center=0,0,0)` | Step 1：选中轮廓曲线 → Step 2：运行 `InflateCrv Distance=1.5` → Step 3：沿径向法线向外鼓胀/收缩曲线形态。 | 曲线轮廓外扩变形 | `Undo` 撤销；⚙️ 网格兼容 |
| **`StretchCrv`** / 曲线拉伸（V9） / `StretchCurve` | `Curve > 曲线编辑与提取 > Curve > StretchCrv` | 选曲线；`(Factor=1.5, Axis=1,0,0, Center=0,0,0)` | Step 1：选中曲线 → Step 2：运行 `StretchCrv Factor=1.5 Axis=1,0,0` → Step 3：沿单轴拉伸曲线尺度。 | 曲线长度按倍率更新 | `Undo` 撤销；⚙️ 网格兼容 |

#### 2.4 由线生成体

> `Curve > Solid From Curve` 提供从 2D/3D 轮廓快速生成三维表皮与管体的直达入口。为避免重复维护，完整操作步骤统一归档于第 3 类 **`Surface 曲面 > 3.2 放样扫掠与成型`**，速查如下：

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（速查） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`ExtrudeCrv`** / 曲线挤出 / `Ext, Extrude` | `Curve > 由线生成体 > Ribbon: Curve > Solid From Curve` | 先选源曲线；`(Height=10, Direction=0,0,1, Both=false)` | Step 1：选源曲线 → Step 2：运行 `ExtrudeCrv` → Step 3：拖拽或输入带单位高度 → Step 4：确认（详见 3.2）。 | 拉伸 Ghost 壳体 + HUD `H <val>` | `Esc` 取消；🟡 接线中 |
| **`Pipe`** / 圆管扫掠 / `PipeCrv` | `Curve > 由线生成体 > Ribbon: Curve > Solid From Curve` | 先选中心轴线；`(Radius=1)` | Step 1：选轴线 → Step 2：运行 `Pipe Radius=0.15` → Step 3：生成圆管（详见 3.2）。 | 视口显示等径圆管 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Revolve`** / 旋转成面 / `Rev` | `Curve > 由线生成体 > Ribbon: Curve > Solid From Curve` | 先选母线；`(Origin=, Axis=, Angle=)` | Step 1：选母线 → Step 2：运行 `Revolve` 并给旋转轴与角度 → Step 3：生成旋转面/体（详见 3.2）。 | 视口生成旋转壳体/穹顶 | `Undo` 撤销；✅ Rust v2 精确 |
| **`Loft`** / 放样 / — | `Curve > 由线生成体 > Ribbon: Curve > Solid From Curve` | 按序选 ≥ 2 条截面线 | Step 1：按序选截面线 → Step 2：运行 `Loft` → Step 3：蒙皮生成曲面（详见 3.2）。 | 视口显示放样曲面 | `Undo` 撤销；🟡 接线中 |

---

### 3. `Surface 曲面`（3 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 3.1 | 基础成面 | 平面、点成面、边成面、闭合轮廓成面 | `Surface > …` | `Plane`, `SrfPt`, `EdgeSrf`, `PlanarSrf` |
| 3.2 | 放样扫掠与成型 | 挤出、放样、单轨/双轨扫掠、旋转面、网面、嵌面、圆管 | `Surface > …` / `Ribbon: Surface > Build` | `ExtrudeCrv`, `ExtrudeSrf`, `Loft`, `Sweep1`, `Sweep2`, `Revolve`, `NetworkSrf`, `Patch`, `Pipe` |
| 3.3 | 曲面编辑与衔接 | 偏移曲面、面圆角、混接面、衔接面、合并面、展开面 | `Surface > …` / `Ribbon: Surface > Edit Surface` | `OffsetSrf`, `FilletSrf`, `BlendSrf`, `MatchSrf`, `MergeSrf`, `UnrollSrf` |

#### 3.1 基础成面

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Plane`** / 矩形平面 / `sr` | `Surface > 基础成面 > Surface > Plane` | 无需选物；`(Center=No\|Yes, Width=10, Height=10)` | Step 1：启动 `Plane`（`sr`）→ Step 2：拾取第一角点（或输入 `c` 切换中心模式）→ Step 3：拾取对角点或输入 `W D` 双数 → Step 4：生成平面面片。 | 半透明青色 Ghost 平面 + HUD `W × D` | 空回车创建 10×10 平面；`Esc` 取消；⚙️ 网格兼容 |
| **`SrfPt`** / 3/4 点成面 / — | `Surface > 基础成面 > Surface > SrfPt` | `(Points=..., Rows=0, Center=0,0,0)` | Step 1：运行 `SrfPt` → Step 2：依次给出 3 或 4 个角点坐标（分号分隔）→ Step 3：生成双线性空间曲面（如折面幕墙单板块）。 | 视口生成张拉四边面片 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`EdgeSrf`** / 边界线成面 / — | `Surface > 基础成面 > Surface > EdgeSrf` | 先选 2–4 条首尾相连的边界曲线 | Step 1：选中 2–4 条边界线 → Step 2：运行 `EdgeSrf` → Step 3：在边界内插值拟合单一曲面。 | 视口生成贴合边界的曲面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`PlanarSrf`** / 闭合轮廓成面 / `srf` | `Surface > 基础成面 > Surface > PlanarSrf` | 先选一条或多条共面闭合曲线；`(Width=20, Height=12, Center=0,0,0)` | Step 1：选中共面闭合曲线（支持带内洞口轮廓）→ Step 2：运行 `PlanarSrf`（`srf`）→ Step 3：生成带孔/无孔平面曲面。 | 闭合环内部填充着色面片 | 若无选曲线则可按参数建矩形面；`Undo` 撤销；⚙️ 网格兼容 |

#### 3.2 放样扫掠与成型

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`ExtrudeCrv`** / 曲线挤出 / `Ext, Extrude` | `Surface > 放样扫掠与成型 > Surface > ExtrudeCrv` | 先选源曲线；`(Height=10, Direction=0,0,1, Both=false)` | Step 1：选中一条闭合或开放曲线 → Step 2：运行 `ExtrudeCrv`（`Ext`）→ Step 3：上下拖拽指定高度，或直接输入带单位高度（如 `3600mm` / `Height=4.2m`）→ Step 4：确认生成壁面/体量。 | 实时拉伸 Ghost 壳体 + 竖向导引线 + HUD `H <val>` | 零高度拒绝提交；`Esc` 取消；🟡 接线中 |
| **`ExtrudeSrf`** / 曲面挤出 / — | `Surface > 放样扫掠与成型 > Solid > ExtrudeSrf` | 先选曲面/面片 | Step 1：选中一个曲面或子面 → Step 2：运行 `ExtrudeSrf` → Step 3：沿面法线或指定高度挤出厚度并自动封底盖成实体，完成。 | 视口更新为加厚后体块 | `Undo` 可撤销；🟡 接线中 |
| **`Loft`** / 放样 / — | `Surface > 放样扫掠与成型 > Surface > Loft` | 按空间顺序选中 ≥ 2 条截面曲线 | Step 1：按自下而上（或沿路径）顺序选中多条截面曲线 → Step 2：运行 `Loft` → Step 3：自动在截面间平滑蒙皮生成放样曲面/塔楼表皮。 | 视口显示完整放样表面 | `Undo` 可撤销；🟡 接线中 |
| **`Sweep1`** / 单轨扫掠 / — | `Surface > 放样扫掠与成型 > Surface > Sweep1` | 先选 1 条轨道线，再选 ≥ 1 条截面线 | Step 1：先选中轨道曲线 → Step 2：加选断面曲线 → Step 3：运行 `Sweep1` → Step 4：沿轨道扫掠生成檐口、扶手或异形梁。 | 视口生成连续扫掠曲面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Sweep2`** / 双轨扫掠 / — | `Surface > 放样扫掠与成型 > Surface > Sweep2` | 先选 2 条轨道线，再选 ≥ 1 条截面线 | Step 1：依次选中两条边界轨道线 → Step 2：加选 1 条以上横截面线 → Step 3：运行 `Sweep2` → Step 4：在双轨间缩放放样生成大跨度屋盖或曲面坡道。 | 视口生成双轨约束曲面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Revolve`** / 旋转成面 / `Rev` | `Surface > 放样扫掠与成型 > Surface > Revolve` | 选母线轮廓；`(Angle=360, Axis=0,0,1, Center=0,0,0, Output=Surface)`；`exactV2`: `(Origin=, Axis=, Angle=)` | Step 1：选中轮廓线 → Step 2：运行 `Revolve`（`Rev`）→ Step 3：指定旋转轴起点/方向与角度（如 `360` 全周或 `180` 半穹顶）→ Step 4：生成旋转面或实体。 | 视口生成旋转壳体/穹顶 | `Esc` 取消；`Undo` 撤销；✅ Rust v2 精确（`exactV2` 解析旋转体/面） |
| **`NetworkSrf`** / 网线成面 / — | `Surface > 放样扫掠与成型 > Surface > NetworkSrf` | 选中交叉的 U 向与 V 向两组曲线 | Step 1：选中两个方向相互交叉的曲线网格 → Step 2：运行 `NetworkSrf` → Step 3：生成双向光顺曲面。 | 视口显示拟合网面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Patch`** / 嵌面 / — | `Surface > 放样扫掠与成型 > Surface > Patch` | 选闭合/空间边界线或点集；`(Height=2)` | Step 1：选中地形等高线、点集或开口边界 → Step 2：运行 `Patch Height=2` → Step 3：最小能量插值生成平滑补面/地形表面。 | 视口生成连续光滑曲面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Pipe`** / 圆管扫掠 / `PipeCrv` | `Surface > 放样扫掠与成型 > Solid > Pipe` | 先选中心轴曲线；`(Radius=1)` | Step 1：选中中心线（如网架杆件、栏杆扶手）→ Step 2：运行 `Pipe Radius=0.15` → Step 3：沿整条曲线生成等径圆管。 | 视口显示闭合/开口圆管 | `Undo` 可撤销；⚙️ 网格兼容 |

#### 3.3 曲面编辑与衔接

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`OffsetSrf`** / 偏移曲面 / — | `Surface > 曲面编辑与衔接 > Surface > OffsetSrf` | 先选曲面；`(Distance=1)` | Step 1：选中曲面（如幕墙表皮）→ Step 2：运行 `OffsetSrf Distance=0.3` → Step 3：沿法线生成偏移面或加厚壳体（正负控制内外方向）。 | 视口显示偏移后表皮/厚壳 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`FilletSrf`** / 曲面圆角 / — | `Surface > 曲面编辑与衔接 > Surface > FilletSrf` | 选中两张相交/邻近曲面；`(Radius=1, Iterations=2)` | Step 1：选中两张曲面 → Step 2：运行 `FilletSrf Radius=1` → Step 3：计算并生成曲面间等半径圆角过渡面。 | 视口显示过渡圆角面片 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`BlendSrf`** / 混接曲面 / — | `Surface > 曲面编辑与衔接 > Surface > BlendSrf` | 选中两张开口曲面的相邻边缘 | Step 1：选中两条待衔接曲面边 → Step 2：运行 `BlendSrf` → Step 3：自动生成 G1/G2 平滑过渡桥接曲面。 | 视口显示连续混接曲面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`MatchSrf`** / 衔接曲面 / — | `Surface > 曲面编辑与衔接 > Surface > MatchSrf` | 选待调整曲面与目标参考曲面；`(Strength=1)` | Step 1：依次选定修改曲面与目标曲面 → Step 2：运行 `MatchSrf Strength=1` → Step 3：调整边缘控制点贴合目标曲面连续性。 | 边缘形状即时收拢贴合 | 可接 `Zebra` 复核；`Undo` 撤销；⚙️ 网格兼容 |
| **`MergeSrf`** / 合并曲面 / — | `Surface > 曲面编辑与衔接 > Surface > MergeSrf` | 选中两张共边光滑衔接曲面 | Step 1：选中两张相邻未修剪曲面 → Step 2：运行 `MergeSrf` → Step 3：融合成单张连续曲面，消除接缝。 | 合并后内部接缝消失 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`UnrollSrf`** / 展开可展曲面 / — | `Surface > 曲面编辑与衔接 > Surface > UnrollSrf` | 选中单曲率曲面/多重曲面 | Step 1：选中纸折面、柱面或锥面表皮 → Step 2：运行 `UnrollSrf` → Step 3：在 XY 平面平铺输出 1:1 施工下料展开图。 | 平面新增展开轮廓与面片 | 适合激光切割与幕墙加工；`Undo` 撤销；⚙️ 网格兼容 |

---

### 4. `Solid 实体`（4 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 4.1 | 实体图元 | 长方体、圆柱、球体、圆锥、圆环、棱锥、空心管、厚板 | `Solid > …` / `Ribbon: Solid > Primitives` | `Box`, `Cylinder`, `Sphere`, `Cone`, `Torus`, `Pyramid`, `Tube`, `Slab` |
| 4.2 | 推拉与开洞 | 子面推拉、面内缩、线切割、开洞、弧墙局部开窗 | `Solid > …` / `Ribbon: Solid > Sub-Object` | `PushPull`, `Inset`, `WireCut`, `MakeHole`, `CutOpening` |
| 4.3 | 布尔运算 | 实体并集、差集、交集、布尔分割及平面曲线布尔 | `Boolean > …` | `BooleanUnion`, `BooleanDifference`, `BooleanIntersection`, `BooleanSplit`, `CurveBoolean` |
| 4.4 | 边圆角抽壳与合并 | 边圆角、边斜角、边混接、抽壳、面/体偏移、封盖、建实体、合并共面 | `Solid > …` / `Ribbon: Solid > Sub-Object` | `FilletEdge`, `ChamferEdge`, `BlendEdge`, `Shell`, `OffsetFace`, `OffsetSolid`, `Cap`, `CreateSolid`, `MergeAllCoplanarFaces` |

#### 4.1 实体图元

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Box`** / 长方体 / — | `Solid > 实体图元 > Solid > Box` | 无需选物；`(Width=10, Depth=10, Height=10, Center=0,0,0)`；`exactV2`: 须完整三尺寸 | Step 1：启动 `Box` → Step 2：拾取底面首角点（或输入 `c` 切中心模式）→ Step 3：拾取对角点或输 `W D`（如 `12 8`）→ Step 4：上下拖拽或输入高度 `Height`（如 `3.6`），完成。 | 底面矩形线框 + 青色半透明 Ghost 方体 + HUD `W × D × H` | 普通模式空回车建 10×10×10；`exactV2` 禁止空回车默认体；✅ Rust v2 精确 |
| **`Cylinder`** / 圆柱体 / `Cyl` | `Solid > 实体图元 > Solid > Cylinder` | 无需选物；`(Radius=5, Height=10, Center=0,0,0, Axis=0,0,1)` | Step 1：启动 `Cylinder`（`Cyl`）→ Step 2：拾取底面圆心 → Step 3：拾取半径点或输入半径 `R` → Step 4：拖拽或输入高度 `H`，完成。 | 底面圆预览 + 青色 Ghost 圆柱 + HUD `R × H` | `Esc` 取消；`exactV2` 拒绝空回车；✅ Rust v2 精确 |
| **`Sphere`** / 球体 / `Sph` | `Solid > 实体图元 > Solid > Sphere` | 无需选物；`(Radius=5, Center=0,0,0)` | Step 1：启动 `Sphere`（`Sph`）→ Step 2：拾取球心 → Step 3：拾取球面点或输入半径数值，完成。 | 青色 Ghost 球体 + 径向虚线 + HUD `R <val>` | `Esc` 取消；`Undo` 撤销；✅ Rust v2 精确 |
| **`Cone`** / 圆锥体 / — | `Solid > 实体图元 > Solid > Cone` | 无需选物；`(Radius=5, Height=10, Center=0,0,0, Axis=0,0,1)` | Step 1：启动 `Cone` → Step 2：拾取底面圆心 → Step 3：指定底面半径 → Step 4：向上或向下指定锥顶高度（`exactV2` 支持负高反向指顶），完成。 | 底面圆 + Ghost 圆锥 + HUD `R × H` | `Esc` 取消；✅ Rust v2 精确 |
| **`Torus`** / 圆环体 / `Tor` | `Solid > 实体图元 > Solid > Torus` | 无需选物；`(MajorRadius=10, MinorRadius=3, Center=0,0,0)` | Step 1：启动 `Torus`（`Tor`）→ Step 2：拾取环心 → Step 3：拾取主半径点或输入主半径（可用 `MinorRadius=` 调整管粗），完成。 | 青色 Ghost 圆环 + HUD `R <major> × r <minor>` | 普通模式空回车建 R=10/r=3；`Esc` 取消；⚙️ 网格兼容 |
| **`Pyramid`** / 正棱锥 / — | `Solid > 实体图元 > Solid > Pyramid` | 无需选物；`(Sides=4, Radius=8, Height=10, Center=0,0,0)` | Step 1：运行 `Pyramid` → Step 2：设定底边数 `Sides=`、外接半径 `Radius=`、高度 `Height=` 与中心 → Step 3：生成棱锥实体。 | 视口直接生成实体棱锥 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Tube`** / 空心圆管 / — | `Solid > 实体图元 > Solid > Tube` | 无需选物；`(Radius=3, InnerRadius=2, Height=12, Center=0,0,0)` | Step 1：运行 `Tube` → Step 2：设定外半径 `Radius=`、内半径 `InnerRadius=` 与高度 `Height=` → Step 3：生成闭合空心圆筒体（桥墩/套管）。 | 视口生成空心管体 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Slab`** / 建筑厚板 / — | `Solid > 实体图元 > Solid > Slab` | 无需选物；`(Width=24, Depth=16, Thickness=0.8, Elevation=0)` | Step 1：运行 `Slab` → Step 2：指定板宽 `Width=`、板深 `Depth=`、板厚 `Thickness=` 与标高 `Elevation=` → Step 3：生成建筑楼板/地台实体。 | 视口生成对应标高厚板 | `Undo` 可撤销；⚙️ 网格兼容 |

#### 4.2 推拉与开洞

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`PushPull`** / 推拉面 / `PP, qq` | `Solid > 推拉与开洞 > Solid > PushPull` | 先 `Ctrl+Shift` 选单个面；`(Distance=3.0, Mode=Extrude)` | Step 1：`Ctrl+Shift` 单击目标面 → Step 2：输入 `PushPull`（或 `PP`/`qq`）→ Step 3：拖拽或输入带符号距离（如 `-250mm` 内推、`250mm` 外拉）→ Step 4：确认更新体块。 | 精确/网格面实时偏移预览 | `Esc` 取消；`Undo` 还原；✅ Rust v2 精确（`exactV2` 单精确面有符号推拉） |
| **`Inset`** / 面内缩 / `InsetFace` | `Solid > 推拉与开洞 > Solid > Inset` | 先 `Ctrl+Shift` 选目标面；`(Ratio=0.2)` | Step 1：选中目标立面或顶面 → Step 2：运行 `Inset Ratio=0.2` → Step 3：在原面内侧按比例生成嵌套内环面（常用于开窗框架）。 | 面内生成缩放边框并分割内/外环面 | 可接续 `PushPull` 做窗洞退进；`Undo` 撤销；⚙️ 网格兼容 |
| **`WireCut`** / 线切割实体 / — | `Solid > 推拉与开洞 > Solid > WireCut` | 先选切割曲线与目标实体 | Step 1：选中闭合或开放剖切曲线与目标体 → Step 2：运行 `WireCut` → Step 3：沿曲线法向贯穿切除实体（如异形洞口/坡屋面切除）。 | 切除区域更新 | `Undo` 恢复；⚙️ 网格兼容 |
| **`MakeHole`** / 矩形穿墙开洞 / — | `Solid > 推拉与开洞 > Solid > MakeHole` | 预选 1 面垂直墙体 + 面内闭合矩形 | Step 1：保证墙体与矩形曲线所在层均可见未锁 → Step 2：同时选中二者并运行 `MakeHole` → Step 3：查看穿墙洞口预览 → Step 4：点击 **Confirm** 才真正修改模型。 | 洞口穿透预览（未确认前原墙不变） | `Esc`/取消不改模型；🟡 接线中（目前仅矩形贯通洞；圆洞/盲洞未开放） |
| **`CutOpening`** / 弧墙精确开洞 / — | `Solid > 推拉与开洞 > Ribbon: Solid` | `exactV2` 专用；须按序 `Ctrl+Shift` 选**外表面**、**内表面**；`(Angle=min,max, Sweep=min,max)` | Step 1：`Ctrl+Shift` 先选弧墙外侧面，再选内侧面 → Step 2：运行 `CutOpening Angle=0.2,0.8 Sweep=0.1,0.7`（弧度与归一化扫掠区间）→ Step 3：确认精确贯穿开洞。 | 生成精确拓扑洞口边界 | 选错顺序将拒绝；✅ Rust v2 精确 |

#### 4.3 布尔运算

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`BooleanUnion`** / 布尔并集 / `BU, Union` | `Solid > 布尔运算 > Boolean > BooleanUnion` | 选 ≥ 2 个相交闭合实体 | Step 1：单击第一体，`Shift+click` 选中第二体（或多体）→ Step 2：运行 `BooleanUnion`（`BU`）→ Step 3：合并为一个连续水密实体并清除内部重叠面。 | 合并结果替换原多体并高亮 | 失败时保留原体；`Undo` 还原；✅ Rust v2 精确 |
| **`BooleanDifference`** / 布尔差集 / `BD, Difference` | `Solid > 布尔运算 > Boolean > BooleanDifference` | **顺序敏感**：先选**被减体**，再 `Shift+click` 选**切割体** | Step 1：先选中主体建筑体块 → Step 2：`Shift+click` 加选挖洞切割体 → Step 3：运行 `BooleanDifference`（`BD`）→ Step 4：生成掏空后新实体。 | 切割体移除并留下清晰切面 | 选反会得到错误差体，可 `Ctrl+Z` 撤销；✅ Rust v2 精确 |
| **`BooleanIntersection`** / 布尔交集 / `BI, Intersection` | `Solid > 布尔运算 > Boolean > BooleanIntersection` | 选 ≥ 2 个相交实体 | Step 1：选中第一体，`Shift+click` 选中第二体 → Step 2：运行 `BooleanIntersection`（`BI`）→ Step 3：仅保留所有输入实体公共重叠体积。 | 公共体积高亮替换原体 | 无交集时提示并保留原体；✅ Rust v2 精确 |
| **`BooleanSplit`** / 布尔分割 / — | `Solid > 布尔运算 > Boolean > BooleanSplit` | 先选被切体，再选切割体 | Step 1：选中主体 → Step 2：`Shift+click` 选中切割体 → Step 3：运行 `BooleanSplit` → Step 4：沿交界切分主体且**保留切割体**。 | 切分后各块与切割体均可独立选择 | `Undo` 还原；✅ Rust v2 精确 |
| **`CurveBoolean`** / 平面曲线布尔 / `CrvBoolean` | `Solid > 布尔运算 > Boolean > CurveBoolean` | 选共面闭合曲线；`(Operation=Difference\|Union\|Intersection)` | Step 1：选中多条共面交叠闭合轮廓线 → Step 2：运行 `CurveBoolean` 并设 `Operation=` → Step 3：生成合并/扣除/相交后的干净外轮廓线。 | 输出新轮廓线 | `Undo` 撤销；⚙️ 网格兼容 |

#### 4.4 边圆角抽壳与合并

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`FilletEdge`** / 实体边圆角 / `FilletEdges` | `Solid > 边圆角抽壳与合并 > Solid > FilletEdge` | `Ctrl+Shift` 选棱边；`ordinary`: `(Radius=1, Segments=3)`；`exactV2`: 显式 `(Radius=)` | Step 1：`Ctrl+Shift` 单击目标棱边 → Step 2：运行 `FilletEdge Radius=0.3` → Step 3：精确构建光滑圆角过渡面并更新水密体（连边链可用 `FilletEdgeChain`，变半径可用 `VariableFilletEdge`）。 | 棱边圆滑倒圆 | 半径过大时安全拒绝并提示；✅ Rust v2 精确 |
| **`ChamferEdge`** / 实体边斜角 / `ChamferEdges` | `Solid > 边圆角抽壳与合并 > Solid > ChamferEdge` | `Ctrl+Shift` 选棱边；`(Distance=1)` | Step 1：`Ctrl+Shift` 选中棱边 → Step 2：运行 `ChamferEdge Distance=0.2` → Step 3：对实体棱边切出等距 45° 倒角斜面。 | 棱边切换为平坦倒角面 | `Undo` 还原；✅ Rust v2 精确 |
| **`BlendEdge`** / 实体边混接 / — | `Solid > 边圆角抽壳与合并 > Solid > BlendEdge` | 选中实体棱边；`(Radius=0.5, Angle=35)` | Step 1：选中棱边 → Step 2：运行 `BlendEdge Radius=0.5 Angle=35` → Step 3：生成曲率平滑过渡倒角面。 | 视口显示柔和过渡带 | `Undo` 可撤销；🟡 接线中 |
| **`Shell`** / 实体抽壳 / — | `Solid > 边圆角抽壳与合并 > Solid > Shell` | 选整体验证体或开口面；`exactV2`: `(Thickness=, Boundary=Closed\|Open)` | Step 1：选中闭合实体（或 `Ctrl+Shift` 先选要打开的顶/底面）→ Step 2：运行 `Shell Thickness=0.25 Boundary=Open` → Step 3：向内等厚抽壳形成中空墙体/外壳（多开口精确版可用 `ShellWithOpenings`）。 | 实体变为空心等厚壳体 | 厚度超过最小半径时报错不破坏原体；✅ Rust v2 精确 |
| **`OffsetFace`** / 精确面偏移 / — | `Solid > 边圆角抽壳与合并 > Ribbon: Solid` | `exactV2` 专用；先 `Ctrl+Shift` 选单一精确面；`(Distance=)` | Step 1：选中单一精确面 → Step 2：运行 `OffsetFace Distance=-250mm` → Step 3：沿面法线精确偏移面并重算相邻边。 | 相邻面自动延伸/裁剪贴合 | `Undo` 撤销；✅ Rust v2 精确 |
| **`OffsetSolid`** / 精确体偏移 / — | `Solid > 边圆角抽壳与合并 > Ribbon: Solid` | `exactV2` 专用；选单一精确实体；`(Distance=)` | Step 1：选中整个精确实体 → Step 2：运行 `OffsetSolid Distance=0.2` → Step 3：全表面沿法线均匀外扩或内缩。 | 实体整体膨胀/收缩 | `Undo` 撤销；✅ Rust v2 精确 |
| **`Cap`** / 平面加盖封口 / `CapHoles` | `Solid > 边圆角抽壳与合并 > Solid > Cap` | 选带平面开口的多重曲面/壳体 | Step 1：选中开口挤出体或壳体 → Step 2：执行 `Cap`（别名 `CapHoles`）→ Step 3：自动侦测所有共面闭合开口并封盖为闭合实体。 | 开口处生成封盖面并成为实体 | 非共面洞口需用 `Patch`；`Undo` 撤销；⚙️ 网格兼容 |
| **`CreateSolid`** / 由相交曲面建实体 / — | `Solid > 边圆角抽壳与合并 > Solid > CreateSolid` | 选 ≥ 2 张围合封闭空间的曲面 | Step 1：选中相互交错围合体腔的多张曲面（如屋面+四墙+地面）→ Step 2：运行 `CreateSolid` → Step 3：自动修剪多余裙边并组合成闭合实体。 | 内部闭腔高亮成为实体 | `Undo` 撤销；⚙️ 网格兼容 |
| **`MergeAllCoplanarFaces`** / 合并所有共面 / — | `Solid > 边圆角抽壳与合并 > Solid > MergeAllCoplanarFaces` | 选多重曲面/实体 | Step 1：选中布尔运算后存在碎线的墙体或楼板 → Step 2：运行 `MergeAllCoplanarFaces` → Step 3：合并相邻共面面片，清除多余内部棱边。 | 模型表面线条瞬间清爽 | 不改变体积形状；`Undo` 撤销；⚙️ 网格兼容 |

---

### 5. `SubD 细分`（3 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 5.1 | SubD 图元 | 细分方体、球体、圆柱、圆环、多管节点 | `Solid > SubD…` / `Ribbon: SubD > Create` | `SubDBox`, `SubDSphere`, `SubDCylinder`, `SubDTorus`, `MultiPipe` |
| 5.2 | SubD 拓扑编辑 | 挤出、内缩、倒角、对称反射、平滑切换、折痕、桥接、刀切、插边、补洞、软变 | `Solid > SubD…` / `Ribbon: SubD > Edit & Rhino 9` | `SubDExtrude`, `SubDInset`, `SubDBevel`, `SubDReflect`, `SubDTab`, `CreaseSubDEdge`, `Bridge`, `Knife`, `InsertEdge`, `FillSubD`, `SoftTransformSrf` |
| 5.3 | 类型转换与重构 | SubD ↔ NURBS ↔ Mesh 互转与四边面重拓扑 | `Solid > To…` / `Ribbon: SubD > Convert` | `ToNURBS`, `ToSubD`, `ToMesh`, `QuadRemesh` |

#### 5.1 SubD 图元

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SubDBox`** / 细分方体 / — | `SubD > SubD 图元 > Solid > SubDBox` | `(Width=10, Depth=10, Height=10, Center=0,0,0)` | Step 1：运行 `SubDBox` → Step 2：设置宽高深与中心 → Step 3：生成默认平滑细分立方体，可 `Ctrl+Shift` 选面直接拉拽造型。 | 视口生成圆润细分方体与控制笼 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SubDSphere`** / 细分球体 / — | `SubD > SubD 图元 > Solid > SubDSphere` | `(Radius=5, Center=0,0,0)` | Step 1：运行 `SubDSphere` → Step 2：指定半径与中心 → Step 3：生成四边拓扑细分球体（无极点奇异）。 | 视口生成平滑细分球 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SubDCylinder`** / 细分圆柱 / — | `SubD > SubD 图元 > Solid > SubDCylinder` | `(Radius=5, Height=10, Center=0,0,0, Axis=0,0,1)` | Step 1：运行 `SubDCylinder` → Step 2：指定半径、高度与轴向 → Step 3：生成细分圆柱体。 | 视口生成平滑细分柱 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SubDTorus`** / 细分圆环 / — | `SubD > SubD 图元 > Solid > SubDTorus` | `(MajorRadius=10, MinorRadius=3, Center=0,0,0)` | Step 1：运行 `SubDTorus` → Step 2：指定主/次半径 → Step 3：生成细分环体（自由形中庭/拱环原型）。 | 视口生成平滑细分圆环 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`MultiPipe`** / 多管融合节点 / `MultiPipes` | `SubD > SubD 图元 > Solid > MultiPipe` | 先选一组相交骨架线；`(Radius=1, Segments=8)` | Step 1：选中交汇的线框网架/分支树柱骨架 → Step 2：运行 `MultiPipe Radius=0.3 Segments=8` → Step 3：自动生成平滑融合的多通节点 SubD 管体。 | 节点处形成有机倒角过渡 | `Undo` 可撤销；⚙️ 网格兼容 |

#### 5.2 SubD 拓扑编辑

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SubDExtrude`** / 细分挤出 / `SubDExt` | `SubD > SubD 拓扑编辑 > Solid > SubDExtrude` | 先选 SubD 面/边；`(Height=10, Direction=0,0,1, Both=false)` | Step 1：`Ctrl+Shift` 选中目标面或边 → Step 2：运行 `SubDExtrude`（`SubDExt`）→ Step 3：设定高度与方向 → Step 4：生成平滑过渡的延伸体块。 | 细分面随延伸方向实时顺滑变形 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SubDInset`** / 细分面内缩 / — | `SubD > SubD 拓扑编辑 > Solid > SubDInset` | 先选 SubD 面；`(Ratio=0.2)` | Step 1：`Ctrl+Shift` 选中面 → Step 2：运行 `SubDInset Ratio=0.2` → Step 3：在当前面内切出缩放环面（适合表皮开窗洞）。 | 新增一圈控制边并保持曲面平滑 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SubDBevel`** / 细分边倒角 / — | `SubD > SubD 拓扑编辑 > Solid > SubDBevel` | 先选 SubD 棱边；`(Distance=1, Ratio=0.15)` | Step 1：`Ctrl+Shift` 选边 → Step 2：运行 `SubDBevel Distance=1` → Step 3：将锐边/单边拓宽为双边斜切面，收紧曲率半径。 | 棱线处出现明显高光硬朗倒角 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SubDReflect`** / 细分对称 / `SubDMirror` | `SubD > SubD 拓扑编辑 > Solid > SubDReflect` | 先选 SubD 对象；`(Point=0,0,0, Normal=0,0,1)` | Step 1：选中 SubD → Step 2：运行 `SubDReflect` 并指定对称平面 `Point=`、`Normal=` → Step 3：开启双向镜像联动编辑（改一侧自动同步另一侧）。 | 对称面两侧拓扑实时同步 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SubDTab`** / 细分平滑切换 / `TabSmooth, Tab` | `SubD > SubD 拓扑编辑 > Ribbon: SubD > Edit` | 选中 SubD 或直接按 `Tab` 键；`(Level=1)` | Step 1：选中 SubD → Step 2：执行 `SubDTab`（或按 `Tab` 键）→ Step 3：在“低模控制箱体（Flat）”与“平滑细分表面（Smooth）”间切换预览。 | 即时切换锐利笼体/光顺曲面 | 仅影响显示细分，不丢数据；⚙️ 网格兼容 |
| **`CreaseSubDEdge`** / 细分边加折痕 / `SubDCrease` | `SubD > SubD 拓扑编辑 > Solid > SubDCrease` | 先选 SubD 棱边；`(Weight=)`（百分比权重） | Step 1：`Ctrl+Shift` 选边 → Step 2：运行 `CreaseSubDEdge`（别名 `SubDCrease`）并输入权重 `Weight=`（如 `100` 全锐折痕）→ Step 3：边线收紧为折棱。 | 边缘从圆润转为锋利折角 | `Undo` 可撤销；🟡 接线中 |
| **`Bridge`** / 细分桥接 / `SubDBridge` | `SubD > SubD 拓扑编辑 > Solid > Bridge` | 选两组开口边界边/面；`(Segments=1, Join=Yes)` | Step 1：依次选中两处相对的洞口边环或面 → Step 2：运行 `Bridge Segments=2 Join=Yes` → Step 3：在两者间自动构建光滑连通通道/连廊。 | 两端自动生成分段桥接四边面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Knife`** / 细分自由刀切 / `SubDKnife` | `SubD > SubD 拓扑编辑 > Solid > Knife` | 先选 SubD 对象，再拾取切线点 | Step 1：启动 `Knife`（`SubDKnife`）→ Step 2：沿 SubD 表面连续拾取割点，跨越多面形成切缝 → Step 3：按 `Enter` 完成拓扑切分（不破坏整体连续）。 | 交互显示实时切割轨迹线 | `Esc` 取消当前刀路；🟡 接线中（`useKnifeStrip.tsx` 专有交互） |
| **`InsertEdge`** / 插入循环边 / `InsertSubDEdge` | `SubD > SubD 拓扑编辑 > Solid > InsertEdge` | 选基准边；`(Type=Ring, Mode=Full, OffsetMode=Proportional, Offset=)` | Step 1：选中 SubD 一条边 → Step 2：运行 `InsertEdge` 并选 `Ring`（环形插边）及偏移比例 → Step 3：增加局部控制密度。 | 沿环向新增一整圈控制边 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`FillSubD`** / 细分补洞（V9） / `FillSubDs` | `SubD > SubD 拓扑编辑 > Solid > FillSubD` | 选中带洞 SubD 对象；`(Tolerance=0.0001)` | Step 1：选中开口 SubD 边界 → Step 2：运行 `FillSubD` → Step 3：自动以四边面片光顺封补破洞。 | 缺口自动缝合且保持连续曲率 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`SoftTransformSrf`** / 曲面软变形（V9） / `SoftTransformSurface` | `SubD > SubD 拓扑编辑 > Ribbon: SubD > Rhino 9` | 选 SubD/曲面；`(Center=0,0,5, Delta=0,0,5, Radius=10)` | Step 1：选中目标曲面/SubD → Step 2：运行 `SoftTransformSrf` 设置影响中心 `Center=`、半径 `Radius=` 与位移 `Delta=` → Step 3：实现高斯衰减式起伏塑形（地形/屋面挑高）。 | 影响半径内平滑鼓起或凹陷 | `Undo` 可撤销；⚙️ 网格兼容 |

#### 5.3 类型转换与重构

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`ToNURBS`** / 转为精确 NURBS / `ToNurbs, ConvertToNURBS` | `SubD > 类型转换与重构 > Solid > ToNURBS` | 选中 SubD 或可转化体 | Step 1：选中完成的 SubD 方案表皮 → Step 2：运行 `ToNURBS` → Step 3：转换为可供施工深化的多重曲面/NURBS 面片集合。 | 控制台报告生成曲面数量 | 原 SubD 可按需保留/撤销；🟡 接线中 |
| **`ToSubD`** / 转为 SubD / `ConvertToSubD` | `SubD > 类型转换与重构 > Solid > ToSubD` | 选中四边网格或简化体 | Step 1：选中低模网格或方体 → Step 2：运行 `ToSubD` → Step 3：转换为可平滑细分推拉的 SubD 对象。 | 对象立刻圆滑细分显示 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`ToMesh`** / 转为三角网格 / `ConvertToMesh` | `SubD > 类型转换与重构 > Solid > ToMesh` | 选中实体/曲面/SubD | Step 1：选中几何体 → Step 2：运行 `ToMesh` → Step 3：按渲染精度离散化为可导出/3D 打印的 `TriMesh` 网格。 | 网格线框/面数更新 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`QuadRemesh`** / 四边面重构 / `QuadRemesher, RemeshQuad` | `SubD > 类型转换与重构 > Solid > QuadRemesh` | 选中三角网格/曲面/体；`(TargetFaces=200)` | Step 1：选中杂乱三角网格（如扫描模型或布尔结果）→ Step 2：运行 `QuadRemesh TargetFaces=400` → Step 3：重新布线为规整全四边面网格（常作 `ToSubD` 前置步骤）。 | 规则四边面拓扑替代凌乱三角面 | 目标面数越高越贴合；`Undo` 撤销；⚙️ 网格兼容 |

---

### 6. `Mesh 网格`（3 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 6.1 | 网格图元 | 网格方体、球体、圆柱、点阵成网、网格挤出 | `Ribbon: Mesh > Create Mesh` | `MeshBox`, `MeshSphere`, `MeshCylinder`, `MeshFromPoints`, `ExtrudeMesh` |
| 6.2 | 网格转换与裹覆 | 网格化裹覆（3D 打印/杂乱模型水密修复） | `Solid > ShrinkWrap` / `Ribbon: Mesh > Convert` | `ShrinkWrap` |
| 6.3 | 网格修复与减面 | 网格自动修复、补洞、减面、焊接、拆分法线、合并共面 | `Ribbon: Mesh > Repair` | `MeshRepair`, `FillMeshHoles`, `ReduceMesh`, `Weld`, `Unweld`, `MergeFaces` |

#### 6.1 网格图元

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`MeshBox`** / 网格方体 / — | `Mesh > 网格图元 > Ribbon: Mesh > Create Mesh` | `(Width=10, Depth=10, Height=10, Center=0,0,0)` | Step 1：运行 `MeshBox` → Step 2：设置尺寸与中心 → Step 3：生成轻量三角网格立方体。 | 视口显示网格方块 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`MeshSphere`** / 网格球体 / — | `Mesh > 网格图元 > Ribbon: Mesh > Create Mesh` | `(Radius=5, Center=0,0,0, SegmentsU=24, SegmentsV=16)` | Step 1：运行 `MeshSphere` → Step 2：设定半径与 UV 细分段数 → Step 3：生成网格球体。 | 视口显示网格球 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`MeshCylinder`** / 网格圆柱 / — | `Mesh > 网格图元 > Ribbon: Mesh > Create Mesh` | `(Radius=5, Height=10, Segments=32, Center=0,0,0)` | Step 1：运行 `MeshCylinder` → Step 2：指定半径、高度与环向分段 → Step 3：生成网格圆柱。 | 视口显示网格柱 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`MeshFromPoints`** / 点阵生成网格 / — | `Mesh > 网格图元 > Ribbon: Mesh > Create Mesh` | `(Points=, Rows=0, WrapRows=false, WrapCols=false)` | Step 1：运行 `MeshFromPoints` → Step 2：传入点列矩阵参数 `Rows=` 及是否首尾闭合 `WrapRows/WrapCols` → Step 3：生成连续地形/表皮网格。 | 视口显示生成网格表面 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`ExtrudeMesh`** / 挤出网格 / — | `Mesh > 网格图元 > Ribbon: Mesh > Convert` | 先选开放网格；`(Height=5, Direction=0,0,1)` | Step 1：选中平面或开放表皮网格 → Step 2：运行 `ExtrudeMesh Height=5 Direction=0,0,1` → Step 3：沿方向挤出闭合网格体。 | 视口更新为加厚网格体 | `Undo` 可撤销；⚙️ 网格兼容 |

#### 6.2 网格转换与裹覆

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`ShrinkWrap`** / 网格裹覆（V9） / `Shrinkwrap` | `Mesh > 网格转换与裹覆 > Solid > ShrinkWrap` | 先选一个或多个杂乱/自交/破洞对象；`(EdgeLength=0, Offset=0)` | Step 1：选中无法布尔或带缝隙的多个实体/网格/点云 → Step 2：运行 `ShrinkWrap EdgeLength=0.5 Offset=0.1` → Step 3：生成完全水密的单一封闭体素包裹网格（直通 3D 打印）。 | 输出平滑连续水密外壳 | `EdgeLength=0` 为自动分辨率；`Undo` 撤销；⚙️ 网格兼容 |

#### 6.3 网格修复与减面

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`MeshRepair`** / 网格自动修复 / — | `Mesh > 网格修复与减面 > Ribbon: Mesh > Repair` | 先选问题网格；`(Tolerance=0.0001)` | Step 1：选中存在法线翻转、退化面或微小裂缝的网格 → Step 2：运行 `MeshRepair Tolerance=0.0001` → Step 3：自动执行焊接、法线统一与坏面清理并输出报告。 | 视口消除黑面与破边闪烁 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`FillMeshHoles`** / 填补网格孔洞 / `FillHole` | `Mesh > 网格修复与减面 > Ribbon: Mesh > Repair` | 选带洞网格；`(MaxEdges=1024)` | Step 1：选中含缺口的网格 → Step 2：运行 `FillMeshHoles`（`FillHole`）并设定 `MaxEdges=` → Step 3：自动封闭边数不超过阈值的裸边孔洞。 | 缺口处生成三角补片 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`ReduceMesh`** / 网格减面 / — | `Mesh > 网格修复与减面 > Ribbon: Mesh > Repair` | 选高模网格；`(Percentage=50)` | Step 1：选中地形/雕刻等超重三角网格 → Step 2：运行 `ReduceMesh Percentage=50` → Step 3：按比例简化三角面数同时尽量保留轮廓特征。 | 面数下降且视口帧率提升 | `Undo` 可还原原高模；⚙️ 网格兼容 |
| **`Weld`** / 焊接网格顶点 / — | `Mesh > 网格修复与减面 > Ribbon: Mesh > Repair` | 选网格；`(Tolerance=0.0001)` | Step 1：选中着色呈棱角折断的曲面网格 → Step 2：运行 `Weld Tolerance=0.0001` → Step 3：合并公差内重合顶点并平滑法线过渡。 | 网格明暗过渡变得柔和 | 对应逆操作为 `Unweld`；⚙️ 网格兼容 |
| **`Unweld`** / 拆分网格顶点 / — | `Mesh > 网格修复与减面 > Ribbon: Mesh > Repair` | 选网格；无必需参数 | Step 1：选中需要硬边折面效果（Low-Poly/折纸幕墙）的网格 → Step 2：执行 `Unweld` → Step 3：打散共用顶点法线，每个面独立平坦着色。 | 表面呈现利落棱面高光 | `Undo` 撤销；⚙️ 网格兼容 |
| **`MergeFaces`** / 合并共面网格面 / — | `Mesh > 网格修复与减面 > Ribbon: Mesh > Repair` | 选网格；`(Angle=2)` | Step 1：选中网格 → Step 2：运行 `MergeFaces Angle=2` → Step 3：合并夹角小于阈值的共面相邻片，整理拓扑。 | 表面杂乱斜对角线减少 | `Undo` 撤销；⚙️ 网格兼容 |

---

### 7. `Transform 变换与阵列`（3 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 7.1 | 基本变换 | 移动、复制、平面/3D 旋转、等比/单轴/二维/非均匀缩放、镜像 | `Move / Rotate / Scale / Mirror` | `Move`, `Copy`, `Rotate`, `Rotate3D`, `Scale`, `Scale1D`, `Scale2D`, `ScaleNU`, `Mirror` |
| 7.2 | 定位对齐与变形 | 定位、对齐、分布、坐标归齐、扭转、弯曲、锥化、拉伸、倾斜、沿面流动、变形框 | `Move / Rotate > …` | `Orient`, `Align`, `Distribute`, `SetPt`, `Twist`, `Bend`, `Taper`, `Stretch`, `Shear`, `FlowAlongSrf`, `CageEdit` |
| 7.3 | 阵列复制 | 矩形/三维阵列、线性阵列、环形阵列、沿曲线阵列 | `Mirror/Array > …` | `Array`, `ArrayLinear`, `ArrayPolar`, `ArrayCrv` |

#### 7.1 基本变换

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Move`** / 移动 / `M` | `Transform > 基本变换 > Move > Move` | 支持先选/后选；`(Delta=10,0,0)` | Step 1：选中对象（或启动后选物按 `Enter` 锁定）→ Step 2：提示 `Point to move from:` 拾取基点 → Step 3：提示 `Point to move to:` 拾取目标点，或沿光标方向输距离（如 `3600mm`）/ `@dx,dy,dz`，完成。 | 实时 Ghost 副本随光标平移 + 导引虚线 + HUD `L <len> ∠ <deg>°` | `Esc` 取消零脏写；`Undo` 退回原位；✅ Rust v2 精确 |
| **`Copy`** / 多重复制 / `C, CO, Cp` | `Transform > 基本变换 > Move > Copy` | 支持先选/后选；`(Delta=10,0,0)` | Step 1：选中对象并启动 `Copy`（`CO`）→ Step 2：拾取基点 → Step 3：连续多次点击目标点或输入距离落位多个副本（每落一点即写入）→ Step 4：按 `Enter`/右键结束（不重复落最后一个副本）。 | 每次移动显示下一个待放副本 Ghost + 导引线 `L / ∠` | 会话内 `u` 不删已放副本；结束会话后 `Ctrl+Z` 撤销；✅ Rust v2 精确 |
| **`Rotate`** / 平面旋转 / `RO` | `Transform > 基本变换 > Rotate > Rotate` | 支持先选/后选；支持 `(Copy=Yes\|No)`；`exactV2`: 显式 `(Angle=, Center=, Axis=)` | Step 1：选中对象并运行 `Rotate`（`RO`）→ Step 2：拾取 `Center of rotation:` 旋转中心 → Step 3：直接输入角度（如 `45`）立即完成，或拾取第一参考点后再拾取第二参考点确定夹角（期间输 `c` 切换复制）。 | 实时旋转 Ghost + 双参考射线 + HUD `∠ <deg>°` | `Esc` 取消；`Undo` 撤销；✅ Rust v2 精确 |
| **`Rotate3D`** / 三维绕轴旋转 / `ro3` | `Transform > 基本变换 > Rotate > Rotate3D` | 先选对象；`(Angle=45, Axis=0,0,1, Center=0,0,0)` | Step 1：选中目标构件 → Step 2：运行 `Rotate3D`（`ro3`）→ Step 3：显式输入旋转轴中心 `Center=`、轴向量 `Axis=` 与角度 `Angle=` → Step 4：执行绕任意空间轴精确旋转。 | 视口更新旋转结果 | `Undo` 可撤销；✅ Rust v2 精确 |
| **`Scale`** / 三维等比缩放 / `sc3` | `Transform > 基本变换 > Scale > Scale` | 支持先选/后选；支持 `(Copy=Yes\|No)`；`exactV2`: `(Factor=, Center=)` | Step 1：选中对象并启动 `Scale` → Step 2：拾取 `Base point:` → Step 3：直接输正倍率（如 `1.5`）即时完成，或拾取第一参考点建立基准长度 → Step 4：拾取第二参考点或输入**目标长度**（如 `6m`）自动反算比例完成。 | 实时缩放 Ghost + HUD `Scale ×<factor>` | 零/负倍率拒绝；`Esc` 取消；✅ Rust v2 精确 |
| **`Scale1D`** / 单轴缩放 / `S1, sc, sc1` | `Transform > 基本变换 > Scale > Scale1D` | 支持先选/后选；支持 `(Copy=Yes\|No)`；`exactV2`: 轴须与物体主轴对齐 | Step 1：选中对象并启动 `Scale1D`（`S1`）→ Step 2：拾取基点 → Step 3：拾取参考拉伸点（或输倍率后选方向）→ Step 4：拾取目标点或输入目标长度完成单向拉伸。 | 沿拉伸轴实时 Ghost 变形 + HUD `Scale1D ×<f> (L <len>)` | `Esc` 取消；✅ Rust v2 精确 |
| **`Scale2D`** / 二维平面缩放 / `S2, sc2` | `Transform > 基本变换 > Scale > Scale2D` | 支持先选/后选；实时**仅**接受 `Copy=Yes\|No` | Step 1：选中对象并运行 `Scale2D`（`S2`）→ Step 2：拾取基点（世界 XY 缩放，Z 高不变）→ Step 3：输入单一缩放倍率或依次拾取两个 XY 参考点，完成。 | 实时 XY 平面缩放 Ghost + HUD `Scale2D ×<f>` | 未知选项将被拦截提示；`Esc` 取消；✅ Rust v2 精确 |
| **`ScaleNU`** / 非均匀三轴缩放 / `Scale3D`（`exactV2` 别名） | `Transform > 基本变换 > Scale > ScaleNU` | 先选对象；`(Factors=2,1,1, Center=0,0,0)` | Step 1：选中对象 → Step 2：运行 `ScaleNU`（或 `exactV2` 下 `Scale3D`）→ Step 3：指定三轴倍率 `Factors=x,y,z` 与基点 `Center=` → Step 4：按各轴独立缩放。 | 视口按 XYZ 三向比例更新 | `Undo` 可撤销；✅ Rust v2 精确（要求因素可表示在当前体轴上） |
| **`Mirror`** / 镜像 / `MI, Mi3` | `Transform > 基本变换 > MirrorArray > Mirror` | 支持先选/后选；支持 `(Copy=Yes\|No)`；`exactV2`: `(Point=, Normal=)` | Step 1：选中对象并运行 `Mirror`（`MI`）→ Step 2：拾取镜像平面原点（如需保留原体输入 `c` 设 `Copy=Yes`）→ Step 3：拾取镜像轴第二点确立对称面 → Step 4：提交翻转/复制结果。 | 实时镜像 Ghost + 对称轴实线 + HUD `Mirror` | `Esc` 取消；✅ Rust v2 精确（`exactV2` 法线须对齐物体主轴） |

#### 7.2 定位对齐与变形

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Orient`** / 两点定位 / — | `Transform > 定位对齐与变形 > Move > Orient` | 先选对象；`(Point=0,0,0)` | Step 1：选中待挪动构件 → Step 2：运行 `Orient` → Step 3：定义源参考位置/基准点与目标位置（旋转+平移一步到位），完成。 | 对象移至目标定位点 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Align`** / 对齐 / — | `Transform > 定位对齐与变形 > Move > Align` | 选中多个构件；`(Point=0,0,0)` | Step 1：框选多栋建筑体块或柱网 → Step 2：运行 `Align` → Step 3：指定对齐目标线/坐标 `Point=` → Step 4：所有构件按轴线对齐。 | 构件同步对齐到基准位置 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Distribute`** / 等距分布 / — | `Transform > 定位对齐与变形 > Move > Distribute` | 选中 ≥ 3 个对象；`(Start=0,0,0, End=30,0,0)` | Step 1：选中待排布的一组百叶/座椅/立柱 → Step 2：运行 `Distribute Start=0,0,0 End=30,0,0` → Step 3：在起终点间自动均分间距。 | 视口自动等距重排对象 | `Undo` 撤销；⚙️ 网格兼容 |
| **`SetPt`** / 设定/归齐坐标 / `xyz` | `Transform > 定位对齐与变形 > Move > SetPt` | 先选点/曲线/对象；`(Point=0,0,0, SetX=true, SetY=true, SetZ=true)` | Step 1：选中需要拍平或拉齐标高的对象 → Step 2：运行 `SetPt`（如拍平至 Z=0：`SetX=false SetY=false SetZ=true Point=0,0,0`）→ Step 3：强制归齐勾选轴向坐标。 | 几何瞬时拍平/齐线 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Twist`** / 扭转 / — | `Transform > 定位对齐与变形 > Rotate > Twist` | 先选对象；`(Angle=90, Center=0,0,0, Axis=0,0,1)` | Step 1：选中超高层塔楼体块 → Step 2：运行 `Twist Angle=90 Axis=0,0,1` → Step 3：沿中心轴由底至顶渐进扭转指定角度。 | 塔身呈现旋转螺旋扭转形态 | `Undo` 撤销；🟡 接线中 |
| **`Bend`** / 弯曲 / — | `Transform > 定位对齐与变形 > Rotate > Bend` | 先选对象；`(Angle=90)` | Step 1：选中长条形幕墙/廊架 → Step 2：运行 `Bend Angle=90` → Step 3：沿脊柱弧度均匀弯曲对象。 | 对象弯成圆弧形态 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Taper`** / 锥化 / — | `Transform > 定位对齐与变形 > Rotate > Taper` | 先选对象；`(TopScale=0.5)` | Step 1：选中柱体或塔楼 → Step 2：运行 `Taper TopScale=0.5` → Step 3：底面保持不变、顶面收分缩放至目标比例（退台/收分塔楼）。 | 顶部渐进收细/放宽 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Stretch`** / 局部拉伸 / — | `Transform > 定位对齐与变形 > Rotate > Stretch` | 先选对象；`(Factor=1.5, Axis=1,0,0, Center=0,0,0)` | Step 1：选中体块 → Step 2：运行 `Stretch Factor=1.5 Axis=1,0,0` → Step 3：沿单轴拉伸变形。 | 对象沿轴伸长 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Shear`** / 错切/倾斜 / — | `Transform > 定位对齐与变形 > Rotate > Shear` | 先选对象；`(ShearX=0.2, ShearY=0)` | Step 1：选中体块 → Step 2：运行 `Shear ShearX=0.2 ShearY=0` → Step 3：保持层高不变沿水平错切出斜向立面。 | 体块按比例斜倾 | `Undo` 撤销；⚙️ 网格兼容 |
| **`FlowAlongSrf`** / 沿曲面流动 / — | `Transform > 定位对齐与变形 > Rotate > FlowAlongSrf` | 先选模块单元、基准平面、目标曲面；`(HeightScale=1)` | Step 1：依次选中平面幕墙表皮模块、基准底面、目标自由曲面 → Step 2：运行 `FlowAlongSrf HeightScale=1` → Step 3：将表皮构件无缝 UV 映射到自由曲面上。 | 自由表皮贴合生成完整幕墙 | `Undo` 撤销；⚙️ 网格兼容 |
| **`CageEdit`** / 变形框控制 / — | `Transform > 定位对齐与变形 > Rotate > CageEdit` | 先选对象；`(Delta=0,0,2, Distance=2, Radius=15)` | Step 1：选中复杂建筑表皮/体群 → Step 2：运行 `CageEdit` → Step 3：通过包围控制笼权重位移整体揉捏形态。 | 控制点带动模型平滑自由变形 | `Undo` 撤销；⚙️ 网格兼容 |

#### 7.3 阵列复制

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Array`** / 矩形/三维阵列 / — | `Transform > 阵列复制 > MirrorArray > Array` | 支持先选/后选；`(XCount=3, YCount=2, ZCount=1)` | Step 1：选中标准柱或房间模块 → Step 2：运行 `Array`（可选 `XCount=4 YCount=3 ZCount=2`）→ Step 3：拾取基准角点 → Step 4：拾取单元间距对角点 `(dx, dy)`，提交三维阵列。 | 实时 Ghost 矩阵预览（超出安全预算自动抽样并提示 `limited preview`） | `Esc` 取消；`Undo` 整体撤销；🟡 接线中（支持 `unitCell` 高级单元间距会话） |
| **`ArrayLinear`** / 线性阵列 / `LinearArray, arrl` | `Transform > 阵列复制 > MirrorArray > ArrayLinear` | 支持先选/后选；`(Items/Count=5)`（实时支持 2–1000） | Step 1：选中对象并启动 `ArrayLinear`（`arrl`）→ Step 2：可直输整数修改份数（如 `8`）→ Step 3：拾取第一参考点 → Step 4：拾取第二参考点定义步距与方向，完成。 | 实时队列 Ghost 副本 + 间距虚线 + HUD `ArrayLinear x<n> - step <d>` | `Esc` 取消；`Undo` 撤销；🟡 接线中 |
| **`ArrayPolar`** / 环形阵列 / `PolarArray` | `Transform > 阵列复制 > MirrorArray > ArrayPolar` | 支持先选/后选；`(Count/Items=6, Angle=360, Axis=WorldZ\|CPlane)` | Step 1：选中看台/格栅/扇形构件 → Step 2：启动 `ArrayPolar`（若需局部平面轴，须在启动时写 `Axis=CPlane`）→ Step 3：拾取圆心 → Step 4：输入数量（如 `12`）与填充角度（如 `360`），或直接 `Enter` 确认预览。 | 实时圆周 Ghost 分布 + HUD `ArrayPolar x<n> - <ang>°` | 实时输入暂不支持切 `Axis`/`ZOffset`；`Esc` 取消；🟡 接线中 |
| **`ArrayCrv`** / 沿曲线阵列 / `arr` | `Transform > 阵列复制 > MirrorArray > ArrayCrv` | 先选对象与路径曲线；`(Count=4)` | Step 1：选中构件与导引曲线（如弧形道路边线）→ Step 2：运行 `ArrayCrv Count=10` → Step 3：沿曲线切线等距排布构件副本（路灯/栏杆立柱）。 | 视口沿路径生成完整阵列副本 | `Undo` 可撤销；⚙️ 网格兼容 |

---

### 8. `Drafting 制图与标注`（3 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 8.1 | 尺寸标注 | 水平/垂直、对齐、角度、半径、直径、坐标、弧长标注 | `Ribbon: Drafting > Dimension` | `Dim`, `DimAligned`, `DimAngle`, `DimRadius`, `DimDiameter`, `DimOrdinate`, `DimCurveLength` |
| 8.2 | 注释与填充 | 引线、文字、标注圆点、剖面填充图案 | `Ribbon: Drafting > Annotate` | `Leader`, `Text`, `Dot`, `Hatch` |
| 8.3 | 2D 出图剖切与布局 | Make2D 消隐投影、等高线、截面、轮廓、剖切图纸、图纸布局与打印预览 | `ViewAnalyze > …` / `Ribbon: Drafting > Drawing & Layout` | `Make2D`, `Contour`, `Section`, `Silhouette`, `ClippingDrawings`, `ExtractClippingSections`, `ExtractClippingSlices`, `Layout`, `Detail`, `PrintPreview` |

#### 8.1 尺寸标注

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Dim`** / 线性尺寸标注 / `Dimension` | `Drafting > 尺寸标注 > Ribbon: Drafting > Dimension` | 无需选物；`(From, To, Gap=2)` | Step 1：启动 `Dim` → Step 2：拾取第一尺寸界点 → Step 3：拾取第二尺寸界点 → Step 4：拖拽放置尺寸线位置（或第 2 点后直接 `Enter`），完成。 | 虚线引出线 + HUD `Dim L <val>` | `Esc` 取消；`Undo` 移除标注；⚙️ 网格兼容 |
| **`DimAligned`** / 对齐尺寸标注 / `DimAli` | `Drafting > 尺寸标注 > Ribbon: Drafting > Dimension` | 无需选物；`(From, To, Gap=2)` | Step 1：启动 `DimAligned`（`DimAli`）→ Step 2：拾取斜边起点 → Step 3：拾取终点 → Step 4：拖拽定出平行尺寸线位置完成（量测斜墙真长）。 | 平行于连线的尺寸辅助线 + HUD `Dim L <val>` | `Esc` 取消；`Undo` 撤销；⚙️ 网格兼容 |
| **`DimAngle`** / 角度标注 / `DimAng` | `Drafting > 尺寸标注 > Ribbon: Drafting > Dimension` | `(Vertex=0,0,0, Point1=10,0,0, Point2=0,10,0)` | Step 1：运行 `DimAngle` → Step 2：指定角顶点与两条边上的参考点 → Step 3：生成夹角弧线与度数标注。 | 视口绘制角度弧与度数文字 | `Undo` 撤销；⚙️ 网格兼容 |
| **`DimRadius`** / 半径标注 / `DimRad` | `Drafting > 尺寸标注 > Ribbon: Drafting > Dimension` | `(Center=0,0,0, Point=5,0,0)` | Step 1：运行 `DimRadius` → Step 2：指定圆心与圆弧上一点 → Step 3：生成 `R` 前缀半径引线标注。 | 视口显示半径标注线 | `Undo` 撤销；⚙️ 网格兼容 |
| **`DimDiameter`** / 直径标注 / `DimDia` | `Drafting > 尺寸标注 > Ribbon: Drafting > Dimension` | `(Center=0,0,0, Point1=-5,0,0, Point2=5,0,0)` | Step 1：运行 `DimDiameter` → Step 2：指定圆心与直径两端点 → Step 3：生成 `Ø` 直径标注线。 | 视口显示直径标注 | `Undo` 撤销；⚙️ 网格兼容 |
| **`DimOrdinate`** / 坐标标注 / `DimOrd` | `Drafting > 尺寸标注 > Ribbon: Drafting > Dimension` | `(Axis=x\|y\|z, Coordinate=10)` | Step 1：运行 `DimOrdinate` → Step 2：选定基准轴向 `Axis=` 与坐标值 `Coordinate=` → Step 3：输出建筑轴网/标高类单轴坐标标注。 | 视口生成坐标标注符号 | `Undo` 撤销；⚙️ 网格兼容 |
| **`DimCurveLength`** / 曲线弧长标注 / `DimLen` | `Drafting > 尺寸标注 > Ribbon: Drafting > Dimension` | 先选目标曲线 | Step 1：选中弧线或样条边界 → Step 2：运行 `DimCurveLength`（`DimLen`）→ Step 3：标注该曲线真实展开弧长。 | 生成带引线的弧长标注 | `Undo` 撤销；⚙️ 网格兼容 |

#### 8.2 注释与填充

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Leader`** / 引线注释 / `Ldr` | `Drafting > 注释与填充 > Ribbon: Drafting > Annotate` | 无需选物；`(Text=Note)` | Step 1：运行 `Leader`（先输入文字或 `Text=做法说明`）→ Step 2：拾取箭头尖端指向构件 → Step 3：拾取折线落地文字位置，完成。 | 实时折线引线 + HUD 预览文本 | `Esc` 取消；`Undo` 撤销；⚙️ 网格兼容 |
| **`Text`** / 文字标注 / `Txt` | `Drafting > 注释与填充 > Ribbon: Drafting > Annotate` | 无需选物；`(Text=Label, Height=1)` | Step 1：启动 `Text` → Step 2：在未拾点前直接输入文本（自动设 `Text=`）→ Step 3：点击放置点插入建筑平面/立面文字标注。 | 光标随动文字 HUD 预览 | `Esc` 取消；`Undo` 撤销；⚙️ 网格兼容 |
| **`Dot`** / 标注圆点 / `Dt` | `Drafting > 注释与填充 > Ribbon: Drafting > Annotate` | 无需选物；`(Text=Dot, Radius=0.25)` | Step 1：启动 `Dot`（`Dt`）→ Step 2：输入标签内容 → Step 3：点击场景关键点位放置恒定朝向相机的气泡标签（校审批注常用）。 | 光标处显示圆点标签文本 | 屏幕面向始终正对用户；`Undo` 撤销；⚙️ 网格兼容 |
| **`Hatch`** / 填充图案 / `Ht` | `Drafting > 注释与填充 > Ribbon: Drafting > Annotate` | 先选闭合平面边界线；`(Spacing=1, Angle=45, Cross=false)` | Step 1：选中闭合墙体剖面/平面轮廓 → Step 2：运行 `Hatch Spacing=0.5 Angle=45 Cross=true` → Step 3：在轮廓内生成单向/交叉斜线填充。 | 区域内部绘制施工图填充线 | `Undo` 撤销；⚙️ 网格兼容 |

#### 8.3 2D 出图剖切与布局

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Make2D`** / 二维消隐线稿 / `M2D` | `Drafting > 2D 出图剖切与布局 > ViewAnalyze > Make2D` | 选中要出图对象；`ordinary`: `(View=top, IncludeHidden=false)`；`exactV2`: `(Format=SVG\|DXF, View=Top\|Bottom\|Front\|Back\|Left\|Right)` | Step 1：选中建筑体块（或全选）→ Step 2：运行 `Make2D`（`exactV2` 指定 `Format=DXF View=Front`）→ Step 3：按正交/指定视角投射并区分可见线与隐藏虚线输出 2D 图纸。 | 投影结果生成到 2D 图层或导出文件 | `Undo` 可撤销（场景投影）；✅ Rust v2 精确（`Make2DSVG` / `Make2DDXF` 认证导出） |
| **`Contour`** / 等高线切片 / `Ctr` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Drawing` | 选中地形/建筑体；`(Spacing=1, Normal=0,0,1)` | Step 1：选中建筑体或地形网格 → Step 2：运行 `Contour Spacing=3 Normal=0,0,1`（如每隔 3m 切楼层线）→ Step 3：批量生成平行等距截面线组。 | 视口新增多层水平/斜向等高线 | `Undo` 可撤销；⚙️ 网格兼容 |
| **`Section`** / 单刀截面线 / `Sect` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Drawing` | 选中目标体；`(Origin=0,0,0, Normal=0,0,1)` | Step 1：选中建筑主体 → Step 2：运行 `Section Origin=0,0,1.5 Normal=0,0,1`（1.5m 平面剖切）→ Step 3：抽取单张平面交线轮廓。 | 生成闭合/开放剖切曲线 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Silhouette`** / 轮廓剪影线 / `Sil` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Drawing` | 选中曲面/实体；`(Direction=0,0,-1)` | Step 1：选中自由形体块 → Step 2：运行 `Silhouette Direction=0,0,-1` → Step 3：提取沿视线方向的外缘剪影线。 | 视口生成投影外轮廓线 | `Undo` 撤销；⚙️ 网格兼容 |
| **`ClippingDrawings`** / 生成动态剖切图（V9） / `ClippingDrawing` | `Drafting > 2D 出图剖切与布局 > ViewAnalyze > ClippingDrawings` | 需已创建 `ClippingSections` 剖切面 | Step 1：选中剖切面（或自动读取当前命名剖面）→ Step 2：运行 `ClippingDrawings` → Step 3：在 XY 平面自动排布剖面线+背景投影线出图块。 | 平面生成结构化剖立面图纸区 | 随模型修改可用 `UpdateClippingDrawings` 刷新；🟡 接线中 |
| **`ExtractClippingSections`** / 提取剖切断面 / `ExtractClippingSection` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Drawing` | 关联当前剖切面；`(Name=)` | Step 1：运行 `ExtractClippingSections` → Step 2：从活跃 `ClippingPlane`/`ClippingSections` 提取断面几何曲线。 | 新增剖切交线图层曲线 | `Undo` 撤销；🟡 接线中 |
| **`ExtractClippingSlices`** / 提取剖切切片 / `ExtractClippingSlice` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Drawing` | 关联剖切面；`(Name=)` | Step 1：运行 `ExtractClippingSlices` → Step 2：抽取切片线框与闭合断面供分析或激光排版。 | 新增切片集合 | `Undo` 撤销；🟡 接线中 |
| **`Layout`** / 新建图纸布局 / `Lay` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Layout` | 无需选物；`(PaperSize=A3)` | Step 1：运行 `Layout PaperSize=A3` → Step 2：创建标准图纸空间页面（支持 A4/A3/A2/A1/A0 比例尺配置）。 | 切换至图纸排版视图 | 可配合 `Detail` 排布多视口；⚙️ 网格兼容 |
| **`Detail`** / 添加图纸视口 / `Det` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Layout` | 须在图纸布局中；`(View=top, Scale=100)` | Step 1：在 `Layout` 页内运行 `Detail View=top Scale=100`（1:100）→ Step 2：在图框内嵌入锁定比例的平面/剖面视口。 | 图纸框中呈现按比例缩放的模型视口 | 缩放比例精确绑定打印输出；⚙️ 网格兼容 |
| **`PrintPreview`** / 打印预览 / `Print` | `Drafting > 2D 出图剖切与布局 > Ribbon: Drafting > Layout` | 无需选物 | Step 1：运行 `PrintPreview` → Step 2：预览图框裁切、线宽、灰度与打印边距 → Step 3：确认输出 PDF 或纸质图纸。 | 显示最终出图版面预览 | 取消关闭预览；⚙️ 网格兼容 |

---

### 9. `Analysis 分析与量测`（3 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 9.1 | 几何量测 | 距离、长度、角度、面积、体积、半径、直径、包围盒 | `ViewAnalyze > …` / `Ribbon: Analysis > Measure` | `Distance`, `Length`, `Angle`, `Area`, `Volume`, `Radius`, `Diameter`, `BoundingBox` |
| 9.2 | 曲面连续性与检测 | 斑马纹、环境球反射、拔模角、曲率梳、法线方向、全局边连续性、GCon、裸边显示 | `ViewAnalyze > …` / `Ribbon: Analysis > Continuity` | `Zebra`, `EMap`, `DraftAngle`, `CurvatureGraph`, `Dir`, `GlobalEdgeContinuity`, `GCon`, `ShowEdges` |
| 9.3 | 质量与拓扑核查 | 对象详情、质量属性、面/体质心、坏物体体检 | `ViewAnalyze > What` / `Ribbon: Analysis > Surface Analysis` | `What`, `MassProperties`, `AreaCentroid`, `VolumeCentroid`, `Check` |

#### 9.1 几何量测

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Distance`** / 两点距离 / `Dist` | `Analysis > 几何量测 > ViewAnalyze > Distance` | 无需选物 | Step 1：运行 `Distance`（`Dist`）→ Step 2：拾取起点 → Step 3：拾取终点（支持直接输入长度校验）→ Step 4：命令行输出空间距离及 `ΔX / ΔY / ΔZ` 分量（随文档单位换算）。 | 实线测量尺 + HUD `L <val>` | 只读查询不写文档；`Esc` 取消；⚙️ 网格兼容 |
| **`Length`** / 曲线长度 / `Len` | `Analysis > 几何量测 > ViewAnalyze > Length` | 先选一条曲线 | Step 1：选中一条曲线（`exactV2` 须为单条受支持精确曲线）→ Step 2：运行 `Length`（`Len`）→ Step 3：命令行回显真实长度（无采样误差）。 | 控制台输出精确长度 | 只读查询；✅ Rust v2 精确（`exactV2` 单精确曲线） |
| **`Angle`** / 两线夹角 / — | `Analysis > 几何量测 > ViewAnalyze > Angle` | 无需选物；`exactV2`: `(From1, To1, From2, To2)` | Step 1：运行 `Angle` → Step 2：依次在视口拾取第一条线起终点与第二条线起终点（`exactV2` 用 `From1=/To1=/From2=/To2=`）→ Step 3：输出 3D 夹角（0°–180°）。 | 实时绘制两条测角参考线 | 不支持交互中手打坐标，仅点选（`ordinary`）；`Esc` 取消；✅ Rust v2 精确 |
| **`Area`** / 面积测量 / — | `Analysis > 几何量测 > ViewAnalyze > Area` | 先选闭合曲线/曲面/实体 | Step 1：选中待统计建筑面积/表皮面积对象 → Step 2：运行 `Area` → Step 3：命令行报告总面积数值。 | 控制台回显面积 | 只读查询；🟡 接线中（精确体建议用 `MassProperties`） |
| **`Volume`** / 体积测量 / `Vol` | `Analysis > 几何量测 > ViewAnalyze > Volume` | 先选闭合实体 | Step 1：选中封闭建筑体块 → Step 2：运行 `Volume`（`Vol`）→ Step 3：命令行输出闭合体积与立方米读数。 | 控制台回显体积 | 只读查询；🟡 接线中（精确体建议用 `MassProperties`） |
| **`Radius`** / 测量半径 / — | `Analysis > 几何量测 > ViewAnalyze > Radius` | 先选圆/圆弧 | Step 1：选中圆或圆弧曲线 → Step 2：运行 `Radius` → Step 3：回显曲线曲率/圆半径。 | 控制台输出数值 | 只读查询；⚙️ 网格兼容 |
| **`Diameter`** / 测量直径 / `Dia` | `Analysis > 几何量测 > ViewAnalyze > Diameter` | 先选圆/圆弧 | Step 1：选中圆形轮廓 → Step 2：运行 `Diameter`（`Dia`）→ Step 3：回显直径数值。 | 控制台输出数值 | 只读查询；⚙️ 网格兼容 |
| **`BoundingBox`** / 生成包围盒 / `BBox` | `Analysis > 几何量测 > Point > BoundingBox` | 先选对象 | Step 1：选中一个或多个构件 → Step 2：运行 `BoundingBox`（`BBox`）→ Step 3：输出世界轴对齐包围盒尺寸（宽×深×高）并生成线框/体元参考盒。 | 视口新增最小包围盒参考几何 | `Undo` 可移除参考盒；⚙️ 网格兼容 |

#### 9.2 曲面连续性与检测

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Zebra`** / 斑马纹分析 / — | `Analysis > 曲面连续性与检测 > ViewAnalyze > Zebra` | 选中曲面/实体；`(Frequency=18)` | Step 1：选中自由曲面或拼接幕墙 → Step 2：运行 `Zebra Frequency=18` → Step 3：切换黑白高光反射条纹着色，检查跨缝条纹是否错位（G0）、折角（G1）或平滑过渡（G2）。 | 实时黑白斑马纹着色模式 | 再次执行或切回 `Shaded` 关闭；⚙️ 网格兼容 |
| **`EMap`** / 环境贴图分析 / — | `Analysis > 曲面连续性与检测 > ViewAnalyze > EMap` | 选中曲面/实体；`(Grid=24)` | Step 1：选中光滑表皮 → Step 2：运行 `EMap Grid=24` → Step 3：映射高反光网格球环境检视凹凸与接缝光影缺陷。 | 金属反射网格环境预览 | 切回 `Shaded` 退出；⚙️ 网格兼容 |
| **`DraftAngle`** / 拔模角分析 / — | `Analysis > 曲面连续性与检测 > ViewAnalyze > DraftAngle` | 选中模型；`(Direction=0,0,1, MinAngle=-10, MaxAngle=10)` | Step 1：选中构件或屋面 → Step 2：运行 `DraftAngle` 并指定参考方向 `Direction=` 与角度区间 → Step 3：按坡度/倒扣角伪彩色渲染（检验排水坡度与脱模）。 | 表面呈红-黄-绿-蓝角度梯度色图 | 切回 `Shaded` 退出；⚙️ 网格兼容 |
| **`CurvatureGraph`** / 曲率梳 / `COn` | `Analysis > 曲面连续性与检测 > ViewAnalyze > CurvatureGraph` | 选曲线或曲面；`(Scale=1)` | Step 1：选中曲线 → Step 2：运行 `CurvatureGraph Scale=1`（`COn`）→ Step 3：沿法向绘制曲率梳针，直观识别 inflection 拐点与抖动。 | 曲线上叠加红色/蓝色梳状包络线 | 再次执行关闭；⚙️ 网格兼容 |
| **`Dir`** / 显示/翻转法线方向 / — | `Analysis > 曲面连续性与检测 > Ribbon: Analysis > Surface Analysis` | 先选曲线/曲面；`(Flip=false)` | Step 1：选中待检曲面/曲线 → Step 2：运行 `Dir` → Step 3：显示法向/切向箭头；传入 `Flip=true` 立即反转朝向（修复渲染单面黑面或布尔异常）。 | 表面绘制法线箭头 | `Undo` 可撤销翻转；⚙️ 网格兼容 |
| **`GlobalEdgeContinuity`** / 全局边连续性（V9） / `EdgeContinuity` | `Analysis > 曲面连续性与检测 > ViewAnalyze > GlobalEdgeContinuity` | 选曲面组；`(Angle=30, Tolerance=0.5)` | Step 1：选中多张相邻表皮曲面 → Step 2：运行 `GlobalEdgeContinuity Angle=30 Tolerance=0.5` → Step 3：扫描并标示所有共用接缝处的 G0/G1/G2 连续等级与最大偏差。 | 接缝边缘按连续性等级着警示色 | 只读分析；⚙️ 网格兼容 |
| **`GCon`** / 几何连续性检查 / — | `Analysis > 曲面连续性与检测 > ViewAnalyze > GCon` | 选中两条相邻曲线/边缘；`(Tolerance=0.01)` | Step 1：选中两条对接曲线 → Step 2：运行 `GCon Tolerance=0.01` → Step 3：报告断点间距、切线夹角差与曲率差（判断 G0/G1/G2）。 | 控制台输出数值等级报告 | 只读分析；⚙️ 网格兼容 |
| **`ShowEdges`** / 显示裸边与流形边 / — | `Analysis > 曲面连续性与检测 > ViewAnalyze > ShowEdges` | 选中曲面/实体/网格；`(Mode=toggle)` | Step 1：选中疑似漏水/无法布尔的对象 → Step 2：运行 `ShowEdges` → Step 3：高亮显示所有未缝合的裸边（Naked Edges）与非流形边。 | 开口缝隙以醒目亮色线标出 | 再次运行关闭；⚙️ 网格兼容 |

#### 9.3 质量与拓扑核查

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`What`** / 对象详细信息 / — | `Analysis > 质量与拓扑核查 > ViewAnalyze > What` | 先选对象 | Step 1：选中任意几何对象 → Step 2：运行 `What` → Step 3：弹出完整属性诊断（类型、图层、顶点数、面数、包围盒、闭合状态与内核标识）。 | 控制台/弹窗输出结构化清单 | 只读查询；⚙️ 网格兼容 |
| **`MassProperties`** / 认证质量属性 / — | `Analysis > 质量与拓扑核查 > Ribbon: Analysis` | `exactV2` 专用；须选中**单个完整精确体**，无参数 | Step 1：选中一个完整 Rust v2 精确实体 → Step 2：直接运行 `MassProperties` → Step 3：输出由 Rust 内核认证的精确表面积、体积、质心坐标与包围盒。 | 控制台输出认证报告 | 选错或多选时拒算；✅ Rust v2 精确 |
| **`AreaCentroid`** / 面积质心 / — | `Analysis > 质量与拓扑核查 > Point > AreaCentroid` | 先选平面闭合轮廓或曲面 | Step 1：选中闭合平面或幕墙片 → Step 2：运行 `AreaCentroid` → Step 3：计算并在几何中心生成质心点对象。 | 新增质心参考点 | `Undo` 可移除；⚙️ 网格兼容 |
| **`VolumeCentroid`** / 体积质心 / — | `Analysis > 质量与拓扑核查 > Point > VolumeCentroid` | 先选闭合实体 | Step 1：选中建筑体量 → Step 2：运行 `VolumeCentroid` → Step 3：计算并在重心位置生成参考点（结构抗震/荷载分析常用）。 | 新增重心参考点 | `Undo` 可移除；⚙️ 网格兼容 |
| **`Check`** / 模型拓扑体检 / — | `Analysis > 质量与拓扑核查 > Ribbon: Analysis > Surface Analysis` | 选中待检对象 | Step 1：选中导入体或待打印/待导出实体 → Step 2：运行 `Check` → Step 3：检查退化面、NaN 顶点、开放边界与自交风险并汇报。 | 控制台输出 Pass/Warning 清单 | 只读检查；⚙️ 网格兼容 |

---

### 10. `Render 渲染与灯光`（2 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 10.1 | 灯光与太阳 | 点光源、聚光灯、平行光、线光源、面光源、太阳日照系统 | `Ribbon: Render > Lights` | `PointLight`, `Spotlight`, `DirectionalLight`, `LinearLight`, `RectangularLight`, `Sun` |
| 10.2 | 材质贴图与出图 | PBR 材质设定、盒状/平面贴图映射、批量渲染命名视图、视口截图 | `Ribbon: Render > Material & Mapping & Capture` | `SetMaterial`, `ApplyBoxMapping`, `ApplyPlanarMapping`, `BatchRenderNamedViews`, `ViewCaptureToFile` |

#### 10.1 灯光与太阳

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`PointLight`** / 点光源 / `PtLight` | `Render > 灯光与太阳 > Ribbon: Render > Lights` | 无需选物；`(Position, Color=#ffffff, Intensity=1.2, CastShadow=false)` | Step 1：运行 `PointLight`（`PtLight`）→ Step 2：在视口拾取放置点（支持带 Z 高度）→ Step 3：生成全向点光源（室内吊灯/氛围点缀）。 | 竖直投影辅助线 + HUD `PointLight Z <z>` | `Esc` 取消；`Undo` 移除灯光；⚙️ 网格兼容 |
| **`Spotlight`** / 聚光灯 / `Spot` | `Render > 灯光与太阳 > Ribbon: Render > Lights` | 无需选物；`(Angle=35, Intensity=2, CastShadow=true, Color=#fff2df)` | Step 1：运行 `Spotlight`（`Spot`）→ Step 2：先拾取光照目标点（`target`）→ Step 3：再拾取灯具安装位置（`position`），完成定向聚光。 | 连接灯位与目标点的锥向辅助线 + HUD `Spotlight` | `Esc` 取消；`Undo` 撤销；⚙️ 网格兼容 |
| **`DirectionalLight`** / 平行光 / `DirLight, SunLight` | `Render > 灯光与太阳 > Ribbon: Render > Lights` | `(Position=40,-30,60, Target=0,0,0, Intensity=2.2, CastShadow=true)` | Step 1：运行 `DirectionalLight` → Step 2：设定光照向量起点/终点、色温与阴影开关 → Step 3：模拟无限远日光或场地平行主光。 | 渲染视口即时更新投影方向 | `Undo` 撤销；⚙️ 网格兼容 |
| **`LinearLight`** / 线光源 / `LineLight` | `Render > 灯光与太阳 > Ribbon: Render > Lights` | `(Position=0,-15,35, Target=0,0,0, Distance=24, Intensity=2)` | Step 1：运行 `LinearLight` → Step 2：指定灯管中心、朝向与长度 `Distance=` → Step 3：生成线性灯槽/幕墙洗墙光。 | 视口新增线型光源并影响高光带 | `Undo` 撤销；⚙️ 网格兼容 |
| **`RectangularLight`** / 矩形面光源 / `RectLight, AreaLight` | `Render > 灯光与太阳 > Ribbon: Render > Lights` | `(Position=0,-15,35, Target=0,0,0, Distance=24, Intensity=2)` | Step 1：运行 `RectangularLight`（`AreaLight`）→ Step 2：设置柔光箱位置、尺寸与亮度 → Step 3：提供建筑室内柔和漫反射阴影。 | 视口产生大面积软阴影照明 | `Undo` 撤销；⚙️ 网格兼容 |
| **`Sun`** / 太阳日照系统 / `SunStudy, RenderSettings` | `Render > 灯光与太阳 > Ribbon: Render > Lights` | 无需选物；通过面板控制经纬度/日期/时刻 | Step 1：运行 `Sun` → Step 2：在太阳面板调整地区、日期、时间（夏至/冬至/日照分析）→ Step 3：实时更新天空色温与物理阴影角。 | 视口建筑阴影实时随时刻流动 | 关闭面板保留当前日照参数；⚙️ 网格兼容 |

#### 10.2 材质贴图与出图

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SetMaterial`** / 设置 PBR 材质 / `pbr, material` | `Render > 材质贴图与出图 > Ribbon: Render > Material & Mapping` | 先选目标对象；`(r=0.8, g=0.8, b=0.8, opacity=1, roughness=0.4, metalness=0)` | Step 1：选中墙体/玻璃/金属构件 → Step 2：运行 `SetMaterial r=0.85 g=0.87 b=0.9 opacity=0.35 roughness=0.05 metalness=0.1` → Step 3：更新对象 PBR 着色与透明反射参数。 | `Rendered` / `Concept` 模式下材质即时刷新 | `Undo` 撤销；⚙️ 网格兼容 |
| **`ApplyBoxMapping`** / 盒状纹理映射 / `BoxMapping` | `Render > 材质贴图与出图 > Ribbon: Render > Material & Mapping` | 先选对象 | Step 1：选中砖墙、木纹或混凝土体块 → Step 2：运行 `ApplyBoxMapping` → Step 3：自动按六向正交盒状投影赋予无拉伸 UV 贴图坐标。 | 纹理在各立面均按真实比例展开 | `ClearMapping` 可清除；⚙️ 网格兼容 |
| **`ApplyPlanarMapping`** / 平面纹理映射 / `PlanarMapping` | `Render > 材质贴图与出图 > Ribbon: Render > Material & Mapping` | 先选平面/屋面/地面 | Step 1：选中铺地或总平面底图 → Step 2：运行 `ApplyPlanarMapping` → Step 3：按平面投影赋予规整贴图 UV。 | 铺装纹理无缝覆盖表面 | `ClearMapping` 清除；⚙️ 网格兼容 |
| **`BatchRenderNamedViews`** / 批量渲染命名视图 / `BatchRender` | `Render > 材质贴图与出图 > Ribbon: Render > Capture` | 需先保存 `NamedView`；`(Prefix=tomo3d, Scale=1)` | Step 1：提前用 `NamedView` 保存多个汇报机位 → Step 2：运行 `BatchRenderNamedViews Prefix=tower Scale=2` → Step 3：按序自动遍历各机位并批量导出高清图。 | 进度条提示逐视角渲染输出 | 可取消批次；⚙️ 网格兼容 |
| **`ViewCaptureToFile`** / 视口截图导出 / `Capture, Screenshot, RenderPNG` | `Render > 材质贴图与出图 > ViewAnalyze > ViewCaptureToFile` | 无需选物 | Step 1：调整好视口构图与显示模式（如 `Arctic` / `Pen`）→ Step 2：运行 `ViewCaptureToFile` → Step 3：指定保存路径导出当前高清 PNG 帧。 | 弹出导出确认与文件名提示 | 取消不保存文件；⚙️ 网格兼容 |

---

### 11. `Display 显示与视图`（3 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 11.1 | 视图导航与命名视图 | 缩放全部、缩放选中、四视图、标准视角、命名视图、转盘环绕 | `ViewAnalyze > …` / `Ribbon: Display > View` | `ZoomExtents`, `ZoomSelected`, `4View`, `Top`, `Front`, `Right`, `Perspective`, `NamedView`, `Turntable` |
| 11.2 | 显示模式 | 着色、线框、半透明、X 光、渲染、白模、技术图、钢笔、概念、单色 | `Ribbon: Display > Display Mode` | `Shaded`, `Wireframe`, `Ghosted`, `XRay`, `Rendered`, `Arctic`, `Technical`, `Pen`, `Concept`, `Monochrome` |
| 11.3 | 工作平面与剖切视图 | CPlane 自定义/自动切换、实时剖切面、命名剖切截面 | `ViewAnalyze > …` / `命令行` | `CPlane`, `AutoCPlane`, `ClippingPlane`, `ClippingSections` |

#### 11.1 视图导航与命名视图

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`ZoomExtents`** / 缩放至全部对象 / `ZE, ZEA` | `Display > 视图导航与命名视图 > ViewAnalyze > ZoomExtents` | 无需选物 | Step 1：点击 `ZoomExtents` 或输入 `ZE` → Step 2：自动计算可见模型总包围盒并平稳适配至视口中央。 | 相机瞬时/平滑聚焦全部几何 | 不修改模型数据；⚙️ 网格兼容 |
| **`ZoomSelected`** / 缩放至选中对象 / `ZS, ZSA, zz` | `Display > 视图导航与命名视图 > ViewAnalyze > ZoomSelected` | 先选目标对象 | Step 1：选中单个构件或节点 → Step 2：运行 `ZoomSelected`（`ZS`/`zz`）→ Step 3：将选中体居中放大至视口最佳编辑视野。 | 相机居中对准选中物 | 若无选择则回退提示；⚙️ 网格兼容 |
| **`4View`** / 切换四视图 / `FourView` | `Display > 视图导航与命名视图 > ViewAnalyze > 4View` | 无需选物 | Step 1：执行 `4View` → Step 2：同步恢复 `Top` / `Perspective` / `Front` / `Right` 标准四宫格工作布局（双击任一视口标题可单视口最大化）。 | 四视口并排联动刷新 | 再点视口标题切回单视口；⚙️ 网格兼容 |
| **`Top` / `Front` / `Right`** / 标准正交视图 / — | `Display > 视图导航与命名视图 > Ribbon: Display > View` | 无需选物 | Step 1：运行 `Top`、`Front` 或 `Right` → Step 2：将当前激活视口切至对应世界正交投影平面并对齐工作平面。 | 视图切为无透视畸变平/立面 | 可与 `4View` 联动；⚙️ 网格兼容 |
| **`Perspective`** / 透视视图 / — | `Display > 视图导航与命名视图 > Ribbon: Display > View` | 无需选物 | Step 1：运行 `Perspective` → Step 2：切回标准 3D 透视相机视图。 | 显示近大远小 3D 空间视角 | 配合右键拖拽环绕；⚙️ 网格兼容 |
| **`NamedView`** / 命名视图管理 / `nv, views, bookmark` | `Display > 视图导航与命名视图 > ViewAnalyze > NamedView` | 无需选物 | Step 1：调整好汇报透视机位 → Step 2：运行 `NamedView`（`nv`）→ Step 3：保存名称、恢复历史机位或删除旧视角（可供 `BatchRenderNamedViews` 批量调用）。 | 列表显示并支持一键切镜 | 仅管理相机书签；⚙️ 网格兼容 |
| **`Turntable`** / 转盘环绕展示 / `orbit, spin` | `Display > 视图导航与命名视图 > ViewAnalyze > Turntable` | 无需选物；`(Speed=30)` | Step 1：运行 `Turntable Speed=30` → Step 2：相机绕场景中心匀速旋转演示方案形态 → Step 3：按 `Esc` 或再次执行停止。 | 持续平滑旋转视口预览 | `Esc` 立即停止；⚙️ 网格兼容 |

#### 11.2 显示模式

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Shaded`** / 着色模式 / — | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：点击或输入 `Shaded` → Step 2：以基础漫反射光照 + 清晰结构边线显示模型（日常建模主力模式）。 | 实体带明暗与黑/细棱线 | 随时切换零副作用；⚙️ 网格兼容 |
| **`Wireframe`** / 线框模式 / — | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Wireframe` → Step 2：隐藏所有着色面片，仅绘制轮廓边、曲线与等参线，便于点选内部构件与检查拓扑。 | 纯线条通透显示 | 随时切回 `Shaded`；⚙️ 网格兼容 |
| **`Ghosted`** / 半透明模式 / — | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Ghosted` → Step 2：所有体块变为半透明玻璃质感，可同时看清表面关系与内部结构/柱网/核心筒。 | 半透明着色 + 清晰边界线 | 随时切换；⚙️ 网格兼容 |
| **`XRay`** / X 光穿透模式 / — | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `XRay` → Step 2：绘制全部前后遮挡棱边且面片弱化显示，排查内部冲突与重合体块。 | 内部所有结构线完全可见 | 随时切换；⚙️ 网格兼容 |
| **`Rendered`** / 渲染预览模式 / — | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Rendered` → Step 2：启用 PBR 材质、环境光、灯光阴影与太阳角度实时着色。 | 接近成图的实时光影画面 | 随时切换；⚙️ 网格兼容 |
| **`Arctic`** / 白模光影模式 / `WhiteModel` | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Arctic`（`WhiteModel`）→ Step 2：忽略材质与线框，以纯白石膏模型 + 柔和环境闭塞（AO）表现纯粹空间体量。 | 高级建筑竞赛白模氛围 | 随时切换；⚙️ 网格兼容 |
| **`Technical`** / 技术工程图模式 / `Tech` | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Technical` → Step 2：实时以轮廓线、折痕线与消隐虚线风格呈现模型（无需先 Make2D 即可查看图纸效果）。 | 白底/浅底工程制图线条感 | 随时切换；⚙️ 网格兼容 |
| **`Pen`** / 钢笔手绘模式 / `Sketch` | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Pen`（`Sketch`）→ Step 2：模拟纸面黑白钢笔草图线稿质感，适合概念汇报。 | 黑白手绘线条表现 | 随时切换；⚙️ 网格兼容 |
| **`Concept`** / 概念模式 / `ConceptModel` | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Concept` → Step 2：开启轻量概念渲染与柔光投影风格，快速出方案评审截图。 | 暖灰柔和建筑概念色调 | 随时切换；⚙️ 网格兼容 |
| **`Monochrome`** / 单色模式 / `Mono` | `Display > 显示模式 > Ribbon: Display > Display Mode` | 无需选物 | Step 1：运行 `Monochrome`（`Mono`）→ Step 2：全场景统一为柔和单色灰阶+细线轮廓，强调形体比例。 | 克制的灰阶线条建筑图 | 随时切换；⚙️ 网格兼容 |

#### 11.3 工作平面与剖切视图

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`CPlane`** / 设置工作平面 / — | `Display > 工作平面与剖切视图 > 命令行` | `(Name=Top, Normal=0,0,1, Origin=0,0,0)` | Step 1：运行 `CPlane`（亦可用 `CPlane3Pt` / `CPlaneObject` / `CPlaneWorldTop` 等）→ Step 2：定义新原点与法向 → Step 3：切换后续绘图与矩形/圆弧默认工作平面。 | 栅格与红绿轴线实时迁移到新平面 | 用 `CPlanePrevious` 或 `CPlaneWorldTop` 复位；⚙️ 网格兼容 |
| **`AutoCPlane`** / 自动贴面工作平面（V9） / `AutoCPl` | `Display > 工作平面与剖切视图 > Ribbon: New in V9` | `(FaceIndex=-1)` | Step 1：开启 `AutoCPlane`（`AutoCPl`）→ Step 2：点击或悬停倾斜屋面/立面 → Step 3：工作平面自动对齐该面法向，直接绘制窗洞/幕墙无需手动设 CPlane。 | 栅格自动贴合选中倾斜平面 | 再次运行或切回 `Top` 关闭；⚙️ 网格兼容 |
| **`ClippingPlane`** / 实时剖切面 / `clip, sectioncut` | `Display > 工作平面与剖切视图 > ViewAnalyze > ClippingPlane` | `(Point=0,0,0, Normal=0,0,1)` | Step 1：运行 `ClippingPlane Point=0,0,1.5 Normal=0,0,1` → Step 2：在任意视口实时剖开建筑内部查看空间关系 → Step 3：可移动或旋转剖切面动态浏览。 | 剖切一侧实时透明隐藏并保护框选 | 删除剖切面即恢复完整模型；⚙️ 网格兼容 |
| **`ClippingSections`** / 命名剖切截面（V9） / `ClippingSection` | `Display > 工作平面与剖切视图 > ViewAnalyze > ClippingSections` | `(Origin, Point, Normal, Axis=z, Position=0, Flip=false, Name=)` | Step 1：运行 `ClippingSections Name=A-A Axis=y Position=5` → Step 2：创建可命名、可翻转方向的施工剖切基准（供 `ClippingDrawings` 生成联动 2D 剖面图）。 | 视口实时剖切并记录剖面元数据 | 支持 `Flip=true` 反向剖视；🟡 接线中 |

---

### 12. `Blueprint & AI 参数与智能`（2 个二级小类）

#### 二级小类总览表

| 编号 | 二级小类 | 职责说明 | 对应左侧栏 / Ribbon 入口 | 核心覆盖命令 |
| :---: | :--- | :--- | :--- | :--- |
| 12.1 | 参数化蓝图 | 蓝图图编译运行、打开 Grasshopper 节点编辑器及播放器 | `Ribbon: Blueprint > Graph` | `Build`, `Grasshopper`, `GrasshopperPlayer`, `GH2` |
| 12.2 | AI 辅助建模 | TOMO3D 原生 AI 助手（自然语言建模、检查与方案辅助） | `Ribbon: Standard > File & Options` / `New in V9` | `TomoAI` |

#### 12.1 参数化蓝图

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Build`** / 编译并执行蓝图 / `Compile, B` | `Blueprint & AI > 参数化蓝图 > Ribbon: Blueprint > Graph` | 无需选物；快捷键 **`Ctrl+B`** | Step 1：在蓝图节点图中调整滑杆/连线 → Step 2：按 `Ctrl+B` 或运行 `Build`（别名 `B`）→ Step 3：编译参数化节点图并将生成几何实时推送至主视口。 | 视口刷新蓝图生成体量并报告编译耗时 | 报错时高亮错误节点不破坏现有几何；⚙️ 网格兼容 |
| **`Grasshopper`** / 打开参数化编辑器 / `Blueprint, gh` | `Blueprint & AI > 参数化蓝图 > Ribbon: Blueprint > Graph` | 无需选物 | Step 1：运行 `Grasshopper`（别名 `gh` / `Blueprint`）→ Step 2：打开节点流编辑器面板 → Step 3：创建/连接几何与参数节点并配合 `Build` 运行。 | 展开蓝图面板与主视口联动 | 随时折叠面板；⚙️ 网格兼容 |
| **`GrasshopperPlayer`** / 参数化快速播放 / — | `Blueprint & AI > 参数化蓝图 > 命令行` | 无需选物 | Step 1：运行 `GrasshopperPlayer` → Step 2：以命令行简化提问方式直接运行已有参数化定义，无需打开完整画布。 | 按输入参数即时输出几何结果 | `Esc` 取消当前参数流；⚙️ 网格兼容 |
| **`GH2`** / Grasshopper 2 工作台 / — | `Blueprint & AI > 参数化蓝图 > 命令行` | 无需选物 | Step 1：运行 `GH2` → Step 2：切换至新一代参数化工作流入口。 | 打开 GH2/蓝图视图 | 关闭面板退出；⚙️ 网格兼容 |

#### 12.2 AI 辅助建模

| 命令 / 中文名 / 别名 | 大类 > 小类 > 左侧栏入口 | 选物顺序 & 命令行括号选项 | 详细分步操作流程（Step 1 → 结束） | 实时预览效果 | 确认 / 取消 / 撤销 & 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`TomoAI`** / TOMO3D AI 建模助手 / `AI, Tomo3DAI, Tomo, 图谋AI` | `Blueprint & AI > AI 辅助建模 > Ribbon: Standard & New in V9` | 可选预选上下文对象；`(Prompt=)` | Step 1：运行 `TomoAI`（支持旧宏兼容别名）打开助手，或直输 `TomoAI Prompt="生成一座 3 层 18×12m 的悬挑美术馆体量"` → Step 2：AI 解析需求并编排命令/参数化蓝图 → Step 3：在视口审阅结果并确认保留或撤销。 | 实时流式展示执行步骤与视口几何变动 | 可随时 `Ctrl+Z` 回退 AI 修改；⚙️ 网格兼容 |

---

## 第 3 篇：全库 1,089 条注册命令归属总映射规则（附录）

### 3.1 19 个原始分类 → 12 标准大类全量归属表（零孤儿）

> 基线：`main`（`c8d212b`）下 `commands.ts` 共注册 **1,089** 条命令（覆盖 19 个原始 `RhinoCommandCategory`）。所有未在第 2 篇逐条展开的命令，均按以下确定性规则归入对应标准页签与二级小类，**零遗漏、零孤儿**：

| # | 原始分类 (`commands.ts`) | 数量 | 主归属标准大类 | 跨类拆分规则（按命令语义精确分流） | 代表性已归档命令 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| 1 | **`Curve`** | **111** | `Curve 曲线` | 全部归入 `2.1 基础绘制 / 2.2 自由与参数曲线 / 2.3 曲线编辑与提取`；其中 `ExtrudeCrv*` 在 Ribbon 上同时提供 `Curve > Solid From Curve` 快捷入口 | `Point`, `Line`, `Polyline`, `Circle`, `Arc`, `ArcCenter`, `Rectangle`, `Polygon`, `Ellipse`, `Helix`, `InterpCrv`, `Offset`, `Fillet`, `Chamfer`, `Extend`, `Project`, `Pull`, `DupEdge`, `DupBorder`, `Rebuild`, `InflateCrv`, `StretchCrv` |
| 2 | **`Solid`** | **145** | `Solid 实体`（主） / `Surface 曲面` / `Mesh 网格` | ① `Mesh*` / `ExtrudeMesh` / `ShrinkWrap` → **`Mesh 网格`**；② `Plane / SrfPt* / EdgeSrf / PlanarSrf / Loft / DevLoft / Sweep* / NetworkSrf / Patch / Revolve / RailRevolve / ExtrudeSrf / OffsetSrf / FilletSrf / ChamferSrf / BlendSrf / MatchSrf / MergeSrf / FitSrf / FlattenSrf / ExtendSrf / UnrollSrf / Untrim / Drape / Ribbon / TweenSurfaces` → **`Surface 曲面`**；③ `Join` → **`Curve / Standard`**；④ 其余图元、推拉、开洞、边倒角、抽壳、建实体及 `exactV2` 专用体命令（`OffsetFace` / `OffsetSolid` / `CutOpening`）→ **`Solid 实体`** | `Box`, `Cylinder`, `Sphere`, `Cone`, `Torus`, `Pyramid`, `Tube`, `Slab`, `PushPull`, `Inset`, `FilletEdge`, `ChamferEdge`, `BlendEdge`, `Shell`, `WireCut`, `Cap`, `CreateSolid`, `MakeHole`, `CutOpening`, `OffsetFace`, `OffsetSolid`, `MergeAllCoplanarFaces` |
| 3 | **`Boolean`** | **14** | `Solid 实体`（`4.3 布尔运算`） | `MeshBoolean*` 同时在 `Mesh` 面板暴露入口；`CurveBoolean` / `Planar*` 服务 2D 轮廓布尔；其余全部归 **`Solid > 4.3 布尔运算`** | `BooleanUnion`, `BooleanDifference`, `BooleanIntersection`, `BooleanSplit`, `Boolean2Objects`, `CurveBoolean`, `PlanarUnion`, `PlanarDifference`, `PlanarIntersection`, `MeshBooleanUnion`, `MeshBooleanDifference`, `MeshBooleanIntersection`, `MeshBooleanSplit`, `DoorwayDifference` |
| 4 | **`SubD`** | **57** | `SubD 细分` | `SelSubD` 亦在 `Standard > 1.2 选择与过滤` 镜像显示；`ToMesh / QuadRemesh` 亦在 `Mesh > 6.2` 联动；其余 57 条全数归 **`SubD 细分`** | `SubDBox`, `SubDSphere`, `SubDCylinder`, `SubDTorus`, `SubDPlane`, `SubDExtrude`, `SubDInset`, `SubDBevel`, `SubDReflect`, `SubDTab`, `CreaseSubDEdge`, `Bridge`, `Knife`, `InsertEdge`, `FillSubD`, `SoftTransformSrf`, `MultiPipe`, `Elmo`, `ToNURBS`, `ToSubD`, `ToMesh`, `QuadRemesh` |
| 5 | **`Edit`** | **166** | `Standard 标准与编辑`（主） / `Mesh 网格` / `Curve 曲线` | ① `MeshRepair / RepairMesh / FillMeshHoles / ReduceMesh / Weld / Unweld / AlignMeshVertices / ExtractMeshFaces` 等网格修复类 → **`Mesh > 6.3`**；② `Trim / Split / InsertControlPoint / ControlPoint*` 等曲线/曲面修剪控制点编辑 → **`Curve > 2.3`**；③ `EndSnap / NearSnap / PointSnap / MidPoint / CenterSnap / IntSnap / PerpSnap / TanSnap / QuadSnap / Ortho / Planar / SmartTrack` 等辅助开关 → **`Display > 辅助/工作平面`（详见第 1.7 节）**；④ 剪贴板、历史记录、点编辑、对象属性编辑等其余命令 → **`Standard > 1.4 基础编辑与撤销`** | `Cut`, `CopyToClipBoard`, `CopyToClipboardAt`, `Paste`, `Trim`, `Split`, `PointsOn`, `PointsOff`, `RecordHistory`, `PurgeHistory`, `Weld`, `Unweld`, `ReduceMesh`, `FillMeshHoles`, `MeshRepair`, `EndSnap`, `MidPoint`, `CenterSnap` |
| 6 | **`Transform`** | **51** | `Transform 变换与阵列` | `Undo / Redo / Delete` 同步镜像至 **`Standard > 1.4`**；`Explode` 同步镜像至 **`Curve > 2.3`**；其余全部归 **`Transform 变换与阵列`** | `Move`, `Copy`, `Rotate`, `Rotate3D`, `Scale`, `Scale1D`, `Scale2D`, `ScaleNU`, `Mirror`, `Orient`, `Align`, `Distribute`, `SetPt`, `Twist`, `Bend`, `Taper`, `Stretch`, `Shear`, `Flow`, `FlowAlongSrf`, `Array`, `ArrayLinear`, `ArrayPolar`, `ArrayCrv`, `Undo`, `Redo`, `Delete`, `Explode` |
| 7 | **`File`** | **62** | `Standard 标准与编辑`（`1.1 文件与工程`） | `ViewCaptureToFile`（及截图/打印导出变体）同步归 **`Render > 10.2 材质贴图与出图`**；`ExportOBJ / ExportSTL / ExportPLY` 同步在 `Mesh > Export` 提供入口；其余全数归 **`Standard > 1.1`** | `New`, `Save`, `SaveAs`, `Import`, `ImportCAD`, `ImportDXF`, `ExportSTEP`, `Export3DM`, `ExportNative3DM`, `ExportSKP`, `ExportDXF`, `ExportOBJ`, `ExportSTL`, `ExportIGES`, `ExportPLY`, `ExportSVG`, `ExportPDF`, `ViewCaptureToFile` |
| 8 | **`Select`** | **98** | `Standard 标准与编辑`（`1.2 选择与过滤`） | 全数 98 条选择与过滤命令归 **`Standard > 1.2 选择与过滤`**（包括 `SelOpen*/SelClosed*/SelBadObjects/SelColor/SelLayer/SelDup/SelWindow/Lasso` 等） | `SelAll`, `SelNone`, `SelLast`, `SelPrev`, `Invert`, `InvertSubObjects`, `SelWindow`, `Lasso`, `SelPt`, `SelCrv`, `SelLine`, `SelPolyline`, `SelSrf`, `SelPolysrf`, `SelMesh`, `SelLayer`, `SelDup` |
| 9 | **`Visibility`** | **32** | `Standard 标准与编辑`（`1.3 可见性与锁定`） | 全数 32 条隐藏/显示/孤立/锁定/图层状态命令归 **`Standard > 1.3`** | `Hide`, `Show`, `ShowSelected`, `Isolate`, `Unisolate`, `HideSwap`, `Lock`, `Unlock`, `UnlockSelected`, `LockSwap`, `LayIso`, `LayUniso`, `ChangeLayer`, `CopyToLayer` |
| 10 | **`Group`** | **7** | `Standard 标准与编辑`（`1.5 组织与图块`） | 全数 7 条编组命令归 **`Standard > 1.5`** | `Group`, `Ungroup`, `AddToGroup`, `RemoveFromGroup`, `SelGroup`, `SetGroupName`, `UngroupAll` |
| 11 | **`Block`** | **16** | `Standard 标准与编辑`（`1.5 组织与图块`） | 全数 16 条图块命令归 **`Standard > 1.5`** | `Block`, `Insert`, `ExplodeBlock`, `BlockManager`, `SelBlockInstance`, `BlockEdit`, `BlockResetScale`, `AddObjectsToBlock`, `CreateUniqueBlock`, `ReplaceBlock`, `ExportLinkedBlocks` |
| 12 | **`CPlane`** | **16** | `Display 显示与视图`（`11.3 工作平面与剖切视图`） | 全数 16 条工作平面命令归 **`Display > 11.3`** | `CPlane`, `CPlaneWorldTop`, `CPlaneWorldFront`, `CPlaneWorldRight`, `CPlane3Pt`, `CPlaneOrigin`, `CPlaneObject`, `CPlanePrevious`, `CPlaneNext`, `NamedCPlane`, `AutoCPlane`, `RemapCPlane`, `MPlane`, `AutoAlignCPlane` |
| 13 | **`Analysis`** | **72** | `Analysis 分析与量测` | 全数 72 条量测、曲面连续性、质心与拓扑核查命令归 **`Analysis 分析与量测`**（含 `exactV2` 专用 `MassProperties`） | `What`, `Distance`, `Length`, `Angle`, `Area`, `Volume`, `MassProperties`, `BoundingBox`, `Radius`, `Diameter`, `AreaCentroid`, `VolumeCentroid`, `Check`, `ShowEdges`, `Zebra`, `EMap`, `DraftAngle`, `CurvatureGraph`, `Dir`, `GlobalEdgeContinuity`, `GCon` |
| 14 | **`View`** | **71** | `Display 显示与视图`（`11.1` 与 `11.3`） | 相机、缩放、标准视角、命名视图与转盘归 **`Display > 11.1`**；`ClippingPlane`、`ClippingSections` 及剖切视口管理归 **`Display > 11.3`** | `ZoomExtents`, `ZoomSelected`, `Zoom`, `ZoomTarget`, `4View`, `Top`, `Front`, `Right`, `Perspective`, `Bottom`, `Back`, `Left`, `Isometric`, `NamedView`, `Turntable`, `ClippingPlane`, `ClippingSections` |
| 15 | **`Display`** | **33** | `Display 显示与视图`（`11.2 显示模式`） | `Sun`（日照/太阳研究）同时归 **`Render > 10.1 灯光与太阳`**；`Grid / Snap / Ortho` 为视口辅助开关；其余全部归 **`Display > 11.2`** | `DisplayModes`, `Shaded`, `Wireframe`, `Ghosted`, `XRay`, `Rendered`, `Arctic`, `Technical`, `Pen`, `Artistic`, `Monochrome`, `Concept`, `Sun`, `Grid`, `Snap` |
| 16 | **`Drafting`** | **81** | `Drafting 制图与标注` | 全数 81 条标注、注释、填充、投影出图、剖切出图与布局打印命令归 **`Drafting 制图与标注`**（含 `Make2DSVG` / `Make2DDXF`） | `Dim`, `DimAligned`, `DimRotated`, `DimAngle`, `DimRadius`, `DimDiameter`, `DimOrdinate`, `DimCurveLength`, `Leader`, `Text`, `Dot`, `Hatch`, `Make2D`, `Make2DSVG`, `Make2DDXF`, `Contour`, `Section`, `Silhouette`, `ClippingDrawings`, `ExtractClippingSections`, `ExtractClippingSlices`, `UpdateClippingDrawings`, `Layout`, `Detail`, `PrintPreview` |
| 17 | **`Render`** | **51** | `Render 渲染与灯光` | 全数 51 条灯光、材质、纹理映射、渲染与批量渲染命令归 **`Render 渲染与灯光`** | `PointLight`, `Spotlight`, `DirectionalLight`, `LinearLight`, `RectangularLight`, `Lights`, `SelLight`, `ClearLights`, `SetMaterial`, `ApplyBoxMapping`, `ApplyPlanarMapping`, `ApplyCylindricalMapping`, `ApplySphericalMapping`, `ApplySurfaceMapping`, `BatchRenderNamedViews` |
| 18 | **`AI`** | **1** | `Blueprint & AI 参数与智能`（`12.2`） | 全数归 **`Blueprint & AI > 12.2 AI 辅助建模`** | `TomoAI` |
| 19 | **`Blueprint`** | **5** | `Blueprint & AI 参数与智能`（`12.1`） | 全数归 **`Blueprint & AI > 12.1 参数化蓝图`** | `Build`, `Grasshopper`, `GrasshopperPlayer`, `GrasshopperPlugInList`, `GH2` |
| **合计** | **19 个原始分类** | **1,089** | **12 大类 × 38 二级小类** | **校验：111+145+14+57+166+51+62+98+32+7+16+16+72+71+33+81+51+1+5 = 1,089（孤儿数 = 0）** | **第 2 篇逐条精讲覆盖 200+ 条建筑高频核心命令** |

### 3.2 `exactCatalog`（Rust v2 精确模式）与源码命名勘误备忘

为避免工程对接与宏脚本编写产生歧义，以下差异已在 `main`（`c8d212b`）源码中实测确认：

1. **`exactV2` 独立增补命令（`commands.ts:2638-2674`）**：
   - 独立精确体/分析：`OffsetFace`、`CutOpening`、`OffsetSolid`、`MassProperties`。
   - 精确曲线族：`NurbsCurve`、`Offset2D`、`Trim2D`、`Fillet2D`、`Chamfer2D`、`JoinCurves`。
   - 高级精确加工族：`FilletEdgeChain`、`VariableFilletEdge`、`ShellWithOpenings`、`SplitHeightfieldByPlane`、`DoorwayDifference`、`ExportNative3DM`、`Make2DSVG`、`Make2DDXF`。
2. **精确模式 `explicitOnly` 行为差异**：在 `exactV2` 文档上下文中，`Box / Cylinder / Sphere / Cone / Line / Polyline / Rectangle / Circle / Arc / Revolve / Split / Rotate / Rotate3D / Scale / Scale1D / Scale2D / ScaleNU / Mirror / PushPull / MoveEdge / FilletEdge / ChamferEdge / Shell / Angle / Length / Make2D / ExportSTEP / Export3DM` 均不静默填充默认尺寸，命令行选项仅作提示；未给全必填参数时拒绝猜测创建。
3. **大小写与别名核实**：
   - `CopyToClipBoard`：目录内 `name` 第 10 位为大写 `B`（命令行查找不区分大小写）。
   - `CreaseSubDEdge`：主名称为 `CreaseSubDEdge`，`SubDCrease` 为其别名。
   - `ScaleNU`：`Scale3D` 为 `exactV2` 专属追加别名（`extraAliases`）。
   - `TomoAI`：旧历史宏别名 `openrhinoai`、`mikirhino`、`rhinoai` 均会在 `findCatalogSpec` 内部静默重定向至 `tomoai`，对外文档统一推荐 `TomoAI`。
4. **Ribbon 13 Tab 与 PRD 12 大类映射关系**：`toolbarConfig.ts` 现行 `RIBBON_TABS` 含 `New in V9` 独立页签；本文档及 `TOMO3D-UI-IA-PRD.md` 标准 12 大类体系将 `New in V9` 下命令按职责并入对应大类（`Elmo / InflateCrv / StretchCrv` → `Curve`，`FillSubD / SoftTransformSrf / QuadRemesh` → `SubD`，`ShrinkWrap` → `Mesh`，`GlobalEdgeContinuity` → `Analysis`，`AutoCPlane / ClippingSections` → `Display`，`ClippingDrawings` → `Drafting`，`TomoAI` → `Blueprint & AI`，`Concept / BatchRenderNamedViews` → `Render` / `Display`）。
