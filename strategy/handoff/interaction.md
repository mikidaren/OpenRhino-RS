# 建筑师操作验收 · 给 Neon

[派工入口](README.md) · [雪汀冰场操作单](https://github.com/mikidaren/OpenRhino-RS/blob/81a809876383cd2b573a2322c13060ba19b502e3/docs/SONGHUA_ICE_HALL.md) · [案例 PR](https://github.com/mikidaren/OpenRhino-RS/pull/5) · [上一阶段标准层](editing.md#floor)

采用 Windows 桌面键鼠作为本轮参考。Rhino 熟练者与 SketchUp 熟练者分开观察。默认继续用现有 Rhino 操作习惯。SketchUp 的推断、导航和面推拉先独立记录，冲突时保留独立选项。团队只维护一套文档、捕捉、几何和历史记录。没有证据前先不新增模式切换 UI。

## Neon 每次只需取一节

1. 每个可独立回答的问题都能并行。按卡分解为参考操作、现有行为观察、实现、独立复核，给每个任务一个子编号。把已有的结果摘要给下游，切勿让所有模型重复扫描仓库。受限于可用免费资源和写入范围，项目不设置总并发或子代理数量上限。
2. 先写明用户的起始状态、手势和预期反馈。把原生说明或授权录屏作为依据。记录真实产品的版本、系统、鼠标或触控板、快捷键设置、单位和视图。下面的官方文档提供基准，Rhino 9 和具体 SketchUp 版本仍须独立观察。
3. 先记第一个不同的动作。比如同样已点基点，转动视图后预览消失，下一次左击重新选择。只改负责这一步的处理逻辑。禁止先加工具栏、弹窗、第二套命令系统或为了验收给案例对象写特例。
4. 验收分三列。**功能**核最终坐标、对象、历史和重开。**操作**核每次按键、鼠标按下/抬起、选区、提示、预览、焦点和确认次数。**独立使用**由未参与开发的熟练使用者执行未提示任务。任一列缺证据填待验。代理运行脚本、模拟按键或观看截图不能代填第三列。

## U1

**先处理单位与输入焦点。** 在 Entry 和命名视图 04 选 P02。目标是将中间导向板沿世界 X 正向移动 300 mm。分别在 mm、m 两种文档单位下操作，记录状态栏、方向、裸数、带单位输入、尺寸回读和结果 X。目标 X=3.9 m。另验负方向、无效输入、撤销以及重复命令。预览和确认必须一致。改变显示单位不得改变已存在的物理尺寸。

源码线索为 [CommandBar](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/components/CommandBar.tsx#L232-L243) → [App](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L3273-L3287) → [交互文本](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/rhino/interactive.ts#L1015-L1049)及[直接距离](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/rhino/interactive.ts#L1126-L1171)。当前该路径直传文本，直接距离用世界坐标计算。检查其他入口是否提前换算，避免重复换算。选定长度、角度、比例、数量四种值的解析位置，先覆盖 Move、Copy、ExtrudeCrv、Distance。相对坐标和已有脚本的单位约定分开处理。缺少参考行为时明确提示，不猜数值。

## U2

**选择与误选恢复。** 从 Entry、04 开始。单选 P02，追加 P01，移除 P02。框住 P01、擦过 P02，用同一矩形反方向再框一次。记录完全包含与相交的差异。在玻璃、竖梃、导向板重叠处重复，确认用户能恢复误选，锁定和隐藏对象不可误入。选区变化核对 V1 的顶点缓冲计数。入口为 `components/Viewport3D.tsx` 的 marquee 和命中处理、`App.tsx` 的 handleSelectMeshes 与 handleSelectCurves。参照 [Rhino 选择](https://docs.mcneel.com/rhino/8/help/en-us/commands/selection_commands.htm)。

## U3

**Move 与连续 Copy。** 用 Entry、04 分别做预选后执行和执行后选择。对照每一步提示、选基点、正交方向预览、输入、实际提交、重新进入时的选择。复制时沿正 X 从同一个基点分别放到两个目标，结束后不多产生一份。再在选基点后、已有一个副本后分别取消，区分已提交的副本和未确认预览。与原生录屏核对历史项粒度，保留源物件。与 S2、D3 共享一位集成人。

读 `rhino/interactive.ts` 的 applyInteractivePoint、finishInteractiveSession、`App.tsx` 的 applyInteractiveOutcome。对照 [Move](https://docs.mcneel.com/rhino/8/help/en-us/commands/move.htm)、[Copy](https://docs.mcneel.com/rhino/8/help/en-us/commands/copy.htm) 和 [SketchUp 移动](https://help.sketchup.com/en/sketchup/moving-entities-around)。不同软件分开记，不能把两种相互冲突的快捷键都绑到默认输入。

## U4

**命令中途导航。** P02 已选，Move 已取基点。透视视图中转动、平移、滚轮缩放，再回到原来的目标继续放置。再从顶视图做一轮。记录右键短击和拖动的区别、光标锚点、是否意外结束命令。SketchUp 路径另查按住中键临时环绕、释放后继续当前工具。记录实际帧时和焦点丢失次数。入口为 `Viewport3D.tsx` 的 pointer 和 wheel 事件、`viewport/cameraController.ts`。参考 [Rhino 快捷键](https://docs.mcneel.com/rhino/8/help/en-us/user_interface/shortcuts.htm) 和 [SketchUp 视图](https://help.sketchup.com/en/sketchup/viewing-model)。

## U5

**数值、重复与取消。** 在命令栏、视口、属性输入框和中文输入法组合态分别操作 Enter、空格、Esc、右键短击。先点工具再直接打数字，查是否必须回命令栏点一下。记录连续重复 Move、正在输入文本和框选中途取消的差异。单次键入只由一处消费，不能既确认又重复、误删物件或撤销上一步已完成工作。查 `components/CommandBar.tsx`、`App.tsx` 中 repeatLast、escape 以及键盘事件。对照 [Rhino 修饰键](https://docs.mcneel.com/rhino/8/help/en-us/user_interface/keyboard%20modifiers.htm)。

## U6

**拉伸和推拉。** Grid、Top 中南广场有 6 × 3 m 闭合轮廓。Rhino 路径验 ExtrudeCrv 的正负方向、实体选项、输入曲线保留、150 mm 高度与撤销。SketchUp 路径先建立可识别的面，再做面预高亮、沿法线拖动、精确改值和撤销。没有可推拉的面就记录不支持。入口为 `rhino/interactive.ts` 的 ExtrudeCrv 和 `App.tsx` 的 handleSubObjectPushPull。对照 [Rhino 曲线挤出](https://docs.mcneel.com/rhino/8/help/en-us/commands/extrudecrv.htm) 与 [SketchUp 推拉](https://help.sketchup.com/en/sketchup/pushing-and-pulling-shapes-3d)。

## U7

**真实专业变更。** 题目只说“找到穿过 07 轴木拱的拟建送风段，下调 600 mm，保持屋架、灯桥和既有风管不动，交一份能重新打开的副本”。观察第一次找视图、隔离、误选、改高程、复核净距和恢复全馆。第二轮才提示 Coord 与视图 06。核对 M03 底/顶标高由 8.8/9.4 m 变为 8.2/8.8 m，局部目标净距约 139 mm。Full 会隐藏待协调样段，重开后恢复 Coord 再看。不得用隐藏代替解决碰撞。入口为图层面板、命名视图、Move、What、保存及重开。

## U8

**独立使用和回归。** 各邀请一位熟练操作者完成入口改图和专业变更，明确其惯用软件。先在惯用软件用等价尺寸的简单构件记录动作，再在 TOMO3D 中只给目的和交付物。不能给按钮路径、快捷键提示或预录宏。记录首个停顿、误选、找命令、取消重来、求助、总时间、结果误差。再换一块板或相反方向复做。经许可录制时只保留最短脱敏片段。没有人参加就保持待验，不虚构满意度或结论。

**最低放行要求**　关键任务没有尺寸错误、改错目标、静默丢失或意外提交。两类使用者分别报告是否能无提示独立完成。同一人在惯用软件和 TOMO3D 的差异只说明该次观察。先修导致错误结果或必须求助的第一处偏差，再处理多余点击和耗时。

**六行回执**　① 卡号、目标版本、平台、参考软件及版本　② 起始视图和任务　③ 期望动作、实际动作、首处差异　④ 文件与符号、改动范围、回退　⑤ 功能 / 操作 / 独立使用三项证据及待验项　⑥ 额外动作、误选、求助、用时和下一项。只贴差异及证据位置。
