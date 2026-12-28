import * as T from "three";
import { useEffect, useRef } from "react";
import type { CameraPreset } from "../types/blueprint";
import { effectiveCPlaneForPane, type CPlaneState } from "../viewport/cplane";
import { visible, type Context } from "./workspace";
import { RhinoGumball } from "../viewport/rhinoGumball";
import { CellBatches } from "./batches";
import { placement } from "./mounting";
import type { KernelReadDisplay, KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
import { display, pose } from "./model";
import type { Instance } from "./archive";
type Host = {
  display: KernelReadDisplay | null;
  binding?: KernelViewportV2Binding;
  fit: () => void;
  scene: T.Scene | null;
  canvas?: HTMLCanvasElement;
  plane: CPlaneState;
  pane: (x: number, y: number) => CameraPreset | null;
  ndc: (x: number, y: number, p: CameraPreset) => T.Vector2 | null;
  camera: (p: CameraPreset) => T.PerspectiveCamera | T.OrthographicCamera | undefined;
  invalidate: () => void;
};
export const dragType = "application/x-tomo-asset";
export function useAssetViewport(ctx: Context | undefined, host: () => Host) {
  const latest = useRef(host);
  latest.current = host;
  useEffect(() => {
    const { scene, canvas, invalidate } = latest.current();
    if (!ctx || !scene || !canvas) return;
    const { w } = ctx;
    w.unit = ctx.unit;
    const group = new T.Group(),
      ray = new T.Raycaster();
    scene.add(group);
    const objects = new Map<T.Object3D, Instance[]>();
    let gizmo: RhinoGumball | undefined,
      pane: CameraPreset | null = null,
      copy = false;
    function handle(obj: T.Group, i: Instance) {
      const initial = obj.scale.clone();
      const start = obj.quaternion.clone();
      let original: T.Group | undefined;
      const finishPreview = () => {
        original?.removeFromParent();
        original = undefined;
        highlight?.box.setFromObject(obj);
        invalidate();
        return true;
      };
      gizmo = new RhinoGumball({
        scene: scene!,
        domElement: canvas!,
        pivot: obj,
        toNdc: (x, y) => (pane ? latest.current().ndc(x, y, pane) : null),
        getCamera: () => (pane ? (latest.current().camera(pane) ?? null) : null),
        onDragStart: (_, duplicate) => {
          copy = duplicate;
          if (copy) original = obj.clone();
        },
        isCopy: () => copy,
        onPreview: () => {
          if (original && !original.parent) group.add(original);

          highlight?.box.setFromObject(obj);
          invalidate();
        },
        onCancel: finishPreview,
        onClick: finishPreview,
        onCommit: ({ copy }) => {
          const q = obj.quaternion
            .clone()
            .multiply(start.invert())
            .multiply(new T.Quaternion(...i.plane));
          const stretch = obj.scale
            .clone()
            .divide(initial)
            .multiply(new T.Vector3(...(i.stretch ?? [1, 1, 1])));
          w.transform(
            {
              point: obj.position.toArray(),
              plane: q.toArray(),
              stretch: stretch.equals(new T.Vector3(1, 1, 1)) ? undefined : stretch.toArray(),
            },
            copy,
          );
        },
      });
      gizmo.setCanExtrude(false);
      gizmo.setEnabled(true);
      scene!.userData.assetGumball = gizmo;
    }
    let highlight: T.Box3Helper | undefined, ghost: T.Group | undefined;
    const cells = new CellBatches();
    const overrides = new Set<T.Material>();
    function add(object: T.Object3D, i: Instance) {
      group.add(object);
      if (i.finish || i.color || i.zones)
        object.traverse((child) => {
          if (
            child instanceof T.Mesh &&
            child.material instanceof T.Material &&
            child.material.userData.tomoAssetOverride
          )
            overrides.add(child.material);
        });
    }
    function clear() {
      for (const override of overrides) override.dispose();
      overrides.clear();
      gizmo?.dispose();
      gizmo = undefined;
      delete scene!.userData.assetGumball;

      highlight?.geometry.dispose();
      (highlight?.material as T.Material)?.dispose();
      highlight = ghost = undefined;
      group.clear();
      objects.clear();
    }
    function redraw() {
      clear();
      const unselected: Instance[] = [];
      for (const i of visible(ctx!)) {
        const model = w.models.get(i.id);
        if (!model) {
          void w.load(i.id);
          continue;
        }
        if (w.selected === i.key && !w.moving) {
          const obj = display(model, i, ctx!.unit);
          objects.set(obj, [i]);
          add(obj, i);
          highlight = new T.Box3Helper(new T.Box3().setFromObject(obj), 0x009aff);
          group.add(highlight);
          if (ctx!.gumball) handle(obj, i);
        } else if (!w.moving || w.copying || w.selected !== i.key) {
          unselected.push(i);
        }
      }
      for (const { object, owners } of cells.update(unselected, w.models, ctx!.unit)) {
        objects.set(object, owners);
        group.add(object);
      }
      invalidate();
    }
    scene.userData.assetBounds = (selected: boolean) => {
      const box = new T.Box3();
      for (const [obj, i] of objects)
        if (!selected || i.some((item) => item.key === w.selected)) box.expandByObject(obj);
      return box.isEmpty() ? null : box;
    };
    w.fit = () => {
      latest.current().fit();
      invalidate();
    };
    let previous = w.instances,
      selected = w.selected,
      copyMode = w.copying,
      moveMode = w.moving,
      armed = w.armed,
      count = w.models.size;
    const off = w.subscribe(() => {
      if (
        previous === w.instances &&
        selected === w.selected &&
        copyMode === w.copying &&
        moveMode === w.moving &&
        armed === w.armed &&
        count === w.models.size
      )
        return;
      previous = w.instances;
      selected = w.selected;
      copyMode = w.copying;
      moveMode = w.moving;
      armed = w.armed;
      count = w.models.size;
      redraw();
    });
    redraw();
    function aim(e: MouseEvent) {
      const h = latest.current(),
        p = h.pane(e.clientX, e.clientY);
      if (!p) return;
      const camera = h.camera(p),
        ndc = h.ndc(e.clientX, e.clientY, p);
      if (!camera || !ndc) return;
      ray.setFromCamera(ndc, camera);
      return { h, camera, plane: effectiveCPlaneForPane(h.plane, p) };
    }
    function target(e: MouseEvent, id: string) {
      const view = aim(e);
      if (!view) return;
      const { h, camera, plane } = view;
      const hit = placement(w.mounting, ray.ray, plane, () =>
        h.binding && h.display?.pickV2(h.binding, ray, camera, [], true, 0),
      );
      if (!hit) return;
      if (w.moving && w.current) {
        return { ...w.current, point: hit.point, plane: w.mounting === "workplane" ? w.current.plane : hit.plane };
      }
      return {
        id,
        family: id,
        key: "",
        layer: ctx!.layer,
        ...hit,
        angle: 0,
        scale: 1,
        mount: w.mount,
      } as Instance;
    }
    function place(e: MouseEvent, id: string) {
      const i = target(e, id);
      if (!i) {
        w.fail(w.mounting === "workplane" ? "请切换到可以看到工作平面的视图" : "请点击可见的建筑表面");
        return;
      }
      if (w.moving) w.transform({ point: i.point, plane: i.plane }, w.copying);
      else {
        ctx!.release?.();
        i.key = crypto.randomUUID();
        w.selected = i.key;
        w.commit([...w.instances, i]);
      }
    }
    function stop(e: Event) {
      e.stopImmediatePropagation();
      e.preventDefault();
    }
    let consumed = false;
    function down(e: PointerEvent) {
      consumed = false;
      if (e.target !== canvas || e.button !== 0) return;
      if (w.armed || w.moving) {
        stop(e);
        consumed = true;
        place(e, w.armed);
        return;
      }
      pane = latest.current().pane(e.clientX, e.clientY);
      if (gizmo?.captureHandle(e)) {
        consumed = true;
        return;
      }
      if (!objects.size || !aim(e)) return;
      const hit = ray.intersectObjects([...objects.keys()], true)[0];
      if (!hit) {
        if (w.selected) w.select("");
        return;
      }
      let obj = hit.object;
      while (obj.parent && obj.parent !== group) obj = obj.parent;
      const i = objects.get(obj)?.[hit.instanceId ?? 0];
      if (i) {
        stop(e);
        consumed = true;
        ctx!.release?.();
        w.select(i.key);
      }
    }
    function move(e: PointerEvent) {
      if (e.target === canvas && !gizmo?.dragging) pane = latest.current().pane(e.clientX, e.clientY);
      if (e.target !== canvas || !(w.armed || w.moving)) return;
      const i = target(e, w.armed);
      if (!i) {
        if (ghost) ghost.visible = false;
        invalidate();
        return;
      }
      const model = w.models.get(i.id);
      if (!model) return;
      if (!ghost) {
        ghost = display(model, i, ctx!.unit);
        add(ghost, i);
      }
      ghost.visible = true;
      pose(ghost, i, ctx!.unit);
      invalidate();
    }
    function click(e: MouseEvent) {
      if (consumed && e.target === canvas) {
        stop(e);
        consumed = false;
      }
    }
    function drag(e: DragEvent) {
      if (!e.dataTransfer?.types.includes(dragType) || e.target !== canvas) return;
      stop(e);
      e.dataTransfer.dropEffect = "copy";
      if (e.type === "drop") {
        const id = e.dataTransfer.getData(dragType);
        if (w.items.has(id)) {
          w.focus = id;
          w.copying = w.moving = false;
          place(e, id);
        }
      }
    }
    function keyboard(e: KeyboardEvent) {
      if (e.target instanceof HTMLElement && e.target.closest("input,textarea,select,[contenteditable=true]"))
        return;
      if (e.key === "Escape" && gizmo?.dragging) {
        gizmo.cancelDrag();
        redraw();
        stop(e);
        return;
      }
      if (e.key === "Escape" && (w.selected || w.armed || w.manager)) {
        w.manager = false;
        w.cancel();
        stop(e);
      } else if (
        w.current &&
        !w.manager &&
        !e.ctrlKey &&
        !e.metaKey &&
        w.command(({ m: "move", q: "rotate", Delete: "delete" } as Record<string, string>)[e.key] ?? "")
      )
        stop(e);
    }
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointermove", move, true);
    window.addEventListener("click", click, true);
    window.addEventListener("dragover", drag, true);
    window.addEventListener("drop", drag, true);
    window.addEventListener("keydown", keyboard, true);
    return () => {
      off();
      delete scene.userData.assetBounds;
      w.fit = undefined;
      clear();
      cells.dispose();
      scene.remove(group);
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointermove", move, true);
      window.removeEventListener("click", click, true);
      window.removeEventListener("dragover", drag, true);
      window.removeEventListener("drop", drag, true);
      window.removeEventListener("keydown", keyboard, true);
    };
  }, [ctx]);
}

export function useRenderCamera(
  camera: React.MutableRefObject<import("../render/studio").CameraSource | null> | undefined,
  panes: React.MutableRefObject<Map<CameraPreset, import("../viewport/cameraController").PaneState>>,
  active: React.MutableRefObject<CameraPreset>,
) {
  useEffect(() => {
    if (!camera) return;
    camera.current = (preset) => panes.current.get(preset ?? active.current);
    return () => {
      camera.current = null;
    };
  }, [camera, panes, active]);
}
