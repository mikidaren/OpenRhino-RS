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
  const [clay, change] = useState(false);
  const [progress, set] = useState<number | null>(null);
  const current = useRef<AbortController>();
  useEffect(() => {
    if (studio) {
      studio.clay = clay;
      studio.dirty = true;
    }
  }, [studio, clay]);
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
      current.current = undefined;
      set(null);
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
        onClick={() => save(false)}
      >
        {progress === null ? (zh ? "通道 ZIP" : "Passes ZIP") : (zh ? "取消 " : "Cancel ") + progress + "%"}
      </button>
      <button disabled={!studio || progress !== null} onClick={() => save(true)}
        title={zh ? "同机位光追彩图、白模、全通道与相机数据。关闭景深以对齐边缘" :
          "Path-traced color, clay, passes and camera. Depth of field off for alignment"}>
        {zh ? "AI 控图包" : "AI control pack"}
      </button>
    </>
  );
}
