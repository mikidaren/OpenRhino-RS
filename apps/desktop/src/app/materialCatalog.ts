import {ARCH_MATERIALS} from "../rhino/arch";
import type {ArchMaterialId} from "../types/blueprint";
export type Swatch = readonly [name: string, zh: string, color: string, materialId?: ArchMaterialId];
export const colors: readonly Swatch[] = [
  ["White", "白色", "#f1efeb"], ["Blush", "浅粉", "#f6b6b7"], ["Rose", "藕粉", "#d98791"], ["Signal Red", "朱红", "#f04447"],
  ["Vermilion", "鲜红", "#e6292a"], ["Crimson", "绯红", "#b81f27"], ["Brick Red", "砖红", "#912c2a"], ["Burgundy", "深酒红", "#632e32"],
  ["Linen", "亚麻白", "#eee2d7"], ["Peach", "浅蜜桃", "#f0c6a5"], ["Coral", "珊瑚红", "#e08263"], ["Amber", "琥珀色", "#d69441"],
  ["Burnt Orange", "烧橙色", "#df6440"], ["Terracotta", "陶土红", "#be6a50"], ["Sienna", "赭红", "#a65b3f"], ["Umber", "棕褐", "#865e44"],
  ["Cream", "奶油色", "#e8d6ab"], ["Wheat", "浅麦色", "#f2eaa5"], ["Ochre", "赭黄", "#c4a24f"], ["Gold", "金黄", "#e5ad40"],
  ["Celadon", "青瓷绿", "#a5b58a"], ["Forest", "松林绿", "#405d48"], ["Teal", "青绿", "#4e8b89"], ["Denim", "靛蓝", "#527996"],
  ["Silver", "银灰", "#c8c9ca"], ["Slate", "石板灰", "#69737c"], ["Charcoal", "炭黑", "#32363c"], ["Lavender", "薰衣草紫", "#a99bbd"],
];
export const finishes: readonly Swatch[] = [
  ...ARCH_MATERIALS.filter(m=>m.id!=="default").map((m):Swatch=>[m.name,m.nameZh,m.color,m.id]),
  ["Warm Plaster", "暖调石膏", "#dfcaba", "plaster"],
];
