import { beginBox } from "./box";
import { marqueeAssets } from "./marquee";
import { relocate } from "./group";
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
  allowsSelection?:()=>boolean;
};
export const dragType = "application/x-tomo-asset";
export function useAssetViewport(ctx: Context | undefined, host: () => Host) {
  const selection=useRef<{pick:(camera:T.Camera,start:T.Vector2,end:T.Vector2)=>string[];select:(ids:string[],mode:NonNullable<ReturnType<typeof import("../viewport/selectionGesture").selectionMode>>)=>void}>();
  const latest = useRef(host);
  latest.current = host;
  useEffect(() => {
    const { scene, canvas, invalidate } = latest.current();
    if (!ctx || !scene || !canvas) return;
    const { w } = ctx;
    w.unit = ctx.unit;
    w.activeLayer = ctx.layer;
    if (w.selection.size && (ctx.hidden.size||ctx.locked?.size)) {
      const visibleKeys = new Set(visible(ctx).filter(i=>!ctx.locked?.has(i.layer)).map((i) => i.key));
      const kept = [...w.selection].filter((key) => visibleKeys.has(key));
      if (kept.length !== w.selection.size) w.selectMany(kept, false);
    }
    let box: ReturnType<typeof beginBox> | undefined;
    const group = new T.Group(),
      ray = new T.Raycaster();
    scene.add(group);
    const objects = new Map<T.Object3D, Instance[]>();
    const eligible=(i:Instance)=>!ctx.hidden.has(i.layer)&&!ctx.locked?.has(i.layer);
    selection.current={pick:(camera,start,end)=>{
      if(latest.current().allowsSelection?.()===false)return [];
      const keys=new Set(marqueeAssets(objects,camera,start,end));
      return visible(ctx).filter(i=>eligible(i)&&keys.has(i.key)).map(i=>i.key);
    },select:(ids,mode)=>w.applyMarqueeSelection(ids,mode)};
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
    let highlight: T.Box3Helper | undefined;
    const ghosts = new Map<Instance, T.Group>();
    const outlines: T.Box3Helper[] = [];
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

      for (const helper of outlines) {
        helper.geometry.dispose();
        (helper.material as T.Material).dispose();
      }
      outlines.length = 0;
      highlight = undefined;
      ghosts.clear();
      group.clear();
      objects.clear();
    }
    let navigating = false, hasProxy = false, settle = 0;
    function navigation(event: WheelEvent | PointerEvent) {
      if (!hasProxy || gizmo?.dragging || box || w.moving || w.armed ||
          (event.type === "pointermove" && !event.buttons)) return;
      if (!navigating) {
        navigating = true;
        redraw();
      }
      clearTimeout(settle);
      settle = window.setTimeout(() => {
        navigating = false;
        redraw();
      }, 180);
    }
    function redraw() {
      hasProxy = false;
      clear();
      const unselected: Instance[] = [];
      for (const i of visible(ctx!)) {
        const model = w.models.get(i.id);
        if (!model) {
          void w.load(i.id);
          continue;
        }
        hasProxy ||= model.proxy !== model.root;
        if (w.selection.has(i.key) && !w.moving) {
          const obj = display(model, i, ctx!.unit, !navigating);
          objects.set(obj, [i]);
          add(obj, i);
          highlight = new T.Box3Helper(new T.Box3().setFromObject(obj), 0x009aff);
          outlines.push(highlight);
          group.add(highlight);
          if (ctx!.gumball && w.selection.size === 1) handle(obj, i);
        } else if (!w.moving || w.copying || !w.selection.has(i.key)) {
          unselected.push(i);
        }
      }
      for (const { object, owners } of cells.update(unselected, w.models, ctx!.unit, !navigating && !w.moving)) {
        objects.set(object, owners);
        group.add(object);
      }
      invalidate();
    }
    scene.userData.assetBounds = (selected: boolean) => {
      const box = new T.Box3();
      for (const [obj, i] of objects)
        if (!selected || i.some((item) => w.selection.has(item.key))) box.expandByObject(obj);
      return box.isEmpty() ? null : box;
    };
    w.fit = () => {
      latest.current().fit();
      invalidate();
    };
    let previous = w.instances,
      selected = w.selection,
      copyMode = w.copying,
      moveMode = w.moving,
      armed = w.armed,
      count = w.models.size;
    const off = w.subscribe(() => {
      if (
        previous === w.instances &&
        selected === w.selection &&
        copyMode === w.copying &&
        moveMode === w.moving &&
        armed === w.armed &&
        count === w.models.size
      )
        return;
      previous = w.instances;
      selected = w.selection;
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
      const hit = placement(
        w.mounting,
        ray.ray,
        plane,
        () => h.binding && h.display?.pickV2(h.binding, ray, camera, [], true, 0),
      );
      if (!hit) return;
      if (w.moving && w.current) {
        return {
          ...w.current,
          point: hit.point,
          plane: w.mounting === "workplane" ? w.current.plane : hit.plane,
        };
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
      if (w.boxing && pane) {
        stop(e);
        consumed = true;
        box = beginBox(e, pane, canvas!);
        return;
      }
      if (gizmo?.captureHandle(e)) {
        consumed = true;
        return;
      }
      if (!objects.size || !aim(e)) return;
      const hit = ray.intersectObjects([...objects.keys()], true)[0];
      if (!hit) {
        if (w.selected && !e.shiftKey && !e.ctrlKey && !e.altKey) w.select("");
        return;
      }
      let obj = hit.object;
      while (obj.parent && obj.parent !== group) obj = obj.parent;
      const i = objects.get(obj)?.[hit.instanceId ?? 0];
      if (i && eligible(i) && latest.current().allowsSelection?.()!==false) {
        stop(e);
        consumed = true;
        ctx!.release?.();
        w.select(i.key, e.shiftKey);
      }
    }
    function endBox(e: PointerEvent) {
      if (!box || box.pointer !== e.pointerId) return;
      stop(e);
      const drag = box;
      box = undefined;
      drag.clear();
      const h = latest.current();
      const camera = h.camera(drag.pane);
      const start = h.ndc(drag.x, drag.y, drag.pane);
      const end = h.ndc(e.clientX, e.clientY, drag.pane);
      if (e.type === "pointercancel" || !camera || !start || !end) return w.cancel();
      const keys = selection.current?.pick(camera,start,end)??[];
      if (keys.length) ctx!.release?.();
      w.selectMany(keys, drag.extend);
    }
    function move(e: PointerEvent) {
      if (box) {
        stop(e);
        box.move(e);
        return;
      }
      if (e.target === canvas && !gizmo?.dragging) pane = latest.current().pane(e.clientX, e.clientY);
      if (e.target !== canvas || !(w.armed || w.moving)) return;
      const i = target(e, w.armed);
      if (!i) {
        for (const ghost of ghosts.values()) ghost.visible = false;
        invalidate();
        return;
      }
      if (!ghosts.size) {
        for (const item of w.moving ? visible(ctx!).filter((j) => w.selection.has(j.key)) : [i]) {
          const model = w.models.get(item.id);
          if (!model) continue;
          const ghost = display(model, item, ctx!.unit);
          add(ghost, item);
          ghosts.set(item, ghost);
        }
      }
      const project = w.current && w.moving && ghosts.size > 1 ? relocate(w.current, i) : () => i;
      for (const [item, ghost] of ghosts) {
        ghost.visible = true;
        pose(ghost, project(item), ctx!.unit);
      }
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
      if (e.key === "Escape" && (w.selected || w.armed || w.manager || w.boxing)) {
        box?.clear();
        box = undefined;
        w.manager = false;
        w.cancel();
        stop(e);
      } else if (
        w.current &&
        !w.manager &&
        !e.ctrlKey &&
        !e.metaKey &&
        w.command(
          ({ m: "move", q: "rotate", delete: "delete", backspace: "delete" } as Record<string, string>)[
            e.key.toLowerCase()
          ] ?? "",
        )
      )
        stop(e);
    }
    canvas.addEventListener("wheel", navigation, true);
    canvas.addEventListener("pointermove", navigation, true);
    window.addEventListener("pointerup", endBox, true);
    window.addEventListener("pointercancel", endBox, true);
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointermove", move, true);
    window.addEventListener("click", click, true);
    window.addEventListener("dragover", drag, true);
    window.addEventListener("drop", drag, true);
    window.addEventListener("keydown", keyboard, true);
    return () => {
      selection.current=undefined;
      off();
      clearTimeout(settle);
      canvas.removeEventListener("wheel", navigation, true);
      canvas.removeEventListener("pointermove", navigation, true);
      box?.clear();
      window.removeEventListener("pointerup", endBox, true);
      window.removeEventListener("pointercancel", endBox, true);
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
  return selection;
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
