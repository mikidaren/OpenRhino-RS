import { useMemo, useState, useEffect } from "react";
import type { KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
import type { ExactPickGroupV2 } from "../app/exactInteractionSelectionV2";
import type { ClippingPlaneConfig } from "../viewport/controlPoints";
import type { CameraPreset } from "../types/blueprint";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import { buildIndex, type Item, type Semantic, type Category } from "./index";
import { renderSlice } from "./sections";
import { mountOverlay } from "./overlay";

export const palette: Record<Category, string> = {
  Column: "#bb795a",
  Beam: "#cfab68",
  Slab: "#9ba8b3",
  Wall: "#d5cfc1",
  Door: "#977260",
  Window: "#66b2c6",
  Stair: "#7a9c80",
  Railing: "#8b85b0",
  Opening: "#53626b",
  Other: "#878c91",
};
export type Ports = {
  plane: ClippingPlaneConfig;
  setPlane: (p: ClippingPlaneConfig) => void;
  camera: CameraPreset;
  setCamera: (c: CameraPreset) => void;
  binding?: KernelViewportV2Binding;
  marquee: (hits: ExactPickGroupV2, mode: "replace") => void;
};
export function useSections(
  owner: object | undefined,
  view: KernelReadProjectionV2 | undefined,
  labels: Map<string, Semantic> | undefined,
  ports: Ports,
  localHidden: ReadonlySet<string> = new Set(),
) {
  const [colors, paint] = useState(false);
  const [section, setSection] = useState<{
    owner: object;
    height: number;
    before: ClippingPlaneConfig;
    camera: CameraPreset;
  }>();
  const active =
    section &&
    section.owner === owner &&
    ports.plane.enabled &&
    ports.plane.axis === "z" &&
    !ports.plane.flip &&
    ports.plane.position === section.height
      ? section
      : undefined;
  useEffect(() => {
    paint(false);
    setSection(undefined);
  }, [owner]);
  const render = useMemo(
    () => (view && active ? renderSlice(view, active.height) : view),
    [view, active],
  );
  const mount = useMemo(() => {
    if (!colors || !view) return;
    const map = new Map<string, string>();
    for (const i of buildIndex(view, labels).items.values())
      map.set(i.id, palette[i.category]);
    return mountOverlay(map, [], 1);
  }, [colors, view, labels]);
  function cut(height?: number) {
    if (!owner) return;
    if (height == null || active?.height === height) {
      if (active) {
        ports.setPlane(active.before);
        if (ports.camera === "top") ports.setCamera(active.camera);
      }
      setSection(undefined);
      return;
    }
    setSection({
      owner,
      height,
      before: active?.before ?? ports.plane,
      camera: active?.camera ?? ports.camera,
    });
    ports.setPlane({ enabled: true, axis: "z", position: height, flip: false });
    ports.setCamera("top");
  }
  function select(items: Item[]) {
    const b = ports.binding;
    if (!b || b.orderedPicking || b.view !== view) return;
    const bodies = items.flatMap((i) => {
      const pick = !i.locked && !i.hidden && !localHidden.has(i.objectId) && i.cache ? b.resolveBody(i.cache) : undefined;
      return pick ? [pick] : [];
    });
    if (bodies.length) ports.marquee({ bodies, curves: [] }, "replace");
  }
  return { render, mount, colors, paint, height: active?.height, cut, select };
}
