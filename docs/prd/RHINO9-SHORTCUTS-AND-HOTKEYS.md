# Rhino 9 快捷键、鼠标手势与别名规范（Agent 与实装对齐表）

> **用途与定位**：本文档对用户提供的参考文章 [`m.ugainian.com/news/n-4868.html`](https://m.ugainian.com/news/n-4868.html) 进行去重、核验与冲突剥离，对照 McNeel Rhino 8/9 官方默认键位及 TOMO3D 当前源码（`globalKeyboard.ts`、`platformKeys.ts`、`ShortcutsPanel.tsx`、`aliasPriorityAndGroupEdit.test.ts`）整理而成，作为前端与桌面端快捷键实装权威清单。
>
> - **配套 UI 规格**：[TOMO3D-RHINO9-UI-PRD.md](./TOMO3D-RHINO9-UI-PRD.md)
> - **配套交互状态机规范**：[RHINO9-COMMAND-INTERACTION-SPEC.md](./RHINO9-COMMAND-INTERACTION-SPEC.md)
> - **配套菜单与 268 图标目录**：[RHINO9-MENUS-AND-TOOLBARS-CATALOG.md](./RHINO9-MENUS-AND-TOOLBARS-CATALOG.md)

---

## §0 来源核验、冲突剥离与 Web / Tauri 按键边界

### 0.1 原文四段混杂结构审计
参考文章 `m.ugainian.com/news/n-4868.html` 实际拼接了 4 套来源完全不同的表格：
- **(A) 个人非标魔改键表（原文第 1 段）**：例如 `F1=Top`、`F2=Right`、`F3=Front`、`F4=Perspective`、`Ctrl+T=Cut`、`Ctrl+D=Delete`、`Ctrl+W=ZE`、`F10=MatchLayer`。**与 McNeel 官方默认严重冲突，严禁设为 TOMO3D 默认键位**（详见 §3.3）。
- **(B) McNeel Rhino 官方 Windows 默认快捷键（原文第 2 段）**：TOMO3D Rhino 模式的唯一默认权威基准（详见 §1）。
- **(C) 高效单手 1–2 字母命令别名包（原文第 3 段）**：`s1=Sweep1`、`s2=Sweep2`、`tt=Untrim`、`dd=Distance` 等实用建模别名，收纳为**可选导入预设**（详见 §3.2），不得覆盖官方默认单键别名。
- **(D) 官方鼠标手势、相机微调与状态栏快捷操作（原文第 4–5 段）**：整合进 §1.3 与 §2。

### 0.2 Web 浏览器 vs Tauri 桌面端按键边界策略
当前 `apps/desktop/src/app/platformKeys.ts` 对 `F1–F12` 一刀切放行给浏览器/系统。后续按运行环境分级接管：

| 运行环境 | 必须原生接管的快捷键 | 保留给宿主/系统的键位 |
| :--- | :--- | :--- |
| **Tauri 桌面端** | 完整接管 Rhino 功能键（`F1–F3`、`F6–F11`、`Ctrl+F1..F4`）与浏览器保留组合键（`Ctrl+T`、`Ctrl+W`、`Ctrl+N`、`Ctrl+Tab`） | 仅保留 `Alt+F4`、`Ctrl+Alt+Del`、`F12`（可选调试开关） |
| **Web 浏览器** | 通过 `preventDefault()` 接管安全功能键（`F2`、`F3`、`F6`、`F7`、`F8`、`F9`、`F10`）及非保留 `Ctrl+*` 组合 | 保留 `F5`（刷新）、`F11`（全屏）、`F12`（DevTools）、`Ctrl+W`（关标签）、`Ctrl+T`（新标签）、`Ctrl+N`（新窗口）、`Ctrl+Tab`（切标签）；统一提供无损命令行别名（`POn` / `POff` / `Tr` / `Sp` / `ZE` / `ZS` / `Z` / `4View`） |

---

## §1 官方默认键盘快捷键总表（含 TOMO3D 实装现状）

状态说明：`✅` 已实装 · `❌` 未实装 · `⚠️` 存在冲突或仅部分支持。

### 1.1 显示模式（5 键）
| 快捷键 | Rhino 官方命令 | 中文说明 | TOMO3D 现状 |
| :--- | :--- | :--- | :---: |
| `Ctrl+Alt+W` | `! _WireframeViewport` | 设定为线框模式 | ❌ |
| `Ctrl+Alt+S` | `! _ShadedViewport` | 设定为着色模式 | ❌ |
| `Ctrl+Alt+R` | `! _RenderedViewport` | 设定为渲染模式 | ❌ |
| `Ctrl+Alt+G` | `! _GhostedViewport` | 设定为半透明模式 | ❌ |
| `Ctrl+Alt+X` | `! _XrayViewport` | 设定为 X 光模式 | ❌ |

### 1.2 视口切换、缩放与视图历史
| 快捷键 | Rhino 官方命令 | 中文说明 | TOMO3D 现状 | 备注 |
| :--- | :--- | :--- | :---: | :--- |
| `Ctrl+F1` | `'_SetMaximizedViewport Top` | 最大化 Top 顶视图 | ❌ | Tauri 原生；Web 走视图按钮/命令 |
| `Ctrl+F2` | `'_SetMaximizedViewport Front` | 最大化 Front 前视图 | ❌ | Tauri 原生 |
| `Ctrl+F3` | `'_SetMaximizedViewport Right` | 最大化 Right 右视图 | ❌ | Tauri 原生 |
| `Ctrl+F4` | `'_SetMaximizedViewport Perspective` | 最大化 Perspective 透视图 | ❌ | Tauri 原生（Web 会关标签） |
| `Ctrl+M` | `'_MaxViewport` | 最大化/还原当前视图 | ❌ | |
| `Ctrl+Tab` | `NextViewport` | 切换下一工作视窗 | ❌ | Tauri 原生（Web 切浏览器标签） |
| `Ctrl+Shift+Tab` | `PreviousViewport` | 激活上一工作视窗 | ❌ | Tauri 原生 |
| `Ctrl+W` | `'_Zoom _Window` | 框选缩放 | ❌ | Tauri 原生；Web 别名 `Z` |
| `Ctrl+Shift+E` | `'_Zoom _Extents` | 缩放至最大范围（当前视图） | ✅ | 已映射 `ZoomExtents` |
| `Ctrl+Alt+E` | `'_Zoom _All _Extents` | 缩放至最大范围（全部视图） | ❌ | |
| `Home` | `'_UndoView` | 复原视图改变 | ❌ | |
| `End` | `'_RedoView` | 重做视图改变 | ❌ | |

### 1.3 键盘相机微调（方向键 / PageUp / PageDown）
| 快捷键 | Rhino 官方行为 | 中文说明 | TOMO3D 现状 |
| :--- | :--- | :--- | :---: |
| `↑` / `↓` / `←` / `→` | `Rotate Up / Down / Left / Right` | 微调旋转视图 | ❌ |
| `Shift` 或 `Ctrl` + 方向键 | `Pan` | 键盘平移视图 | ❌ |
| `PageUp` / `PageDown` | `Zoom In / Out` | 视图放大 / 缩小 | ❌ |
| `Ctrl+PageUp` / `Ctrl+PageDown` | `Pan Forward / Backward` | 相机向前 / 向后推移 | ❌ |
| `Shift+PageUp` / `Shift+PageDown` | `Lens Length` | 调整透视图相机焦距 | ❌ |
| `Ctrl+Shift+PageUp` / `Ctrl+Shift+PageDown` | `Tilt Left / Right` | 视图向左 / 向右倾斜 | ❌ |

### 1.4 编辑、建模与组织
| 快捷键 | Rhino 官方命令 | 中文说明 | TOMO3D 现状 | 冲突 / 处理原则 |
| :--- | :--- | :--- | :---: | :--- |
| `Ctrl+Z` | `_Undo` | 撤销 | ✅ | 文本输入框聚焦时保留原生撤销 |
| `Ctrl+Y` / `Ctrl+Shift+Z` | `! _Redo` | 重做 | ✅ | 文本输入框聚焦时保留原生重做 |
| `Ctrl+A` | `'_SelAll` | 选择全部物体 | ✅ | 文本输入框聚焦时保留原生全选 |
| `Ctrl+C` | `'_CopyToClipboard` | 复制至剪贴板 | ✅ | |
| `Ctrl+V` | `'_Paste` | 粘贴 | ✅ | |
| `Ctrl+X` | `'_Cut` | 剪切 | ❌ | P0 补齐 |
| `Ctrl+D` | TOMO3D Duplicate | 偏移复制副本 | ✅ | TOMO3D 便捷扩展（非官方冲突） |
| `Ctrl+J` | `! _Join` | 结合（线/面/实体） | ❌ | P0 补齐 |
| `Ctrl+T` | `! _Trim` | 修剪 | ❌ | Tauri 原生；Web 用 `Tr` / `Trim` |
| `Ctrl+Shift+S` | `! _Split` | 分割 | ⚠️ | **冲突**：当前 `globalKeyboard.ts` 绑定为 `ZoomSelected`。Rhino 模式下改为 `Split`，`ZoomSelected` 统一走 `ZS` / `ZSA` |
| `Ctrl+G` | `! _Group` | 群组 | ❌ | P0 补齐 |
| `Ctrl+Shift+G` | `! _Ungroup` | 解散群组（可选别名 `Ctrl+U`） | ❌ | P0 补齐 |
| `Ctrl+B` | `! _Block` | 定义图块 | ⚠️ | **冲突**：当前 `globalKeyboard.ts` 绑定为蓝图 `Build`。改为按焦点分流：蓝图面板聚焦时 `Build`，视口聚焦时 `Block` |
| `Ctrl+I` | `! _Insert` | 插入图块 | ❌ | |
| `Ctrl+H` | `! _Hide` | 隐藏 | ✅ | |
| `Ctrl+Alt+H` | `! _Show` | 全部显示 | ✅ | |
| `Ctrl+Shift+H` | `! _ShowSelected` | 显示选取的物体 | ❌ | P0 补齐 |
| `Ctrl+L` | `! _Lock` | 锁定 | ❌ | P0 补齐 |
| `Ctrl+Alt+L` | `! _Unlock` | 全部解锁 | ❌ | P0 补齐 |
| `Ctrl+Shift+L` | `! _UnlockSelected` | 解锁选取的物体 | ❌ | P0 补齐 |
| `Ctrl+N` | `! _New` | 新建 | ❌ | Tauri 原生 |
| `Ctrl+O` | `! _Open` | 打开 | ✅ | |
| `Ctrl+S` | `! _Save` | 保存 | ✅ | |
| `Ctrl+P` | `! _Print` | 打印 | ❌ | |
| `Ctrl+,` | `Options` | 选项设置 | ✅ | TOMO3D 跨平台标准 |

### 1.5 F 功能键与通用控制键
| 按键 | Rhino 官方命令 | 中文说明 | TOMO3D 现状 | 备注 |
| :--- | :--- | :--- | :---: | :--- |
| `F1` | `'_Help` | 帮助 | ❌ | 当前被 `platformKeys.ts` 整体放行 |
| `F2` | `! _CommandHistory` | 指令历史 | ❌ | Web / Tauri 均可接管 |
| `F3` | `! _Properties` | 物体属性 | ❌ | Web / Tauri 均可接管 |
| `F6` | `! _Camera _Toggle` | 显示 / 隐藏摄像机 | ❌ | Web / Tauri 均可接管 |
| `F7` | `-_Grid _ShowGrid` | 显示 / 隐藏网格 | ❌ | Web / Tauri 均可接管 |
| `F8` | `'_Ortho` | 开启 / 关闭正交模式 | ❌ | Web / Tauri 均可接管 |
| `F9` | `'_Snap` | 开启 / 关闭格线捕捉 | ❌ | Web / Tauri 均可接管 |
| `F10` | `! _PointsOn` | 开启控制点 | ❌ | Web / Tauri 均可接管 |
| `F11` | `! _PointsOff` | 关闭控制点 | ❌ | Tauri 原生；Web 保留全屏，用 `POff` / `Esc` |
| `F12` | `'_DigClick` | 三维数字化仪取点 | ❌ | P2 延后（建筑低频） |
| `Esc` | Cancel / Deselect | 取消命令 / 清空选择 | ✅ | |
| `Enter` / `Space` | Confirm / Repeat | 确认当前步 / 重复上一命令 | ✅ | |
| `Delete` / `Backspace` | Delete | 删除选中物件/蓝图节点 | ✅ | |
| `Tab` | `SubDTab` / 方向锁 | SubD 平滑切换；落点时锁方向射线 | ⚠️ | SubD 已实现；**方向射线锁定待补** |

---

## §2 官方鼠标手势与状态栏快捷操作

### 2.1 视口导航鼠标手势（Rhino 模式）
| 手势 | Rhino 官方行为 | TOMO3D 现状 |
| :--- | :--- | :---: |
| `RMB drag`（右键拖动） | 透视图旋转 / 平行视图平移 | ✅ |
| `Shift+RMB drag` | 与纯右键相反（透视图平移 / 平行视图旋转） | ✅ |
| `Ctrl+RMB drag` | 垂直推拉缩放（Dolly zoom） | ✅ |
| `Ctrl+Shift+RMB drag` | 平行视图中强制旋转视图 | ⚠️ 需核验并补齐 |
| `Ctrl+Alt+RMB drag` | 原地旋转相机（`RotateCamera`） | ❌ |
| `Shift+Alt+RMB drag` | 倾斜视图（`TiltView`） | ❌ |
| `Ctrl+Shift+Alt+RMB drag` | 调整透视图相机焦距并在状态栏实时显示 | ❌ |
| `Wheel`（滚轮） | 缩放光标所在视窗 | ✅ |
| `MMB drag`（中键拖动） | 平移（禁止浏览器自动滚屏） | ✅ |
| `MMB click`（中键单击） | 弹出快捷工具栏（Popup Toolbar） | ✅ |
| `RMB click`（右键单击） | 结束/取消命令，空闲时重复上一命令 | ✅ |

### 2.2 建模选择与拖拽修饰键
| 手势 | Rhino 官方行为 | TOMO3D 现状 |
| :--- | :--- | :---: |
| `LMB drag L→R` | 蓝色窗选（Window，完全包围） | ✅ |
| `LMB drag R→L` | 绿色交叉框选（Crossing，相交即选） | ✅ |
| `Shift+LMB` / `Ctrl+LMB` | 加选 / 减选 | ✅ |
| `Ctrl+Shift+LMB / drag` | 子物体（面/边）局部点选与框选 | ✅（`#831`） |
| `Alt+drag` | 拖拽或操作轴移动时保留原物并复制 | ✅（`#836`） |
| `Alt+click / hold` | 临时挂起物件锁点（Suspend OSnap） | ❌ P0 待补 |

### 2.3 状态栏快捷操作
| 状态栏区域 | 交互行为 | TOMO3D 现状 |
| :--- | :--- | :---: |
| 图层块（单击） | 切换当前工作图层 | ⚠️ 待补快捷下拉 |
| 图层块（右键） | 打开图层面板 | ⚠️ 待补 |
| `格线捕捉` / `正交` / `平面模式` / `物件锁点` | 一键开关对应辅助约束 | ✅（`#840`） |
| OSnap `⋮⋮` 把手拖动 | 底部 ↔ 左侧工具栏下方 ↔ 独立浮动窗 | ✅（`#840`） |

---

## §3 命令行高频别名体系

### 3.1 TOMO3D 已内置官方默认别名（严禁被个人包覆盖）
经 `apps/desktop/src/__tests__/aliasPriorityAndGroupEdit.test.ts` 锁死校验：
- 单键：`M=Move`、`C=Copy`、`W=SelWindow`、`O=Ortho`、`P=Planar`、`S=Snap`、`U=Undo`、`Z=Zoom`、`G=Group`
- 常用双/三键：`gg=Group`、`ZE / ZEA=ZoomExtents`、`ZS / ZSA=ZoomSelected`、`zz=ZoomSelected`、`ZT=ZoomTarget`、`POn=PointsOn`、`POff=PointsOff`、`sc=Scale1D`、`sc3=Scale`、`Ci / Cir=Circle`、`ex=Explode`、`et=Extend`、`gh=Grasshopper`、`op=Options`、`qq=PushPull`、`ro3=Rotate3D`、`xyz=SetPt`、`shows=ShowSelected`、`unls=UnlockSelected`、`arr=ArrayCrv`、`sr=Plane`、`srf=PlanarSrf`、`ss=SelLast`、`view=View`、`Mi3=Mirror`、`Break=DeleteSubCrv`、`COn=CurvatureGraph`、`COff=CurvatureGraphOff`、`DisplayAttrsMgr=DisplayModes`

### 3.2 可选「高效单手别名预设包」（整理自参考文章第 3 段）
以下别名适合建筑与工业设计师导入（Rhino `.txt` 格式 `alias=Command`），**仅作为 `Options → Aliases` 中的可选预设包，绝不覆盖 §3.1 默认表**：

| 别名 | 目标命令 | 作用 | 与 §3.1 默认单键冲突提示 |
| :--- | :--- | :--- | :--- |
| `s` | `Split` | 分割（点打断用 `p`） | 冲突（默认 `S=Snap`） |
| `se` | `SplitEdge` | 打断面的边 | — |
| `j` | `Join` | 结合线/面/实体 | — |
| `s1` / `s2` | `Sweep1` / `Sweep2` | 单轨 / 双轨扫掠 | — |
| `p` | `Project` | 线投影到面 | 冲突（默认 `P=Planar`） |
| `aO` | `AllLayersOn Show` | 打开所有图层并显示全部隐藏物 | — |
| `r` | `Rebuild` | 重建曲线/曲面布点 | — |
| `rd` / `dd` | `Radius` / `Distance` | 测量半径 / 距离 | — |
| `cc` | `Copy` | 连续多份复制 | — |
| `h` / `w` / `hh` | `Hide` / `Show` / `HideSwap` | 隐藏 / 全显 / 互换隐藏 | `w` 冲突（默认 `W=SelWindow`） |
| `i` | `Intersect` | 求交点/交线 | — |
| `t` / `tt` | `Trim` / `Untrim` | 修剪 / 还原修剪 | — |
| `b` / `bb` | `Blend` / `BlendSrf` | 混接曲线 / 混接曲面 | — |
| `2` / `4` | `EdgeSrf` / `NetworkSrf` | 边界拉面 / 网格曲面 | — |
| `3` / `33` | `CPlane3Pt` / `Plan` | 三点定工作平面 / 归正坐标面 | — |
| `1` | `Extrude` (`Cap=No`) | 挤出直面 | — |
| `g` / `gg` | `DupEdge` / `DupBorder` | 提取边缘 / 提取外边框 | 冲突（默认 `G/gg=Group`） |
| `q` / `qq` | `Extend` / `ExtendSrf` | 延伸线 / 延伸面 | `qq` 冲突（默认 `qq=PushPull`） |
| `n` / `nn` | `Offset` / `OffsetSrf` | 偏移曲线 / 偏移曲面 | — |
| `f` / `ff` | `Fillet` / `FilletSrf` | 曲线圆角 / 曲面圆角 | — |
| `k` / `kk` / `lk` | `Lock` / `Unlock` / `LockSwap` | 锁定 / 解锁 / 互换锁定 | — |
| `tg` | `Match` | 切线匹配 | — |
| `x` | `Section` | 求剖面线 | — |
| `cv` | `Crv2View` | 双视图求空间曲线 | — |
| `3a` | `Arc3Pt` | 三点画弧 | — |
| `je` | `MergeEdge` | 合并被打断的边 | — |
| `vw` | `ViewportProperties` | 视窗属性 | — |

### 3.3 明确剔除的非标冲突项（禁止设为默认）
以下键位来自参考文章第 1 段的个人配置，与 Rhino 官方及常见软件习惯严重冲突，**严禁进入 TOMO3D 默认映射**：

| 非标冲突键 | 原文写法 | 正确处理方式 |
| :--- | :--- | :--- |
| `F1` / `F2` / `F3` / `F4` | `Top` / `Right` / `Front` / `Perspective` | 保留给 `Help` / `CommandHistory` / `Properties`；切换最大化视图用 `Ctrl+F1..F4` |
| `Ctrl+T` | `Cut`（剪切） | 剪切使用 `Ctrl+X`；`Ctrl+T` 保留给 `Trim` |
| `Ctrl+D` | `Delete`（删除） | 删除使用 `Delete` / `Backspace`；`Ctrl+D` 保留为偏移复制 |
| `F10` | `MatchLayer` | `F10` 保留给 `PointsOn`（开启控制点） |

---

## §4 DOT1 / DOT3 分阶段实装优先级

### P0（Wave U6 / V1 — 建筑师高频闭环）
1. **组织与编辑**：`Ctrl+G`（`Group`）、`Ctrl+Shift+G`（`Ungroup`）、`Ctrl+J`（`Join`）、`Ctrl+X`（`Cut`）、`Ctrl+L` / `Ctrl+Alt+L` / `Ctrl+Shift+L`（锁定体系）、`Ctrl+Shift+H`（`ShowSelected`）。
2. **显示与视图**：`Ctrl+Alt+W/S/R/G/X`（5 种显示模式）、`Ctrl+M`（`MaxViewport`）、`Home` / `End`（`UndoView` / `RedoView`）。
3. **冲突修复**：`Ctrl+Shift+S` 在 Rhino 模式下归还给 `Split`（`ZoomSelected` 走 `ZS` / `ZSA`）；`Ctrl+B` 按焦点分流（蓝图=`Build`，视口=`Block`）。
4. **建模约束**：`Alt` 临时挂起 OSnap；`Tab` 在落点命令中锁定当前方向射线。
5. **功能键分级接管**：更新 `platformKeys.ts`，Web 接管安全键 `F2/F3/F6/F7/F8/F9/F10`，Tauri 原生全接管 `F1–F3/F6–F11` 及 `Ctrl+F1..F4/Ctrl+T/Ctrl+W/Ctrl+N/Ctrl+Tab`。

### P1（Wave V2 — 进阶相机与个人预设）
1. 键盘相机微调：`Arrow` 旋转、`Shift/Ctrl+Arrow` 平移、`PageUp/PageDown` 缩放及焦距/倾斜组合。
2. 鼠标相机进阶手势：`Ctrl+Alt+RMB`（`RotateCamera`）、`Shift+Alt+RMB`（`TiltView`）、`Ctrl+Shift+Alt+RMB`（焦距 + 状态栏读数）。
3. `Options → Aliases` 内置「高效单手别名预设包（§3.2）」一键导入 / 恢复默认开关，以及状态栏图层块单击快速切层。
