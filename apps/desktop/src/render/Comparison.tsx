import { useEffect, useRef, useState } from "react";
import { comparePng, type StillRecord } from "./history";
import "./comparison.css";

function useImage(png: Blob | undefined) {
  const [url, set] = useState("");
  useEffect(() => {
    if (!png) {
      set("");
      return;
    }
    const next = URL.createObjectURL(png);
    set(next);
    return () => URL.revokeObjectURL(next);
  }, [png]);
  return url;
}

function clampPercent(value: number, fallback: number): number {
  return Number.isFinite(value) ? Math.max(0, Math.min(100, Math.round(value))) : fallback;
}

export function Comparison({ frames, zh, close, report }: {
  frames: StillRecord[];
  zh: boolean;
  close: () => void;
  report: (message: string) => void;
}) {
  const list = Array.isArray(frames) ? frames : [];
  const [left, pickA] = useState(list[1]?.id ?? list[0]?.id ?? -1);
  const [right, pickB] = useState(list[0]?.id ?? -1);
  const [cut, slide] = useState(50);
  const [ratio, aspect] = useState(1);
  const [ready, loaded] = useState([false, false]);
  const a = useRef<HTMLImageElement>(null);
  const b = useRef<HTMLImageElement>(null);
  const first = list.find(f => f.id === left) ?? list[0];
  const second = list.find(f => f.id === right) ?? list[0];
  const urlA = useImage(first?.png), urlB = useImage(second?.png);
  if (!first || !second) return null;
  const label = (frame: StillRecord) => {
    const style = (zh ? ["写实", "白卡纸", "椴木", "石膏"] : ["Realistic", "Clay", "Basswood", "Plaster"])[frame.style] ?? String(frame.style);
    const ev = Number.isFinite(frame.camera?.ev) ? frame.camera.ev.toFixed(1) : "–";
    return `#${frame.id} · ${style} · ${frame.sky} · EV ${ev} · r${frame.revision ?? "–"}`;
  };
  const mismatch = first.format !== second.format ||
    !Array.isArray(first.matrix) || !Array.isArray(second.matrix) ||
    first.matrix.length !== second.matrix.length ||
    first.matrix.some((n, i) => !Number.isFinite(n) || !Number.isFinite(second.matrix[i]) || Math.abs(n - second.matrix[i]) > 1e-5);
  async function save() {
    if (!a.current || !b.current) return;
    try {
      const blob = await comparePng(a.current, b.current, cut);
      const link = document.createElement("a");
      link.href = URL.createObjectURL(blob);
      link.download = "TOMO-AB.png";
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 30000);
    } catch (e) { report(String(e)); }
  }
  return (
    <section className="tr-compare" aria-label={zh ? "静帧对比" : "Still comparison"}>
      <header>
        {[first, second].map((item, i) => (
          <label key={i}>{i ? "B" : "A"}
            <select value={item.id} onChange={e => {
              const nextId = +e.target.value;
              if (nextId !== item.id) loaded(old => old.map((v, j) => j === i ? false : v));
              (i ? pickB : pickA)(nextId);
            }}>
              {list.map(f => <option key={f.id} value={f.id}>{label(f)}</option>)}
            </select>
          </label>
        ))}
        <button type="button" disabled={!ready.every(Boolean)} onClick={save}>{zh ? "导出对比 PNG" : "Export A/B PNG"}</button>
        <button type="button" aria-label={zh ? "关闭对比" : "Close comparison"} onClick={close}>×</button>
      </header>
      {mismatch && <small>{zh ? "机位或画幅不同，按 A 画幅居中比较" : "Different cameras or frames · fitted to A"}</small>}
      <div className="tr-ab-stage">
        <div className="tr-ab-image" style={{ aspectRatio: ratio, width: `min(100cqw, ${100 * ratio}cqh)` }}>
          <img alt="A" ref={a} src={urlA || undefined} style={{ clipPath: `inset(0 ${100-cut}% 0 0)` }}
            onLoad={e => {
              const { naturalWidth, naturalHeight } = e.currentTarget;
              if (naturalWidth > 0 && naturalHeight > 0) aspect(naturalWidth / naturalHeight);
              loaded(old => [true, old[1]]);
            }} />
          <img alt="B" ref={b} src={urlB || undefined} style={{ clipPath: `inset(0 0 0 ${cut}%)` }}
            onLoad={() => loaded(old => [old[0], true])} />
          <i style={{ left: cut + "%" }} />
          <input aria-label={zh ? "对比分界" : "A/B split"} type="range" value={cut}
            onPointerDown={e => {
              e.preventDefault();
              e.currentTarget.setPointerCapture?.(e.pointerId);
              e.currentTarget.focus();
              const w = e.currentTarget.clientWidth;
              if (w > 0) slide(clampPercent((100 * e.nativeEvent.offsetX) / w, cut));
            }}
            onPointerMove={e => {
              if (!e.currentTarget.hasPointerCapture?.(e.pointerId)) return;
              const rect = e.currentTarget.getBoundingClientRect();
              if (rect.width > 0) slide(clampPercent((100 * (e.clientX - rect.left)) / rect.width, cut));
            }}
            onChange={e => slide(clampPercent(+e.target.value, cut))} />
        </div>
      </div>
    </section>
  );
}
