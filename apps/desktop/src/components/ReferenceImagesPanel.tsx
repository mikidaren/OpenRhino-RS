import { useState } from "react";
import type { AppLanguage } from "../i18n";
import { MAX_REFERENCE_ORIGIN_M, MIN_REFERENCE_SIZE_M, MAX_REFERENCE_SIZE_M } from "../core/referenceImageLimits";
import type { ReferenceImage, ReferenceImagePlane } from "../core/referenceImage";
import "./ReferenceImagesPanel.css";

type Pixel = { u: number; v: number };
type Props = {
  images: ReferenceImage[];
  activeId: string | null;
  language: AppLanguage;
  onSelect: (id: string) => void;
  onAdd: () => void;
  onClose: () => void;
  onChange: (image: ReferenceImage) => void;
  onRemove: (id: string) => void;
  onTrace: (image: ReferenceImage) => void;
};

function referenceSpan(image: ReferenceImage, a: Pixel, b: Pixel): number {
  return Math.hypot((b.u - a.u) * image.width, (b.v - a.v) * image.height);
}

export function calibrateReference(image: ReferenceImage, a: Pixel, b: Pixel, distance: number, anchor?: readonly [number, number]): ReferenceImage | null {
  const span = referenceSpan(image, a, b);
  const scale = distance / span;
  return placeReference(image, a, scale, anchor);
}

export function translateReference(image: ReferenceImage, mark: Pixel, target: readonly [number, number]) {
  return placeReference(image, mark, 1, target, true);
}

function placeReference(image: ReferenceImage, a: Pixel, scale: number, anchor?: readonly [number, number], moving = false): ReferenceImage | null {
  const width = image.width * scale;
  const height = image.height * scale;
  // Moving an existing sheet must accept the full project size range.
  const min = moving ? MIN_REFERENCE_SIZE_M : 1e-6;
  const max = moving ? MAX_REFERENCE_SIZE_M : 1e6;
  if (!Number.isFinite(width) || !Number.isFinite(height) || width < min || height < min || width > max || height > max) return null;
  // Raster coordinates refer to the original file, even in a mirrored preview.
  // Keep the first mark fixed unless the user assigns a common drawing datum.
  const { x, y, z } = image.origin;
  const h = (a.u - 0.5) * (image.flipHorizontal ? -1 : 1);
  const v = 0.5 - a.v;
  const centerH = image.plane === "right" ? y : x;
  const centerV = image.plane === "top" ? y : z;
  const rad=image.plane==="top"?image.rotationRad??0:0;
  const c=Math.cos(rad),s=Math.sin(rad);
  const offset=(w:number,hgt:number)=>[c*h*w-s*v*hgt,s*h*w+c*v*hgt];
  const oldOffset=offset(image.width,image.height),nextOffset=offset(width,height);
  const nextH = anchor ? anchor[0] - nextOffset[0] : centerH + oldOffset[0] - nextOffset[0];
  const nextV = anchor ? anchor[1] - nextOffset[1] : centerV + oldOffset[1] - nextOffset[1];
  const origin = image.plane === "top" ? { x: nextH, y: nextV, z }
    : image.plane === "front" ? { x: nextH, y, z: nextV }
    : { x, y: nextH, z: nextV };
  // Out-of-bounds sheets would be silently excluded by sanitizeReferenceImages.
  if (!Object.values(origin).every(n => Number.isFinite(n) && Math.abs(n) <= MAX_REFERENCE_ORIGIN_M)) return null;
  return { ...image, width, height, origin };
}

export function ReferenceImagesPanel(props: Props) {
  const zh = props.language === "zh-CN";
  const tx = (cn: string, en: string) => zh ? cn : en;
  const item = props.images.find(image => image.id === props.activeId) ?? props.images[0];
  const planes = { top: tx("顶视", "Top"), front: tx("前视", "Front"), right: tx("右视", "Right") };
  return <section className="ref-panel" aria-label={tx("图片底图", "Reference images")}>
    <header>
      <strong>{tx("图片底图", "Reference images")}</strong>
      <button type="button" onClick={props.onAdd}>{tx("添加 JPG／PNG", "Add JPG / PNG")}</button>
      <button type="button" onClick={props.onClose} aria-label={tx("关闭底图面板", "Close reference images")}>×</button>
    </header>
    {!item ? <p>{tx("拖入 JPG 或 PNG，或从文件中选择。底图不会被选中或导出为模型。", "Drop a JPG or PNG, or choose a file. References are locked and excluded from model exports.")}</p> :
      <>
        <label>{tx("底图", "Reference")} <select value={item.id} onChange={e => props.onSelect(e.target.value)}>
          {props.images.map((image, index) => {
            const duplicate = props.images.some(other => other.id !== image.id && other.name === image.name);
            return <option key={image.id} value={image.id}>
              {duplicate ? `${index + 1} · ${planes[image.plane]} · ${image.name}` : image.name}
            </option>;
          })}
        </select></label>
        <ReferenceEditor key={item.id} image={item} zh={zh} onChange={props.onChange} onRemove={props.onRemove} onTrace={props.onTrace} />
      </>}
  </section>;
}

function ReferenceEditor({ image, zh, onChange, onRemove, onTrace }: {
  image: ReferenceImage; zh: boolean; onChange: Props["onChange"]; onRemove: Props["onRemove"]; onTrace: Props["onTrace"];
}) {
  const tx = (cn: string, en: string) => zh ? cn : en;
  const [mode, setMode] = useState<"scale" | "move" | null>(null);
  const picking = mode !== null;
  const move = mode === "move";
  const [marks, setMarks] = useState<Pixel[]>([]);
  const [distance, setDistance] = useState("");
  const [zoom, setZoom] = useState(1);
  const [error, setError] = useState(false);
  const [register, setRegister] = useState(false);
  const [datum, setDatum] = useState(["0", "0"]);
  const axes = image.plane === "top" ? ["X", "Y"] : image.plane === "front" ? ["X", "Z"] : ["Y", "Z"];
  const begin = (next: typeof mode) => {
    setRegister(false); setDatum(next === "move" ? ["", ""] : ["0", "0"]);
    setMode(next); setMarks([]); setDistance(""); setError(false);
  };
  if(image.dwgFloorBinding?.mappingState==="user_confirmed_nominal")return <>
    <p>{tx("已锁定楼层底图","Locked floor underlay")}: {image.dwgFloorBinding.level} · Z={image.origin.z}m</p>
    <label><input type="checkbox" checked={image.visible} onChange={e=>onChange({...image,visible:e.target.checked})}/>{tx("显示","Visible")} <input aria-label={tx("不透明度","Opacity")} type="range" min="0" max="1" step="0.05" value={image.opacity} onChange={e=>onChange({...image,opacity:Number(e.target.value)})}/></label>
    <button type="button" onClick={()=>onTrace(image)}>{tx("对齐视图描图","Trace in view")}</button>
    <button type="button" onClick={()=>onChange({...image,dwgFloorBinding:{...image.dwgFloorBinding!,mappingState:"manual_modified"}})}>{tx("解除映射锁定（人工修改，待确认）","Unlock mapping (manual edit; confirmation pending)")}</button>
    <button type="button" onClick={()=>onRemove(image.id)}>{tx("移除底图","Remove reference")}</button>
  </>;
  return <>
    {image.dwgFloorBinding&&<p>{tx("源裁图保留；映射人工修改，待确认","Source crop retained; manually modified mapping, confirmation pending")}: {image.dwgFloorBinding.level}</p>}
    <div className="ref-row">
      <label>{tx("平面", "Plane")} <select value={image.plane} onChange={e => { begin(mode); onChange({ ...image, plane: e.target.value as ReferenceImagePlane, ...(e.target.value!=="top"?{rotationRad:undefined}:{}) }); }}>
        <option value="top">{tx("顶视 XY", "Top XY")}</option>
        <option value="front">{tx("前视 XZ", "Front XZ")}</option>
        <option value="right">{tx("右视 YZ", "Right YZ")}</option>
      </select></label>
      <button type="button" onClick={() => onTrace(image)}>{tx("进入描图视图", "Trace in view")}</button>
    </div>
    <div className="ref-row">
      <label><input type="checkbox" checked={image.visible} onChange={e => onChange({ ...image, visible: e.target.checked })} /> {tx("显示", "Visible")}</label>
      <label>{tx("不透明度", "Opacity")} <input type="range" min="0" max="1" step="0.05" value={image.opacity} onChange={e => onChange({ ...image, opacity: Number(e.target.value) })} /></label>
    </div>
    <label><input type="checkbox" checked={Boolean(image.flipHorizontal)} onChange={e => { onChange({ ...image, flipHorizontal: e.target.checked }); begin(mode); }} /> {tx("水平翻转", "Flip horizontally")}</label>
    {image.dwgFloorBinding&&image.plane==="top"&&<label>{tx("旋转（度）","Rotation (degrees)")}<input type="number" step="any" value={(image.rotationRad??0)*180/Math.PI} onChange={e=>{const v=Number(e.target.value);if(Number.isFinite(v))onChange({...image,rotationRad:(v%360)*Math.PI/180});}}/></label>}
    <fieldset>
      <legend>{tx("底图中心坐标（米）", "Reference center (m)")}</legend>
      {(["x", "y", "z"] as const).map(axis => <label key={axis}>{axis.toUpperCase()}
        <input aria-label={`Center ${axis.toUpperCase()}`} key={`${axis}:${image.origin[axis]}`} type="number" step="any" defaultValue={Number(image.origin[axis].toFixed(6))}
          onBlur={e => {
            const value = e.currentTarget.valueAsNumber;
            const previous = Number(image.origin[axis].toFixed(6));
            if (!Number.isFinite(value) || Math.abs(value) > MAX_REFERENCE_ORIGIN_M) {
              e.currentTarget.value = String(previous);
            } else if (value !== previous) {
              onChange({ ...image, origin: { ...image.origin, [axis]: value } });
            }
          }}
          onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); }} />
      </label>)}
    </fieldset>
    <div className="ref-row">
      <span>{tx("图宽", "Width")} {Number(image.width.toFixed(3))} m</span>
      {picking
        ? <button type="button" onClick={() => begin(null)}>{move ? tx("取消平移", "Cancel move") : tx("取消定标", "Cancel calibration")}</button>
        : <>
          <button type="button" onClick={() => begin("scale")}>{tx("两点定标", "Calibrate from two points")}</button>
          <button type="button" onClick={() => begin("move")}>{tx("仅平移", "Move only")}</button>
        </>}
    </div>
    {picking && <div className="ref-calibrate" onLoad={e => {
      // A short viewport can put the entire calibration image below the fold.
      // Scroll only this panel, once the new preview has its intrinsic height.
      if (!(e.target instanceof HTMLImageElement)) return;
      const panel = e.currentTarget.closest<HTMLElement>(".ref-panel");
      if (!panel) return;
      const bounds = panel.getBoundingClientRect();
      const preview = e.target.getBoundingClientRect();
      if (preview.bottom > bounds.bottom) {
        const top = e.currentTarget.getBoundingClientRect().top;
        panel.scrollTop += Math.max(0, top - bounds.top - 6);
        // Do not leave keyboard focus on the now offscreen Cancel button,
        // or steal it if the user has already moved to another field.
        const trigger = e.currentTarget.previousElementSibling?.querySelector("button");
        if (trigger && document.activeElement === trigger && trigger.getBoundingClientRect().top < bounds.top) {
          e.currentTarget.querySelector<HTMLInputElement>('input[type="range"]')?.focus({ preventScroll: true });
        }
      }
    }}>
      <p>{move ? tx("点选一个锚点，输入目标坐标。只平移，不改变比例、翻转或法向位置。", "Pick one anchor and enter its destination. Scale, flip and plane offset stay fixed.") : tx("点选已知长度的两端。没有标尺或已知尺寸？取消定标，保留当前坐标和尺寸。", "Pick both ends of a known length. No scale or known dimension? Cancel to keep current coordinates and size.")}</p>
      <label>{tx("放大预览", "Preview zoom")} <input type="range" min="1" max="6" step="1" value={zoom} onChange={e => setZoom(Number(e.target.value))} /> {zoom}×</label>
      <div className="ref-preview-scroll">
      <div className="ref-preview" style={{ width: zoom * 100 + "%" }}>
        <img src={image.dataUrl} alt={tx("定标图片预览", "Calibration image preview")} draggable={false} style={{ aspectRatio: `${image.width} / ${image.height}`, transform: image.flipHorizontal ? "scaleX(-1)" : undefined }} onClick={e => {
          const rect = e.currentTarget.getBoundingClientRect();
          const u = (e.clientX - rect.left) / rect.width;
          const mark = { u: image.flipHorizontal ? 1 - u : u, v: (e.clientY - rect.top) / rect.height };
          if (marks.length >= 2) setDistance("");
          setMarks(m => move || m.length >= 2 ? [mark] : [...m, mark]);
          setError(false);
        }} />
        {marks.map((mark, i) => <span key={i} style={{ left: (image.flipHorizontal ? 1 - mark.u : mark.u) * 100 + "%", top: mark.v * 100 + "%" }}>{i + 1}</span>)}
      </div>
      </div>
      {marks.length === 2 && <p role="status">
        <strong>{tx("当前两点距离（米）", "Current distance (m)")}: {Number(referenceSpan(image, marks[0], marks[1]).toPrecision(7))}</strong><br/>
        {tx("按当前底图尺寸量取图面直线距离。仅取点不会改图，点击应用才会定标。",
          "Straight-line distance at the current sheet size. Picking does not change the image. Apply to calibrate.")}
      </p>}
      {!move && <label><input type="checkbox" checked={register} onChange={e => { setRegister(e.target.checked); setError(false); }} />
        {tx("将第 1 点对齐到指定坐标", "Align mark 1 to drawing coordinates")}</label>}
      {(move || register) && <fieldset>
        <legend>{tx("第 1 点坐标（米），不改变底图所在平面", "Mark 1 (m), plane offset unchanged")}</legend>
        {axes.map((axis, i) => <label key={axis}>{axis}
          <input type="number" step="any" value={datum[i]} onChange={e => {
            const value = e.target.value;
            setDatum(prev => prev.map((n, k) => i === k ? value : n));
            setError(false);
          }} />
        </label>)}
      </fieldset>}
      {move ? <button type="button" disabled={marks.length !== 1 || datum.some(n => !n.trim())} onClick={() => {
        const reference = translateReference(image, marks[0], [Number(datum[0]), Number(datum[1])]);
        if (!reference) { setError(true); return; }
        onChange(reference);
        begin(null);
      }}>{tx("应用平移", "Apply move")}</button> : <div className="ref-row">
        <label>{tx("实际长度（米）", "Known length (m)")} <input type="number" min="0" step="any" value={distance} onChange={e => setDistance(e.target.value)} /></label>
        <button type="button" disabled={marks.length !== 2 || !(Number(distance) > 0) || (register && datum.some(n => !n.trim()))} onClick={() => {
          const reference = calibrateReference(image, marks[0], marks[1], Number(distance),
            register ? [Number(datum[0]), Number(datum[1])] : undefined);
          if (!reference) { setError(true); return; }
          onChange(reference);
          begin(null);
        }}>{tx("应用", "Apply")}</button>
      </div>}
      {error && <p role="alert">{move ? tx("请检查目标坐标范围。", "Check destination coordinates.") : tx("请检查两点间距、实际长度和坐标范围。", "Check point spacing, known length and coordinate limits.")}</p>}
    </div>}
    <div className="ref-row">
      <small>{tx("底图不参与模型对象选取。", "Reference is not selectable as model geometry.")}</small>
      <button type="button" onClick={() => onRemove(image.id)}>{tx("移除", "Remove")}</button>
    </div>
  </>;
}
