import { useEffect, useRef, useState } from "react";
import type { TrayObjectBrush } from "../app/sketchUpMaterial";
import { fromEdge } from "../materials/placement";
import { placeFinish, textureById } from "../materials/textures";
import { textureLibrary } from "../materials/textureLibrary";
import type { Hit, SurfaceHit } from "./scene";

type Start = { surface: SurfaceHit; x: number; y: number };
type Step = { start?: Start; warning?: boolean };

export function useSurfaceRuler(
  target: Hit | undefined,
  finish: TrayObjectBrush | undefined,
  paint: (brush: TrayObjectBrush) => void,
  zh: boolean,
) {
  const [step, set] = useState<Step>();
  const line = useRef<SVGLineElement>(null);
  const tile = textureById(finish?.textureId);
  const active = !!(step && tile && target);
  const cancel = () => set(undefined);
  useEffect(cancel, [target]);
  useEffect(() => {
    if (!active) return;
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        cancel();
      }
    };
    window.addEventListener("keydown", escape, true);
    return () => window.removeEventListener("keydown", escape, true);
  }, [active]);

  function pick(hit: SurfaceHit | undefined, x: number, y: number) {
    if (!target || !step || !finish || !tile) return;
    if (!hit || hit.bodyId !== target.bodyId || hit.face !== target.face) {
      set({ ...step, warning: true });
      return;
    }
    if (!step.start) {
      set({ start: { surface: hit, x, y } });
      return;
    }
    const first = step.start.surface;
    if (first.axis !== hit.axis || (first.point[0] === hit.point[0] && first.point[1] === hit.point[1])) {
      set({ ...step, warning: true });
      return;
    }
    const previous = tile.placement;
    const image = textureLibrary.snapshot().get(tile.id);
    const aspect =
      previous && Number.isFinite(previous.width) && Number.isFinite(previous.height) && previous.width > 0 && previous.height > 0
        ? previous.width / previous.height
        : image && image.height > 0 && image.width > 0
          ? image.width / image.height
          : 1;
    const placement = fromEdge(first.point, hit.point, aspect);
    placement.flipU = previous?.flipU;
    placement.flipV = previous?.flipV;
    cancel();
    paint({ ...finish, textureId: placeFinish(tile.id, placement) });
  }

  const tr = (cn: string, en: string) => (zh ? cn : en);
  const start = step?.start;
  return {
    active,
    pick,
    cancel,
    move(x: number, y: number) {
      line.current?.setAttribute("x2", String(x));
      line.current?.setAttribute("y2", String(y));
    },
    button: tile && (
      <button type="button" onClick={() => set({})}>
        {tr("在面上定两点铺贴", "Set tile by two points")}
      </button>
    ),
    overlay: active && (
      <>
        {start && (
          <svg className="tr-tile-guide" aria-hidden="true">
            <line ref={line} x1={start.x} y1={start.y} x2={start.x} y2={start.y} />
            <circle cx={start.x} cy={start.y} r="4" />
          </svg>
        )}
        <div className="tr-tile-hint">
          <span role="status">
            {step?.warning
              ? tr("请在同一面上选不同的点", "Pick a distinct point on the same face")
              : start
                ? tr("第二点定方向和一幅宽度", "Pick direction and tile width")
                : tr("点选该面的铺贴基点", "Pick the tile origin on this face")}
          </span>
          <button type="button" onClick={cancel}>
            {tr("取消", "Cancel")} · Esc
          </button>
        </div>
      </>
    ),
  };
}
