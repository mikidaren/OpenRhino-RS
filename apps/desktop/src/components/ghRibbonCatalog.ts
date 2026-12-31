import type { ResearchRibbonProvenance } from "../plugins/researchRibbonProvenance";
import type { NodeCategory, NodeSpec } from "../types/blueprint";

export const GH_RIBBON_TABS = [
  { id: "Params", en: "Params", zh: "参数" },
  { id: "Maths", en: "Maths", zh: "数学" },
  { id: "Sets", en: "Sets", zh: "集合" },
  { id: "Vector", en: "Vector", zh: "矢量" },
  { id: "Curve", en: "Curve", zh: "曲线" },
  { id: "Surface", en: "Surface", zh: "曲面" },
  { id: "Solid", en: "Solid", zh: "实体" },
  { id: "SubD", en: "SubD", zh: "细分物件" },
  { id: "Transform", en: "Transform", zh: "变换" },
  { id: "Physics", en: "Physics", zh: "物理" },
  { id: "Research", en: "Research", zh: "科研" },
] as const;
export type GhRibbonTab = typeof GH_RIBBON_TABS[number]["id"];
type OrdinaryTab = Exclude<GhRibbonTab, "Research">;

export interface GhRibbonGroup {
  id: string;
  en: string;
  zh: string;
  specs: NodeSpec[];
}

const CATEGORY_TAB: Record<NodeCategory, OrdinaryTab> = {
  Input: "Params", Output: "Params", Event: "Params", Flow: "Params",
  Math: "Maths", List: "Sets", Curve: "Curve", Solid: "Solid", SubD: "SubD", Transform: "Transform",
};

const TRANSFORM_GROUPS = [
  { id: "affine", en: "Affine", zh: "仿射", kinds: ["scale", "scale_xyz", "shear"] },
  { id: "array", en: "Array", zh: "阵列", kinds: ["linear_array", "polar_array", "rectangular_array"] },
  { id: "euclidean", en: "Euclidean", zh: "欧氏", kinds: ["move", "rotate_z", "rotate_axis", "mirror", "orient"] },
  { id: "morph", en: "Morph", zh: "形变", kinds: ["twist", "taper", "bend", "stretch"] },
];

const NAMESPACE_LABELS: Record<string, readonly [string, string]> = {
  input: ["Input", "输入"], output: ["Output", "输出"], flow: ["Flow", "流程"], event: ["Event", "事件"],
  math: ["Math", "数学"], list: ["List", "列表"], tree: ["Data trees","数据树"], brep:["Native topology","原生拓扑"], curve: ["Curve", "曲线"], nurbs: ["NURBS", "NURBS"],
  panel: ["Panelization", "曲面分格"], solid: ["Solids", "实体"], arch: ["Architecture", "建筑"],
  subd: ["SubD", "细分物件"], transform: ["Other transforms", "其他变换"], material: ["Material", "材质"],
  block: ["Block", "图块"], vector: ["Vectors", "向量"], plane: ["Planes", "平面"],
  other: ["Other", "其他"],
};

function ordinaryGroup(spec: NodeSpec): { tab: OrdinaryTab; id: string; en: string; zh: string } {
  const [namespace, name] = spec.kind.split(".");
  const id = name === undefined ? "other" : namespace;
  if (id === "brep" || ["solid.fillet_edges_exact", "solid.chamfer_edges_exact", "solid.shell_openings_exact"].includes(spec.kind)) return { tab:"Solid", id:"brep", en:"Native topology", zh:"原生拓扑" };
  if (id === "physics") return { tab: "Physics", id, en: "Goals and solver", zh: "目标与求解器" };
  if (id === "vector" || id === "plane" || ["math.make_vec3", "math.break_vec3", "input.vec3", "input.plane"].includes(spec.kind)) {
    const group = id === "plane" || spec.kind === "input.plane" ? "plane" : "vector";
    const [en, zh] = NAMESPACE_LABELS[group];
    return { tab: "Vector", id: group, en, zh };
  }
  const tab = spec.category === "Solid" && (id === "nurbs" || id === "panel") ? "Surface" : CATEGORY_TAB[spec.category];
  if (tab === "Transform" && id === "transform") {
    const transform = TRANSFORM_GROUPS.find(group => group.kinds.includes(name));
    if (transform) return { tab, ...transform };
  }
  const [en, zh] = NAMESPACE_LABELS[id] ?? [id, id];
  return { tab, id, en, zh };
}

/** Placement only. Do not filter the search or rewrite graph/pin identities.
 * Research rows are the exact intersection of manifest ownership and the
 * catalog actually loaded by this host; an absent kind cannot be inserted. */
export function buildGhRibbon(catalog: readonly NodeSpec[], provenance: readonly ResearchRibbonProvenance[]) {
  const ribbon: Record<GhRibbonTab, GhRibbonGroup[]> = {
    Params: [], Maths: [], Sets: [], Vector: [], Curve: [], Surface: [], Solid: [], SubD: [], Transform: [], Physics: [], Research: [],
  };
  const owners = new Map<string, GhRibbonGroup>();
  for (const manifest of provenance) {
    const group = { id: manifest.id, en: manifest.label, zh: manifest.label, specs: [] };
    for (const kind of manifest.kinds) owners.set(kind, group);
    ribbon.Research.push(group);
  }
  const ordinary = new Map<string, GhRibbonGroup>();
  const seen = new Set<string>();
  for (const spec of catalog) {
    if (seen.has(spec.kind)) continue;
    seen.add(spec.kind);
    const owner = owners.get(spec.kind);
    if (owner) {
      owner.specs.push(spec);
      continue;
    }
    const { tab, id, en, zh } = ordinaryGroup(spec);
    const key = `${tab}:${id}`;
    let group = ordinary.get(key);
    if (!group) {
      group = { id, en, zh, specs: [] };
      ordinary.set(key, group);
      ribbon[tab].push(group);
    }
    group.specs.push(spec);
  }
  ribbon.Research = ribbon.Research.filter(group => group.specs.length);
  return ribbon;
}
