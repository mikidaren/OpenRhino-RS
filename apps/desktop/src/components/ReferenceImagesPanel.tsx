import { useState } from "react";
import type { AppLanguage } from "../i18n";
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

export function calibrateReference(image: ReferenceImage, a: Pixel, b: Pixel, distance: number): ReferenceImage | null {
  const span = Math.hypot((b.u - a.u) * image.width, (b.v - a.v) * image.height);
  const scale = distance / span;
  const width = image.width * scale;
  const height = image.height * scale;
  if (!Number.isFinite(width) || !Number.isFinite(height) || width < 1e-6 || height < 1e-6 || width > 1e6 || height > 1e6) return null;
  // Keep the first calibration mark fixed in world space as the sheet scales.
  const dx = (a.u - 0.5) * (image.width - width) * (image.flipHorizontal ? -1 : 1);
  const dy = (0.5 - a.v) * (image.height - height);
  const { x, y, z } = image.origin;
  const origin = image.plane === "top" ? { x: x + dx, y: y + dy, z }
    : image.plane === "front" ? { x: x + dx, y, z: z + dy }
    : { x, y: y + dx, z: z + dy };
  return { ...image, width, height, origin };
}

export function ReferenceImagesPanel(props: Props) {
  const zh = props.language === "zh-CN";
  const tx = (cn: string, en: string) => zh ? cn : en;
  const item = props.images.find(image => image.id === props.activeId) ?? props.images[0];
  return <section className="ref-panel" aria-label={tx("图片底图", "Reference images")}>
    <header>
      <strong>{tx("图片底图", "Reference images")}</strong>
      <button type="button" onClick={props.onAdd}>{tx("添加 JPG／PNG", "Add JPG / PNG")}</button>
      <button type="button" onClick={props.onClose} aria-label={tx("关闭底图面板", "Close reference images")}>×</button>
    </header>
    {!item ? <p>{tx("拖入 JPG 或 PNG，或从文件中选择。底图不会被选中或导出为模型。", "Drop a JPG or PNG, or choose a file. References are locked and excluded from model exports.")}</p> :
      <>
        <label>{tx("底图", "Reference")} <select value={item.id} onChange={e => props.onSelect(e.target.value)}>
          {props.images.map(image => <option key={image.id} value={image.id}>{image.name}</option>)}
        </select></label>
        <ReferenceEditor key={item.id} image={item} zh={zh} onChange={props.onChange} onRemove={props.onRemove} onTrace={props.onTrace} />
      </>}
  </section>;
}

function ReferenceEditor({ image, zh, onChange, onRemove, onTrace }: {
  image: ReferenceImage; zh: boolean; onChange: Props["onChange"]; onRemove: Props["onRemove"]; onTrace: Props["onTrace"];
}) {
  const tx = (cn: string, en: string) => zh ? cn : en;
  const [picking, setPicking] = useState(false);
  const [marks, setMarks] = useState<Pixel[]>([]);
  const [distance, setDistance] = useState("");
  const [zoom, setZoom] = useState(1);
  const [error, setError] = useState(false);
  const begin = () => { setPicking(!picking); setMarks([]); setError(false); };
  return <>
    <div className="ref-row">
      <label>{tx("平面", "Plane")} <select value={image.plane} onChange={e => onChange({ ...image, plane: e.target.value as ReferenceImagePlane })}>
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
    <label><input type="checkbox" checked={Boolean(image.flipHorizontal)} onChange={e => { onChange({ ...image, flipHorizontal: e.target.checked }); setMarks([]); }} /> {tx("水平翻转", "Flip horizontally")}</label>
    <fieldset>
      <legend>{tx("底图中心坐标（米）", "Reference center (m)")}</legend>
      {(["x", "y", "z"] as const).map(axis => <label key={axis}>{axis.toUpperCase()}
        <input aria-label={`Center ${axis.toUpperCase()}`} key={`${axis}:${image.origin[axis]}`} type="number" step="any" defaultValue={Number(image.origin[axis].toFixed(6))}
          onBlur={e => { const value = e.target.valueAsNumber; if (Number.isFinite(value) && Math.abs(value) <= 1e6 && value !== Number(image.origin[axis].toFixed(6))) onChange({ ...image, origin: { ...image.origin, [axis]: value } }); }}
          onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); }} />
      </label>)}
    </fieldset>
    <div className="ref-row">
      <span>{tx("图宽", "Width")} {Number(image.width.toFixed(3))} m</span>
      <button type="button" onClick={begin}>{picking ? tx("取消定标", "Cancel calibration") : tx("两点定标", "Calibrate from two points")}</button>
    </div>
    {picking && <div className="ref-calibrate">
      <p>{tx("在预览中点选同一段已知长度的两端（例如比例尺）。", "Click both ends of a known length on the preview, such as the scale bar.")}</p>
      <label>{tx("放大预览", "Preview zoom")} <input type="range" min="1" max="6" step="1" value={zoom} onChange={e => setZoom(Number(e.target.value))} /> {zoom}×</label>
      <div className="ref-preview-scroll">
      <div className="ref-preview" style={{ width: zoom * 100 + "%" }}>
        <img src={image.dataUrl} alt={tx("定标图片预览", "Calibration image preview")} draggable={false} style={image.flipHorizontal ? { transform: "scaleX(-1)" } : undefined} onClick={e => {
          const rect = e.currentTarget.getBoundingClientRect();
          const u = (e.clientX - rect.left) / rect.width;
          const mark = { u: image.flipHorizontal ? 1 - u : u, v: (e.clientY - rect.top) / rect.height };
          setMarks(m => m.length >= 2 ? [mark] : [...m, mark]);
          setError(false);
        }} />
        {marks.map((mark, i) => <span key={i} style={{ left: (image.flipHorizontal ? 1 - mark.u : mark.u) * 100 + "%", top: mark.v * 100 + "%" }}>{i + 1}</span>)}
      </div>
      </div>
      <div className="ref-row">
        <label>{tx("实际长度（米）", "Known length (m)")} <input type="number" min="0" step="any" value={distance} onChange={e => setDistance(e.target.value)} /></label>
        <button type="button" disabled={marks.length !== 2 || !(Number(distance) > 0)} onClick={() => {
          const reference = calibrateReference(image, marks[0], marks[1], Number(distance));
          if (!reference) { setError(true); return; }
          onChange(reference);
          setPicking(false);
        }}>{tx("应用", "Apply")}</button>
      </div>
      {error && <p role="alert">{tx("两点重合或尺寸无效，请重新选择。", "The points coincide or the scale is invalid. Pick the points again.")}</p>}
    </div>}
    <div className="ref-row">
      <small>{tx("底图已锁定，不会随模型选中。", "Locked (not selectable as geometry).")}</small>
      <button type="button" onClick={() => onRemove(image.id)}>{tx("移除", "Remove")}</button>
    </div>
  </>;
}
