import {DATA_PANEL_KIND,DATA_PANEL_BODY_H} from "./dataPanelReport";
/*
 * Blueprint human-readability helpers (Wave Q-23B) — pure TS, no DOM/React.
 *
 * Provides bilingual (EN / zh-CN) node titles and semantic subtitles, a
 * compact one-line parameter summary capsule per node, data-flow
 * highlighting (upstream/downstream of the current selection), wire hover
 * tooltip data, interactive-minimap geometry, and a DAG hierarchical
 * (left-to-right topological columns) auto-layout. BlueprintCanvas wires
 * these into the UI; ghImport reuses the layout/minimap math so imported
 * Grasshopper graphs land in readable columns.
 */
import type {
  BlueprintGraph,
  NodeCategory,
  NodeInstance,
  NodeSpec,
  PinType,
  PinValue,
  Wire,
} from "../../types/blueprint";
import { blueprintLiteralEditor } from "./literalDraft";
import { EXTRA_NODE_ZH } from "./blueprintZhLabels";

export type BlueprintLanguage = "en" | "zh-CN";
export type ReadabilityLanguage = BlueprintLanguage;

/** Canvas node width mirror (BlueprintCanvas exports its own NODE_WIDTH). */
export const READABILITY_NODE_WIDTH = 248;
/** Extra vertical space the subtitle + capsule strip occupies on a node. */
export const SUBTITLE_STRIP_H = 16;
export const CAPSULE_STRIP_H = 22;
export const READABILITY_STRIP_H = SUBTITLE_STRIP_H + CAPSULE_STRIP_H;

/* ------------------------------------------------------------------ */
/* Small formatting helpers                                            */
/* ------------------------------------------------------------------ */

export function humanizeId(id: string): string {
  return id
    .split("_")
    .map((w) => (w ? w.charAt(0).toUpperCase() + w.slice(1) : w))
    .join(" ");
}

/** 12 -> "12", 3.5 -> "3.5", 3.14159 -> "3.14", -0 -> "0". */
export function formatCapsuleNumber(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Math.round(value * 100) / 100;
  const clean = Object.is(rounded, -0) ? 0 : rounded;
  return String(clean);
}

function formatPoint(p: { x: number; y: number; z: number }): string {
  return `(${formatCapsuleNumber(p.x)},${formatCapsuleNumber(p.y)},${formatCapsuleNumber(p.z)})`;
}

function truncate(text: string, max: number): string {
  const t = text.replace(/\s+/g, " ").trim();
  return t.length > max ? `${t.slice(0, Math.max(0, max - 1))}…` : t;
}

/* ------------------------------------------------------------------ */
/* Bilingual readable titles + semantic subtitles                      */
/* ------------------------------------------------------------------ */

export interface BilingualText {
  en: string;
  zh: string;
}

const TITLES: Record<string, BilingualText> = {
  "event.on_build": { en: "Begin Build", zh: "开始构建" },
  "flow.branch": { en: "Branch", zh: "分支" },
  "flow.sequence": { en: "Sequence", zh: "顺序执行" },
  "input.float_slider": { en: "Float Slider", zh: "浮点滑杆" },
  "input.int_slider": { en: "Integer Slider", zh: "整数滑杆" },
  "input.float_literal": { en: "Number", zh: "数值" },
  "input.int_literal": { en: "Integer", zh: "整数" },
  "input.float_list": { en: "Number List", zh: "数值列表" },
  "input.bool_list": { en: "Boolean List", zh: "布尔列表" },
  "input.float_tree": { en: "Number Tree", zh: "数值树" },
  "input.bool_tree": { en: "Boolean Tree", zh: "布尔树" },
  "tree.make_vec3": { en: "Tree Make Vec3", zh: "构造点树" },
  "tree.cull_points": { en: "Cull Point Tree", zh: "筛选点树" },
  "tree.sphere": { en: "Tree Spheres", zh: "树阵列球体" },
  "list.cull_bool_points": { en: "Cull Points by Pattern", zh: "按模式筛选点" },
  "input.bool_toggle": { en: "Bool Toggle", zh: "布尔开关" },
  "input.gh_boolean_relay": { en: "Boolean Parameter", zh: "布尔参数" },
  "input.vec3": { en: "Point / Vector", zh: "点 / 向量" },
  "input.plane": { en: "Plane", zh: "平面" },
  "math.add": { en: "Addition", zh: "加法" },
  "math.sub": { en: "Subtraction", zh: "减法" },
  "math.mul": { en: "Multiplication", zh: "乘法" },
  "math.div": { en: "Division", zh: "除法" },
  "math.pow": { en: "Power", zh: "幂运算" },
  "math.lerp": { en: "Interpolate", zh: "线性插值" },
  "math.clamp": { en: "Clamp", zh: "钳制范围" },
  "math.remap": { en: "Remap Numbers", zh: "数值重映射" },
  "math.sin_cos": { en: "Sine / Cosine", zh: "正弦 / 余弦" },
  "math.make_vec3": { en: "Construct Point", zh: "构造点" },
  "math.break_vec3": { en: "Deconstruct Point", zh: "拆解点" },
  "math.construct_domain": { en: "Construct Domain", zh: "构造区间" },
  "math.deconstruct_domain": { en: "Deconstruct Domain", zh: "拆解区间" },
  "math.graph_mapper": { en: "Graph Mapper", zh: "曲线映射" },
  "math.brep_mass_props": { en: "Mass Properties", zh: "质量属性" },
  "math.section_props_2d": { en: "Area Properties", zh: "面积属性" },
  "curve.line": { en: "Line (2-Point)", zh: "两点线" },
  "curve.circle": { en: "Circle", zh: "圆" },
  "curve.circle_plane": { en: "Circle on Plane", zh: "平面上的圆" },
  "curve.rectangle": { en: "Rectangle", zh: "矩形" },
  "curve.rectangle_plane": { en: "Rectangle on Plane", zh: "平面矩形" },
  "curve.polygon": { en: "Polygon", zh: "多边形" },
  "curve.arc": { en: "Arc", zh: "圆弧" },
  "curve.arc_plane": { en: "Arc on Plane", zh: "平面圆弧" },
  "curve.helix": { en: "Helix", zh: "螺旋线" },
  "curve.polyline": { en: "Polyline", zh: "折线" },
  "curve.nurbs_points": { en: "Interpolate Points", zh: "点插值曲线" },
  "curve.fillet_corners": { en: "Fillet Curve", zh: "曲线圆角" },
  "curve.sub_curve": { en: "Subset Curve", zh: "截取曲线" },
  "curve.offset_normal": { en: "Offset Normal (experimental)", zh: "法向偏移曲线（实验）" },
  "curve.offset_2d_miter": { en: "Offset Curve (XY Miter)", zh: "偏移曲线（XY 平面尖角）" },
  "solid.box": { en: "Box", zh: "长方体" },
  "solid.cylinder": { en: "Cylinder", zh: "圆柱" },
  "solid.sphere": { en: "Sphere", zh: "球体" },
  "solid.cone": { en: "Cone", zh: "圆锥" },
  "solid.torus": { en: "Torus", zh: "圆环" },
  "solid.plane": { en: "Plane Surface", zh: "平面曲面" },
  "solid.ellipsoid": { en: "Ellipsoid", zh: "椭球" },
  "solid.extrude": { en: "Extrude", zh: "挤出" },
  "solid.cap_holes": { en: "Cap Holes", zh: "封闭平面开口" },
  "solid.revolve": { en: "Revolve", zh: "旋转成体" },
  "solid.pipe": { en: "Pipe", zh: "管道" },
  "solid.loft_sections": { en: "Loft Sections", zh: "放样" },
  "solid.loft_tower": { en: "Loft Tower", zh: "塔楼放样" },
  "solid.beam": { en: "Beam", zh: "梁" },
  "solid.sweep_rect": { en: "Sweep Rectangle", zh: "矩形扫掠" },
  "solid.boolean_union": { en: "Boolean Union", zh: "布尔并集" },
  "solid.boolean_difference": { en: "Boolean Difference", zh: "布尔差集" },
  "solid.boolean_intersection": { en: "Boolean Intersection", zh: "布尔交集" },
  "solid.boolean_split": { en: "Split Brep", zh: "分割实体" },
  "solid.slice_plane": { en: "Slice by Plane", zh: "平面剖切" },
  "solid.fillet_edge": { en: "Fillet Edge", zh: "边圆角" },
  "solid.chamfer_edge": { en: "Chamfer Edge", zh: "边倒角" },
  "solid.shell": { en: "Shell", zh: "抽壳" },
  "transform.move": { en: "Move", zh: "移动" },
  "transform.rotate_z": { en: "Rotate Z", zh: "绕 Z 旋转" },
  "transform.rotate_axis": { en: "Rotate Axis", zh: "绕轴旋转" },
  "transform.scale": { en: "Scale", zh: "缩放" },
  "transform.scale_xyz": { en: "Scale XYZ", zh: "三轴缩放" },
  "transform.twist": { en: "Twist", zh: "扭转" },
  "transform.taper": { en: "Taper", zh: "渐缩" },
  "transform.bend": { en: "Bend", zh: "弯曲" },
  "transform.shear": { en: "Shear", zh: "剪切" },
  "transform.mirror": { en: "Mirror", zh: "镜像" },
  "transform.orient": { en: "Orient", zh: "定向" },
  "transform.linear_array": { en: "Linear Array", zh: "线性阵列" },
  "transform.polar_array": { en: "Polar Array", zh: "极坐标阵列" },
  "transform.set_color": { en: "Set Colour", zh: "设置颜色" },
  "list.range": { en: "Number Range", zh: "数值范围" },
  "list.domain_range": { en: "Range from Domain", zh: "区间等分" },
  "list.series": { en: "Series", zh: "数列" },
  "list.reverse_float": { en: "Reverse Number List", zh: "反转数值列表" },
  "list.length": { en: "List Length", zh: "列表长度" },
  "list.get_float": { en: "List Item", zh: "列表项" },
  "list.remap": { en: "Remap List", zh: "列表重映射" },
  "list.make_vec3": { en: "Construct Points", zh: "批量构造点" },
  "list.curve_divide": { en: "Divide Curve", zh: "等分曲线" },
  "list.copy_to_points": { en: "Copy to Points", zh: "复制到点" },
  "list.loft_curve_list": { en: "Loft Curves", zh: "曲线放样" },
  "list.polyline_from_points": { en: "Polyline from Points", zh: "点连折线" },
  "list.nurbs_from_points": { en: "Curve from Points", zh: "点生成曲线" },
  "list.collect_curves": { en: "Collect Curves", zh: "收集曲线" },
  "list.collect_geometry": { en: "Collect Geometry", zh: "收集几何" },
  "list.cull_pattern": { en: "Cull Pattern", zh: "按图筛选" },
  "list.dispatch": { en: "Dispatch", zh: "分发列表" },
  "list.shift": { en: "Shift List", zh: "移位列表" },
  "list.weave": { en: "Weave", zh: "交织列表" },
  "list.jitter": { en: "Jitter Points", zh: "抖动点" },
  "list.sub_list": { en: "Subset / Reverse List", zh: "子列表 / 反转" },
  "nurbs.loft": { en: "NURBS Loft", zh: "NURBS 放样" },
  "nurbs.sweep1": { en: "Sweep 1 Rail", zh: "单轨扫掠" },
  "nurbs.sweep2": { en: "Sweep 2 Rails", zh: "双轨扫掠" },
  "nurbs.extrude": { en: "Extrude Surface", zh: "挤出曲面" },
  "nurbs.revolve": { en: "Revolve Surface", zh: "旋转曲面" },
  "nurbs.offset_curve": { en: "NURBS Offset Curve", zh: "NURBS 偏移曲线" },
  "nurbs.rebuild_curve": { en: "Rebuild Curve", zh: "重构曲线" },
  "output.viewport": { en: "Preview Geometry", zh: "预览几何" },
  "output.data_panel": { en:"Data Panel", zh:"数据面板" },
  "output.curve_preview": { en: "Preview Curve", zh: "预览曲线" },
  "output.nurbs_brep": { en: "Bake Brep", zh: "烘焙实体" },
  "output.export_step": { en: "Export STEP", zh: "导出 STEP" },
};

const SUBTITLES: Record<string, BilingualText> = {
  "curve.offset_normal": { en: "Experimental · Web/Rust results differ", zh: "实验 · Web 与 Rust 跨端结果不同" },
  "event.on_build": { en: "Exec entry · fires the build chain", zh: "执行入口 · 触发构建链" },
  "input.float_slider": { en: "Number parameter · drag to tune", zh: "数值参数 · 拖动调节" },
  "input.int_slider": { en: "Integer parameter · drag to tune", zh: "整数参数 · 拖动调节" },
  "input.bool_toggle": { en: "On / off switch", zh: "开 / 关开关" },
  "input.gh_boolean_relay": { en: "Relay a Boolean value", zh: "传递布尔值" },
  "input.vec3": { en: "Three numbers → one point", zh: "三个数 → 一个点" },
  "input.plane": { en: "Origin + normal → plane", zh: "原点 + 法向 → 平面" },
  "curve.circle": { en: "Closed loop · center + radius", zh: "闭合圆环 · 中心 + 半径" },
  "solid.box": { en: "Width × depth × height in m · 1 m = 1000 mm", zh: "长 × 宽 × 高（米）· 1 m = 1000 mm" },
  "solid.cylinder": { en: "Round column · base + radius + height", zh: "圆柱 · 基点 + 半径 + 高" },
  "solid.sphere": { en: "Ball · center + radius", zh: "球体 · 中心 + 半径" },
  "solid.extrude": { en: "Direction vector in m · 1 m = 1000 mm", zh: "挤出向量（米）· 1 m = 1000 mm" },
  "solid.loft_sections": { en: "Sections: A → B → C → D (skip blanks)", zh: "截面顺序：A → B → C → D，跳过空位" },
  "solid.pipe": { en: "Tube along a curve", zh: "沿曲线生成的管" },
  "transform.move": { en: "Shift geometry by a vector", zh: "按向量平移几何" },
  "transform.rotate_axis": { en: "Spin around an axis line", zh: "绕任意轴旋转" },
  "transform.scale": { en: "Grow / shrink around a center", zh: "绕中心缩放" },
  "list.range": { en: "Evenly spaced numbers", zh: "等距数值列" },
  "list.series": { en: "Arithmetic progression", zh: "等差数列" },
  "output.viewport": { en: "Send geometry to the 3D view", zh: "把几何送到三维视图" },
};

const CATEGORY_ZH: Record<NodeCategory, string> = {
  Event: "事件",
  Flow: "流程",
  Input: "输入",
  Math: "数学",
  Curve: "曲线",
  Solid: "实体",
  Transform: "变换",
  Output: "输出",
  List: "列表",
  SubD: "SubD",
};

export function blueprintCategoryLabel(category: NodeCategory, language: BlueprintLanguage) {
  return language === "zh-CN" ? CATEGORY_ZH[category] : category;
}

export function isGhUnmappedKind(kind: string): boolean {
  return kind === "gh.unmapped" || kind.startsWith("gh.unmapped");
}

/** Bilingual readable title for a node kind (falls back to spec title). */
export function readableTitleForKind(
  kind: string,
  language: BlueprintLanguage = "en",
  spec?: NodeSpec,
): string {
  if (isGhUnmappedKind(kind)) {
    return language === "zh-CN" ? "未映射组件" : "Unmapped Component";
  }
  const entry = TITLES[kind];
  if (entry) return language === "zh-CN" ? entry.zh : entry.en;
  if (language === "zh-CN" && EXTRA_NODE_ZH[kind]) return EXTRA_NODE_ZH[kind];
  if (spec?.title) return spec.title;
  const suffix = kind.includes(".") ? kind.slice(kind.indexOf(".") + 1) : kind;
  return humanizeId(suffix);
}

/**
 * Header title shown on a node: an explicit user/GH label always wins,
 * otherwise the bilingual readable title for the kind.
 */
export function getReadableNodeTitle(
  node: Pick<NodeInstance, "kind" | "label">,
  spec: NodeSpec | undefined,
  language: BlueprintLanguage = "en",
): string {
  const label = node.label?.trim();
  if (label) return label;
  return readableTitleForKind(node.kind, language, spec);
}

/** Short semantic subtitle under the header (category + purpose). */
export function semanticSubtitle(
  node: Pick<NodeInstance, "kind">,
  spec: NodeSpec | undefined,
  language: BlueprintLanguage = "en",
): string {
  if (isGhUnmappedKind(node.kind)) {
    return language === "zh-CN"
      ? "未映射的 GH 插件节点 · 已保留"
      : "Unmapped GH plugin node · preserved";
  }
  const sub = SUBTITLES[node.kind];
  if (sub) return language === "zh-CN" ? sub.zh : sub.en;
  const title = readableTitleForKind(node.kind, language, spec);
  if (language === "zh-CN") {
    return spec ? `${CATEGORY_ZH[spec.category]} · ${title}` : title;
  }
  if (spec) return `${spec.category} · ${spec.title}`;
  return title;
}

export const getSemanticSubtitle = semanticSubtitle;
export const readableNodeTitle = getReadableNodeTitle;
export const nodeSubtitle = semanticSubtitle;

/* ------------------------------------------------------------------ */
/* Parameter access helpers                                            */
/* ------------------------------------------------------------------ */

function pinValueOf(
  node: NodeInstance,
  spec: NodeSpec | undefined,
  pinId: string,
): PinValue | undefined {
  const own = node.params?.[pinId];
  if (own !== undefined) return own;
  const pin =
    spec?.inputs.find((p) => p.id === pinId) ?? spec?.outputs.find((p) => p.id === pinId);
  return pin?.default_value ?? undefined;
}

export function paramNumber(
  node: NodeInstance,
  spec: NodeSpec | undefined,
  pinId: string,
): number | undefined {
  const v = pinValueOf(node, spec, pinId);
  if (!v) return undefined;
  if (v.kind === "Float" || v.kind === "Int") return v.value;
  return undefined;
}

export function paramVec3(
  node: NodeInstance,
  spec: NodeSpec | undefined,
  pinId: string,
): { x: number; y: number; z: number } | undefined {
  const v = pinValueOf(node, spec, pinId);
  if (v?.kind === "Vec3") return v.value;
  if (v?.kind === "Plane") return v.value.origin;
  return undefined;
}

function paramText(node: NodeInstance, spec: NodeSpec | undefined, pinId: string): string | undefined {
  const v = pinValueOf(node, spec, pinId);
  return v?.kind === "String" ? v.value : undefined;
}

function paramBool(node: NodeInstance, spec: NodeSpec | undefined, pinId: string): boolean | undefined {
  const v = pinValueOf(node, spec, pinId);
  return v?.kind === "Bool" ? v.value : undefined;
}

function fmtDim(node: NodeInstance, spec: NodeSpec | undefined, pinId: string): string {
  const n = paramNumber(node, spec, pinId);
  return n === undefined ? "?" : formatCapsuleNumber(n);
}

function fmtVecPin(
  node: NodeInstance,
  spec: NodeSpec | undefined,
  pinId: string,
): string | undefined {
  const v = paramVec3(node, spec, pinId);
  return v ? formatPoint(v) : undefined;
}

function formatScalarValue(v: PinValue, language: BlueprintLanguage): string | null {
  switch (v.kind) {
    case "Float":
    case "Int":
      return formatCapsuleNumber(v.value);
    case "Bool":
      return language === "zh-CN" ? (v.value ? "开" : "关") : v.value ? "true" : "false";
    case "String":
      return truncate(v.value, 18) || "∅";
    case "Vec3":
      return formatPoint(v.value);
    case "Plane":
      return formatPoint(v.value.origin);
    case "Interval":
      return `${formatCapsuleNumber(v.value.start)} → ${formatCapsuleNumber(v.value.end)}`;
    case "FloatList":
    case "BoolList":
      return `n=${v.value.length}`;
    case "Vec3List":
      return `n=${v.value.length}`;
    case "FloatTree":
    case "BoolTree":
    case "Vec3Tree":
      return `branches=${v.value.length}, n=${v.value.reduce((n, b) => n+b.items.length, 0)}`;
    case "CurveList":
    case "GeometryList":
      return `n=${v.value.length}`;
    default:
      return null;
  }
}

/* ------------------------------------------------------------------ */
/* Parameter summary capsule (exactly one line, never empty)           */
/* ------------------------------------------------------------------ */

export function parameterSummary(
  node: NodeInstance,
  spec?: NodeSpec,
  language: BlueprintLanguage = "en",
): string {
  const kind = node.kind;
  const num = (pinId: string) => paramNumber(node, spec, pinId);
  const dim = (pinId: string) => fmtDim(node, spec, pinId);
  const vec = (pinId: string) => fmtVecPin(node, spec, pinId);
  const seg = num("segments") ?? num("u_steps") ?? num("u_segments");

  let text: string | null = null;

  switch (kind) {
    case "input.float_slider":
    case "input.int_slider": {
      const value = num("value");
      const min = num("min");
      const max = num("max");
      const range =
        min !== undefined && max !== undefined
          ? ` · ${formatCapsuleNumber(min)}–${formatCapsuleNumber(max)}`
          : "";
      text = `${value === undefined ? "?" : formatCapsuleNumber(value)}${range}`;
      break;
    }
    case "input.float_tree":
    case "input.bool_tree": {
      const value = pinValueOf(node, spec, "values");
      text = value ? formatScalarValue(value, language) : null;
      break;
    }
    case "input.bool_toggle":
      text = paramBool(node, spec, "value") === undefined ? null : formatScalarValue({ kind: "Bool", value: paramBool(node, spec, "value") as boolean }, language);
      break;
    case "input.vec3":
    case "math.make_vec3":
      text = vec("vec") ?? `(${dim("x")},${dim("y")},${dim("z")})`;
      break;
    case "math.break_vec3":
    case "input.plane":
      text = vec("vec") ?? vec("origin") ?? null;
      if (kind === "input.plane") text = vec("origin") ?? text;
      break;
    case "solid.box":
    case "solid.chamfer_box":
      text = `${dim("width")}×${dim("depth")}×${dim("height")}`;
      break;
    case "solid.cylinder":
    case "solid.cone":
      text = `r=${dim("radius")} · h=${dim("height")}${seg !== undefined ? ` · ${formatCapsuleNumber(seg)} seg` : ""}`;
      break;
    case "solid.sphere":
    case "tree.sphere":
      text = `r=${dim("radius")}${seg !== undefined ? ` · ${formatCapsuleNumber(seg)} seg` : ""}`;
      break;
    case "solid.torus":
      text = `R=${dim("major_radius")} · r=${dim("minor_radius")}`;
      break;
    case "solid.ellipsoid":
      text = `${dim("rx")}×${dim("ry")}×${dim("rz")}`;
      break;
    case "solid.plane":
      text = `${dim("width")}×${dim("depth")}`;
      break;
    case "solid.pipe":
      text = `r=${dim("radius")}`;
      break;
    case "curve.circle":
    case "curve.circle_plane":
      text = `r=${dim("radius")}${seg !== undefined ? ` · ${formatCapsuleNumber(seg)} seg` : ""}`;
      break;
    case "curve.rectangle":
    case "curve.rectangle_plane":
      text = `${dim("width")}×${dim("depth")}`;
      break;
    case "curve.polygon":
      text = `r=${dim("radius")} · ${dim("sides")} sides`;
      break;
    case "curve.line": {
      const a = vec("start");
      const b = vec("end");
      text = a && b ? `${a}→${b}` : null;
      break;
    }
    case "curve.arc":
    case "curve.arc_plane":
      text = `r=${dim("radius")} · ${dim("start_deg")}°→${dim("end_deg")}°`;
      break;
    case "curve.helix":
      text = `r=${dim("radius")} · h=${dim("height")} · ${dim("turns")} turns`;
      break;
    case "math.add":
      text = `a + b`;
      break;
    case "math.sub":
      text = `a − b`;
      break;
    case "math.mul":
      text = `a × b`;
      break;
    case "math.div":
      text = `a ÷ b`;
      break;
    case "math.pow":
      text = `base ^ exp`;
      break;
    case "math.lerp":
      text = `t=${dim("t")}`;
      break;
    case "math.clamp":
      text = `${dim("min")} … ${dim("max")}`;
      break;
    case "math.remap":
      text = `${dim("in_min")}→${dim("in_max")} ⇒ ${dim("out_min")}→${dim("out_max")}`;
      break;
    case "math.sin_cos":
      text = `${dim("angle_deg")}°`;
      break;
    case "transform.move":
      text = vec("offset") ?? null;
      break;
    case "transform.rotate_z":
    case "transform.rotate_axis":
    case "transform.twist":
      text = `${dim("angle_deg")}°`;
      break;
    case "transform.scale":
      text = vec("factor") ?? null;
      break;
    case "transform.scale_xyz":
      text = `${dim("sx")}×${dim("sy")}×${dim("sz")}`;
      break;
    case "transform.linear_array":
      text = `×${dim("count")} · step ${vec("step") ?? ""}`.trim();
      break;
    case "transform.polar_array":
      text = `×${dim("count")} · ${dim("total_angle_deg")}°`;
      break;
    case "list.range":
      text = `${dim("start")}→${dim("end")} · ${dim("count")}`;
      break;
    case "list.series":
      text = `${dim("start")} + ${dim("step")} × ${dim("count")}`;
      break;
    case "list.length":
      text = "count";
      break;
    case "list.get_float":
      text = `index ${dim("index")}`;
      break;
    case "list.curve_divide":
      text = `${dim("count")} points`;
      break;
    case "output.viewport":
    case "output.nurbs_brep": {
      const name = paramText(node, spec, "name");
      const layer = paramText(node, spec, "layer");
      text = name || layer || null;
      break;
    }
    default:
      break;
  }

  if (!text) {
    // Generic fallback: first few scalar params (own values first, then defaults).
    const parts: string[] = [];
    const seen = new Set<string>();
    const consider = (pinId: string, label: string) => {
      if (parts.length >= 3 || seen.has(pinId)) return;
      seen.add(pinId);
      const v = pinValueOf(node, spec, pinId);
      if (!v || v.kind === "Exec") return;
      const s = formatScalarValue(v, language);
      if (s !== null && s !== "") parts.push(`${label}=${s}`);
    };
    Object.keys(node.params ?? {}).forEach((pinId) => consider(pinId, pinId));
    (spec?.inputs ?? []).forEach((p) => consider(p.id, p.id));
    text = parts.length > 0 ? parts.join(" · ") : null;
  }

  if (!text) {
    if (isGhUnmappedKind(kind)) {
      text = node.label?.trim() ? truncate(node.label.trim(), 28) : kind;
    } else if (spec) {
      text = spec.is_pure ? "pure" : "exec";
    } else {
      text = truncate(node.label?.trim() || kind, 28);
    }
  }

  // Capsule contract: exactly one line.
  return truncate(text.replace(/\n/g, " "), 34);
}

export const parameterCapsule = parameterSummary;
export const nodeParameterSummary = parameterSummary;
export const getParameterSummary = parameterSummary;

/* ------------------------------------------------------------------ */
/* Data-flow highlighting                                              */
/* ------------------------------------------------------------------ */

export interface DataFlowHighlight {
  /** True when at least one node is selected. */
  active: boolean;
  selectedNodeIds: Set<string>;
  upstreamNodeIds: Set<string>;
  downstreamNodeIds: Set<string>;
  /** Selected + upstream + downstream (all nodes to emphasize). */
  nodeIds: Set<string>;
  /** Wires touching the highlighted subgraph. */
  wireIds: Set<string>;
}

function normalizeSelection(selected: string | string[] | null | undefined): string[] {
  if (!selected) return [];
  return (Array.isArray(selected) ? selected : [selected]).filter(Boolean);
}

export function computeDataFlowHighlight(
  graph: Pick<BlueprintGraph, "nodes" | "wires">,
  selected: string | string[] | null | undefined,
): DataFlowHighlight {
  const selectedNodeIds = new Set(normalizeSelection(selected));
  const nodeIdSet = new Set(graph.nodes.map((n) => n.id));
  for (const id of [...selectedNodeIds]) {
    if (!nodeIdSet.has(id)) selectedNodeIds.delete(id);
  }
  const upstream = new Set<string>();
  const downstream = new Set<string>();

  if (selectedNodeIds.size > 0) {
    const forward = new Map<string, string[]>();
    const backward = new Map<string, string[]>();
    for (const w of graph.wires) {
      if (!nodeIdSet.has(w.from_node) || !nodeIdSet.has(w.to_node)) continue;
      const f = forward.get(w.from_node) ?? [];
      f.push(w.to_node);
      forward.set(w.from_node, f);
      const b = backward.get(w.to_node) ?? [];
      b.push(w.from_node);
      backward.set(w.to_node, b);
    }
    const walk = (starts: Iterable<string>, graphMap: Map<string, string[]>, into: Set<string>) => {
      const stack = [...starts];
      const seen = new Set<string>(starts);
      while (stack.length > 0) {
        const cur = stack.pop() as string;
        for (const nxt of graphMap.get(cur) ?? []) {
          if (seen.has(nxt)) continue;
          seen.add(nxt);
          into.add(nxt);
          stack.push(nxt);
        }
      }
    };
    walk(selectedNodeIds, backward, upstream);
    walk(selectedNodeIds, forward, downstream);
  }

  const nodeIds = new Set<string>([...selectedNodeIds, ...upstream, ...downstream]);
  const wireIds = new Set<string>();
  for (const w of graph.wires) {
    const touchesSelected =
      selectedNodeIds.has(w.from_node) || selectedNodeIds.has(w.to_node);
    const insideFlow = nodeIds.has(w.from_node) && nodeIds.has(w.to_node);
    if (selectedNodeIds.size > 0 && (touchesSelected || insideFlow)) wireIds.add(w.id);
  }

  return {
    active: selectedNodeIds.size > 0,
    selectedNodeIds,
    upstreamNodeIds: upstream,
    downstreamNodeIds: downstream,
    nodeIds,
    wireIds,
  };
}

export const getDataFlowHighlight = computeDataFlowHighlight;
export const dataFlowHighlightForSelection = computeDataFlowHighlight;

export function upstreamNodeIds(
  graph: Pick<BlueprintGraph, "nodes" | "wires">,
  nodeId: string,
): Set<string> {
  return computeDataFlowHighlight(graph, nodeId).upstreamNodeIds;
}

export function downstreamNodeIds(
  graph: Pick<BlueprintGraph, "nodes" | "wires">,
  nodeId: string,
): Set<string> {
  return computeDataFlowHighlight(graph, nodeId).downstreamNodeIds;
}

/* ------------------------------------------------------------------ */
/* Wire hover tooltip                                                  */
/* ------------------------------------------------------------------ */

export interface WireTooltipInfo {
  wireId: string;
  sourceNodeId: string;
  targetNodeId: string;
  sourceNodeLabel: string;
  targetNodeLabel: string;
  sourcePinId: string;
  targetPinId: string;
  sourcePinName: string;
  targetPinName: string;
  pinType: PinType;
  /** Short badge text, e.g. "Float". */
  typeBadge: string;
  /** One-line human text: "Circle · Radius (Float) → Box · Width (Float)". */
  text: string;
}

function pinDisplayName(
  spec: NodeSpec | undefined,
  direction: "Input" | "Output",
  pinId: string,
): string {
  const pins = direction === "Output" ? spec?.outputs : spec?.inputs;
  const pin = pins?.find((p) => p.id === pinId);
  return pin?.name ?? humanizeId(pinId);
}

export function describeWire(
  wire: Wire,
  graph: Pick<BlueprintGraph, "nodes">,
  specByKind?: ReadonlyMap<string, NodeSpec>,
  language: BlueprintLanguage = "en",
): WireTooltipInfo {
  const nodesById = new Map(graph.nodes.map((n) => [n.id, n]));
  const fromNode = nodesById.get(wire.from_node);
  const toNode = nodesById.get(wire.to_node);
  const fromSpec = fromNode ? specByKind?.get(fromNode.kind) : undefined;
  const toSpec = toNode ? specByKind?.get(toNode.kind) : undefined;
  const sourcePinName = pinDisplayName(fromSpec, "Output", wire.from_pin);
  const targetPinName = pinDisplayName(toSpec, "Input", wire.to_pin);
  const sourcePinType =
    fromSpec?.outputs.find((p) => p.id === wire.from_pin)?.pin_type ??
    toSpec?.inputs.find((p) => p.id === wire.to_pin)?.pin_type ??
    "Float";
  const sourceNodeLabel = fromNode
    ? getReadableNodeTitle(fromNode, fromSpec, language)
    : wire.from_node;
  const targetNodeLabel = toNode
    ? getReadableNodeTitle(toNode, toSpec, language)
    : wire.to_node;
  const text = `${sourceNodeLabel} · ${sourcePinName} (${sourcePinType}) → ${targetNodeLabel} · ${targetPinName} (${sourcePinType})`;
  return {
    wireId: wire.id,
    sourceNodeId: wire.from_node,
    targetNodeId: wire.to_node,
    sourceNodeLabel,
    targetNodeLabel,
    sourcePinId: wire.from_pin,
    targetPinId: wire.to_pin,
    sourcePinName,
    targetPinName,
    pinType: sourcePinType,
    typeBadge: sourcePinType,
    text,
  };
}

export function formatWireTooltip(
  wire: Wire,
  graph: Pick<BlueprintGraph, "nodes">,
  specByKind?: ReadonlyMap<string, NodeSpec>,
  language: BlueprintLanguage = "en",
): string {
  return describeWire(wire, graph, specByKind, language).text;
}

export const wireTooltipText = formatWireTooltip;
export const getWireTooltipInfo = describeWire;

/* ------------------------------------------------------------------ */
/* DAG hierarchical auto-layout                                        */
/* ------------------------------------------------------------------ */

export type NodeHeightMap = ReadonlyMap<string, number> | Record<string, number>;

export interface DagLayoutOptions {
  nodeWidth?: number;
  /** Horizontal gap between topological columns. */
  columnGap?: number;
  /** Vertical gap between stacked nodes in a column. */
  rowGap?: number;
  originX?: number;
  originY?: number;
  heights?: NodeHeightMap;
  heightForNode?: (node: NodeInstance) => number;
  defaultHeight?: number;
}

function heightFromMap(heights: NodeHeightMap | undefined, id: string): number | undefined {
  if (!heights) return undefined;
  const v = heights instanceof Map ? heights.get(id) : (heights as Record<string, number>)[id];
  return typeof v === "number" && Number.isFinite(v) && v > 0 ? v : undefined;
}

/** Rough rendered height estimate used when no canvas height map is given. */
export function estimateNodeHeightForLayout(
  node: Pick<NodeInstance, "kind" | "params">,
  spec?: NodeSpec,
): number {
  const inputRows = spec?.inputs.length ?? Math.max(2, Object.keys(node.params ?? {}).length);
  const outputRows = spec?.outputs.length ?? 1;
  const rows = Math.max(inputRows, outputRows, 2);
  const editorExtra = node.kind === "input.float_slider" || node.kind === "input.int_slider"
    ? 70 : blueprintLiteralEditor(node.kind)?.height ?? 0;
  return 36 + READABILITY_STRIP_H + 20 + rows * 48 + editorExtra + (node.kind===DATA_PANEL_KIND?DATA_PANEL_BODY_H:0);
}

export const estimateNodeHeight = estimateNodeHeightForLayout;

/**
 * Longest-path topological depth per node (0 = source column).
 *
 * One Kahn pass over the adjacency lists — O(V + E) instead of rescanning
 * every edge up to V times (the old relaxation was O(V·E), worst on a
 * reversed chain). On a DAG this yields exactly the same longest-path
 * depths as the relaxation. Disconnected nodes stay at depth 0, and
 * self-loops / wires to unknown nodes are ignored as before. On a cycle
 * no topological order exists, so the earliest remaining node (in input
 * order) is forced next — its already-processed predecessors have set
 * its depth, and edges back into processed nodes are skipped — which
 * keeps depths finite and layout terminating in a single pass per edge.
 */
export function computeNodeDepths(
  nodes: readonly Pick<NodeInstance, "id">[],
  wires: readonly Pick<Wire, "from_node" | "to_node">[],
): Map<string, number> {
  // Unique ids in first-seen order (duplicate ids collapse, as a Map did).
  const indexById = new Map<string, number>();
  for (const node of nodes) {
    if (!indexById.has(node.id)) indexById.set(node.id, indexById.size);
  }
  const count = indexById.size;
  const depthByIndex = new Array<number>(count).fill(0);
  const outgoing: number[][] = Array.from({ length: count }, () => []);
  const indegree = new Array<number>(count).fill(0);
  for (const w of wires) {
    if (w.from_node === w.to_node) continue;
    const from = indexById.get(w.from_node);
    const to = indexById.get(w.to_node);
    if (from === undefined || to === undefined) continue;
    outgoing[from].push(to);
    indegree[to] += 1;
  }

  const processed = new Uint8Array(count);
  const queue: number[] = [];
  for (let i = 0; i < count; i++) {
    if (indegree[i] === 0) queue.push(i);
  }
  let head = 0; // index pointer — shift() would make dequeue O(V) each
  let processedCount = 0;
  let nextUnprocessed = 0;
  while (processedCount < count) {
    if (head >= queue.length) {
      // Cycle remainder: break it at the earliest unprocessed node.
      while (nextUnprocessed < count && processed[nextUnprocessed] === 1) {
        nextUnprocessed += 1;
      }
      if (nextUnprocessed >= count) break;
      queue.push(nextUnprocessed);
    }
    const cur = queue[head];
    head += 1;
    if (processed[cur] === 1) continue;
    processed[cur] = 1;
    processedCount += 1;
    const nextDepth = depthByIndex[cur] + 1;
    for (const to of outgoing[cur]) {
      // Back/cycle edge into a finished node: its depth is already final
      // for this pass, so skipping it is what guarantees termination.
      if (processed[to] === 1) continue;
      if (nextDepth > depthByIndex[to]) depthByIndex[to] = nextDepth;
      indegree[to] -= 1;
      if (indegree[to] === 0) queue.push(to);
    }
  }

  const depth = new Map<string, number>();
  for (const [id, index] of indexById) depth.set(id, depthByIndex[index]);
  return depth;
}

/**
 * Left-to-right DAG layout: column = topological depth, nodes inside a
 * column keep their original vertical order, generously spaced.
 */
export function dagHierarchicalLayout(
  nodes: readonly NodeInstance[],
  wires: readonly Wire[],
  options: DagLayoutOptions = {},
): Map<string, [number, number]> {
  const nodeWidth = options.nodeWidth ?? READABILITY_NODE_WIDTH;
  const columnGap = options.columnGap ?? 80;
  const rowGap = options.rowGap ?? 52;
  const originX = options.originX ?? 48;
  const originY = options.originY ?? 36;
  const defaultHeight = options.defaultHeight ?? 180;

  const heightOf = (node: NodeInstance): number =>
    options.heightForNode?.(node) ??
    heightFromMap(options.heights, node.id) ??
    estimateNodeHeightForLayout(node);

  const depths = computeNodeDepths(nodes, wires);
  const byDepth = new Map<number, NodeInstance[]>();
  for (const node of nodes) {
    const d = depths.get(node.id) ?? 0;
    let arr = byDepth.get(d);
    if (!arr) {
      arr = [];
      byDepth.set(d, arr);
    }
    arr.push(node);
  }

  const positions = new Map<string, [number, number]>();
  const sortedDepths = [...byDepth.keys()].sort((a, b) => a - b);
  for (const d of sortedDepths) {
    // byDepth is local, so sorting the column in place needs no copy.
    const column = (byDepth.get(d) ?? []).sort((a, b) => {
      const dy = a.position[1] - b.position[1];
      if (dy !== 0) return dy;
      const dx = a.position[0] - b.position[0];
      return dx !== 0 ? dx : 0;
    });
    let y = originY;
    for (const node of column) {
      positions.set(node.id, [originX + d * (nodeWidth + columnGap), y]);
      const h = heightOf(node);
      y += (Number.isFinite(h) && h > 0 ? h : defaultHeight) + rowGap;
    }
  }
  return positions;
}

export const hierarchicalLayout = dagHierarchicalLayout;
export const dagLayout = dagHierarchicalLayout;

/** Return a copy of `graph` with DAG hierarchical positions applied. */
export function layoutBlueprintGraph(
  graph: BlueprintGraph,
  specByKind?: ReadonlyMap<string, NodeSpec>,
  options: DagLayoutOptions = {},
): BlueprintGraph {
  const heightForNode =
    options.heightForNode ??
    ((node: NodeInstance) => estimateNodeHeightForLayout(node, specByKind?.get(node.kind)));
  const positions = dagHierarchicalLayout(graph.nodes, graph.wires, {
    ...options,
    heightForNode,
  });
  return {
    ...graph,
    nodes: graph.nodes.map((n) => ({
      ...n,
      position: positions.get(n.id) ?? n.position,
    })),
  };
}

export const autoLayoutGraph = layoutBlueprintGraph;

/* ------------------------------------------------------------------ */
/* Minimap geometry                                                    */
/* ------------------------------------------------------------------ */

export interface WorldBounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  width: number;
  height: number;
}

export interface MinimapSize {
  width: number;
  height: number;
}

export interface MinimapTransform {
  scale: number;
  offsetX: number;
  offsetY: number;
  bounds: WorldBounds;
  width: number;
  height: number;
}

export interface MinimapOptions {
  nodeWidth?: number;
  heights?: NodeHeightMap;
  heightForNode?: (node: NodeInstance) => number;
  padding?: number;
}

export function computeWorldBounds(
  nodes: readonly NodeInstance[],
  options: MinimapOptions = {},
): WorldBounds {
  const nodeWidth = options.nodeWidth ?? READABILITY_NODE_WIDTH;
  if (nodes.length === 0) return { minX: 0, minY: 0, maxX: 1, maxY: 1, width: 1, height: 1 };
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const node of nodes) {
    const h =
      options.heightForNode?.(node) ??
      heightFromMap(options.heights, node.id) ??
      estimateNodeHeightForLayout(node);
    minX = Math.min(minX, node.position[0]);
    minY = Math.min(minY, node.position[1]);
    maxX = Math.max(maxX, node.position[0] + nodeWidth);
    maxY = Math.max(maxY, node.position[1] + (Number.isFinite(h) && h > 0 ? h : 180));
  }
  if (![minX, minY, maxX, maxY].every(Number.isFinite)) {
    return { minX: 0, minY: 0, maxX: 1, maxY: 1, width: 1, height: 1 };
  }
  return {
    minX,
    minY,
    maxX,
    maxY,
    width: Math.max(1, maxX - minX),
    height: Math.max(1, maxY - minY),
  };
}

export function computeMinimapTransform(
  nodes: readonly NodeInstance[],
  minimapSize: MinimapSize,
  options: MinimapOptions = {},
): MinimapTransform {
  const width = Math.max(1, minimapSize.width);
  const height = Math.max(1, minimapSize.height);
  const padding = options.padding ?? 8;
  const bounds = computeWorldBounds(nodes, options);
  const availW = Math.max(1, width - padding * 2);
  const availH = Math.max(1, height - padding * 2);
  const scale = Math.min(availW / bounds.width, availH / bounds.height);
  const offsetX = padding + (availW - bounds.width * scale) / 2 - bounds.minX * scale;
  const offsetY = padding + (availH - bounds.height * scale) / 2 - bounds.minY * scale;
  return { scale, offsetX, offsetY, bounds, width, height };
}

export function worldToMinimapPoint(
  point: { x: number; y: number },
  transform: MinimapTransform,
): { x: number; y: number } {
  return {
    x: point.x * transform.scale + transform.offsetX,
    y: point.y * transform.scale + transform.offsetY,
  };
}

export function minimapToWorldPoint(
  point: { x: number; y: number },
  transform: MinimapTransform,
): { x: number; y: number } {
  return {
    x: (point.x - transform.offsetX) / transform.scale,
    y: (point.y - transform.offsetY) / transform.scale,
  };
}

/** World-space rectangle currently visible in the main canvas. */
export function viewportRectInWorld(
  pan: { x: number; y: number },
  zoom: number,
  containerSize: MinimapSize,
): { x: number; y: number; width: number; height: number } {
  const z = zoom > 0 && Number.isFinite(zoom) ? zoom : 1;
  return {
    x: -pan.x / z,
    y: -pan.y / z,
    width: containerSize.width / z,
    height: containerSize.height / z,
  };
}

/** Viewport rectangle in minimap pixel coordinates. */
export function getMinimapViewportRect(
  transform: MinimapTransform,
  pan: { x: number; y: number },
  zoom: number,
  containerSize: MinimapSize,
): { x: number; y: number; width: number; height: number } {
  const world = viewportRectInWorld(pan, zoom, containerSize);
  const topLeft = worldToMinimapPoint(world, transform);
  return {
    x: topLeft.x,
    y: topLeft.y,
    width: world.width * transform.scale,
    height: world.height * transform.scale,
  };
}

/**
 * Pan that centers the world point under a minimap click/drag position —
 * the inverse used by interactive minimap panning.
 */
export function panForMinimapPoint(
  minimapPoint: { x: number; y: number },
  transform: MinimapTransform,
  containerSize: MinimapSize,
  zoom: number,
): { x: number; y: number } {
  const world = minimapToWorldPoint(minimapPoint, transform);
  const z = zoom > 0 && Number.isFinite(zoom) ? zoom : 1;
  return {
    x: containerSize.width / 2 - world.x * z,
    y: containerSize.height / 2 - world.y * z,
  };
}

export const minimapPanForPoint = panForMinimapPoint;

/* ------------------------------------------------------------------ */
/* Wheel zoom + viewport culling (large-graph render perf)             */
/*                                                                     */
/* Pure helpers used by BlueprintCanvas: cursor-anchored wheel zoom    */
/* math, the world-space rect currently under the container, and      */
/* node/wire visibility tests against it. The canvas only renders      */
/* nodes/wires intersecting this rect (plus an overscan margin and a   */
/* small forced-visible set: selection, drag source, hovered wire),   */
/* so wheel/pan commits cost O(visible) DOM instead of O(all nodes).  */
/* Every helper is conservative: unknown size/zoom or non-finite       */
/* geometry yields "visible" (render it) rather than dropping it.     */
/* ------------------------------------------------------------------ */

export interface WorldRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Point2D {
  x: number;
  y: number;
}

export interface WheelZoomOptions {
  minZoom?: number;
  maxZoom?: number;
}

export interface WheelZoomResult {
  pan: Point2D;
  zoom: number;
}

/**
 * Cursor-anchored wheel zoom: the world point under `cursor` (container-
 * relative px) stays under the cursor after zooming. Same exponential
 * factor and clamps [0.22, 2.6] the canvas wheel handler always used,
 * extracted as a pure function so consecutive events can accumulate in
 * refs between animation frames (the world point under a stationary
 * cursor is invariant across any number of accumulated events).
 * Non-finite input returns the input transform unchanged.
 */
export function computeWheelZoom(
  pan: Point2D,
  zoom: number,
  cursor: Point2D,
  deltaY: number,
  options?: WheelZoomOptions,
): WheelZoomResult {
  const unchanged: WheelZoomResult = { pan: { x: pan.x, y: pan.y }, zoom };
  if (!Number.isFinite(deltaY)) return unchanged;
  if (!Number.isFinite(pan.x) || !Number.isFinite(pan.y)) return unchanged;
  if (!Number.isFinite(cursor.x) || !Number.isFinite(cursor.y)) return unchanged;
  if (!Number.isFinite(zoom) || zoom <= 0) return unchanged;
  const rawMin = options?.minZoom ?? 0.22;
  const rawMax = options?.maxZoom ?? 2.6;
  const minZoom = Number.isFinite(rawMin) && rawMin > 0 ? rawMin : 0.22;
  const maxZoom = Number.isFinite(rawMax) && rawMax > 0 ? Math.max(minZoom, rawMax) : 2.6;
  const wx = (cursor.x - pan.x) / zoom;
  const wy = (cursor.y - pan.y) / zoom;
  const factor = Math.exp(-deltaY * 0.0012);
  const z1 = Math.min(maxZoom, Math.max(minZoom, zoom * factor));
  return { zoom: z1, pan: { x: cursor.x - wx * z1, y: cursor.y - wy * z1 } };
}

export const wheelZoomTransform = computeWheelZoom;

/**
 * World-space rect visible inside a container of `containerSize` px at
 * (pan, zoom), expanded on every side by `overscanPx` screen px
 * (converted to world units). Returns null when the viewport is
 * unknown (non-positive/non-finite size, invalid zoom or pan) — callers
 * must then render everything.
 */
export function visibleWorldRect(
  pan: Point2D,
  zoom: number,
  containerSize: MinimapSize,
  overscanPx = 0,
): WorldRect | null {
  if (!Number.isFinite(zoom) || zoom <= 0) return null;
  if (!Number.isFinite(pan.x) || !Number.isFinite(pan.y)) return null;
  if (!Number.isFinite(containerSize.width) || !Number.isFinite(containerSize.height)) return null;
  if (containerSize.width <= 0 || containerSize.height <= 0) return null;
  const margin =
    Number.isFinite(overscanPx) && overscanPx > 0 ? overscanPx / zoom : 0;
  return {
    x: -pan.x / zoom - margin,
    y: -pan.y / zoom - margin,
    width: containerSize.width / zoom + margin * 2,
    height: containerSize.height / zoom + margin * 2,
  };
}

export const getVisibleWorldRect = visibleWorldRect;

/**
 * Axis-aligned rect intersection; touching edges count as intersecting.
 * Non-finite geometry on either side is treated as intersecting so a
 * malformed node/wire is never silently culled.
 */
export function rectsIntersect(a: WorldRect, b: WorldRect): boolean {
  const aRight = a.x + Math.max(0, a.width);
  const aBottom = a.y + Math.max(0, a.height);
  const bRight = b.x + Math.max(0, b.width);
  const bBottom = b.y + Math.max(0, b.height);
  if (
    !Number.isFinite(a.x) || !Number.isFinite(aRight) ||
    !Number.isFinite(a.y) || !Number.isFinite(aBottom) ||
    !Number.isFinite(b.x) || !Number.isFinite(bRight) ||
    !Number.isFinite(b.y) || !Number.isFinite(bBottom)
  ) {
    return true;
  }
  return a.x <= bRight && aRight >= b.x && a.y <= bBottom && aBottom >= b.y;
}

export const isRectInViewport = rectsIntersect;

/** World rect occupied by a node at `node.position` (top-left origin). */
export function nodeWorldRect(
  node: Pick<NodeInstance, "position">,
  heightPx: number,
  nodeWidth: number = READABILITY_NODE_WIDTH,
): WorldRect {
  return {
    x: node.position[0],
    y: node.position[1],
    width: Number.isFinite(nodeWidth) && nodeWidth > 0 ? nodeWidth : READABILITY_NODE_WIDTH,
    height: Number.isFinite(heightPx) && heightPx > 0 ? heightPx : 0,
  };
}

/**
 * Conservative bounding box of the cubic bezier drawn between anchors
 * `a` and `b` (mirrors the canvas bezierPath: control points offset by
 * dx = max(48, |b.x-a.x| * 0.45) horizontally from each anchor). A cubic
 * curve lies inside the convex hull of its control points, so this box
 * contains the whole stroke — a wire whose endpoints are both offscreen
 * but which crosses the viewport is still reported visible.
 */
export function wireWorldRect(a: Point2D, b: Point2D): WorldRect {
  const dx = Math.max(48, Math.abs(b.x - a.x) * 0.45);
  const minX = Math.min(a.x, b.x, a.x + dx, b.x - dx);
  const maxX = Math.max(a.x, b.x, a.x + dx, b.x - dx);
  const minY = Math.min(a.y, b.y);
  const maxY = Math.max(a.y, b.y);
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

/**
 * True when the node rect intersects `viewport` (null viewport = all).
 * Allocation-free arithmetic on the same rect nodeWorldRect builds —
 * this runs per node per frame on large graphs.
 */
export function isNodeInViewport(
  node: Pick<NodeInstance, "position">,
  heightPx: number,
  viewport: WorldRect | null,
  nodeWidth: number = READABILITY_NODE_WIDTH,
): boolean {
  if (!viewport) return true;
  if (!Number.isFinite(heightPx) || heightPx <= 0) return true;
  const x = node.position[0];
  const y = node.position[1];
  if (!Number.isFinite(x) || !Number.isFinite(y)) return true;
  const w = Number.isFinite(nodeWidth) && nodeWidth > 0 ? nodeWidth : READABILITY_NODE_WIDTH;
  const vRight = viewport.x + Math.max(0, viewport.width);
  const vBottom = viewport.y + Math.max(0, viewport.height);
  if (
    !Number.isFinite(viewport.x) || !Number.isFinite(vRight) ||
    !Number.isFinite(viewport.y) || !Number.isFinite(vBottom)
  ) {
    return true;
  }
  return x <= vRight && x + w >= viewport.x && y <= vBottom && y + heightPx >= viewport.y;
}

/** True when the bezier between anchors `a`/`b` intersects `viewport`. */
export function isWireInViewport(
  a: Point2D,
  b: Point2D,
  viewport: WorldRect | null,
): boolean {
  if (!viewport) return true;
  if (
    !Number.isFinite(a.x) || !Number.isFinite(a.y) ||
    !Number.isFinite(b.x) || !Number.isFinite(b.y)
  ) {
    return true;
  }
  const dx = Math.max(48, Math.abs(b.x - a.x) * 0.45);
  const minX = Math.min(a.x, b.x, a.x + dx, b.x - dx);
  const maxX = Math.max(a.x, b.x, a.x + dx, b.x - dx);
  const minY = Math.min(a.y, b.y);
  const maxY = Math.max(a.y, b.y);
  const vRight = viewport.x + Math.max(0, viewport.width);
  const vBottom = viewport.y + Math.max(0, viewport.height);
  if (
    !Number.isFinite(minX) || !Number.isFinite(maxX) ||
    !Number.isFinite(viewport.x) || !Number.isFinite(vRight) ||
    !Number.isFinite(viewport.y) || !Number.isFinite(vBottom)
  ) {
    return true;
  }
  return minX <= vRight && maxX >= viewport.x && minY <= vBottom && maxY >= viewport.y;
}

export interface ConnectedPinIndex {
  inputsByNodeId: Map<string, Set<string>>;
  outputsByNodeId: Map<string, Set<string>>;
}

/**
 * One-pass pin-connectivity index over all wires — O(nodes + wires)
 * instead of rescanning every wire for every pin of every node
 * (O(nodes x pins x wires)) on each render.
 */
export function buildConnectedPinIndex(
  wires: readonly Pick<Wire, "from_node" | "to_node" | "from_pin" | "to_pin">[],
): ConnectedPinIndex {
  const inputsByNodeId = new Map<string, Set<string>>();
  const outputsByNodeId = new Map<string, Set<string>>();
  for (const w of wires) {
    let ins = inputsByNodeId.get(w.to_node);
    if (!ins) {
      ins = new Set<string>();
      inputsByNodeId.set(w.to_node, ins);
    }
    ins.add(w.to_pin);
    let outs = outputsByNodeId.get(w.from_node);
    if (!outs) {
      outs = new Set<string>();
      outputsByNodeId.set(w.from_node, outs);
    }
    outs.add(w.from_pin);
  }
  return { inputsByNodeId, outputsByNodeId };
}

// Search order is presentation-only: never remap a saved kind or a GH alias.
export function prioritizePlanarOffset(specs: NodeSpec[], query: string): NodeSpec[] {
  if (query !== "偏移曲线" && query !== "offset curve") return specs;
  const i = specs.findIndex(s => s.kind === "curve.offset_2d_miter");
  return i > 0 ? [specs[i], ...specs.slice(0, i), ...specs.slice(i + 1)] : specs;
}

export function offsetMenuTitle(spec: NodeSpec, language: BlueprintLanguage): string {
  if (spec.kind === "curve.offset_normal") {
    return language === "zh-CN" ? "法向偏移曲线 · 实验，跨端不同" : "Offset Normal · experimental, Web/Rust differ";
  }
  return spec.kind === "curve.offset_2d_miter" || spec.kind === "nurbs.offset_curve"
    ? readableTitleForKind(spec.kind, language) : spec.title;
}
