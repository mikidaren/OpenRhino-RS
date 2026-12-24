# TOMO3D Internal Beta 15-Minute Architect QA Script (`v0.4.0-beta.1`)

> 面向内部测试与 DOT3 A 组 Playwright 红军验收的统一 15 分钟端到端剧本。必须针对**已部署正式包或本地真实构建**在真实浏览器/桌面端执行，**严禁以单测或源码字符串匹配替代**。连续 3 轮全部 6 个阶段无 P0 阻断项通过，即达到 `v0.4.0-beta.1` 封闭内测准出标准。

**测试场景**：从零搭建一栋 **3 层概念小楼（含轴网、核心筒/墙体、门窗洞、坡/曲屋面、图块柱网）**，完成存盘恢复、`.3dm` 往返与二维出图。

---

## Stage 1 · 图层与工作平面准备（Layers & CPlane）
- [ ] 新建 4 个自定义图层：`Grid`、`Walls`、`Slabs`、`Roof`，分别为其改色并切换 `Grid` 为当前活动图层。
- [ ] 切换 `Top` / `Front` / `Right` / `Perspective` / `4View` 视口，确认网格线、视图标签与 `Ctrl+Alt+W/S/R/G/X` 显示模式正常不白屏。
- [ ] 在非 Default 活动图层下创建物件，确认不触发任何“必须在 Default 图层”或无效拒绝提示。

## Stage 2 · 多视图二维轮廓与基础体量（Multi-View Curves & Primitives）
- [ ] 在 `Top` 与 `4View` 中用 `Line`、`Polyline`、`Rectangle`、`Circle`、`Arc`、`Curve` / `InterpCrv` 绘制轴网与首层平面轮廓（裸命令按 `Space` 直接进入拾点，无误塞空格）。
- [ ] 单点左键可选中任意直线、多段线与曲线，选后即时高亮黄色，按 `Esc` 立即取消并恢复原色。
- [ ] 切换 `Walls` 层，用 `Box`、`ExtrudeCrv`（含 `BothSides`）生成外墙与柱体；验证 `Offset`（含 `BothSides` 与 `Distance = 0.24` 带空格写法）、`Fillet`、`Chamfer`、`Trim`、`Split`、`JoinCurves`。

## Stage 3 · 实体编辑、曲面、布尔与子物件操作轴（Solids, Surfaces, Booleans & Gumball）
- [ ] 用 `BooleanDifference` / `BooleanUnion`（含 N ≥ 2 个体块预选或二阶段点选，确认第二体块高亮）在墙体开设门窗洞口。
- [ ] 用 `PushPull`（含正交/四视图及 Rhino 模式按 `P`）推拉调整墙体与露台尺寸，确认实时幽灵预览、无 3 秒超时闪退。
- [ ] 用 `Ctrl+Shift` 点选实体面/边，确认子物件 Gumball 正常显示并可拖拽或点击输数值；操作完成后原选区不异常清空或卡死。
- [ ] 切换 `Roof` 层，用 `SrfPt`（含真三维空间拾点）、`Loft`（确认方向/样式门禁）、`Sweep1`（确认未按 Enter 不提前写入）生成屋面。

## Stage 4 · 多模态变换、阵列、图块与连续撤销（Transforms, Arrays, Blocks & Undo）
- [ ] 对实体、曲线、点及多选集合分别执行 `Move`（含 `600mm` 毫米输入）、`Copy`（连续多目标放置）、`Rotate` / `Rotate3D`、`Mirror`、`Scale1D`（3 点完整逻辑）、`Align`、`ArrayLinear` 与 `ArrayPolar`（任意角度/数量）。
- [ ] 创建 `Block` 定义并验证首个实例原子生成；验证 `Group` / `Ungroup`、`Hide` / `Show`、`Lock` / `Unlock`、`LayIso` 与 `ZS` / `ZE` 视口聚焦。
- [ ] 连续执行至少 5 次 `Undo`（`Ctrl+Z`）与 3 次 `Redo`（`Ctrl+Y`），确认几何、拓扑 ID、图层与选区状态完全一致（撤回后再做布尔/编辑不报旧 ID 错）。

## Stage 5 · 存盘、刷新恢复与原生 `.3dm` 往返（Persistence & 3DM Round-Trip）
- [ ] 在含自定义图层与多构件的工程中执行 `Save`，确认不报 `checkpoint 未准备` 且保留文件名。
- [ ] 刷新浏览器页面，验证本地自动保存/手动重新打开 `.tomo3d.json` 完整恢复模型与图层。
- [ ] 执行原生 `.3dm` 导出，清空或冷启新会话后重新导入该 `.3dm` 文件，确认几何体、图层与对象身份 `100%` 可读可编辑。

## Stage 6 · 建筑出图与外部交换（Make2D & Export）
- [ ] 对当前小楼执行 `Make2D`（Top/Front），导出 `DXF` / `SVG` / `PDF` 与 `STEP`，确认无空文件、单位一致（mm/m 清晰标明）。
- [ ] 导入一份真实平面 `DXF`，确认走 Rust 原生路径（不静默退回 legacy curves）且尺寸正确。

---

## 判定规则（Pass / Fail Gate）
- **任何 P0 阻断**（崩溃白屏、无法选中/取消选中、无法存盘、自有 3DM 导不出或导不回、未确认提前写入、非法拒绝合法建模动作）→ **本轮打回，必须修完重测**。
- 每次测试在 PR 描述或测试记录中写明：测试 commit、浏览器/系统环境、耗时、6 阶段逐项结果与截图/失败复现步骤。
