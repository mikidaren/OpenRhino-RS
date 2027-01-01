import { createContext, useContext } from "react";

export const AssetZh = createContext(true);
const en: Record<string, string> = Object.assign(Object.create(null), {
  "Reed · 餐椅": "Reed · Dining chair",
  "Frame · 餐桌": "Frame · Dining table",
  "Halo · 落地灯": "Halo · Floor lamp",
  "Fern · 盆栽": "Fern · Potted plant",
  "Walker · 行人": "Walker · Pedestrian",
  "Linden · 椴树": "Linden · Tree",
  "Hedge · 灌木": "Hedge · Shrub",
  "Tour · 轿车": "Tour · Sedan",
  "Loft · 双人沙发": "Loft · Sofa",
  "Tree Small 02 · 写实阔叶树": "Tree Small 02 · Textured broadleaf tree",
  人物: "People",
  交通: "Vehicles",
  座椅: "Seating",
  桌几: "Tables",
  照明: "Lighting",
  绿植: "Plants",
  我的资产: "My assets",
  资产转换器未能加载: "Could not load the asset converter",
  "请先选中完整实体或网格，再打开资产库": "Select whole solids or meshes before opening the library",
  所选实体没有可用的显示网格: "No display mesh for this solid",
  无法生成资产: "Could not create the asset",
  "请将贴图和几何嵌入 GLB": "Embed textures and geometry in the GLB",
  请切换到可以看到工作平面的视图: "Choose a view facing the construction plane",
  请点击可见的建筑表面: "Click a visible building surface",
  材质: "Material",
  "GLB 转换失败": "GLB conversion failed",
} as Record<string, string>);
export function localized(value: string, zh: boolean) {
  if (typeof value !== "string") return value as any;
  if (zh) return value;
  for (const [key, label] of Object.entries(en)) {
    if (value === key) return label;
    if (value.endsWith(" · " + key) || value.endsWith("Error: " + key)) return value.slice(0, -key.length) + label;
  }
  return value;
}
const errors: Record<string, string> = Object.assign(Object.create(null), {
  "GLB 2.0 required": "请选择 GLB 2.0 文件",
  "Empty GLB": "GLB 文件为空",
  "Static GLB required": "仅支持静态 GLB 模型",
  "External resource": "请将外部资源嵌入 GLB",
  "No triangle mesh": "模型中没有三角网格",
  "Asset checksum mismatch": "资产校验失败",
  "empty or invalid mesh": "网格为空或无效",
  "cyclic or oversized assembly": "装配体循环引用或规模过大",
} as Record<string, string>);
export function assetMessage(message: string, zh: boolean) {
  if (typeof message !== "string") return message as any;
  return message
    .split(" · ")
    .map((part) => {
      const value = part.replace(/^Error: /, "");
      const translated = Object.prototype.hasOwnProperty.call(errors, value) ? errors[value] : undefined;
      return zh ? (translated ?? value) : localized(value, false);
    })
    .join(" · ");
}
export function useLabels() {
  const zh = useContext(AssetZh);
  return {
    zh,
    t: (cn: string, english: string) => (zh ? cn : english),
    label: (value: string) => localized(value, zh),
  };
}
