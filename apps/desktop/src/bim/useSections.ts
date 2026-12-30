import { useMemo, useState, useEffect } from "react";
import type { KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
import type { ExactPickGroupV2 } from "../app/exactInteractionSelectionV2";
import type { ClippingPlaneConfig } from "../viewport/controlPoints";
import type { CameraPreset } from "../types/blueprint";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import { buildIndex, type Item, type Semantic, type Category } from "./index";
import type { TriMeshData } from "../types/blueprint";
import { panels, caps, mountCaps } from "./sectionCap";
import { drawing } from "./sectionExport";
import { download } from "./compare";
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
  hidden: ReadonlySet<string>,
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
  const [filled, toggle] = useState(true),
    [light, style] = useState(false);
  const { enabled, axis, position, flip } = ports.plane;
  const plane = useMemo(
    () => ({ enabled, axis, position, flip }),
    [enabled, axis, position, flip],
  );
  const index = useMemo(
    () => (view && enabled ? buildIndex(view, labels) : undefined),
    [view, enabled, labels],
  );
  const parts = useMemo(
    () => (index && filled ? panels(index.items.values(), plane, hidden) : []),
    [index, plane, hidden, filled],
  );
  const solids = useMemo(
    () => caps(parts, plane, light),
    [parts, plane, light],
  );
  const withCaps = useMemo(() => {
    const cache = new WeakMap<TriMeshData[], TriMeshData[]>();
    return (m: TriMeshData[]) => {
      if (!solids.length) return m;
      if (!cache.has(m)) cache.set(m, m.concat(solids));
      return cache.get(m)!;
    };
  }, [solids]);
  function save(format: "svg" | "dxf") {
    if (!index) return false;
    const level =
      axis === "z" && Number.isFinite(position)
        ? index.levels
            .filter((l) => l.elevation != null && Number.isFinite(l.elevation) && l.elevation <= position)
            .pop()
        : undefined;
    const title =
      (level ? level.name + " · " + level.elevation + " m / " : "") +
      axis.toUpperCase() +
      " = " +
      position +
      " m · 1:1 mm";
    const data = drawing(
      panels(index.items.values(), plane, hidden, true),
      title,
      format,
      light,
    );
    if (data) download("Section-" + axis + "." + format, data);
    return !!data;
  }
  const render = useMemo(
    () =>
      view && plane.enabled
        ? renderSlice(view, plane.position, plane.axis, plane.flip)
        : view,
    [view, plane],
  );
  const mount = useMemo(() => {
    if ((!colors && !solids.length) || !view) return;
    const map = new Map<string, string>();
    if (colors)
      for (const i of buildIndex(view, labels).items.values())
        map.set(
          i.id,
          Object.prototype.hasOwnProperty.call(palette, i.category) ? palette[i.category] : palette.Other,
        );
    const base = mountOverlay(map, [], 1);
    return (root: Parameters<typeof base>[0]) => {
      const overlay = base(root);
      let release: () => void;
      try {
        release = mountCaps(root, solids);
      } catch (err) {
        overlay.dispose();
        throw err;
      }
      return {
        ...overlay,
        dispose() {
          release();
          overlay.dispose();
        },
      };
    };
  }, [colors, view, labels, solids]);
  function cut(height?: number) {
    if (!owner) return;
    if (height != null && !Number.isFinite(height)) return;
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
      const pick = !i.locked && !i.hidden && !hidden.has(i.objectId) && i.cache ? b.resolveBody(i.cache) : undefined;
      return pick ? [pick] : [];
    });
    if (bodies.length) ports.marquee({ bodies, curves: [] }, "replace");
  }
  return {
    enabled,
    filled,
    toggle,
    light,
    style,
    save,
    withCaps,
    render,
    mount,
    colors,
    paint,
    height: active?.height,
    cut,
    select,
  };
}
