# TOMO3D 下一阶段决策｜改完一个构件，整个工程还能继续用

[总提案](core-architecture-plan.md) · [跟踪 #4](https://github.com/mikidaren/OpenRhino-RS/issues/4) · [主线 0.1.6](https://github.com/mikidaren/OpenRhino-RS/tree/e9a58c1b463d99b875027102c1b010e23c238853) · 2026-12-12

**当前可以继续做建筑方案建模和限定范围的 AI 编辑。要把它用作真实项目的唯一工作底稿，先证明编辑、撤销、重开、计量和出图一直指向同一批对象。** 这个判断来自源码和分支审阅。本轮没有实现、运行用例或采集性能数据。下文中的例子与完成条件用于安排后续开发。

## 一、对上次方案的调整

保留 A 保存安全、B 视口局部更新。将 C 中“对象身份、变更边界、历史归属”提前到 A 和 B 的开头，先做一个小范围约定。把 D 分成连线语义与增量求值两次交付，E 中关于几何精度的声明也要提前。否则，缓存会把错误的端口输入保存下来，实例化会给身份不稳定的对象分配长期引用。

| 可以投入的范围 | 已有基础 | 进入下一阶段前仍缺的证据 |
|---|---|---|
| 建筑师单机方案推敲、参数化原型 | 现有工作台、命令、Blueprint、Three.js、Rust 几何模块可继续使用 | 同一工程连续改模、存盘和交接，确认对象身份、关联与比例一致 |
| 重复构件多的塔楼、街区 | 有组、块、实例和视距相关显示逻辑 | 场景规模扩大后，单个实例变换的几何复制量、捕捉正确性和响应时间 |
| AI 生成方案、精确改模 | 已有命令和脚本预览入口 | 固定编辑目标，逐步获取执行结果，失败无残留，整批只需一次撤销 |
| 自由曲面、幕墙和加工接口 | Rust 已有曲面、修剪环和 B-Rep，Web 可显示网格 | 可编辑曲面穿过求值、存盘、重开、再修剪和交换全过程，误差有记录 |
| 规划、建筑、景观、机电协作 | 已有 CAD 交换和专业插件入口 | 坐标可逆、引用能追溯、变更能局部失效、专业冲突能被识别 |

下一次产品演示建议用一层真实标准层。先从 DXF 轴网定位，再插入同一窗型的三个实例。手动移动其中一个，AI 复制这个实例并将副本沿项目 X 轴移动 600 mm。中途换选另一樘窗，撤销整次 AI 操作，保存、关闭、重开，再编辑窗型并导出回原图叠合。第三个未触及实例作为对照。一个楼层就能暴露这些架构问题，无需等到整座城市。

## 二、先处理会改变设计结果的路径

下表中的“现状”仅描述该入口在基线中的行为。不同命令入口可能走不同路径，不能把一个分支的风险当成所有操作的实测结论。

| 顺序 | 现状与源码 | 建议修改和完成条件 |
|---|---|---|
| 01 保存与打开 | [序列化](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/projectIO.ts#L823-L834)异常后可能改写为空工程文本；[下载入口](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L3791-L3843)按正常返回处理。另有[字段清洗](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/projectIO.ts#L262-L322)把部分非法数字转为零 | 将旧文件的容错读取和当前工程的严格写入分开。先在候选文档核对必需字段、ID、索引、引用、有限数值，再切换。失败时保留原文件、当前编辑和未保存标记。浏览器明确区分“已发起下载”和“文件写入已确认” |
| 02 曲线复制 | [命令栏 Copy 的曲线分支](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L6043-L6058)生成新 ID 后仍执行替换，随后再次追加同一个副本；[Gumball 分支](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L9648-L9660)分开处理复制与替换 | 先统一复制约定。原对象 ID 和形状不变，副本只有一个新 ID，引用、图层、材质随复制策略处理。所有入口先复用同一变换操作 |
| 03 局部 Bake | [指定节点烘焙](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L1124-L1142)按预览 ID 前缀寻找，找不到时扩展到全部结果。[蓝图预览](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/blueprint/localEval.ts#L3445-L3477)还可能跳过已连接输出的节点 | 将“烘焙选中输出”和“烘焙全部”拆开。给结果带节点、端口和条目来源。目标不存在、无输出、过期或无法定位时新增对象数为零，给出原因 |
| 04 多线输入 | [画布](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/components/BlueprintCanvas.tsx#L1817-L1834)允许部分列表端口保留多条入线；[Web](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/blueprint/localEval.ts#L3376-L3389)与 [Rust](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-blueprint/src/evaluator/mod.rs#L305-L316)在输入索引中只保留首条 | 明确“一个列表值”和“多个来源”的区别。新图对多源端口定义有序合并，暂未支持的端口拒绝第二条线。旧图检测到歧义时保留原图和旧结果预览，列出未生效的线，用户可显式迁移。不要让老图在重开时突然多出几何 |
| 05 工程切换 | [重开](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L3925-L3945)恢复实例数组，[检查器](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L10594-L10604)还依赖反向映射。当前打开路径未见相应重建。[历史快照](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L989-L1061)覆盖的字段与[文件字段](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/projectIO.ts#L98-L143)不同 | 从同一份文档重建对象到实例的索引。重置旧会话的控制笼、预览、选择、缓存和任务，按新文档恢复源数据。打开失败时旧会话原样保留 |
| 06 AI 完成语义 | [AI 面板](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/components/RhinoAIPanel.tsx#L815-L839)逐行发命令并用行数报告完成，[工作台回调](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L9452-L9457)没有将异步结果返回给面板 | 立即区分已提交、等待输入、成功、失败、取消。对缺目标、未知命令、无权限写入和不支持的操作，在产生修改前停止。第一阶段只开放已经支持事务的编辑命令 |

**第一项架构决定**：场景里“看得见”与“应当计入工程”分开。现有 [allMeshesNow](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L1249-L1254)拼接预览和场景，[面积体积](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L7266-L7310)与 [CAD 导出](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L3582-L3596)都可能消费这个集合。不要在每个消费者里按对象名字排除预览。定义正式构件、临时预览、分析覆盖层、参考底图四类用途。计量、导出、选择、吸附、AI 修改各自声明需要的对象范围。允许量取预览，但默认工程总量只计正式构件，隐藏与否单独决定。

## 三、把一樘窗的修改落实到数据结构

### 先建立一个工程写入口

工作台继续用 React，浏览器先由一个独立于 React 的文档模块管理提交。Rust 工作区继续做几何运算、原生命令和 CLI。先统一对象及变更含义，再逐项迁移实现。每次编辑只有一个文档版本负责提交，Rust 任务和 Worker 返回候选结果，禁止两个后端同时改同一份工程。

| 数据 | 归属与规则 | 保存和撤销 |
|---|---|---|
| 定义与实例 | 定义持有局部几何和成员 ID，实例持有自己的 ID、定义 ID、局部到父级的仿射变换及覆盖属性。名称可改，名称不作外键 | 保存定义与实例。移动只记录前后变换。改窗型只替换一次定义，所有引用实例更新显示 |
| 可编辑源 | 按类型保存原生网格、曲线、曲面与修剪、SubD 控制笼、蓝图定义等。构件与几何资源分开编号 | 保留源数据或足以确定性重建的定义与版本。派生缓存可删，不能只剩渲染三角形 |
| 关联和统计 | 组、图层、建筑属性、标注目标、蓝图来源和专业引用指向稳定对象。选中定义内成员时携带实例路径 | 关联与移动在同一事务更新。反向索引由正向关系重建，禁止单独存两份互相竞争的事实 |
| 临时状态 | 相机交互、悬停、预览、拾取索引、渲染资源、任务队列 | 由会话持有。命名视图或用户明确保存的显示设置另列持久字段。普通撤销不恢复旧任务 |

**为什么先做块。** 当前[插入路径](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L6924-L6980)已计算实例世界坐标几何并合并网格，同时记录实例位置。[手柄路径](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L9662-L9668)将三轴比例取平均，[实例更新](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L9727-L9744)另存平移、统一比例和 Z 轴角度。它们无法完整表达绕任意支点旋转、镜像和非等比缩放。保留完整变换后，几何、捕捉、导出必须用同一个变换。镜像须处理绕序与法线；遇到不能处理的变换，明确拒绝或经确认派生独立几何。

**旧工程迁移。** 不要直接把已有世界坐标顶点再乘一次实例矩阵。先用定义、基点和实例记录重建候选，与旧对象位置、成员、方向和误差核对。能解释的才转成共享定义；不能解释的保留原世界几何与来源并列出待修复项。旧文件不覆盖。旧版程序会丢弃新字段时，另存新版并提供明确标注损失的旧版导出。

### 一次 AI 编辑如何提交

1. **解析目标。** AI 接到“复制选中的窗，沿项目 X 轴移动 600 mm”时记录会话、文档版本、原实例 ID、定义版本、坐标系、单位和锁定状态。后续选区变化不能改写目标。追踪目标所属楼层、定义等读取依赖，初期可保守地要求文档版本完全一致。
2. **生成草稿。** 在私有草稿中生成一个临时副本。移动操作引用前一步的副本，禁止重新读取“最后创建对象”或实时选择集。预览应显示新增一个实例、原实例无变化、影响的图层和统计。
3. **一次提交。** 等待每步返回真实结果，确认刚才引用的对象仍存在且版本匹配。若期间改过同一对象则丢弃草稿并请求更新方案。提交时一次发布对象差异、关系差异及受影响的空间范围。重试同一请求不得重复创建副本。
4. **撤销与重做。** 一个成功批次对应一条历史。失败直接丢弃草稿，禁止以连续调用全局 Undo 补偿，因为可能撤销用户期间的手工操作。撤销本身生成新版本。导出、上传等外部动作与可撤销编辑分开。
5. **逐步接入。** 顺序为命令行 Move/Copy、手柄和快捷键、AI 面板、MCP。手动与 AI 只在意图生成上有差别。未迁移命令继续走原入口，禁止混入承诺整批回退的计划。过渡期用同一历史序列兼容旧快照和新差量，禁止出现两套相互独立的全局撤销栈。

## 四、速度从哪里来

**先让交互触发的工作量与改动范围相称。** 三个独立环节都能卡住一次拖动。求值移到后台，只覆盖其中一个环节。

| 操作 | 当前路径 | 下一步实现 | 观察量 |
|---|---|---|---|
| 单击选中另一实例 | [视口更新](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/components/Viewport3D.tsx#L2423-L2534)清空模型子对象后重建，[材质与缓冲创建](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/viewport/materials.ts#L105-L129)重新打包顶点 | 先保留几何，只更新前后选集差异。用覆盖层或实例状态着色。改材质不能污染共享实例 | 仅改选择时，几何缓冲创建和释放均为 0，蓝图求值 0 次 |
| 拖动一个块 | [局部变换函数](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/geometry/localOps.ts#L99-L159)会复制网格、遍历顶点和边并重算法线，历史还会[整份复制](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/app/sceneHelpers.ts#L4-L6) | 拖动阶段只改预览矩阵，确认后更新实例变换、包围盒、空间索引和一条变更记录。共享几何按最后一个引用回收 | 纯平移不新增完整顶点副本，不重算法线，拖动一百次指针事件只产生一条历史 |
| 放大远端窗角并捕捉 | [候选构建](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/viewport/osnap.ts#L164-L196)按类别截断，[端点和中点上限](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/viewport/osnap.ts#L81-L85)各为 1,100。已进入候选的点还需[逐个投影](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/viewport/osnap.ts#L539-L549) | 先按光标附近的拾取范围查实例包围盒，再进入定义局部空间查曲线和边，最后按屏幕距离、深度和捕捉优先级排序。预算用在附近候选上 | 同一视角、相同几何下重排创建顺序，唯一最近可见目标不变；降低显示细节后仍可捕捉到设计端点 |
| 改一条参数分支 | [Web](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/blueprint/localEval.ts#L5493-L5495)和 [Rust](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-blueprint/src/evaluator/mod.rs#L1243-L1257)每次建立求值器 | 先复用拓扑和目录，再做纯节点缓存。节点、几何、材质和显示分别标记变化；只传变化的资源和删除清单 | 未触及的独立纯节点分支重算 0 次，最终输出和诊断与完整求值一致 |

一个量级示例：每个窗型有 2 万个顶点，每个顶点各存三项位置和三项法线，按单精度计算，一份数据约 0.48 MB。1,000 份独立副本约 480 MB。共享一份数据加 1,000 个单精度矩阵，约 0.544 MB。这里只比较两类原始缓冲，不含索引、材质、应用对象、加速结构或其他副本，不能当作整机内存实测。先做资源共享，绘制调用仍过多时再按定义、材质和空间分区批量绘制。

**后续性能记录**：固定一份实际工程、一组重复实例和一条相机路径。按输入到高亮、命令提交、几何计算、消息传输、视口更新和首个正确画面分别计时。记录 P50/P95、峰值内存、上传字节和实际重算节点数。先看工作量是否正确，再定位最长阶段。总提案中的毫秒预算待基线校准。

## 五、蓝图和几何内核的取舍

### 先整合两个在途 PR

截至本次查阅，[#3 后台调度](https://github.com/mikidaren/OpenRhino-RS/pull/3) 和 [#2 平滑放样](https://github.com/mikidaren/OpenRhino-RS/pull/2) 均未合入 main。#2 的基线早于 0.1.6，GitHub 当时报告不可直接合并。建议把 #3 的调度边界作为集成起点，分别审阅 #2 的算法、打包和页面改动。

- [#3 的 Worker](https://github.com/mikidaren/OpenRhino-RS/blob/cccdcabd595e7f803f92df1da440c6d1c1ee7837/apps/desktop/src/core/blueprint/evaluation.worker.ts)直接运行本地求值器；[#2 的 Worker](https://github.com/mikidaren/OpenRhino-RS/blob/ed9d9a585c6cb2735090efa7d1624d895a4b7cc8/apps/desktop/src/core/blueprint/loftWorker.ts)加载 WASM 后也运行整张图。保留一个图调度入口。将放样内核作为节点能力按需加载，复用 #3 的任务替换、会话销毁和结果发布规则。后续可有多个计算线程，但整图只有一个提交者。
- [#2 的返回结构](https://github.com/mikidaren/OpenRhino-RS/blob/ed9d9a585c6cb2735090efa7d1624d895a4b7cc8/apps/desktop/src/core/blueprint/loftKernel.ts)提供网格和两组导线。第一版可用于 [The Henderson 场景](https://github.com/mikidaren/OpenRhino-RS/issues/1)的视觉对照。要支持继续修剪，应保留放样定义、截面方向、接缝、误差和曲面引用。Worker 重启时要能由源数据重建，不能把内存句柄直接写进工程。
- 若内核不可用，显式要求平滑曲面的任务应给出原因。保留原直纹放样的行为。不要把旧分支的展示入口、发布配置与几何算法打包成一个不可分割的变更。

### 端口规则要能回答建筑师的问题

现有 [Move 特例](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/components/BlueprintCanvas.tsx#L774-L795)已让曲线穿过 Move，但把同样的例外逐个加入 Rotate、Mirror、Scale 会让画布、导入器与两个求值器持续分歧。把四个维度写入共享节点声明。

| 维度 | 例子 | 规则 |
|---|---|---|
| 几何类型 | 曲线、精确曲面、B-Rep、网格 | Move 接受多种输入并保留实际类型。已知网格经过 Move 仍为网格。无法静态推断时显示待确认，到求值时核实 |
| 消费能力 | 可拉伸、可生成平面域、可测封闭体积 | Extrude 允许曲线；需要封盖时另查闭合、共面和轮廓合法性。网格取边界是显式操作，多条边界由用户决定保留哪些 |
| 数据组织 | 单项、列表、有路径的分支 | 多条入线与单根列表线分开定义。顺序和分支路径要可保存。未实现的数据树操作保留原连接并标明限制 |
| 精度和来源 | 原生几何、拟合、离散近似、显示代理 | 对近似注明依据和可用操作，显示代理不作为精确修剪输入。保留原始源与生成参数 |

缓存键必须包含算法版本、有序输入、容差、单位、外部资源版本及实际依赖。时间、未固定随机数、文件写入和其他副作用不可按纯节点复用。改线要同时失效旧和新依赖。只改预览开关时重新收集可见输出，首次需要尚未算过的分支时才补算。全量求值始终保留作对照与恢复路径。

### 曲面能力先做三项明确承诺

1. **可编辑。** 主线的 [Rust Loft](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-blueprint/src/evaluator/nurbs_subd.rs#L327-L345)返回网格和 B-Rep，[Web Loft](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/core/blueprint/localEval.ts#L4737-L4749)返回网格。[Rust 输出](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-blueprint/src/graph.rs#L59-L80)还定义精确几何字段，[前端输出](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/types/blueprint.ts#L162-L170)未表达它们。先对齐“能预览、能改参数重建、能继续编辑源曲面”三个能力等级。用同一曲面生成幕墙分格和冠口，换显示精度后分格位置应保持。
2. **有依据的闭合和精度。** [BrepSolid::join](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-nurbs/src/brep.rs#L1579-L1588)用面数判断 closed，四个互不相连的面也会满足条件。改为按容差缝合，检查裸边、邻面方向、非流形边、退化边、周期接缝及壳体连通性，必要时核对自交和内外壳。未确定是否有效时不发布实体体积。[平面切分](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-nurbs/src/brep_analysis.rs#L464-L497)对曲面先按固定网格离散再重建三角面，输出类型虽为 B-Rep，精度仍应标为近似。
3. **能往返。** [CLI 写入和恢复](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-cli/src/scene/mod.rs#L51-L108)的镜像结构没有保留 UV 修剪环，读取时赋空；[面离散化](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-nurbs/src/brep.rs#L260-L281)在环为空时采用整张曲面。优先验证一块带洞曲面的保存重开。源文件若缺 UV 数据，恢复只能在误差可验证时进行，否则标记未恢复并保留原始边界。

在这三项成立前，不建议承诺任意复杂布尔、直接加工或全面替代 Rhino。后续按失败案例决定自研曲面相交、缝合算法还是引入外部几何后端。保留现有可用算法，后端接口需能表达失败和近似。

## 六、用一次真实出图决定何时推进协同

[DXF 导入](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/cad/tomoCad.ts#L940-L950)可以减去原点并转换到米，[导出](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/cad/tomoCad.ts#L1133-L1149)也提供反变换参数。但[工作台导入和导出](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/App.tsx#L3541-L3596)没有把这组信息完整接回。按来源保存原单位、缩放、原点、坐标系和到项目的变换。多份底图可以有不同原点，不允许最后一次导入覆盖整个工程的坐标基准。

在米制坐标约 500,000 m 处，相邻 32 位浮点数间隔约 31.25 mm。这是数值表示的间隔，并非测得的项目偏差。[Rust 向量](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-geom/src/math.rs#L11-L15)使用双精度，[网格](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/crates/openrhino-geom/src/mesh.rs#L99-L115)与[显示位置缓冲](https://github.com/mikidaren/OpenRhino-RS/blob/e9a58c1b463d99b875027102c1b010e23c238853/apps/desktop/src/viewport/materials.ts#L108-L128)使用单精度。先以双精度变换到局部原点，再转单精度。若在写入网格前已失去精度，渲染时移动相机无法补回。

首个专业协作场景建议从哈尔滨冰雪项目取一小块有轴网、洞口和机电穿越的区域。每个开洞请求引用楼板 ID、定位基准、版本、轮廓与净空。建筑改洞口时列出需重算的检查，引用不明的拆并交给专业人员确认。先本地完成“原图叠合、冲突清单、批准一项、撤回一项、导出复核”，再讨论多人同步和云端审批。

## 七、下一批工作怎么分

| 顺序 | 可独立交付的工作 | 依赖与停止条件 |
|---|---|---|
| 1 | 工程负责人定字段归属、来源和复制规则，修保存失败、曲线复制、定向 Bake；视口负责人并行拆选中高亮 | 都沿用现有工程和渲染栈。发现对象身份冲突时先处理冲突，暂缓把缓存扩展到整库 |
| 2 | 单个块的移动、复制、撤销、重开走统一变更入口；并行统一列表端口与 #2/#3 调度边界 | 只有这条链路跑通，才批量迁其他命令。保留旧工程和旧放样的行为 |
| 3 | AI 只接入已支持事务的 Move / Copy；视口按实例共享资源；蓝图只缓存独立纯节点分支 | 分别用换选目标、重复标准层和两条独立分支判断是否成功。性能收益按阶段归因 |
| 4 | 带洞曲面往返、闭合判定和精度标记；单层 DXF 原坐标出图 | 若重开后不可继续编辑，优先修源几何与关联，不用更密的网格替代 |
| 5 | 单机专业引用与审批原型 | 真实项目解决一次跨专业变更后，再选协同存储和网络架构 |

**建议的分工边界**：Codex 维护文档、命令提交和几何能力约定；Neon 可并行维护视口记录、覆盖层、拾取与资源统计。双方先约定一份“对象新增、删除、变换、外观、源几何、关联变化”的输入清单，不在两个模块里分别推断。新模块按职责独立，App.tsx 只改接线位置。分工为建议，未派发任务。

**本阶段暂缓**：全量 Rust 重写、全量 WASM、替换 Three.js、一次性重排所有目录、实时多人编辑和无差别增加节点。若记录显示主要耗时在绘制，优先实例化和裁剪；在主线程传输，优先差量和二进制缓冲；在几何运算，优先局部重算和内核优化。每一步用同一批项目决定是否继续。
