import { isLengthField } from "./lengthDraft";
import { EXTRA_PIN_ZH } from "./blueprintZhPorts";
import { EXTRA_DEFINITION_ZH } from "./blueprintZhDefinitions";
import type { NodeSpec, PinDef, PinType } from "../../types/blueprint";
import { blueprintCategoryLabel, readableTitleForKind, type BlueprintLanguage } from "./blueprintReadability";

const PIN_TYPES_ZH: Record<PinType, string> = {
  Exec: "执行信号", Float: "数值", Int: "整数", Bool: "布尔值", String: "文本",
  Vec3: "三维点或向量", Plane: "平面", Interval: "区间", Curve: "曲线", Geometry: "几何", Brep:"原生边界表示", BrepList:"原生边界表示列表", NurbsCurve:"原生 NURBS 曲线数据", NurbsSurface:"原生 NURBS 曲面数据",
  FloatList: "数值列表", BoolList: "布尔列表", CurveList: "曲线列表",
  GeometryList: "几何列表", Vec3List: "三维点或向量列表", FloatTree: "数值树",
  BoolTree: "布尔树", Vec3Tree: "三维点或向量树", PhysicsGoals: "物理目标列表", EdgeRefs:"原生边引用", FaceRefs:"原生面引用", VertexRefs:"原生顶点引用",
};

const PIN_ZH: Readonly<Record<string, string>> = {
  a: "A", b: "B", c: "C", d: "D", x: "X", y: "Y", z: "Z",
  exec: "执行", condition: "条件", true_exec: "条件为真", false_exec: "条件为假",
  then_0: "第 1 步", then_1: "第 2 步", then_2: "第 3 步",
  max: "最大值", min: "最小值", value: "值", values: "值列表", result: "结果",
  length: "长度", lengths: "长度列表", width: "宽度", depth: "进深", height: "高度",
  count: "数量", radius: "半径", outer_radius: "外半径", inner_radius: "内半径",
  rotation_deg: "旋转角（°）", bottom_radius: "底面半径", top_radius: "顶面半径",
  rx: "X 半轴", ry: "Y 半轴", rz: "Z 半轴", end_width: "终点宽度", end_depth: "终点进深",
  angle: "角度", angle_deg: "角度（°）", angle_rad: "角度（rad）",
  count_x: "X 向数量", count_y: "Y 向数量", count_z: "Z 向数量",
  step_x: "X 向步进", step_y: "Y 向步进", step_z: "Z 向步进", total_angle_deg: "总角度（°）",
  start_angle_deg: "起始角度（°）", end_angle_deg: "终止角度（°）",
  allow_reverse: "允许反转方向", segments: "分段数", divisions: "分割数", sections: "截面", tolerance: "容差",
  start: "起点／起值", end: "终点／终值", starts: "起点组", ends: "终点组",
  center: "中心", centers: "中心列表", origin: "原点", base: "基准",
  point: "点", points: "点列表", target: "目标", targets: "目标列表",
  normal: "法向", axis: "轴向", x_axis: "X 轴", y_axis: "Y 轴",
  direction: "方向", vec: "向量", vector: "向量", vectors: "向量列表",
  unitize: "单位化", factor: "系数", scale: "比例", scale_x: "X 比例", scale_y: "Y 比例", scale_z: "Z 比例",
  step: "步长", delta: "位移", distance: "距离", signed_distance: "有符号距离", offset: "偏移距离",
  curve: "曲线", curves: "曲线列表", rail: "轨道曲线", profile: "截面", plane: "平面",
  geometry: "几何", brep: "边界表示", mesh: "网格", solid: "实体", surface: "曲面",
  uv_space:"UV 参数域", patch:"原生曲面", patch_low:"曲面低侧", patch_high:"曲面高侧", plane_low:"平面低侧", plane_high:"平面高侧",
  bounds: "范围", domain: "区间", interval: "区间", u: "U", v: "V", t: "参数 t",
  cap: "封口", closed: "闭合", index: "索引", indices: "索引列表", list: "列表",
  input: "输入", name: "名称", layer: "图层", color: "颜色", opacity: "不透明度",
  red: "红", green: "绿", blue: "蓝", pattern: "模式列表", invert: "反转",
  degree: "次数", expression: "表达式", margin: "边距", thickness: "厚度",
  dot: "点积", goals: "目标列表", rest_lengths: "静止长度", rest_angles: "静止角度（rad）",
  stiffness: "刚度", force: "力向量", pivot: "顶点索引", groups: "粒子分组",
  max_iterations: "迭代上限", force_tolerance: "力残差容差",
  iterations: "迭代次数", status: "求解状态", max_free_force: "最大未平衡力",
  max_distance_error: "最大长度误差", max_angle_error: "最大角度误差（rad）",
  edges:"边引用列表",faces:"面引用列表",vertices:"顶点引用列表",min_lengths:"长度下界",max_lengths:"长度上界",from_prefix:"源路径前缀",to_prefix:"目标路径前缀",
  old_to_new: "旧索引到新索引", edges_a: "边起点索引", edges_b: "边终点索引", boundary_indices: "边界粒子索引",
  corner_00: "角点 00", corner_10: "角点 10", corner_11: "角点 11", corner_01: "角点 01",
  count_u: "U 向粒子数", count_v: "V 向粒子数", corner_indices: "角点索引", particle_indices: "全部粒子索引",
  hinge_a: "铰链边起点 A", hinge_b: "铰链边终点 B", hinge_c: "正向板对角点 C", hinge_d: "反向板对角点 D", skipped_hinges: "未生成铰链的内边数",
  weld_tolerance: "焊接距离容差", tension: "膜面张力", pressure: "压力",
  radii: "粒子半径", max_penetration: "最大穿透量",
};

const DEFINITIONS_ZH: Readonly<Record<string, string>> = {
  "event.on_build": "构建时发出执行信号。",
  "flow.branch": "按条件选择一条执行路径。",
  "flow.sequence": "按端口顺序执行三条路径。",
  "input.float_slider": "在指定范围内调节小数。",
  "input.int_slider": "在指定范围内调节整数。",
  "input.float_literal": "输出一个可输入的数值。",
  "input.int_literal": "输出一个可输入的整数。",
  "input.float_list": "输出有序数值列表。",
  "input.bool_list": "输出有序布尔列表。",
  "input.float_tree": "输出带分支路径的数值树。",
  "input.bool_tree": "输出带分支路径的布尔树。",
  "input.bool_toggle": "切换真与假。",
  "input.gh_boolean_relay": "优先传递连线输入的真或假；未连线时使用已储存的布尔值。",
  "input.vec3": "从 XYZ 坐标得到点或向量。",
  "input.plane": "输出定位与定向使用的平面。",
  "math.add": "计算两数之和。",
  "math.sub": "从 A 减去 B。",
  "math.mul": "计算两数之积。",
  "math.div": "用 A 除以 B。",
  "math.expression_scalar": "按表达式计算数值。",
  "math.make_vec3": "把三个坐标组合为三维点。",
  "math.break_vec3": "拆出三维点的 XYZ 坐标。",
  "math.construct_domain": "用起值和终值构造区间。",
  "math.deconstruct_domain": "拆出区间的起值与终值。",
  "math.sin_cos": "计算角度的正弦与余弦。",
  "curve.line": "连接起点与终点。",
  "curve.polyline": "依序连接各点。",
  "curve.nurbs_points": "拟合通过给定点的曲线。",
  "curve.circle": "按中心与半径构造圆。",
  "curve.circle_plane": "在给定平面构造圆。",
  "curve.rectangle": "按宽与深构造矩形。",
  "curve.rectangle_plane": "在给定平面构造矩形。",
  "curve.arc": "按半径与角度构造圆弧。",
  "curve.arc_plane": "在给定平面构造圆弧。",
  "curve.join_native": "在指定平面按输入顺序精确连接原生曲线，允许调整方向但不改变真实端点。",
  "curve.offset_native": "按指定平面中的有符号左侧距离偏移原生曲线；保持已认证的解析曲线。",
  "curve.offset_normal": "实验性法向偏移；跨端结果不同。",
  "curve.offset_2d_miter": "在 XY 平面以尖角连接偏移段。",
  "solid.box": "按尺寸构造长方体。",
  "solid.cylinder": "按半径与高度构造圆柱。",
  "solid.sphere": "按中心与半径构造球体。",
  "solid.extrude": "沿指定向量挤出原生曲线；开放曲线成面，经认证的闭合平面轮廓可封口成体。",
  "solid.offset": "按有符号距离偏移闭合实体。",
  "solid.cap_holes": "用平面填补闭合开口。",
  "nurbs.trim_srf": "修剪真实原生表面，平面可保留旧洞口；显式 UV 模式沿 NURBS 面原生参数域裁剪。",
  "nurbs.offset_shell": "沿支持的原生平面真实法向加厚，保留洞口、生成闭合实体。",
  "nurbs.split_surfaces": "按原生交线将相交的 NURBS 面与有限平面各切为两份开曲面。",
  "nurbs.planar_trimmed": "用原生圆或闭合平面折线作外边界，允许同平面的圆形与多边形洞口；零厚度为开曲面，非零为实体。",
  "solid.loft_sections": "按 A→B→C→D 输入对应角点的原生闭合凸多段线截面，允许不同形状、尺寸、面内旋转及任意共同倾斜轴；Cap 仅封首尾，中间折棱保留。开放放样接受两条原生直线截面。",
  "solid.boolean_difference": "从保留实体中减去刀具实体。",
  "solid.pipe": "沿原生直线或圆形轨道构造精确管，轨道可来自曲线变换。",
  "nurbs.sweep1": "沿单条轨道扫掠截面。",
  "nurbs.sweep2": "沿双轨扫掠截面。",
  "nurbs.loft": "在有序原生曲线截面之间放样精确曲面。",
  "transform.move": "按向量平移原生曲线或实体，保持原有类型。",
  "transform.rotate_axis": "绕指定轴旋转原生曲线或实体，保持原有类型。",
  "transform.scale": "以基准点按轴缩放原生曲线或实体，保持原有类型。",
  "transform.scale_xyz": "沿三轴分别缩放原生曲线或实体，保持原有类型。",
  "transform.linear_array": "沿步进向量阵列，数量含原件。",
  "transform.rectangular_array": "沿三组正交步进向量阵列。",
  "transform.polar_array": "绕指定轴阵列，整圈不重复末位。",
  "transform.orient": "将几何从源平面转到目标平面。",
  "list.curve_divide": "按段数取得曲线等分点。",
  "solid.beam": "在起点和终点之间构造矩形梁。",
  "list.beams_between": "配对两组点，短列表重复末点。",
  "list.series": "按起值、步长和数量生成数列。",
  "list.range": "在起值与终值之间等分。",
  "list.make_vec3": "按坐标列表生成三维点组。",
  "tree.make_vec3": "按路径匹配分支并构造点。",
  "tree.cull_points": "按每个分支的模式筛选点。",
  "tree.sphere": "为每个树分支中的点构造球。",
  "output.viewport": "将接入几何显示在视口。",
  "output.curve_preview": "将接入曲线送往预览。",
  "vector.unit_x": "输出沿世界 X 轴的向量。",
  "vector.unit_y": "输出沿世界 Y 轴的向量。",
  "vector.unit_z": "输出沿世界 Z 轴的向量。",
  "vector.between_points": "求从起点指向终点的向量。",
  "vector.add": "逐坐标相加两个向量。",
  "vector.subtract": "从向量 A 减去向量 B。",
  "vector.cross": "求垂直于两个向量的叉积。",
  "vector.dot": "计算两个向量的点积。",
  "vector.length": "计算向量的欧氏长度。",
  "vector.unitize": "保持方向并将长度设为一。",
  "vector.amplitude": "改变向量长度。",
  "vector.angle": "求两个非零向量的夹角。",
  "vector.rotate": "绕指定轴按角度旋转向量。",
  "brep.deconstruct_topology": "读取原生边、面、顶点身份，保留源成员索引，不输出显示网格索引。",
  "brep.select_edges": "按每个源成员从0起的索引筛选边；非零方向筛选双向平行直边，零向量不限制方向。",
  "brep.select_faces": "按每个源成员从0起的索引筛选面；非零方向仅筛选外法线同向的平面。",
  "solid.fillet_edges_exact": "对同一几何的选定原生边按半径倒圆，空选择保留输入。",
  "solid.chamfer_edges_exact": "对同一几何的选定原生边按两侧等距倒角，空选择保留输入。",
  "solid.boolean_many": "一次原生布尔运算处理有序闭合实体集合，保留所有真实结果。",
  "solid.boolean_sets": "一次原生布尔运算处理目标 A 和工具 B，切分保留所有分块而非刀具。",
  "solid.shell_openings_exact": "按正向内缩厚度移除指定面并抽壳；无指定面时保留封闭空腔。",
  "brep.extract_faces": "原位复制带真实修剪边界的开放面片，保留源实体。",
  "physics.clamp_length": "仅当长度越过上下界时施加弹性修正，可仅设上界或下界。",
  "physics.equalize_lengths": "使同组配对构件长度趋近当前均值，均值随其他目标变化。",
  "tree.partition_points": "按指定数量顺序分组，保留末尾不足一组的点。",
  "tree.flatten_points": "按原分支与点次序合并为单个列表。",
  "tree.graft_points": "在路径后追加组内点索引，保留空分支。",
  "tree.simplify_points": "移除共享路径索引，每条非空路径至少保留一级。",
  "tree.shift_points": "各分支独立移位；开启循环时，正值将首项移到末尾。",
  "tree.replace_point_path_prefix": "按分号分隔的路径索引替换前缀，重合分支顺序合并。",
  "list.cross_reference_points": "每个A与每个B配对，以A优先顺序输出两组对应点。",
  "vector.display": "在基点显示箭头，不生成几何。",
  "plane.construct": "从原点及两轴构造平面。",
  "plane.deconstruct": "拆出平面的原点、轴与法向。",
  "plane.closest_point": "求给定点在平面上的投影。",
  "list.vectors_between_points": "由配对的起点与终点求向量。",
  "list.vector_lengths": "求列表中每个向量的长度。",
  "tree.vector_lengths": "逐分支求向量长度。",
  "physics.grid_mesh": "按四角点生成双线性四边网格粒子及零基面索引树；U 向最快、数量含端点。可改变密度，无需手改面索引。",
  "physics.mesh_topology": "从三角／四边网格提取粒子、边、边界及有向铰链索引；零容差保留原点。铰链包括四边面第一至第三点的分片对角线；歧义内边计数，不猜测。",
  "physics.mesh_display": "用求解后的粒子和原面索引显示三角／四边网格；只读预览，不能烘焙成 CAD 实体。",
  "physics.area_tension": "用膜面张力使网格趋向减小总面积，每四边形按第一点到第三点的对角线分片。",
  "physics.pressure": "向闭合且绕向一致的三角或四边网格施加有符号压力。正值膨胀、负值收缩，仅用于形态寻找。",
  "physics.anchor": "将粒子固定在目标位置。",
  "physics.spring": "使粒子对趋向指定长度。",
  "physics.load": "向指定粒子施加力。",
  "physics.angle": "使三粒子形成指定夹角。",
  "physics.planarize": "使每组粒子向同一平面靠拢。",
  "physics.on_plane": "使指定粒子趋向给定平面。",
  "physics.direction_angle": "约束两个有向线段的夹角。",
  "physics.hinge": "绕共享边控制两片板的折角。",
  "physics.sphere_collision": "排斥互相重叠的粒子球。",
  "physics.merge_goals": "汇集多个物理目标列表。",
  "physics.solve": "迭代求解约束与力的平衡。",
};

const STEPS: Readonly<Record<string, { zh: string[]; en: string[] }>> = {
  "math.brep_mass_props": {zh:["接入原生 B-Rep；以米为坐标单位，面积为 m²、体积为 m³。","闭合实体可求体积与均匀密度质心；开放曲面不算体积，部分裁切曲面的面积暂不可用。","密度单位 kg/m³；改变密度只影响质量 kg。可将有数值的输出接下游，认证区间不替换为中值，不可用不当作零。"],en:["Connect native B-Rep geometry; world coordinates are in m, area in m² and volume in m³.","Closed solids may provide volume and uniform-density centroid. Open sheets have no volume; area is unavailable for some trimmed surfaces.","Density in kg/m³ changes only mass in kg. Wire available scalar quantities downstream; certified intervals are not replaced by midpoints and unavailable quantities are not zero."]},
  "physics.clamp_length": {zh:["输入从0起的成对粒子索引。","填写上下界，单值广播；不需要的界限可留空。"],en:["Enter zero-based paired particle indices.","Set bounds; one value broadcasts and an unused bound can be empty."]},
  "physics.equalize_lengths": {zh:["连接成对粒子索引。","使用独立组件为不同组分别求均值。"],en:["Connect paired particle indices.","Use separate components for independent group means."]},
  "brep.deconstruct_topology": {zh:["连接原生几何。","按需接边或面筛选组件。","拓扑引用本身不烘焙。"],en:["Connect native geometry.","Connect an edge or face selector.","Topology references are not bakeable."]},
  "brep.select_edges": {zh:["接入边引用。","每个成员从0编号；不填索引表示全选。","非零方向筛选双向平行直边。"],en:["Connect edge references.","Indices are zero-based per member; empty means all.","A nonzero direction filters parallel straight edges."]},
  "brep.select_faces": {zh:["接入面引用。","每个成员从0编号；不填索引表示全选。","非零方向筛选外法线同向的平面。"],en:["Connect face references.","Indices are zero-based per member; empty means all.","A nonzero direction filters aligned outward planar normals."]},
  "solid.fillet_edges_exact": {zh:["连接原几何及同源边引用。","填入倒圆半径（米）。","检查输出，烘焙时才写入CAD。"],en:["Wire geometry and its own edge references.","Set radius in metres.","Inspect the output; bake separately."]},
  "solid.chamfer_edges_exact": {zh:["连接原几何及同源边引用。","填入两侧倒角距离（米）。","检查输出，烘焙时才写入CAD。"],en:["Wire geometry and its own edge references.","Set equal setbacks in metres.","Inspect the output; bake separately."]},
  "solid.boolean_many": {zh:["收集 2–16 个闭合原生实体，连接 List。","operation 填 union、difference 或 intersection；差集按首个实体减去后续全部。","预览完整结果；烘焙才写入工程。"],en:["Connect an ordered list of 2–16 closed native solids.","Set operation to union, difference or intersection; difference subtracts all later items from the first.","Preview all results; Bake is the explicit document edit."]},
  "solid.boolean_sets": {zh:["A 连接目标集合，B 连接工具集合（每组至少一个，总计不超过16）。","operation 填 union、difference、intersection 或 split。","Split 输出全部分块且不输出刀具；烘焙一次性发布所有结果。"],en:["Connect stock A and tools B (at least one each, up to 16 total).","Set operation to union, difference, intersection or split.","Split returns every piece, not cutters; Bake publishes the whole result in one edit."]},
  "solid.shell_openings_exact": {zh:["连接原几何及同源面引用。","填入向内厚度（米）。","无选面时保留封闭空腔。"],en:["Wire geometry and its own face references.","Enter inward thickness in metres.","No selected face leaves a sealed cavity."]},
  "brep.extract_faces": {zh:["连接待提取面引用。","预览开放面片，原实体不变。","烘焙几何输出发布独立面片。"],en:["Connect selected native faces.","Preview the open sheets; originals are unchanged.","Bake the geometry output for independent sheets."]},

  "curve.line": { zh: ["连接起点与终点。", "将曲线输出接到下游。"], en: ["Connect a start point and an end point.", "Use the curve output downstream."] },
  "curve.join_native": { zh: ["按端点连接顺序汇集原生曲线，接入曲线列表与所属平面。", "允许反转只调整曲线方向，不自动吸合真实缝隙；闭合要求首尾相连。", "将输出接入预览、变换或挤出。"], en: ["Collect native curves in endpoint order and connect the list and its plane.", "Optional reversal changes direction only; genuine gaps are not snapped. Closing requires meeting endpoints.", "Connect the result to preview, transforms or extrusion."] },
  "curve.offset_native": { zh: ["接入原生曲线及其所属平面。", "正值向曲线左侧偏移（同向圆缩小），负值向相反方向；零距离保留原样。", "用输出进行预览或后续挤出。"], en: ["Connect a native curve and its plane.", "Positive distance offsets to the left (shrinks a consistently oriented circle); negative reverses it; zero preserves the source.", "Connect the resulting curves to preview or extrusion."] },
  "nurbs.perp_frames": { zh: ["连接一条原生曲线，数量为 0–1024 的整数；数量为 1 时仅取起点。", "采样沿原生曲线等参数分布，不是等弧长；标架通过平行运输保持旋转最小。", "原点列表可连接复制到点；三个单位轴连接矢量显示，以原点列表作基点。"], en: ["Connect one native curve and an integer count from 0 to 1024; one returns the start.", "Stations use equal curve parameters, not equal arc length; parallel transport minimizes twist.", "Connect origins to Copy to Points and unit axes to Vector Display with origins as its base."] },
  "nurbs.rebuild_curve": { zh: ["接入原生曲线，设置次数与控制点数。", "开放曲线保持端点，闭合曲线沿用周期拟合；重构不保证形状完全不变。", "将拟合后的原生曲线接入预览、等分或其他建模组件。"], en: ["Connect a native curve and set its degree and control count.", "Open curves preserve endpoints; closed curves retain periodic fitting. Rebuild may change the shape.", "Connect the native fitted curve to preview, Divide or modeling nodes."] },
  "curve.fillet_corners": { zh: ["接入开放或闭合线性折线，输入实际半径（米），例如 500mm。", "保留原生有理圆弧和相切的直线段；半径过大导致相邻圆角重叠时不自动缩小。", "将曲线接入预览、等分；开放曲线可接开放挤出。旧采样输入只为兼容存档，不影响原生几何。"], en: ["Connect an open or closed linear polyline and enter the actual radius in metres, e.g. 500mm.", "Retain native rational circular arcs and tangent straight spans; overlapping fillets do not silently shrink the radius.", "Connect the curve to preview or Divide; an open curve can feed open Extrude. Legacy samples are kept for compatibility and do not control the native shape."] },
  "list.polyline_from_points": { zh: ["按顺序连接点列表；需要环形边界时开启闭合。", "每段保留直线，可接原生挤出或预览。"], en: ["Connect an ordered point list and enable Closed for a loop.", "The line segments stay native for preview or extrusion."] },
  "list.nurbs_from_points": { zh: ["点列表是控制点，不是曲线必须通过的插值点。", "闭合时可形成周期曲线；旧版采样值不改变原生几何。"], en: ["Supply control points, not points the curve must pass through.", "Closed lists can produce periodic curves. Legacy sampling does not change native geometry."] },
  "nurbs.blend_curves": { zh: ["按方向连接 C0 的终点和 C1 的起点。", "默认三次匹配切向。开启 G2 后使用五次曲线，在调整鼓度时也保持两端曲率。"], en: ["Connect the end of C0 to the start of C1 in the authored direction.", "The cubic matches tangents. G2 uses a quintic that preserves endpoint curvature when bulge changes."] },
  "curve.sub_curve": { zh: ["接入原生曲线，设置 0 ≤ T0 < T1 ≤ 1。", "T0/T1 是原曲线参数域比例，不是弧长比例；截取结果保留原生曲线，不改变输入。", "将截取曲线接入预览、等分或扫掠等组件。"], en: ["Connect a native curve and set 0 ≤ T0 < T1 ≤ 1.", "T0 and T1 are fractions of the original parameter domain, not arc length. The source is unchanged.", "Connect the trimmed native curve to preview, Divide or sweep nodes."] },
  "list.collect_curves": { zh: ["先接列表 A、B，再按 C0 到 C11 顺序接单条或匹配后的原生曲线组。", "不改变曲线本身，在视口检查曲线预览。", "将曲线列表连接至原生曲线连接或放样。"], en: ["Connect lists A and B first, then native curves or matched groups in C0–C11 order.", "Inspect the curve preview in the viewport; the source geometry is unchanged.", "Connect the collection to native Join or Loft."] },
  "list.collect_curves_dynamic": { zh: ["依次连接列表 A、B 及 C0 到 C7 原生曲线。", "在视口检查曲线预览。", "将曲线列表连接至原生曲线连接或放样。"], en: ["Connect lists A and B and then C0–C7 native curves in order.", "Inspect the curve preview.", "Connect the collection to native Join or Loft."] },
  "nurbs.loft": { zh: ["连接按截面顺序整理的开放原生曲线列表；闭合四截面另有 polyline4 专用模式。", "根据轮廓选择现有均匀或弦长选项，检查放样预览。"], en: ["Connect ordered open native curve sections; aligned closed sections have a separate polyline4 mode.", "Choose an applicable uniform or chord-length mode and inspect the loft preview."] },
  "solid.pipe": { zh: ["接入原生直线或圆形轨道，可使用变换后的曲线。", "填写半径，检查闭合管体预览。"], en: ["Connect a native line or circular rail, including a transformed curve.", "Set the radius and inspect the closed pipe preview."] },
  "solid.sweep_rect": { zh: ["接入原生直线轨道，可来自变换后的曲线。", "填写截面的宽度与进深，设置向上参考向量。"], en: ["Connect a native straight rail, including a transformed line.", "Set section width, depth and an up vector."] },
  "nurbs.sweep1": { zh: ["连接原生轨道和开放截面曲线，可使用变换后的曲线。", "检查扫掠曲面；采样数只影响显示。"], en: ["Connect native rail and open section curves, including transformed curves.", "Inspect the swept surface; sampling controls affect display."] },
  "solid.beam": { zh: ["连接起点与终点。", "在精确模式使用等截面。"], en: ["Connect the start and end points.", "Use a constant section for native exact mode."] },
  "solid.offset": { zh: ["连接支持的闭合原生实体。", "输入偏移距离，正值外偏。", "检查全新的输出实体。"], en: ["Connect a supported closed native solid.", "Enter an offset distance; a positive value grows the solid.", "Use the new output solid."] },
  "list.copy_to_points": { zh: ["连接要复制的几何。", "接入相对位移向量列表。", "零向量保留原位副本。"], en: ["Connect the source geometry.", "Connect a list of relative world displacements.", "Use a zero vector to keep an original-position copy."] },
  "transform.rectangular_array": { zh: ["连接原生几何。", "填写各轴数量，包含原件。", "设置相互正交的步进向量。"], en: ["Connect the native geometry.", "Set axis counts, including the original station.", "Set mutually orthogonal step vectors."] },
  "solid.extrude": { zh: ["连接原生轮廓曲线，亦可接保曲线变换的几何输出。", "设置挤出方向和长度。", "开放曲线或关闭封口选项生成面；已认证闭合平面轮廓可封口成体。"], en: ["Connect a native profile or the Geometry output of a curve-preserving transform.", "Set the extrusion vector.", "Open curves or Cap off produce sheets; Cap closes certified planar profiles."] },
  "nurbs.extrude": { zh:["连接原生轮廓或保曲线变换的几何端口。","输入挤出向量。","经认证的闭合平面轮廓封口成体，开放曲线成面；采样数仅用于显示。"],en:["Connect the native profile or a curve-preserving transform's Geometry output.","Set the extrusion vector.","Certified closed planar profiles are capped; open curves produce sheets. Sampling counts are display hints."]},
  "list.array_2d": {zh:["连接原生几何，填写X、Y向数量（含原件）。","按每列的X步长和每行的Y、Z步长位移。","合并开启时两输出共用有序原生实体组；关闭时仅输出列表。"],en:["Connect geometry; enter X and Y counts including the source.","Set the X column step and Y/Z row steps.","Merge on exposes the same ordered native bodies through Geometry and List; off leaves only List."]},
  "transform.rotate_z": {zh:["连接原生曲线或实体。","指定基点和绕Z轴的角度。","几何输出保持源类型，曲线可接挤出。"],en:["Connect a native curve or body.","Set the center and Z-axis angle.","Geometry preserves the source type; a curve can feed Extrude."]},
  "transform.rotate_axis": {zh:["连接原生曲线或实体。","指定旋转原点、轴方向与角度。","几何输出保持源类型，曲线可接挤出。"],en:["Connect a native curve or body.","Set the origin, axis and angle.","Geometry preserves the source type; a curve can feed Extrude."]},
  "transform.scale": {zh:["连接原生曲线或实体。","指定基点与三轴比例。","几何输出保持源类型，曲线可接挤出。"],en:["Connect a native curve or body.","Set the center and per-axis factors.","Geometry preserves the source type; a curve can feed Extrude."]},
  "transform.scale_xyz": {zh:["连接原生曲线或实体。","分别设置三轴比例和基点。","几何输出保持源类型，曲线可接挤出。"],en:["Connect a native curve or body.","Set X, Y, Z scale factors and center.","Geometry preserves the source type; a curve can feed Extrude."]},
  "transform.mirror": {zh:["连接原生曲线或实体。","指定镜像平面原点与法向。","几何输出保持源类型，曲线可接挤出。"],en:["Connect a native curve or body.","Set the mirror plane origin and normal.","Geometry preserves the source type; a curve can feed Extrude."]},
  "transform.move": { zh: ["连接原生曲线或实体。", "指定移动向量。", "几何输出保持源类型，曲线可接挤出。"], en: ["Connect a native curve or body.", "Set a displacement vector.", "Geometry preserves the source type; a curve can feed Extrude."] },
  "vector.between_points": { zh: ["连接起点与终点。", "用向量输出驱动移动等操作。"], en: ["Connect start and end points.", "Use the vector to drive a move or another operation."] },
  "vector.display": { zh: ["连接基点与向量。", "在视口检查方向和长度。", "箭头不可选取或烘焙。"], en: ["Connect base points and vectors.", "Check direction and length in the viewport.", "Arrows cannot be selected or baked."] },
  "plane.construct": {zh:["输入原点及两个非平行轴方向。","原生求值生成正交的右手坐标系；红、绿、蓝箭头分别为 X、Y 和法向，长度均为 1 米。","将平面接入原生圆、矩形等组件；预览眼睛只控制显示，不创建 CAD 几何。"],en:["Enter an origin and two nonparallel axis directions.","The native evaluator produces a right-handed orthonormal frame; red, green and blue unit-metre arrows show X, Y and normal.","Wire Plane to native circles, rectangles and other components; its preview eye controls a read-only glyph, not CAD geometry."]},
  "plane.deconstruct": {zh:["连接原生平面。","分别输出原点、X 轴、Y 轴与法向，三个方向为单位向量。","可将原点与任一方向接到向量显示器查看。"],en:["Connect a native plane.","Read its origin, X, Y and normal as separate unit axes.","Wire the origin and a direction to Vector Display to inspect it."]},
  "plane.closest_point": {zh:["连接平面与待投影点。","投影点位于原生平面上，U/V 为局部坐标，有符号距离沿法向计量。","连接投影点到下游几何或打开末端预览。"],en:["Connect a plane and point.","The projected point lies on the native plane; U/V are its local coordinates, and signed distance follows the normal.","Wire the point downstream or inspect the terminal preview."]},
  "tree.partition_points": {zh:["连接有序点列表并填写每组数量。","路径从 0 开始；末组不足指定数量也保留。","将点树接到分支运算，末端预览显示全部实际点。"],en:["Connect an ordered point list and set group size.","Branch paths start at zero; the shorter final group is retained.","Wire the tree to branch operations; terminal preview shows all actual points."]},
  "tree.flatten_points": {zh:["连接点树。","按照原分支与组内点次序合并，不排序或去重。","末端预览显示所得点列表。"],en:["Connect a point tree.","Flatten in authored branch and item order, without sorting or deduplicating.","Terminal preview shows the resulting point list."]},
  "tree.graft_points": {zh:["连接点树。","每个点追加从 0 开始的组内索引，空分支保留。","将输出接到分支操作；末端预览显示全部实际点。"],en:["Connect a point tree.","Append each item's zero-based index to its path, preserving empty branches.","Wire to another tree operator; terminal preview shows the actual points."]},
  "tree.simplify_points": {zh:["连接点树。","移除各分支共享的路径索引，非空路径至少保留一级。","只调整路径，不改变点坐标；末端预览仍显示全部点。"],en:["Connect a point tree.","Remove path indices shared by all branches, leaving at least one index in a nonempty path.","Only paths change; terminal preview still shows every point."]},
  "tree.shift_points": {zh:["连接点树并输入移位数。","每个分支独立处理；正值向列表末端移位，循环关闭时不补点。","将输出与原点树配对或查看末端预览。"],en:["Connect a point tree and enter an offset.","Shift each branch independently; positive values move leading items toward the tail. Without wrapping, do not add items.","Pair with the original tree or inspect terminal preview."]},
  "tree.replace_point_path_prefix": {zh:["连接点树，填写原前缀与新前缀（如 0;2）。","只替换匹配路径；重合路径按原顺序合并。","点坐标不变，末端预览显示这些分支的全部点。"],en:["Connect a point tree and enter old and new prefixes, e.g. 0;2.","Only matching paths change; coincident branches merge in authored order.","Coordinates stay unchanged; terminal preview shows all branch points."]},
  "list.cross_reference_points": {zh:["连接两组点 A 与 B。","每个 A 按顺序与所有 B 配对，两输出均为 A×B 的同序列表。","可分别用于两点向量、梁或其他配对操作；末端预览不生成 CAD 几何。"],en:["Connect two point lists A and B.","Pair each A with every B in order; both outputs contain the aligned A×B lists.","Wire them into vector, beam or other pair operations; terminal preview creates no CAD geometry."]},
  "nurbs.trim_srf": {zh:["连接原生单张平面或全域 NURBS 面；平面模式的闭合外线和孔线必须在原面内。外线可留空，仅添加孔。", "UV 参数域开启时，曲线必须在 XY 坐标中按 u、v 绘制（X=u、Y=v、Z=0），使用原生曲线和真参数边界，不投影任意三维曲线。", "零厚度保留开曲面与原孔；已认证的平面可设置正负厚度成体。"],en:["Connect a native single planar sheet or full NURBS patch. In planar mode, closed boundaries must be coplanar and within the source; leave the outer curve empty to add holes only.","When UV space is enabled use authored XY curves with X=u, Y=v, Z=0 in the native chart, not arbitrary projected world-space curves.","Zero leaves an open sheet. Signed nonzero thickness creates certified planar material only."]},
  "nurbs.offset_shell": {zh:["连接原生单张平面、斜平面或支持的平面 NURBS 面片。", "填写厚度（米）：正值沿负法向、负值沿正法向；零保留开面。", "洞口保留并形成侧壁；任意曲面等距厚壳尚未认证，不返回假实体。"],en:["Connect a native planar sheet, tilted sheet or certified planar NURBS patch.","Set thickness in metres: positive opposite the normal, negative along it; zero keeps the open sheet.","Holes are retained and receive side walls. General curved thickness is not certified and never returns a substitute mesh."]},
  "nurbs.split_surfaces": {zh:["连接相交的有限平面与原生 NURBS 全域曲面（共同真实坐标框架）。", "构建后分别查看曲面低侧、曲面高侧、平面低侧、平面高侧。", "四份均为开曲面，可独立继续编辑或烘焙，不会擅自封口。"],en:["Connect a finite plane and a natural NURBS patch in their common native frame.","Preview the low/high patch and low/high plane outputs separately.","All four are independent open native sheets for further editing or Bake; no cap is invented."]},
  "nurbs.planar_trimmed": { zh: ["连接原生圆或闭合平面折线作外边界，例如由点列生成的闭合多边形。", "将同平面圆形、多边形洞口连接到内孔列表，可混合使用；洞口不得相交或越出外圈。", "厚度为零生成开曲面，正厚度沿负法向、负厚度沿正法向挤出原生闭合实体。"], en: ["Connect a native circle or closed planar line chain, including a closed polyline from points.", "Collect any mix of coplanar circular and polygonal holes; holes must not intersect or leave the boundary.", "Zero thickness creates an open sheet. Positive thickness extrudes along the negative normal, negative thickness along the positive normal; both yield a native closed solid."] },
  "physics.grid_mesh": { zh: ["填写四角点和 U／V 向粒子数量（均包含端点）。", "改变数量时点列与面索引树同时更新。", "将点列和面树接入网格拓扑；角点索引为未焊接的原始索引。"], en: ["Set four corners and the U/V particle counts including endpoints.", "Changing the counts updates points and face indices together.", "Wire points and faces into Mesh Topology; corner indices refer to the original unwelded grid."] },
  "physics.mesh_topology": { zh: ["连接点列与面索引树；每枝三或四个零基索引。", "零容差保留原点，正值按距离焊接；将边端索引接弹簧、边界接锚定、全部粒子索引接载荷。", "将铰链 A/B/C/D 接铰链折角；包括四边面第一至第三点的分片对角线，歧义内边计数并跳过。"], en: ["Connect a point list and face index tree: three or four zero-based indices per branch.", "Zero tolerance preserves particles; positive distance welds. Connect edges to Springs, boundaries to Anchors and all particle indices to Loads.", "Connect hinge A/B/C/D to Hinge Fold. Includes each quad's first-to-third diagonal; ambiguous shared edges are counted and skipped."] },
  "solid.tensile_membrane": {zh:["旧版节点仅保留历史蓝图参数；精确蓝图不可预览。","新建网格粒子生成 → 网格拓扑 → 物理目标与求解器。","将求解点与面树接网格显示；此找形结果不作为结构验算。"],en:["Stored legacy parameters remain readable; this node has no exact preview.","Use Grid Mesh Particles → Mesh Topology → native goals and solver.","Wire solved points and faces to Mesh Display; form finding is not structural certification."]},
  "physics.mesh_display": { zh: ["连接求解后的点列表与同索引面树。", "在视口查看三角面片及边线；关闭预览眼睛即可隐藏。", "此显示不可烘焙或选为原生几何。"], en: ["Connect solved points and the corresponding face index tree.", "Inspect triangles and edges in the viewport; switch the preview eye off to hide them.", "The visual mesh cannot be baked or selected as native CAD geometry."] },
  "physics.area_tension": { zh: ["连接网格拓扑输出的三角／四边面索引树。", "填写膜面张力；与边界锚定、弹簧或载荷合并。", "将目标接求解器，查看新点列。"], en: ["Connect triangular or quad face index branches from Mesh Topology.", "Set area tension and merge with anchors, springs or loads.", "Connect goals to the solver and inspect solved points."] },
  "curve.catenary": { zh: ["垂度模式填两端点与垂直于弦的垂度（米）；零垂度为直线。", "弧长模式填旧原生起终点与弧长（米）；不得短于弦。旧网页模式保留原竖向和最小1mm。", "原生样条密集采样误差目标1mm（非连续严格上界）；接分点、移动或开放挤出。"], en: ["Sag mode: enter endpoints and perpendicular sag in metres; zero gives a line.", "Arc length mode uses the historical origin/end and length in metres, at least the chord. Legacy Web mode preserves the old vertical direction and 1mm minimum.", "Native spline with a sampled 1mm error target, not a continuous certified bound; connect Divide, Move or open Extrude."] },
  "curve.parabola": { zh: ["跨度模式填基线中心、横向轴、上向轴、跨度与有符号矢高（米）。", "顶点／焦点模式：原点为顶点，中心为焦点，长度为半跨。", "输出真二次原生曲线，接分点、移动或开放挤出。"], en: ["Span mode: set baseline centre, axes, span and signed rise in metres.", "Vertex/focus mode: origin is vertex, center is focus, length is half span.", "Connect the exact quadratic curve to Divide, Move or open Extrude."] },
  "curve.hyperbola": { zh: ["填中心、两正交方向、半轴 A/B（米）与无量纲范围。", "XY 模式保留旧原生 radius/height/length；旧网页模式保留原半轴语义。", "输出真有理二次原生曲线，接分点、移动或开放挤出。"], en: ["Set center, two directions, semi-axes A/B in metres and dimensionless extent.", "XY mode preserves old native radius/height/length; legacy Web mode retains its semi-axis semantics.", "Connect the exact rational quadratic curve to Divide, Move or open Extrude."] },
  "physics.pressure": { zh: ["输入闭合且绕向一致的三角／四边面索引树。", "正压力膨胀，负压力收缩；与弹簧或膜面张力共同求解。", "用解算点进行网格显示，不作为结构验算。"], en: ["Connect a closed, consistently wound triangle or quad index tree.", "Positive pressure expands; negative contracts. Combine with springs or area tension.", "Display solved mesh points; do not use the result as structural certification."] },
  "physics.anchor": { zh: ["输入从零开始的粒子索引。", "连接同序目标位置，或固定初始位置。", "将目标列表接到求解器。"], en: ["Enter zero-based particle indices.", "Connect matching targets, or anchor at the initial positions.", "Connect the goals to the solver."] },
  "physics.on_plane": { zh: ["给出从零开始的粒子索引。", "连接目标平面与刚度。", "连接输出目标到求解器。"], en: ["Enter zero-based particle indices.", "Set the destination plane and stiffness.", "Connect the goal to the solver."] },
  "physics.direction_angle": { zh: ["按 A→B 与 C→D 输入两段索引。", "用弧度指定两方向夹角。"], en: ["Enter index pairs for A→B and C→D.", "Set the direction angle in radians."] },
  "physics.hinge": { zh: ["用 A→B 定义共享边。", "用 C、D 指定两板的对角点。", "输入有符号折角（弧度）。"], en: ["Set A→B as the shared edge.", "Use C and D as the opposite panel vertices.", "Enter the signed fold angle in radians."] },
  "physics.sphere_collision": { zh: ["指定粒子索引与各自半径。", "连接碰撞目标到求解器。", "检查求解器输出的穿透量。"], en: ["Supply particle indices and their radii.", "Connect the collision goals to the solver.", "Inspect penetration at the solver output."] },
  "physics.solve": { zh: ["连接初始粒子及合并的目标。", "检查求解状态与残差。", "用结果点生成预览几何。"], en: ["Connect starting particles and combined goals.", "Check the solver status and residuals.", "Use the solved points to build preview geometry."] },
};

const roofLabels: Record<string,Record<string,[string,string]>> = {
    "curve.catenary":{mode:["模式","Mode"],from:["起点","From"],to:["终点","To"],origin:["起点","Origin"],end:["终点","End"],sag:["垂度","Sag"],length:["弧长","Arc length"],samples:["初始采样步数","Initial samples"],count:["初始采样点数","Initial points"]},
    "curve.parabola":{mode:["模式","Mode"],center:["基线中心／焦点","Baseline centre / focus"],origin:["顶点","Vertex"],span:["跨度","Span"],length:["半跨","Half span"],height:["矢高（有符号）","Signed rise"],axis:["横向","Span axis"],up:["上向","Up"]},
    "curve.hyperbola":{mode:["模式","Mode"],a:["半轴 A","Semi-axis A"],b:["半轴 B","Semi-axis B"],radius:["半轴 A","Semi-axis A"],height:["半轴 B","Semi-axis B"],extent:["参数范围（无量纲）","Extent (dimensionless)"],length:["参数范围（无量纲）","Extent (dimensionless)"]},
  };

export function blueprintPinLabel(pin: PinDef, language: BlueprintLanguage, kind?: string) {
  if(kind==="curve.fillet_corners"&&pin.id==="samples")return language==="zh-CN"?"旧采样（仅兼容）":"Legacy samples (compatibility)";
  const roofLabel=kind&&roofLabels[kind]?.[pin.id]; if(roofLabel)return roofLabel[language==="zh-CN"?0:1];
  if (pin.pin_type === "NurbsCurve") return language === "zh-CN" ? "原生 NURBS 曲线数据" : "Native NURBS curve data";
  if (pin.pin_type === "NurbsSurface") return language === "zh-CN" ? "原生 NURBS 曲面数据" : "Native NURBS surface data";
  if (pin.id === "frames_brep") return language === "zh-CN" ? "原生框架组" : "Native frames";
  if (pin.id === "glass_brep") return language === "zh-CN" ? "原生玻璃组" : "Native glass";
  if (pin.pin_type === "Brep" && pin.id === "brep") return language === "zh-CN" ? "原生边界表示" : "Native B-Rep";
  if (kind?.startsWith("physics.") && pin.id === "faces") return language === "zh-CN" ? "面索引树（零基）" : "Face index tree (zero-based)";
  if (kind === "vector.display" && pin.id === "base") return language === "zh-CN" ? "基点列表" : pin.name;
  if (kind === "solid.truncated_pyramid") {
    if (pin.id === "distance") return language === "zh-CN" ? "顶面半径" : "Top radius";
    if (pin.id === "count") return language === "zh-CN" ? "边数" : "Side count";
  }
  if (language !== "zh-CN") return pin.name;
  if (pin.id === "start") return pin.pin_type === "Vec3" ? "起点" : "起值";
  if (pin.id === "end") return pin.pin_type === "Vec3" ? "终点" : "终值";
  return PIN_ZH[pin.id] ?? EXTRA_PIN_ZH[pin.id] ?? pin.name;
}

export const blueprintPinTypeLabel = (type: PinType, zh: boolean) => zh ? PIN_TYPES_ZH[type] ?? type : type;
const typeLabel = blueprintPinTypeLabel;
const pinSummary = (pins: readonly PinDef[], language: BlueprintLanguage, kind: string) =>
  pins.map(pin => `${blueprintPinLabel(pin, language, kind)} · ${typeLabel(pin.pin_type, language === "zh-CN")}`).join(" / ");

type HelpRow = Readonly<{ label: string; value: string }>;
export type BlueprintHelp = Readonly<{ title: string; rows: readonly HelpRow[]; steps: readonly string[] }>;

export function blueprintNodeHelp(spec: NodeSpec, language: BlueprintLanguage): BlueprintHelp {
  const zh = language === "zh-CN";
  const en = readableTitleForKind(spec.kind, "en", spec);
  const local = readableTitleForKind(spec.kind, language, spec);
  const steps = zh ? STEPS[spec.kind]?.zh : STEPS[spec.kind]?.en;
  return {
    title: zh && local !== en ? `${local} | ${en}` : en,
    rows: [
      { label: zh ? "定义" : "Definition", value: zh ? DEFINITIONS_ZH[spec.kind] ?? EXTRA_DEFINITION_ZH[spec.kind] ?? spec.description : spec.description },
      { label: zh ? "分类" : "Category", value: blueprintCategoryLabel(spec.category, language) },
      ...(spec.inputs.length ? [{ label: zh ? "输入" : "Inputs", value: pinSummary(spec.inputs, language, spec.kind) }] : []),
      ...(spec.outputs.length ? [{ label: zh ? "输出" : "Outputs", value: pinSummary(spec.outputs, language, spec.kind) }] : []),
    ],
    steps: steps ?? [
      spec.inputs.length
        ? (zh ? "连接同类型输入，或填写可编辑值。" : "Connect matching inputs or edit the available values.")
        : (zh ? "在组件上调整可编辑参数。" : "Adjust the editable settings on the component."),
      spec.outputs.length
        ? (zh ? "拖动输出端口连接下游。" : "Drag an output port to a downstream input.")
        : (zh ? "构建蓝图以运行本组件。" : "Build the blueprint to run this component."),
    ],
  };
}

const NATIVE_LENGTHS: Readonly<Record<string, readonly string[]>> = {
  "solid.beam": ["start", "end", "width", "depth", "end_width", "end_depth"],
  "list.beams_between": ["starts", "ends", "width", "depth"],
  "solid.paraboloid": ["origin", "radius", "height"],
  "solid.truncated_pyramid": ["origin", "radius", "height", "distance"],
  "solid.pipe": ["radius"], "curve.join_native": ["tolerance"], "curve.offset_native": ["distance"], "solid.sweep_rect": ["width","depth"],
  "solid.ellipsoid": ["rx", "ry", "rz"],
  "solid.tube": ["outer_radius", "inner_radius", "height"],
  "solid.tcone": ["bottom_radius", "top_radius", "height"],
  "solid.pyramid": ["radius", "top_radius", "height"],
  "solid.offset": ["signed_distance"], "nurbs.trim_srf":["thickness"], "nurbs.offset_shell":["thickness"], "transform.linear_array": ["step"],
  "transform.rectangular_array": ["step_x", "step_y", "step_z"],
  "physics.grid_mesh": ["corner_00","corner_10","corner_11","corner_01"],
  "physics.mesh_topology": ["weld_tolerance"],
  "physics.spring": ["rest_lengths"], "physics.clamp_length":["min_lengths","max_lengths"],
  "solid.fillet_edges_exact":["radius"],"solid.chamfer_edges_exact":["distance"],"solid.shell_openings_exact":["thickness"], "physics.sphere_collision": ["radii"],
  "physics.solve": ["max_distance_error", "max_penetration"],
};

export function blueprintPinHelp(pin: PinDef, language: BlueprintLanguage, connected: boolean, kind?: string): BlueprintHelp {
  const zh = language === "zh-CN";
  const input = pin.direction === "Input";
  const label = blueprintPinLabel(pin, language, kind);
  const v = pin.default_value;
  const stored = v && "value" in v && ["Float", "Int", "Bool"].includes(v.kind)
    ? String(v.value)
    : null;
  const massUnit = kind === "math.brep_mass_props"
    ? ({density:"kg/m³",volume:"m³",surface_area:"m²",area:"m²",centroid:"m",center_of_mass:"m",center:"m",mass:"kg"} as Record<string,string>)[pin.id] : undefined;
  const unit = massUnit ??
    (kind && (isLengthField(kind, pin.id) || NATIVE_LENGTHS[kind]?.includes(pin.id))
      ? (zh ? "米（m）" : "metres (m)")
      : pin.id.endsWith("_deg") ? (zh ? "度（°）" : "degrees (°)")
        : pin.id.endsWith("_rad") || pin.id === "rest_angles" || pin.id === "max_angle_error"
          ? (zh ? "弧度（rad）" : "radians (rad)") : null);
  return {
    title: `${label} · ${input ? (zh ? "输入" : "Input") : (zh ? "输出" : "Output")}`,
    rows: [
      { label: zh ? "类型" : "Type", value: typeLabel(pin.pin_type, zh) },
      ...(unit ? [{ label: zh ? "单位" : "Units", value: unit }] : []),
      { label: zh ? "连接" : "Wire", value: connected ? (zh ? "已连接" : "Connected") : (zh ? "未连接" : "Not connected") },
      ...(input && stored !== null ? [{ label: zh ? "预设值" : "Default", value: stored }] : []),
    ],
    steps: kind==="nurbs.trim_srf"&&pin.id==="uv_space" ? [zh?"开启：X=u、Y=v、Z=0 的原生闭合曲线作为真实参数边界。关闭：在原生平面世界坐标内修剪。":"On: closed XY curves use X=u, Y=v, Z=0 as native chart boundaries. Off: trim within the model-space native planar sheet."] : kind==="curve.fillet_corners"&&pin.id==="samples" ? [zh?"仅保留旧图连线，不控制实际圆角半径或原生曲线。":"Retains saved legacy wires; does not control the actual fillet radius or native curve."] : (pin.pin_type === "NurbsCurve" || pin.pin_type === "NurbsSurface") ? [zh ? "原生数据引用；当前使用已认证的曲线或边界表示输出进行预览和编辑。" : "Native data reference; use the certified Curve or B-Rep output for current preview and editing."] : [input
      ? (zh ? "从兼容的输出端口拉线到此处。" : "Drag a wire from a compatible output to this port.")
      : (zh ? "从此端口拉线到兼容的输入。" : "Drag a wire from this port to a compatible input.")],
  };
}
