import { captureGuides, captureRenderControlPack, controlFrame, type PackSettings } from "./controlPack";
import { useEffect, useState, useRef } from "react";
import type { Studio } from "./studio";

export function Presentation({
  settings,
  studio,
  width,
  zh,
  report,
}: {
  settings: PackSettings;
  studio?: Studio;
  width: number;
  zh: boolean;
  report: (message: string) => void;
}) {
  const [style, change] = useState(0);
  const [edges, toggle] = useState(false);
  const [weight, setWeight] = useState(1);
  const [opacity, setOpacity] = useState(65);
  const [progress, set] = useState<number | null>(null);
  const current = useRef<AbortController>();
  useEffect(() => {
    if (studio) {
      studio.style = style;
      studio.stroke = edges ? { width: weight, opacity: opacity / 100 } : undefined;
      studio.dirty = true;
    }
  }, [studio, style, edges, weight, opacity]);
  useEffect(() => () => current.current?.abort(), []);
  async function save(pack: boolean) {
    if (current.current) return current.current.abort();
    if (!studio) return;
    const job = new AbortController();
    current.current = job;
    set(0);
    try {
      const capture = pack ? captureRenderControlPack : captureGuides;
      const blob = await capture(controlFrame(studio, width, settings), job.signal, set);
      job.signal.throwIfAborted();
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = pack ? "TOMO-Control.zip" : "TOMO-Passes.zip";
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 30000);
    } catch (e) {
      if (!job.signal.aborted) report(String(e));
    } finally {
      if (current.current === job) {
        current.current = undefined;
        set(null);
      }
    }
  }
  return (
    <>
      <select aria-label={zh ? "表现模式" : "Presentation"} value={style} onChange={e => {
        const next = +e.target.value;
        if (Number.isFinite(next)) change(next);
      }}>
        {(zh ? ["写实", "白卡纸", "椴木手工模型", "石膏模型"] : ["Realistic", "Clay", "Basswood", "Plaster"])
          .map((label, i) => <option key={i} value={i}>{label}</option>)}
      </select>
      <button type="button" aria-pressed={edges} onClick={() => toggle(!edges)}
        title={zh ? "叠加原生精确边线" : "Overlay native edges"}>{zh ? "边线" : "Edges"}</button>
      {edges && <>
        <label>{zh ? "线宽" : "Width"}
          <input type="range" min={0.5} max={4} step={0.5} value={weight}
            onChange={e => {
              const next = +e.target.value;
              if (Number.isFinite(next)) setWeight(Math.max(0.5, Math.min(4, next)));
            }} />{weight}px</label>
        <label>{zh ? "不透明度" : "Opacity"}
          <input type="range" min={0} max={100} value={opacity}
            onChange={e => {
              const next = +e.target.value;
              if (Number.isFinite(next)) setOpacity(Math.max(0, Math.min(100, next)));
            }} />{opacity}%</label>
      </>}
      <button
        type="button"
        disabled={!studio}
        title={zh ? "导出材质 ID、16 位深度、世界法线、视图法线、环境遮蔽、白底与透明底线稿 PNG" : "Export material ID, 16-bit depth, world and view normals, AO and linework PNGs on white and transparent backgrounds"}
        onClick={() => save(false)}
      >
        {progress === null ? (zh ? "通道 ZIP" : "Passes ZIP") : (zh ? "取消 " : "Cancel ") + progress + "%"}
      </button>
      <button type="button" disabled={!studio || progress !== null} onClick={() => save(true)}
        title={zh ? "同机位光追彩图、白模、全通道与相机数据。关闭景深以对齐边缘" :
          "Path-traced color, clay, passes and camera. Depth of field off for alignment"}>
        {zh ? "AI 控图包" : "AI control pack"}
      </button>
    </>
  );
}
