import { useEffect, useRef, useState } from "react";
import { comparePng, type StillRecord } from "./history";
import "./comparison.css";

function useImage(png: Blob) {
  const [url, set] = useState("");
  useEffect(() => {
    const next = URL.createObjectURL(png);
    set(next);
    return () => URL.revokeObjectURL(next);
  }, [png]);
  return url;
}

export function Comparison({ frames, zh, close, report }: {
  frames: StillRecord[];
  zh: boolean;
  close: () => void;
  report: (message: string) => void;
}) {
  const [left, pickA] = useState(frames[1]?.id ?? frames[0].id);
  const [right, pickB] = useState(frames[0].id);
  const [cut, slide] = useState(50);
  const [ratio, aspect] = useState(1);
  const [ready, loaded] = useState([false, false]);
  const a = useRef<HTMLImageElement>(null);
  const b = useRef<HTMLImageElement>(null);
  const first = frames.find(f => f.id === left) ?? frames[0];
  const second = frames.find(f => f.id === right) ?? frames[0];
  const urlA = useImage(first.png), urlB = useImage(second.png);
  const label = (frame: StillRecord) => {
    const style = (zh ? ["写实", "白卡纸", "椴木", "石膏"] : ["Realistic", "Clay", "Basswood", "Plaster"])[frame.style];
    return `#${frame.id} · ${style} · ${frame.sky} · EV ${frame.camera.ev.toFixed(1)} · r${frame.revision ?? "–"}`;
  };
  const mismatch = first.format !== second.format || first.matrix.some((n, i) => Math.abs(n - second.matrix[i]) > 1e-5);
  async function save() {
    try {
      const blob = await comparePng(a.current!, b.current!, cut);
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
              loaded(old => old.map((v, j) => j === i ? false : v));
              (i ? pickB : pickA)(+e.target.value);
            }}>
              {frames.map(f => <option key={f.id} value={f.id}>{label(f)}</option>)}
            </select>
          </label>
        ))}
        <button disabled={!ready.every(Boolean)} onClick={save}>{zh ? "导出对比 PNG" : "Export A/B PNG"}</button>
        <button aria-label={zh ? "关闭对比" : "Close comparison"} onClick={close}>×</button>
      </header>
      {mismatch && <small>{zh ? "机位或画幅不同，按 A 画幅居中比较" : "Different cameras or frames · fitted to A"}</small>}
      <div className="tr-ab-stage">
        <div className="tr-ab-image" style={{ aspectRatio: ratio, width: `min(100cqw, ${100 * ratio}cqh)` }}>
          <img alt="A" ref={a} src={urlA || undefined} style={{ clipPath: `inset(0 ${100-cut}% 0 0)` }}
            onLoad={e => { aspect(e.currentTarget.naturalWidth / e.currentTarget.naturalHeight); loaded(old => [true, old[1]]); }} />
          <img alt="B" ref={b} src={urlB || undefined} style={{ clipPath: `inset(0 0 0 ${cut}%)` }}
            onLoad={() => loaded(old => [old[0], true])} />
          <i style={{ left: cut + "%" }} />
          <input aria-label={zh ? "对比分界" : "A/B split"} type="range" value={cut}
            onPointerDown={e => {
              e.preventDefault();
              e.currentTarget.setPointerCapture(e.pointerId);
              e.currentTarget.focus();
              slide(Math.round(100 * e.nativeEvent.offsetX / e.currentTarget.clientWidth));
            }}
            onPointerMove={e => {
              if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
              const rect = e.currentTarget.getBoundingClientRect();
              slide(Math.max(0, Math.min(100, Math.round(100 * (e.clientX - rect.left) / rect.width))));
            }}
            onChange={e => slide(+e.target.value)} />
        </div>
      </div>
    </section>
  );
}
