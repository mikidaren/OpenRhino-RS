import { useEffect, useState, useRef } from "react";
import type { Studio } from "./studio";

export function Presentation({
  studio,
  width,
  zh,
  report,
}: {
  studio?: Studio;
  width: number;
  zh: boolean;
  report: (message: string) => void;
}) {
  const [clay, change] = useState(false);
  const [progress, set] = useState<number | null>(null);
  const current = useRef<Worker>();
  useEffect(() => {
    if (studio) {
      studio.clay = clay;
      studio.dirty = true;
    }
  }, [studio, clay]);
  useEffect(() => () => current.current?.terminate(), []);
  function stop() {
    current.current?.terminate();
    current.current = undefined;
    set(null);
  }
  function guides() {
    if (current.current) return stop();
    if (!studio) return;
    try {
      studio.draw(performance.now());
      const { url, params, vertices, width: w, height } = studio.snapshot(width);
      const far = studio.current.position.distanceTo(studio.center) + studio.radius;
      const worker = new Worker(new URL("./guides.worker.ts", import.meta.url), { type: "module" });
      current.current = worker;
      set(0);
      worker.onmessage = ({ data }) => {
        if (data.percent !== undefined) return set(data.percent);
        stop();
        if (data.error) return report(data.error);
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([data.zip], { type: "application/zip" }));
        a.download = "TOMO-Passes.zip";
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 30000);
      };
      worker.onerror = (e) => {
        stop();
        report(e.message);
      };
      const mask = studio.guideMask();
      worker.postMessage({ segments: studio.scene.segments(), mask, url, params, vertices, width: w, height, far, labels: studio.scene.labels });
    } catch (e) {
      stop();
      report(String(e));
    }
  }
  return (
    <>
      <button aria-pressed={clay} onClick={() => change(!clay)}>
        {zh ? "白模" : "Clay"}
      </button>
      <button
        disabled={!studio}
        title={zh ? "导出材质 ID、16 位深度、世界法线、视图法线、环境遮蔽、白底与透明底线稿 PNG" : "Export material ID, 16-bit depth, world and view normals, AO and linework PNGs on white and transparent backgrounds"}
        onClick={guides}
      >
        {progress === null ? (zh ? "通道 ZIP" : "Passes ZIP") : (zh ? "取消 " : "Cancel ") + progress + "%"}
      </button>
    </>
  );
}
