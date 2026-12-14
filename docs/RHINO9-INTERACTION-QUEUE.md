# TOMO3D × Rhino 9｜操作验收队列

基线 #471。以下是待回放任务，不是通过报告。先跑墙体建模，再跑移层和右键分区。中英文界面分开记录。

## 从清单到行为

1. 读取 [历史矩阵](rhino9_command_matrix.csv)（UTF-8 BOM，962 条），按 `Domain → Toolbar_EN → No` 分组，保留原始 Command、两个 OpenRhino 入口列及 Status。用 No 追踪，不把同名按钮、别名或「已对齐」视为执行证据。组合手势另记 G 编号，不计入命令通过数。
2. 每行分别追踪 Web 的[命令栏](../apps/desktop/src/components/CommandBar.tsx) → [分发](../apps/desktop/src/App.tsx) → 拾取/计算 → 文档提交，以及 Native 的桌面交互 → [Tauri](../apps/desktop/src-tauri/src/lib.rs) → 实际处理器。共享前端也要分平台回放。仅前端处理的手势注明无需原生调用；[CLI](../crates/openrhino-cli/src/scene/commands.rs) 和蓝图另列，不能抵扣桌面交互。
3. 记录 `No/G｜平台与构建 SHA｜入口及参数｜操作前选集｜逐步输入｜预期/实测｜证据路径｜结论`。结论限待测、缺入口、明确拒绝、部分、通过。按平台分别报可回放数和通过数。缺支持时说明卡在哪一步，拒绝无损也不算功能通过。

## 第一轮：八条回放及墙面扩展

共用场景：米制，World XY，透视视口。墙 A：X=0…6，Y=0…0.2，Z=0…3；另一墙 B 不参与编辑。两普通图层 A、B，A 为当前层；另备一条可选曲线。各例独立恢复起点。每个写入步骤先试 Esc，再重跑确认：取消不写入、不新增撤销；确认后一次 Undo 还原、Redo 重现，检查对象数、坐标、所属层、非目标对象和重开结果。纯导航和菜单不改模型历史。

| 编组 | 操作与验收条件 |
|---|---|
| 01 墙面 · 500/535/563 | `Polyline` 拾点时用 `OnSrf` 选墙 A 的 Y=0.2 面，移到边界外不可误落相邻面，取一点后解除约束。重跑改用 `POnSrf`，沿该面以 (X,Z)=(1,1)、(3,1)、(3,2)、(1,2) 闭合。查每点 Y=0.2，结束后下一命令不继承。只吸到世界 XY 或渲染三角形不算。 |
| 01a 墙面扩展 · G6 | 从 01 的矩形闭环开始，明确指定墙 A。按 [Gumball](https://docs.mcneel.com/rhino/9/help/en-us/commands/gumball.htm) 区分手柄：Move 只移动，Extrude 生成拉伸几何，Cut 仅出现于垂直曲线平面的轴（此例 Y）。拖 Cut 或点按输入距离。首版只验矩形贯通：从 Y=0.2 朝 −Y 扫掠 0.25 m，预览洞口，确认前模型不变，Esc 取消，重跑确认后墙 A 为 3.2 m³，Undo/Redo 各一步。反向、仅扫 0.1 m、从 Y=0.3 只扫 0.25 m 均未穿透，不得自动延长。另把 B 放在 A 后方，长拖扫过两墙也不得误切 B。Rhino 的开放曲线横切保留两侧，属分割，首版不支持时须明确拒绝。 |
| 02 开洞 · 407 | 选上例闭环 → `MakeHole` → 选墙 A → 沿面法线向内，Enter 贯穿。检查洞壁、闭壳、体积 3.2 m³，B 不变。另测开环与取消。历史矩阵标暂不可用；不能拿其他精确拉伸命令代替。 |
| 03 中键 · 502/G1 | Options → Mouse 分别配置最近命令、弹出工具栏、宏、视图操作。每种点按一次，拖动另测平移/旋转；检查仅触发所选动作。Esc 关闭弹层，重开核对设置。无配置入口或只有固定平移则记录差距。 |
| 04 快捷移层 · 90/92 | 预选 A 层普通对象和曲线 → `ChangeLayer` → B；不复制、不切换当前层。保持 A 当前，重选这两件 → `ChangeToCurrentLayer`，直接返回 A。再测无预选时的选取提示与 Esc。 |
| 05 图层分区 · 381/G2 | **状态栏图层弹窗**：无选集点 B 改当前层；重置后有选集点 B 仅移对象。右键状态栏图层入口打开 Layers；右键弹窗内 B 行分别试选该层对象、移动及复制。不要把面板行高亮当成移层。 |
| 06 对象与空白 · G3 | 在视口分别清空、选中对象，再右键按住超过所设延迟后释放，核对视口菜单与对象菜单。逐项检查目标、禁用理由和 Esc；不得同时重复命令。图层行、命令栏、工具条右键分别记录，不应透传视口。 |
| 07 视口 · G4 | 启用长按菜单且延迟非零。透视右拖旋转，Top 右拖平移；松开不得重复命令或开菜单。短按在可结束的折线中确认，空闲时重复上一条可重复命令。延迟设零另测：右击直接开菜单，不重复。 |
| 08 命令焦点 · G5 | 上一命令为 Box，键入 `Save`，不接受自动建议，按 Enter 只保存一次；重测焦点在命令栏时的右键文本菜单和视口右击。TOMO3D 验收约束：未提交文本、中文候选、菜单或拖动不能误触发旧 Box。Esc 后检查对象数。 |

Rhino 9 操作依据：[Object Snaps](https://docs.mcneel.com/rhino/9/help/en-us/user_interface/object_snaps.htm) · [MakeHole](https://docs.mcneel.com/rhino/9/help/en-us/commands/makehole.htm) · [Mouse](https://docs.mcneel.com/rhino/9/help/en-us/options/mouse.htm) · [Context Menu](https://docs.mcneel.com/rhino/9/help/en-us/options/context_menu.htm) · [Layer](https://docs.mcneel.com/rhino/9/help/en-us/commands/layer.htm)。示例坐标、事务检查和焦点防误触是本项目验收条件。
