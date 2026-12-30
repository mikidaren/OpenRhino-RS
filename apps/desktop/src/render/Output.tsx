import { useEffect, useRef, useState } from "react";
import { frame, aspectOf, formats } from "./frame";
import "./output.css";

export function SafeFrame({ format, children }: { format: string; children?: React.ReactNode }) {
  const node = useRef<HTMLDivElement>(null);
  const [aspect, resize] = useState(1);
  useEffect(() => {
    const el = node.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([e]) => {
      if (e && e.contentRect.width > 0 && e.contentRect.height > 0) {
        resize(e.contentRect.width / e.contentRect.height);
      }
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const { x, y } = frame(aspect, aspectOf(format));
  return (
    <div className="tr-mask" ref={node} aria-hidden="true">
      <div style={{ position:"relative", width: x * 100 + "%", height: y * 100 + "%" }}>
        {format && <small>{format}</small>}{children}
      </div>
    </div>
  );
}

export function Output({
  zh,
  format,
  change,
  trace,
  spp,
  samples,
  denoise,
  transparent,
  setTransparent,
  filter,
}: {
  zh: boolean;
  format: string;
  change: (v: string) => void;
  trace: boolean;
  spp: number;
  samples: (v: number) => void;
  denoise: boolean;
  transparent: boolean;
  setTransparent: (value: boolean) => void;
  filter: (v: boolean) => void;
}) {
  return (
    <div className="tr-output">
      <label>
        {zh ? "安全框" : "Safe frame"}
        <select value={format} onChange={(e) => change(e.target.value)}>
          <option value="">{zh ? "跟随视口" : "Viewport"}</option>
          {formats.map((r) => (
            <option key={r}>{r}</option>
          ))}
        </select>
      </label>
      {trace && (
        <>
          <label>
            {zh ? "画质" : "Quality"}
            <select value={spp} onChange={(e) => samples(+e.target.value)}>
              {[16, 64, 128, 256].map((n, i) => (
                <option key={n} value={n}>
                  {(zh ? ["草图", "标准", "精渲", "精渲+"] : ["Draft", "Standard", "Fine", "Fine+"])[i]} · {n} SPP
                </option>
              ))}
            </select>
          </label>
          <label>
            <input type="checkbox" checked={denoise} onChange={(e) => filter(e.target.checked)} />
            {zh ? "边缘保留降噪" : "Edge-aware denoising"}
          </label>
          <label>
            <input type="checkbox" checked={transparent} onChange={(e) => setTransparent(e.target.checked)} />
            {zh ? "透明背景 PNG" : "Transparent PNG background"}
          </label>
        </>
      )}
    </div>
  );
}
