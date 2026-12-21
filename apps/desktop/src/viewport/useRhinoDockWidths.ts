import { useRef, useState, type CSSProperties } from "react";
import { DEFAULT_RHINO_UI_SCALE } from "./graphicsQuality";
import { loadDockWidths, saveDockWidths, type DockController, type DockSide } from "./rhinoDockWidths";

export function useRhinoDockWidths(scale: number, enabled: boolean) {
  const [saved, setSaved] = useState(loadDockWidths);
  const committed = useRef(saved);
  const [draft, setDraft] = useState<Partial<typeof saved>>({});
  const controller = (side: DockSide): DockController => ({
    width: draft[side] ?? saved[side],
    scale,
    preview(value) {
      setDraft(current => current[side] === value ? current : { ...current, [side]: value });
    },
    commit(value) {
      if (!enabled || committed.current[side] === value) return;
      const next = { ...committed.current, [side]: value };
      committed.current = next;
      setSaved(next);
      saveDockWidths(next);
    },
  });
  const left = controller("left");
  const right = controller("right");
  const columns = ((left.width - 76) / 36 + 2) as 2 | 3 | 4;
  const style = enabled ? {
    "--rhino9-left-width": `${left.width / DEFAULT_RHINO_UI_SCALE}px`,
    "--rhino9-left-columns": columns,
    "--rhino9-right-width": `${right.width / DEFAULT_RHINO_UI_SCALE}px`,
  } as CSSProperties : undefined;
  return { left, right, columns, style };
}
