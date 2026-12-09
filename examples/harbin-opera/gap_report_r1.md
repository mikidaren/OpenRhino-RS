# 哈尔滨大剧院 Round 1 — CAD / NURBS / SubD / Blueprint / CLI 差距报告

构建产物：`build_harbin.py`、`harbin.blueprint.json`、`harbin_r1.obj`、`harbin_r1.mtl`、`harbin_r1.step`、`harbin_r1_render.png`。
实测规模：805 个 Blueprint 节点、824 条 wire、7 个 mesh、7680 个三角形；总 bbox 为 160 × 108 × 56.36 m（含广场台地）。建筑主体按大剧院 56 m、小剧院 34 m、玻璃中庭约 31 m 建模。

## 结论摘要

Round 1 已能由 `openrhino.exe eval` 生成多部件彩色 OBJ/STEP，并以 `render` 输出四视图 PNG。但当前链路本质上是“Python 生成大量点列 → Blueprint 节点拼装三角面”，尚不是完整的参数化 NURBS 曲面建模链：任意曲线列表无法 loft、缺少曲面增厚/修剪/布尔、SubD 只能用原语、玻璃无法透明、OBJ→render 丢失 MTL 颜色并以调色板替代。以下均为本轮实际建模中遇到的限制或探针证据，不包含未验证的猜测；推测部分已注明。

| 优先级 | 差距 | 直接影响 |
|---|---|---|
| P0 | 无 CurveList 收集节点，任意曲线不能喂给 `nurbs.loft` | 哈尔滨双飘带壳无法按原方案做真正的多截面 NURBS loft |
| P0 | OBJ 加载/渲染不恢复 MTL Kd，白色及默认色走轮换调色板 | 白色铝板在 PNG 中渲染为鼠尾草绿，无法校核规定颜色 |
| P0 | 无曲面 thicken/shell offset/trim/boolean | 飘带只能做闭合实心山丘，玻璃与木核只能靠互相嵌入 |
| P1 | `solid.loft_sections` 最多 4 个截面且为分段放样 | 需要链式拼接，截面间出现可见折面感 |
| P1 | `nurbs.sweep1` 的 rail/profile 坐标框架不透明 | 不能可靠地沿 S 形脊线扫掠异形截面 |
| P1 | SubD 无控制笼编辑、无任意笼导入、无位移/捏点 | 木质核心只能用缩放球体或放样山丘凑形 |
| P1 | 视口颜色只有 RGB，无透明度/粗糙度/金属度 | 玻璃幕墙无法呈现半透明与高光，木核不能“透过玻璃看见” |
| P1 | 无 UV 面板化/diagrid 节点 | 玻璃网格与白色壳缝只能在 Python 中采样后逐 beam 生成 |
| P2 | points_json 是不透明字符串、无统一 schema 提示 | 图形参数化能力弱，蓝图文件巨大且编辑器不可读 |
| P2 | CLI 的 `--help`、`catalog` 默认值与视图别名不一致 | 学习与排错成本高 |

---

## 1. Blueprint / CurveList / Loft

### 1.1 没有把任意多条 Curve 收集为 CurveList 的节点（P0）
- 现象：`nurbs.loft` 与 `list.loft_curve_list` 的输入都是 `CurveList`；在 83 个 catalog 节点中，唯一产出 `CurveList` 的是 `solid.loft_tower`，其曲线只能是规则正多边形楼层轮廓（radius/sides/floors/twist/taper）。
- 证据：`catalog --compact` 中无 `list.collect`、`list.make_curve_list` 或多输入 curve-list 构造节点；哈尔滨的雪丘截面（拱顶 + 底边）无法组装。
- 本轮 workaround：用链式 `solid.loft_sections` 代替，共生成大壳 4 段、小壳 3 段、玻璃 3 段、木核 2 段，相邻段共享端截面，仅首尾段 `cap=true`。
- 建议：新增 `list.collect_curves`（多 Curve 输入 → CurveList），或允许把多个同类型 Curve 输出以编号 pin 汇入 loft 节点；示例里应对“5–12 条任意 NURBS 截面直接 loft”提供最小用例。

### 1.2 `solid.loft_sections` 硬上限 4 截面（P1）
- 现象：输入 pin 固定为 `a/b/c/d`，整条 68–80 m 的飘带脊线只能拆段。
- 影响：段间接缝依赖人工共享截面；若首尾段 cap 设置不当会出现内部盖面或开源洞；截面数量越多，图节点越碎。
- 建议：可变数量截面输入（数组 pin 或 CurveList 输入），并提供“开放曲面模式”与“闭合实体模式”明确区分；cap 应只作用于整体端部而非每段。

### 1.3 放样截面只能是离散点列，面片折痕明显（P1）
- 现象：截面由 `curve.polyline` 的 16 个点（13 点拱 + 3 点底边）组成，`loft_sections` 在 PPT 中呈现为大三角面；四视图里大、小剧院都更像陡峭的穹顶雪丘，而非沿长向缓起缓落的飘带。
- 原因：当前截面宽高比（大剧院宽 54 m、高 55 m）本身接近等高，叠加直线段插值后体积感更强；端部高度从 5% 控制值快速升至峰值，进一步强化“帐篷/穹顶”读图。
- 建议：放样结果应支持截面平滑（NURBS 插值）、脊线导向（guide curves）、截面法向约束（保持竖直/与路径垂直）与张力参数；同时在节点文档中标注插值算法是 ruled、cosine 还是 cubic。

### 1.4 NURBS loft 缺少导向曲线、UV 网格与连续性控制（P1）
- 需要的能力：沿长向的脊线 guide、横向等高线 guide、截面从地平面“掀起”一侧的非对称控制、G1/G2 连续性与张力滑杆。
- 本轮不得不把不对称性近似为平面中心 `cy` 的 S 形偏移和高度/宽度控制表；截面本身保持对称拱形，缺少哈尔滨飘带一侧贴地、另一侧卷起的标志性姿态。
- 建议：`nurbs.loft` 增加 `guides: CurveList`、每截面 rotation/offset、path mode（straight / spine / guide）与 continuity 参数；文档中给出参数定义与示例蓝图。

### 1.5 `curve.nurbs_points` 只有点列与 `samples`（P2）
- 现象：节点不暴露次数、节点向量、权重、端点切向；`samples` 对“控制点数还是采样数”的含义需靠试探。
- 对坡道扫掠尚可，但对需要精确 NURBS 截面与可控反射高光的壳体不够。
- 建议：至少暴露 degree、clamp 状态、端点切向与 rational weights；或允许直接由结构化点表（Node pin 数组）驱动，而不是仅靠 JSON 字符串。

---

## 2. `nurbs.sweep1` 与扫掠

### 2.1 rail/profile 坐标框架不可预测（P1）
- 探针：rail 为 X 向波浪曲线，profile 为 XY 平面拱线；期望是沿 rail 平移的带状面。实际输出 bbox 为 X 0–40、Y −10–10、Z 0–17.17，并且 `volume=3683.43`，显示结果已被框架变换/翻转影响，难以从节点参数推导最终位置。
- 影响：无法可靠地用“脊线 rail + 横向截面 profile”构造双飘带屋顶，也无法预期截面是否保持竖直、是否绕 rail 翻滚。
- 本轮 workaround：屋顶观景坡道只用已验证的 `curve.nurbs_points + solid.sweep_rect(up=(0,0,1))`；壳体改用链式 `loft_sections`。
- 建议：在节点说明中明确 sweep1 的局部坐标系（profile 起点对齐 rail 起点、切向/法向定义、是否使用 Frenet 或平行运输）；增加 `frame_mode`、`profile_origin`、`keep_up` 等参数，并在 catalog 示例中提供可复现探针。

### 2.2 `solid.sweep_rect` 的 up 向量与端部处理有限（P2）
- 坡道在四视图中可读，但矩形扫掠的侧向姿态完全依赖单个 `up` 向量；没有平行运输、扭转角分布、端部封口样式控制。
- 建议：增加 frame 策略枚举、沿路径 twist 曲线、可变宽高与端部 cap 样式；对坡道/栏杆这类任务提供“水平顶面”预设。

### 2.3 缺少 curve-on-surface 与修剪（P0/P1）
- 屋顶坡道末端、玻璃与白壳的交界、木核从玻璃南坡透出的部位，本应是“曲线投影到曲面 → 修剪/开洞 → 贴合连接”。
- 本轮只能把坡道末点埋入大剧院壳体内部、把木核偏移到玻璃表面之外，让相交体在视觉上“汇合”。这会留下内部面、双重体积与不可制造的交线。
- 建议：新增 `curve.project_to_surface`、`surface.split/trim`、`surface.intersect_curve` 等节点；至少对 sweep/loft 结果提供按平面或按另一曲面修剪的入口。

---

## 3. 实体建模：增厚、布尔、连接与公差

### 3.1 无 surface thicken / shell offset（P0）
- 哈尔滨飘带在真实建筑中是薄壳系统（外铝板、内衬与结构层），但本轮只能做闭合的“雪丘实体”：有底面、有体积，不存在壳厚、内外表面与边缘收口。
- 后果：渲染中壳体显得厚重；若直接删底面又会变零厚面，无法稳定导出实体 STEP。
- 建议：为 loft/sweep 输出增加 `thicken(distance, direction, cap_style)`，并在 OBJ/STEP 中保留内外表面与收口逻辑。

### 3.2 无 boolean union/cut/intersect（P0）
- catalog 中只有 `transform.merge`（网格合并），没有布尔运算节点。
- 大壳—玻璃—木核的交界只能靠体积重叠；坡道与壳体、入口玻璃带与白壳的连接同样靠嵌入。
- 体积/面积统计因此重复计数，重叠区在 STEP 中成为自交面；后续制造、面板下单与结构分析都无法直接使用。
- 建议：优先提供稳健的 mesh/B-rep boolean（union、difference、intersection），以及“仅显示用相交”与“制造用修剪”两种明确模式。

### 3.3 Beam 连接是裸露对接，无节点/收口抽象（P1）
- 玻璃 diagrid 由约 264 个 `solid.beam` 组成，ShellSeams 另有 84 个 beam；端点只是被移动到表面点位附近，存在 0.2 m 的抬升以避免与玻璃面共面闪烁。
- 缺少 diagrid node（球铰/铸造节点）、面板边框、压条与玻璃板块对象；beam 的截面滚转角也无显式控制，锐角交汇处容易出现穿插或缺口。
- 建议：新增 `surface.diagrid` / `surface.panelize` 节点：输入曲面与 U/V 或菱形网格参数，直接输出面板、边框与节点球；同时保留任意点对 beam 的通用接口。

### 3.4 无 UV 面板化与板块统计（P1）
- 本轮用 Python 在玻璃表面函数 `surf_pt` 上采样，再手工连 beam；但 Blueprint 图本身不理解“U 向面板数、V 向分格、板块尺寸、玻璃分割线”。
- 缺少按 UV 切割曲面、统计每块玻璃面积/边长/平面度、把不规则四边形优化为可制造板块的链路。
- 建议：提供参数化曲面的 UV 采样与 panelize 节点，输出每块面板的边界曲线、平面度与面积参数，供后续下单表使用。

---

## 4. SubD

### 4.1 只有原语，无控制笼编辑（P1）
- catalog 的 SubD 节点仅有 `subd.box/sphere/cylinder/torus/extrude_box/to_nurbs_box`。
- 本轮木质穹顶鼓包只能取 `subd.sphere` 后做非均匀 `transform.scale`；无法把球的控制点向一侧拉长、压平、掀起，形成哈尔滨那种有方向性的雕塑壳。
- 缺少：任意控制笼导入、顶点/边/面选择、点位移、边循环缩放、crease、局部细分等级与对称约束。
- 建议：新增 cage 输入与编辑节点序列（move vertex、scale face、crease edge、subdivide），或提供 `subd.from_points/faces` 结构化输入。

### 4.2 `face_index` 魔法数字不稳定（P2）
- `subd.extrude_box` 需要填写整数 `face_index`；节点文档未给出 box 各面编号规则，换参数后极易选错面。
- 建议：用语义枚举（+X/−X/+Y/−Y/+Z/−Z）替代裸整数，并在 catalog 中给出默认盒子的面编号图。

### 4.3 SubD 结果在导出后丢失类型信息（P2）
- `eval` 的汇总中 `subd_count=0`、`nurbs_solid_count=0`；OBJ/STEP 侧只剩普通 mesh，无法回溯哪一部分来自 SubD、哪一部分为 NURBS 精确面。
- 建议：导出统计中按来源类型分别计数，或在 mesh 名称/图层中保留 `SubD`/`NURBS` 标记选项。

---

## 5. 材料、颜色与渲染

### 5.1 OBJ→render 丢失 MTL 颜色，白色被调色板覆盖（P0）
- 实测 `.mtl` 中颜色完全正确：白色壳 `Kd 0.933 0.941 0.961`、广场 `0.765 0.776 0.800`、玻璃 `0.529 0.745 0.882`、木材 `0.737 0.518 0.322`。
- 但 PNG 中白色壳呈鼠尾草绿、广场呈棕橙色、玻璃偏铜色；这些颜色正好对应渲染器内置的 6 色调色板（bronze、slate、sage、copper、steel、clay）按 mesh 索引轮换的结果。
- 代码证据（只读核查）：`render.rs` 的 `mesh_color` 对 `[255,255,255]` 和默认灰 `[192,192,192]` 返回 `PALETTE[index % 6]`；OBJ 导入路径显然没有把 MTL 的 Kd 回填为 mesh.color，于是所有部件都落入调色板。
- 影响：规定颜色（白铝板 `[238,240,245]`、玻璃 `[135,190,225]`、深铝 `[55,65,78]`、木 `[188,132,82]`、水 `[70,92,115]`）在最终预览中无法校核；纯白更是永远无法经此路径渲染成白色。
- 建议：OBJ loader 解析同目录 `.mtl` 的 `newmtl/Kd` 并写入 mesh.color；渲染器仅当颜色确实未定义时才用调色板，且应在日志中提示“颜色来自调色板回退”。

### 5.2 视口材质只有 RGB，无透明与物理参数（P1）
- `output.viewport` 只有 `name/layer/r/g/b`；没有 alpha、不透明度、粗糙度、金属度、反射、法线或贴图。
- 本轮玻璃只能用不透明浅蓝实体，木核必须移出玻璃表面才能可见；真实建筑中“玻璃后透出木质内壳”的层级关系无法表达。
- MTL 侧输出也只有 Kd，未见对玻璃的 d/Tr（透明）处理。
- 建议：材质参数扩展为 color + opacity + roughness + metalness，并确保 OBJ MTL（Kd、d/Tr、Ns）在 loader 与 renderer 中闭环。

### 5.3 渲染器无抗锯齿/纹理/环境语境（P2）
- 1200×900 四视图可读，但大三角面上的长直边与阶梯锯齿明显；无阴影、无环境反射、无地面湿地/水面语境。
- 这对 Round 1 校核形体足够，但无法评价铝板泛光、玻璃反射与木材纹理。
- 建议：至少支持 MSAA 或超采样、简单阴影与可配置的背景环境；纹理可后置。

---

## 6. 导出：STEP 与 OBJ

### 6.1 STEP 不是分析曲面（P1）
- `eval` 汇总的 `nurbs_solid_count=0`、`curve_count=0`，导出的 STEP 本质上是三角网格的封装，而不是可编辑的 NURBS B-rep 面、边与拓扑。
- 在其他 CAD 中打开后难以继续做修剪、布尔、面板展开与 CNC 下料。
- 建议：区分“mesh STEP”与“analytic STEP”：对 `nurbs.*` 结果输出真正的 surface/face 实体，并在汇总中报告面类型分布。

### 6.2 重叠体直接进入导出（P1）
- 由于没有 boolean/trim（见 3.2/2.3），壳—玻璃—木核—坡道的内部面与自交面一并写入 OBJ/STEP。
- 对渲染影响有限，但污染体积/面积统计，也让下游结构与制造流程不可用。
- 建议：导出前提供可选的“布尔合并/自交修复”步骤；或在报告中单独输出自交面数量提示。

---

## 7. 参数化与图结构

### 7.1 图纸过度依赖 Python 预计算（P1）
- 壳体高度、宽度、S 形中心、网格采样全部在 Python 中算成绝对点列，再以 `points_json` 字符串注入节点；Blueprint 图内部唯一的原生参数滑杆是 `overall_scale`。
- 因此改一个峰值高度或截面宽度必须回 Python 重跑，而不是在图内拖动滑杆完成；这与“参数化图”的目标有距离。
- 建议：为 loft 提供参数化截面生成链（range → eval_expr → make_vec3 → nurbs_from_points），使脊线高度、宽度、中心偏移可由图内列表与滑杆驱动。

### 7.2 `points_json` 不透明且无校验（P2）
- 点列以 JSON 字符串传入，图编辑器中无法预览或微调；节点数 805、wire 824，全部节点 `position=[0,0]`，在桌面编辑器里会重叠成不可读图。
- 建议：支持真正的 Vec3List 输入 pin；生成脚本应对节点自动布局（x 按阶段、y 按部件分行）；`eval` 应校验 points_json 并给出节点级错误定位（当前解析错误仅报告缺字段）。

### 7.3 蓝图必填字段不友好（P2）
- 探针发现：自建蓝图缺少 `description` 字段时，`eval` 直接报 `missing field description` 并以 rc=1 退出；catalog/帮助中没有列出最小 schema。
- 建议：缺省 `description`，或在错误信息中给出最小合法文档骨架；`catalog --schema` 可输出顶层字段与默认值。

---

## 8. CLI 易用性

### 8.1 `eval/render --help` 不可用（P2）
- 三条子命令加 `--help` 均返回 `unknown option '--help'` 与 JSON 错误（rc=1）；只有顶层 `--help` 有效。
- 建议：各子命令支持 `--help/-h` 并返回与顶层一致的用法文本。

### 8.2 `catalog --compact` 不含默认值与说明（P2）
- compact 输出只给 pin 名和类型，不给默认值、范围与一句话用途；写脚本时仍需查源码或反复试错。
- 建议：compact 至少保留 `default` 与 `description` 字段，并增加按 kind 过滤的选项（如 `catalog --kind nurbs.*`）。

### 8.3 帮助文本与实现不一致（P2）
- 顶层帮助中 `render --views` 只列举 `4view|perspective|front|top`，但实现还接受 `right` 与多种别名（`persp`、`3/4`、`four`、`grid`），未在帮助中说明。
- 建议：帮助与 `normalize_views` 共用同一份常量表，避免文档漂移。

### 8.4 `inspect` 输出过噪（P2）
- 默认输出包含每个 section 的全部 hit points，命令行会被大段 JSON 淹没；本轮脚本只能截断前 1600 字符并从顶层字段里抠 bbox。
- 建议：增加 `--summary`（仅 bbox/mesh/triangle/部件清单）与截面点数上限选项；并允许 `--sections` 结果只输出每条截面的 bbox/点数。

---

## 9. 哈尔滨形体在 Round 1 的具体缺口（建模复盘）

1. **飘带读作穹顶**：大剧院长度 68 m、宽度 54 m、高度 55 m，宽高比接近 1；加之截面快速升峰，远景更像雪丘/帐篷而非沿江展开的长飘带。后续应拉长长向（控制表放缓升峰、加长尾部衰减）、降低峰宽比，并让一侧截面贴地、另一侧抬起卷曲。
2. **缺少截面不对称与脊线扭转**：当前只有平面中心 `cy` 偏移；真实屋顶的脊线在平面与竖向同时游走，截面法向也随之变化。需要 section rotation/roll 的逐截面控制（见 1.4）。
3. **玻璃中庭体量感不足以区分“幕墙”与“实体山丘”**：因玻璃不透明、内部无空间层次，中央蓝丘与两侧白丘只是颜色不同的三个山丘。需要透明材质 + 内层木壳 + diagrid 板块的组合（见 5.2、3.4）。
4. **观景坡道的“螺旋”关系弱**：Round 1 坡道是东南广场向西北升起的直斜桥带，靠支撑柱落地；尚未形成贴着飘带壳面盘旋、最终融入屋顶的路径。需要 curve-on-surface 路径与壳面修剪（见 2.3）。
5. **场地语境缺失**：只有平板广场与两块矩形水池，没有松花江岸线、湿地植被与远景天际线；这属于场景丰富度问题，不影响结构节点结论，但影响建筑读图与评审判断。

---

## 10. 建议的修复顺序（按性价比）

1. **OBJ loader 读取 MTL Kd 并回填 mesh.color**；渲染调色板只作未定义颜色的回退并给出警告。这一项直接恢复所有颜色校核能力，改动面小。
2. **新增 `list.collect_curves`**，打通 `nurbs.loft` / `list.loft_curve_list` 的任意截面输入；附一个“3 条 NURBS 截面 loft”的官方最小示例蓝图。
3. **loft 增加 guide curves 与开放曲面模式**，并支持超过 4 个截面；同步文档说明插值与框架定义（同时澄清 `nurbs.sweep1` 的坐标系）。
4. **材质参数扩展**：opacity/roughness/metalness，MTL 输出 d/NS 并在 loader/renderer 中闭环；让玻璃—木核层次可表达。
5. **曲面操作三件套**：thicken、trim/project、boolean union/cut；这是从“视觉拼装”走向“可制造模型”的分水岭。
6. **UV panelize/diagrid 节点**：用统一节点替代脚本内数百个 beam 样板，同时产出面板面积/边长统计。
7. **SubD 控制笼编辑链**：cage 导入、点/面变换、crease 与局部细分。
8. **CLI 收尾**：子命令 `--help`、catalog 默认值、inspect `--summary`、蓝图 schema 提示与节点自动布局。
