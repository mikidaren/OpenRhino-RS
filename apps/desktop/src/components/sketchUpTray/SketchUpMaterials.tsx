import { useEffect, useId, useRef, useState } from "react";
import { Pipette, Star } from "lucide-react";
import type { AppLanguage } from "../../i18n";
import { sketchUpSwatchOpacity, type TrayObjectBrush } from "../../app/sketchUpMaterial";
import type { ArchMaterialId } from "../../types/blueprint";
import "./SketchUpMaterials.css";

export type SketchupMaterialValue = { materialId: ArchMaterialId; name: string; color: string };
export type SketchupMaterialTarget = TrayObjectBrush & { meshId: string };
export type SketchupMaterialsProps = {
  language: AppLanguage;
  selectedMaterial: SketchupMaterialTarget | null;
  pickedMaterial?: TrayObjectBrush | null;
  canApply: boolean;
  picking?: boolean;
  objectPainting?: boolean;
  onArmObjectPaint?: (brush:TrayObjectBrush) => void;
  onCancelObjectPaint?: () => void;
  onPickMaterial: () => void;
  onApply: (value: TrayObjectBrush) => void;
  onEdit: (edit: { meshId: string; name: string; color: string }) => void;
};

type EditDraft = { source: SketchupMaterialTarget; name: string; color: string };
type Swatch = readonly [name: string, zh: string, color: string, materialId?: ArchMaterialId];
const colors: readonly Swatch[] = [
  ["White", "白色", "#f1efeb"], ["Blush", "浅粉", "#f6b6b7"], ["Rose", "藕粉", "#d98791"], ["Signal Red", "朱红", "#f04447"],
  ["Vermilion", "鲜红", "#e6292a"], ["Crimson", "绯红", "#b81f27"], ["Brick Red", "砖红", "#912c2a"], ["Burgundy", "深酒红", "#632e32"],
  ["Linen", "亚麻白", "#eee2d7"], ["Peach", "浅蜜桃", "#f0c6a5"], ["Coral", "珊瑚红", "#e08263"], ["Amber", "琥珀色", "#d69441"],
  ["Burnt Orange", "烧橙色", "#df6440"], ["Terracotta", "陶土红", "#be6a50"], ["Sienna", "赭红", "#a65b3f"], ["Umber", "棕褐", "#865e44"],
  ["Cream", "奶油色", "#e8d6ab"], ["Wheat", "浅麦色", "#f2eaa5"], ["Ochre", "赭黄", "#c4a24f"], ["Gold", "金黄", "#e5ad40"],
  ["Celadon", "青瓷绿", "#a5b58a"], ["Forest", "松林绿", "#405d48"], ["Teal", "青绿", "#4e8b89"], ["Denim", "靛蓝", "#527996"],
  ["Silver", "银灰", "#c8c9ca"], ["Slate", "石板灰", "#69737c"], ["Charcoal", "炭黑", "#32363c"], ["Lavender", "薰衣草紫", "#a99bbd"],
];
const finishes: readonly Swatch[] = [
  ["White Plaster", "白色石膏", "#f2f0eb", "plaster"], ["Warm Plaster", "暖调石膏", "#dfcaba", "plaster"],
  ["Architectural Concrete", "清水混凝土", "#9b9b94", "concrete"], ["Warm Timber", "温润木饰面", "#b07d4f", "timber"],
  ["Low-E Glass", "Low-E 幕墙玻璃", "#9fc9da", "glass"], ["Brushed Aluminum", "拉丝铝板", "#c8ccd2", "aluminum"],
  ["Corten Steel", "耐候钢", "#8a4a2b", "corten"], ["Travertine", "洞石", "#d9ccb3", "travertine"],
  ["Red Brick", "清水红砖", "#a85b4a", "brick"], ["Water", "水体", "#3d7ea6", "water"],
];
const plasterCollection: readonly Swatch[] = [
  ["Ivory Plaster", "象牙色石膏", "#d4c5ad", "plaster"],
  ["Sand Plaster", "砂灰色石膏", "#ad9b81", "plaster"],
  ["Gray Plaster", "灰色石膏", "#91918d", "plaster"],
  ["Charcoal Plaster", "深灰色石膏", "#666868", "plaster"],
];
const validIds = new Set<ArchMaterialId>(["default", ...finishes.map(([, , , id]) => id ?? "default")]);
const favoriteKey = "tomo3d.sketchup.material-favorites.v1";
const neutral: SketchupMaterialValue = { materialId: "default", name: "Default", color: "#b9bec7" };
const hex = (value: string) => /^#[\da-f]{6}$/i.test(value) ? value.toLowerCase() : neutral.color;
const same = (a: SketchupMaterialValue, b: SketchupMaterialValue) =>
  a.name === b.name && a.materialId === b.materialId && hex(a.color) === hex(b.color);

function readFavorites(): SketchupMaterialValue[] {
  try {
    const entries: unknown = JSON.parse(localStorage.getItem(favoriteKey) ?? "[]");
    if (Array.isArray(entries)) return entries.filter((entry): entry is SketchupMaterialValue =>
      typeof entry?.name === "string" && !!entry.name.trim() && entry.name.length <= 80 &&
      typeof entry.color === "string" && /^#[\da-f]{6}$/i.test(entry.color) && validIds.has(entry.materialId),
    ).slice(0, 48);
  } catch { /* browser storage can be unavailable */ }
  return [];
}

function shade(color: string, light: number): string {
  return "#" + hex(color).slice(1).match(/../g)!.map((part) => {
    const n = Number.parseInt(part, 16);
    return Math.round(light > 0 ? n + (255 - n) * light : n * (1 + light)).toString(16).padStart(2, "0");
  }).join("");
}

/** Original SVG thumbnails; the plaster flecks are a preview graphic only. */
function MaterialCube({color,plaster,opacity=1}: {color:string;plaster?:boolean;opacity?:number}) {
  return <svg opacity={opacity} viewBox="0 0 93 88" aria-hidden="true" focusable="false">
    <path d="M46 6 82 23 46 41 10 23Z" fill={shade(color, .24)} />
    <path d="M10 23 46 41 46 79 10 60Z" fill={shade(color, -.13)} />
    <path d="M46 41 82 23 82 60 46 79Z" fill={shade(color, -.35)} />
    <path d="M10 23 46 41 82 23M46 41V79" fill="none" stroke="#fff" strokeOpacity=".19" strokeWidth=".8" />
    {plaster && <path d="M25 51h1m8 12h2m-13-24h1m13 11h2m-21 2h1m22 16h1m-25-7h2m40-9h1m9 8h2m-5-25h2m-9 6h1m15 10h2m-14 16h1m-24-43h2m4-6h1m-13 7h1m12 5h2m10-8h1m-10 13h1"
      fill="none" stroke="#302d29" strokeOpacity=".22" strokeWidth=".7" strokeLinecap="round" />}
  </svg>;
}

export function SketchUpMaterials({
  language, selectedMaterial, pickedMaterial, canApply, picking = false, onPickMaterial, onApply, onEdit,
  objectPainting = false,onArmObjectPaint,onCancelObjectPaint,
}: SketchupMaterialsProps) {
  const tr = (en: string, cn: string) => language === "zh-CN" ? cn : en;
  const id = useId();
  const [tab, setTab] = useState<"select" | "edit">("select");
  const [category, setCategory] = useState<"colors" | "surfaces" | "favorites">("colors");
  const [choice, setChoice] = useState<TrayObjectBrush | null>(null);
  const priorSample=useRef<TrayObjectBrush|null>(null);
  const [favorites, setFavorites] = useState(readFavorites);
  const [draft, setDraft] = useState<EditDraft | null>(null);
  const selectRef = useRef<HTMLButtonElement>(null), editRef = useRef<HTMLButtonElement>(null);
  const meshId = selectedMaterial?.meshId, nameSeed = selectedMaterial?.name, colorSeed = selectedMaterial?.color;
  const materialIdSeed = selectedMaterial?.materialId;
  // Never show or submit the previous object's draft, even before effects run.
  const current = draft && selectedMaterial && draft.source.meshId === selectedMaterial.meshId &&
    same(draft.source, selectedMaterial) ? draft : null;
  const name = current?.name ?? nameSeed ?? "";
  const color = current?.color ?? hex(colorSeed ?? neutral.color);
  const preview = tab === "edit" && selectedMaterial ? { ...selectedMaterial, name, color }
    : choice ?? selectedMaterial ?? { ...neutral, name: tr("Default", "默认材质") };
  const favorite = favorites.some((item) => same(item, preview));
  const editable = !!selectedMaterial && canApply;
  const changed = !!selectedMaterial && (name.trim() !== selectedMaterial.name || color !== hex(selectedMaterial.color));
  const toValue = ([en, zh, value, materialId = "default"]: Swatch): SketchupMaterialValue =>
    ({ materialId, name: tr(en, zh), color: value });
  const palette = category === "favorites" ? favorites : (category === "colors" ? colors : finishes).map(toValue);

  useEffect(() => {
    if(pickedMaterial){
      priorSample.current=pickedMaterial;
      setChoice(pickedMaterial);
      setTab("select");
    }else if(priorSample.current){
      const previous=priorSample.current;
      priorSample.current=null;
      setChoice(current=>current===previous?null:current);
    }
  }, [pickedMaterial]);
  useEffect(() => setDraft(null), [meshId, nameSeed, colorSeed, materialIdSeed]);

  const toggleFavorite = () => {
    const saved = { materialId: preview.materialId, name: preview.name.trim(), color: hex(preview.color) };
    if (!saved.name) return;
    const next = favorite ? favorites.filter((item) => !same(item, saved)) : [saved, ...favorites].slice(0, 48);
    setFavorites(next);
    try { localStorage.setItem(favoriteKey, JSON.stringify(next)); } catch { /* session-only in this browser */ }
  };
  const updateDraft = (patch: Partial<Pick<EditDraft, "name" | "color">>) => {
    if (selectedMaterial && editable) setDraft({ source: { ...selectedMaterial }, name, color, ...patch });
  };
  const apply = (item: TrayObjectBrush) => {
    if(objectPainting)onCancelObjectPaint?.();
    if (canApply) onApply({ ...item, color: hex(item.color) });
  };
  const choose=(value:SketchupMaterialValue)=>{
    if(objectPainting)onCancelObjectPaint?.();
    setChoice(value);
  };
  const jump = (value: typeof tab) => {
    if(value==="edit"&&objectPainting)onCancelObjectPaint?.();
    setTab(value);
    (value === "select" ? selectRef : editRef).current?.focus();
  };

  const heroAlpha=sketchUpSwatchOpacity(preview);
  return <div className="su-materials" onKeyDownCapture={event=>{
    if(objectPainting&&event.key==="Escape"){
      event.preventDefault();event.stopPropagation();onCancelObjectPaint?.();
    }
  }}>
    <div className="su-materials__preview">
      <div className="su-materials__hero" data-color={hex(preview.color)} data-opacity={heroAlpha}>
        <div className="su-materials__hero-sample" style={{ backgroundColor: hex(preview.color),opacity:heroAlpha }} aria-hidden="true" />
        <MaterialCube color={preview.color} plaster={preview.materialId === "plaster"} opacity={heroAlpha} />
      </div>
      <div className="su-materials__preview-meta">
        <span className="su-materials__preview-label">{tr("Name", "名称")}</span>
        <span className="su-materials__preview-name" title={preview.name}>{preview.name || tr("Untitled material", "未命名材质")}</span>
        <button type="button" className="su-materials__icon" aria-pressed={picking}
          aria-label={tr("Pick material from object", "吸取对象材质")} title={tr("Pick material from object", "吸取对象材质")}
          onClick={onPickMaterial}><Pipette size={15} /></button>
        <button type="button" className="su-materials__icon" aria-pressed={favorite}
          aria-label={tr("Favorite material", "收藏此材质")} title={tr("Favorite material", "收藏此材质")}
          disabled={!preview.name.trim()} onClick={toggleFavorite}><Star size={15} fill={favorite ? "currentColor" : "none"} /></button>
      </div>
    </div>
    <div className="su-materials__tabs" role="tablist" aria-label={tr("Material options", "材质选项")}>
      {(["select", "edit"] as const).map((value) => <button type="button" role="tab" key={value}
        ref={value === "select" ? selectRef : editRef} tabIndex={value === tab ? 0 : -1}
        id={`${id}-${value}`} aria-selected={value === tab} aria-controls={`${id}-${value}-panel`}
        onClick={() => setTab(value)} onKeyDown={(event) => {
          if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
          event.preventDefault();
          jump(event.key === "Home" ? "select" : event.key === "End" ? "edit" : value === "select" ? "edit" : "select");
        }}>{value === "select" ? tr("Select", "选择") : tr("Edit", "编辑")}</button>)}
    </div>
    <div role="tabpanel" id={`${id}-select-panel`} aria-labelledby={`${id}-select`} hidden={tab !== "select"}>
      <div className="su-materials__collection">
        <label htmlFor={`${id}-collection`}>{tr("Collection", "材质分类")}</label>
        <select id={`${id}-collection`} value={category}
          onChange={(event) => setCategory(event.currentTarget.value as typeof category)}>
          <option value="colors">{tr("Colors", "纯色")}</option>
          <option value="surfaces">{tr("Architectural finishes", "建筑饰面")}</option>
          <option value="favorites">{tr("Favorites", "收藏")}</option>
        </select>
      </div>
      <div className="su-materials__palette" role="group" aria-label={tr("Material swatches", "材质色板")}>
        {palette.map((item) => <button type="button" className="su-materials__swatch" aria-label={item.name}
          title={item.name} aria-pressed={same(item, preview)} key={`${item.materialId}/${item.name}/${item.color}`}
          onClick={() => choose(item)} onDoubleClick={() => apply(item)}>
          <MaterialCube color={item.color} plaster={item.materialId === "plaster"} />
        </button>)}
        {!palette.length && <p className="su-materials__hint">{tr("No favorites yet. Use the star on a material to save it here.", "暂无收藏。点击材质旁的星标可添加。")}</p>}
      </div>
      <section className="su-materials__plaster" aria-labelledby={`${id}-plaster`}>
        <h4 id={`${id}-plaster`}>{tr("Plaster", "石膏")}</h4>
        <div className="su-materials__palette" role="group" aria-label={tr("Plaster swatches", "石膏色板")}>
          {plasterCollection.map(toValue).map((item) => <button type="button" className="su-materials__swatch"
            aria-label={item.name} title={item.name} aria-pressed={same(item, preview)} key={item.name}
            onClick={() => choose(item)} onDoubleClick={() => apply(item)}>
            <MaterialCube color={item.color} plaster />
          </button>)}
        </div>
      </section>
      <button type="button" className="su-materials__primary" disabled={!canApply} onClick={() => apply(preview)}>
        {tr("Apply to selection", "应用到选中对象")}
      </button>
      {!canApply && <p className="su-materials__hint">{tr("Select an editable object to apply a material.", "选中可编辑对象后可应用材质。")}</p>}
      {onArmObjectPaint && <>
        <button type="button" className="su-materials__primary" aria-pressed={objectPainting}
          disabled={!choice || picking} onClick={()=>objectPainting?onCancelObjectPaint?.():choice&&onArmObjectPaint(choice)}>
          {objectPainting ? tr("Cancel whole-object painting","取消整件涂材质") : tr("Paint one whole object","给一整件对象涂材质")}
        </button>
        <p className="su-materials__hint">{tr("Choose or sample a material, then click one editable object. Applies to the whole object, not one face.","先选择或吸取材质，再点击一个可编辑对象。会应用到整件对象，不会只涂一张面。")}</p>
      </>}
    </div>
    <div role="tabpanel" id={`${id}-edit-panel`} aria-labelledby={`${id}-edit`} hidden={tab !== "edit"}>
      <form className="su-materials__editor" onSubmit={(event) => {
        event.preventDefault();
        if (selectedMaterial && editable && name.trim() && changed) {
          onEdit({meshId: selectedMaterial.meshId, name: name.trim(), color: hex(color)});
        }
      }}>
        <label htmlFor={`${id}-name`}>{tr("Material name", "材质名称")}</label>
        <input id={`${id}-name`} type="text" maxLength={80} required disabled={!editable}
          value={name} onChange={(event) => updateDraft({name: event.currentTarget.value})} />
        <label htmlFor={`${id}-color`}>{tr("Material color", "材质颜色")}</label>
        <div className="su-materials__color">
          <input id={`${id}-color`} type="color" value={color} disabled={!editable}
            onChange={(event) => updateDraft({color: hex(event.currentTarget.value)})} />
          <output aria-hidden="true">{color.toUpperCase()}</output>
        </div>
        <button type="submit" className="su-materials__primary" disabled={!editable || !name.trim() || !changed}>
          {tr("Save material", "保存材质")}
        </button>
        {!editable && <p className="su-materials__hint">{tr("Select one editable object to edit its material.", "选中一个可编辑对象后可编辑其材质。")}</p>}
      </form>
    </div>
  </div>;
}
