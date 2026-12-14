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

## 首批行为核对｜Web

以下均为**部分验证**。回放步骤与已验证范围分列。浏览器证据限所列场景，不代表已部署或 Windows 桌面通过。

| 工作流与 Rhino 9 依据 | TOMO3D 回放 | 证据及边界 |
|---|---|---|
| 659 · [Scale1D](https://docs.mcneel.com/rhino/9/help/en-us/commands/scale1d.htm) 斜向构件 | 选普通构件，输入 `Scale1D 1,2,3 4,6,3 7,10,3`。再以裸命令依次拾取基点、参考点、目标点。 | #479 源码测试：三点文本得到轴 (0.6,0.8,0)、倍数 2，不复制；另测交互投影。[#487 构建](https://github.com/mikidaren/OpenRhino-RS/pull/487) 用 Top 云端实点：第二点后仍为 10×4×3 m，第三点确认后只有 X 延长（约 20.599 m）；撤销恢复，另测三点逐次输入使 X 恰为 20 m。斜向鼠标与文本尚未逐点对表。 |
| 01a · [Object Snaps](https://docs.mcneel.com/rhino/9/help/en-us/user_interface/object_snaps.htm) 贴面折线 | Ctrl+Shift 选中可编辑、无孔凸平面，从属性面板点「在面上画折线」。 | 云端 Chrome 五边山墙选面、闭合、撤销、重做、重开。误点邻墙不会落点，内三角边不吸附，凹墙不显示入口。贴面画线扩展不代表 MakeHole 可切任意形状。 |
| G3 · [Context Menu](https://docs.mcneel.com/rhino/9/help/en-us/options/context_menu.htm) 蓝图节点与空白 | 节点右键显示节点操作；空白右键显示添加；右拖仍平移；搜索文字用原生右键。 | [#502](https://github.com/mikidaren/OpenRhino-RS/pull/502) 云端浏览器验证；没复现空白右键后停滚，不计为已修。 |
| 407 · [MakeHole](https://docs.mcneel.com/rhino/9/help/en-us/commands/makehole.htm) 普通墙窗 | **同时预选墙和矩形**：普通场景、可编辑轴对齐薄盒墙、严格位于墙面内部的闭合矩形。墙与轮廓可在不同图层，两层均须可见且未锁。输入 `MakeHole`，先 Esc，再重做并确认。 | [#479](https://github.com/mikidaren/OpenRhino-RS/pull/479) 生产构建浏览器验证：洞内 9 条检测射线均穿过，保留原闭环和邻墙，一次 Undo/Redo、保存重开通过。仅矩形贯通，不是 Rhino 通用闭环投影或指定深度；历史「暂不可用」不描述此新入口。 |
| G6 · [Gumball Cut](https://docs.mcneel.com/rhino/9/help/en-us/commands/gumball.htm) 专用手柄 | 先到「选项 → 建模辅助 → 操作轴切割（试验）」开启，默认关闭。单透视、世界坐标模式，**只选墙面闭合矩形**，沿粉色 Cut 柄拖穿唯一一面支持的薄墙，松手预览并确认。 | [#481](https://github.com/mikidaren/OpenRhino-RS/pull/481) 浏览器验证：确认才提交，洞内 9 条射线穿过，实体对照点仍命中，撤销、重做及重开通过。不同于 01a 的目标流程：不能扫到邻墙，Shift 双向不能降级为单向切割；不把 Move、Extrude 或开放曲线分割计入。 |
| 90/92 · [Layer](https://docs.mcneel.com/rhino/9/help/en-us/commands/layer.htm) 移层 | 设 B 为当前层，预选 A 层一个普通网格和一条曲线，执行 `ChangeToCurrentLayer`。另测指定目标的 `ChangeLayer Layer=B`，两条路径分开记。 | [#482](https://github.com/mikidaren/OpenRhino-RS/pull/482) 浏览器验证移至当前层：两件一起移动，一次撤销、重做、重开通过。图层行右键可选本层对象、设当前层，或明确点「将所选对象移至此层」。最后一项将普通选集中两件一起移动，不切换当前层；验证一次撤销、重做及重开。[#499](https://github.com/mikidaren/OpenRhino-RS/pull/499) 修复显式目标移层曾漏写网格：普通网格、曲线一起写入，已有层和新建带空格层均一次撤销，当前层不变。 |

源码复跑（已安装依赖的 `apps/desktop`，不包含浏览器操作）：

```sh
npm test -- src/__tests__/scale1dExplicit.test.ts src/rhino/scale1dProjection.test.ts src/app/rhino/wallHole.test.ts src/core/geometry/boxWallOpening.test.ts src/__tests__/layerSelectionPreflight.test.ts src/app/rhino/currentLayerMove.test.ts
```
