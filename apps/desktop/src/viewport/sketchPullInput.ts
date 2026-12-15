import { Plane, Ray, Vector3 } from "three";
import type { armSketchPushPull } from "../app/rhino/sketchPushPull";
import { isCommandImeKey } from "../rhino/commandPhysicalKeys";
import type { SubObjectSelection, TriMeshData } from "../types/blueprint";
import { createSketchPullPaintLease, sketchPullNumericKey } from "./sketchPullNumeric";
import type { PointerOwner } from "./pointerOwner";

type Tool = NonNullable<ReturnType<typeof armSketchPushPull>>;
type Sample = ReturnType<Tool["preview"]>;
type Point = {clientX:number; clientY:number};
export type SketchPullHost = {
  begin(viewReady: boolean): Tool | undefined;
  select(face: SubObjectSelection, source: TriMeshData): boolean;
  clear(face: SubObjectSelection): void;
};
type View = {
  owner: PointerOwner;
  host(): SketchPullHost | undefined;
  key(starting?: boolean): string;
  ray(p: Point): Ray | undefined;
  pick(p: Point): {face: SubObjectSelection; source: TriMeshData} | undefined;
  paint(source: TriMeshData, mesh: TriMeshData, rendered: () => void): void;
  clear(): void;
  parseDistance?(text:string): number|null;
  hint(en: string, zh: string, distance?: number): void;
};

// Closest point of the cursor ray on the signed normal through the actual
// hit (not the face centroid). An end-on axis has no reliable screen span.
export function pullProjection(face: SubObjectSelection, ray: Ray) {
  const n = new Vector3(...face.normal).normalize();
  const anchor = ray.intersectPlane(new Plane().setFromNormalAndCoplanarPoint(n, new Vector3(...face.centroid)), new Vector3());
  if (!anchor || n.lengthSq() < .99 || 1 - n.dot(ray.direction) ** 2 < .01) return;
  return (next: Ray) => {
    const dot = n.dot(next.direction), denom = 1 - dot * dot;
    if (denom < .01) return null;
    const v = next.origin.clone().sub(anchor);
    const d = (v.dot(n) - dot * v.dot(next.direction)) / denom;
    return Number.isFinite(d) && d * dot - v.dot(next.direction) > 0 ? d : null;
  };
}

const delta = (a: Point, b: Point) => Math.hypot(a.clientX-b.clientX, a.clientY-b.clientY);
const consume = (e: Event) => { e.preventDefault(); e.stopImmediatePropagation(); };

/** The focused P gesture validates the same camera, pane and projection.
 * Orbit controls may normalize an idle pose by a few floating-point ulps. */
export function sameSketchPullView(captured: string, current: string): boolean {
  if (current === captured) return true;
  const a = captured.split(","), b = current.split(",");
  if (a.length !== 28 || b.length !== a.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] === b[i]) continue;
    // UUID (0), pane rectangle (1..4) and projection matrix (12..27)
    // must all match exactly. Only the world position/quaternion may drift.
    if (i < 5 || i > 11) return false;
    const oldPose = Number(a[i]), newPose = Number(b[i]);
    if (!Number.isFinite(oldPose) || !Number.isFinite(newPose)) return false;
    const magnitude = Math.max(1, Math.abs(oldPose), Math.abs(newPose));
    const tolerance = i < 8 ? Math.max(1e-8, 64 * Number.EPSILON * magnitude) : 1e-12;
    if (Math.abs(oldPose - newPose) > tolerance) return false;
  }
  return true;
}

// Installed only on the focused SketchUp model canvas. No document-level
// key mapping: P in the command bar still belongs to the command parser.
export function installSketchPull(canvas: HTMLCanvasElement, view: View) {
  let tool: Tool | undefined, press: PointerEvent | undefined, frame = 0;
  let target: { face: SubObjectSelection; source: TriMeshData; start: Point; distance: NonNullable<ReturnType<typeof pullProjection>>; key: string } | undefined;
  let pending: Point | undefined, sampled: Point | undefined, displayed: Sample;
  let swallowDoubleClick = false, consumedEnter = false, dragged = false;
  let numeric="", numericDirty=false;
  const paintLease=createSketchPullPaintLease();
  const distanceHint=()=>view.hint("Move along the normal or type a height · Esc cancels",
    "沿法线移动鼠标，或输入高度 · Esc 取消");

  function end() {
    if (!tool) return;
    tool.cancel();
    tool = undefined;
    cancelAnimationFrame(frame);
    paintLease.invalidate();
    numeric="";numericDirty=false;
    if (press) {
      view.owner.end("canvas", press.pointerId);
      if (canvas.hasPointerCapture(press.pointerId)) canvas.releasePointerCapture(press.pointerId);
    }
    press = pending = sampled = displayed = undefined;
    view.clear();
    view.hint("", "");
    if (target) view.host()?.clear(target.face);
    target = undefined;
  }
  function current() {
    if (!tool) return false;
    const key = view.key();
    if (!key || tool.phase === "closed" || (target && !sameSketchPullView(target.key, key))) {
      end();
      return false;
    }
    return true;
  }
  function confirm() {
    if (current() && displayed && !pending && !numericDirty && tool!.confirm(displayed)) end();
  }
  function paint(distance:number|null, typed:boolean) {
    if(!target || !tool) return;
    const valid=paintLease.begin();
    const sample=tool.preview(distance);
    view.clear();
    if(sample?.kind!=="shell") {
      if(typed) view.hint(`Height: ${numeric} · enter a valid nonzero length`,`高度：${numeric} · 请输入有效的非零长度`);
      else distanceHint();
      return;
    }
    view.paint(target.source,sample.mesh,()=>{
      if(valid()&&!pending&&!numericDirty&&current()) {
        displayed=sample;
        if(typed)view.hint(`Typed preview (${numeric}) · Enter to confirm · Esc cancels`,`数字预览（${numeric}）· Enter 确认 · Esc 取消`,sample.distance);
        else view.hint("Click or Enter to confirm · Esc cancels","单击或 Enter 确认 · Esc 取消",sample.distance);
      }
    });
  }
  function tick() {
    if (!current()) return;
    frame = requestAnimationFrame(tick);
    if(numericDirty) {
      numericDirty=false;
      if(numeric) paint(view.parseDistance?.(numeric)??null,true);
      else distanceHint();
      return;
    }
    if (!pending || !target || numeric) return;
    sampled = pending;
    pending = undefined;
    const ray = view.ray(sampled);
    const distance = ray && delta(sampled, target.start) >= 3 ? target.distance(ray) : null;
    paint(distance,false);
  }
  function start() {
    if (tool || view.owner.mode !== "idle" || document.activeElement !== canvas ||
        document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) return false;
    const host = view.host();
    if (!host) return false;
    tool = host.begin(!!view.key(true));
    if (tool) {
      view.hint("Pick a Pencil or rectangle face, box face or extrusion cap · Esc cancels", "选择铅笔闭合面、矩形面、盒体表面或直挤出封盖 · Esc 取消");
      frame = requestAnimationFrame(tick);
    }
    return true;
  }
  function key(e: KeyboardEvent) {
    if (document.activeElement !== canvas || e.defaultPrevented || isCommandImeKey(e)) return;
    if (e.key === "Enter" && e.repeat && consumedEnter) { consume(e); return; }
    consumedEnter = false;
    if(e.key==="Shift" && tool && target && view.parseDistance) return; // allow the physical + key
    const nextNumber=tool && target && view.parseDistance && !press ? sketchPullNumericKey(numeric,e.key):undefined;
    if (e.ctrlKey || e.metaKey || e.altKey || (e.shiftKey && nextNumber===undefined)) { end(); return; }
    if (!tool) {
      if (e.key.toLowerCase() === "p" && !e.repeat && start()) consume(e);
      return;
    }
    consume(e);
    if (e.repeat) return;
    if(nextNumber!==undefined) {
      numeric=nextNumber;
      numericDirty=true;pending=sampled=displayed=undefined;
      paintLease.invalidate();view.clear();tool.preview(null);
      if(numeric)view.hint(`Height: ${numeric} · updating preview`,`高度：${numeric} · 正在更新预览`);
      else distanceHint();
      return;
    }
    if (e.key === "Escape" || e.key === " ") end();
    if (e.key === "Enter") { consumedEnter = true; if (!press) confirm(); }
  }
  function down(e: PointerEvent) {
    swallowDoubleClick = false;
    if (!tool) return;
    if (e.button === 2) { consume(e); return; }
    if (e.button !== 0 || e.pointerType !== "mouse") { end(); return; }
    consume(e);
    if (!current() || !view.owner.begin("picking", e.pointerId)) return;
    dragged = false;
    press = e;
    canvas.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (press) {
      if (!dragged && press.pointerId === e.pointerId && delta(press,e) >= 4) {
        dragged = true;
        if (target) {
          // Dragging is not confirmation. Revoke the old receipt even
          // when the pointer returns to its starting pixel before release.
          pending = sampled = displayed = undefined;
          paintLease.invalidate();numericDirty=Boolean(numeric);
          tool?.preview(null);
          view.clear();
          view.hint("Move to preview again · Esc cancels", "移动鼠标重新预览 · Esc 取消");
        }
      }
      return;
    }
    if (!tool || !target || numeric || (sampled && !pending && delta(e,sampled) === 0)) return;
    consume(e);
    displayed = undefined;
    paintLease.invalidate();pending = e;
  }
  function up(e: PointerEvent) {
    if (!press || press.pointerId !== e.pointerId) return;
    consume(e);
    const start = press;
    press = undefined;
    if (!view.owner.end("canvas", e.pointerId) || !current() || e.button !== 0 || dragged || delta(start,e) >= 4) return;
    swallowDoubleClick = true;
    if (target) {
      if (sampled && delta(sampled, e) < 2) confirm();
      return;
    }
    const hit = view.pick(e), ray = view.ray(e);
    const distance = hit && ray && pullProjection(hit.face, ray);
    const host = view.host();
    if (hit && distance && host?.select(hit.face, hit.source)) {
      try {
        if (tool!.select(hit.source)) {
          target = { ...hit, start:e, distance, key:view.key() };
          distanceHint();
          return;
        }
      } catch { /* Incomplete or invalid region: stay in pick mode. */ }
      host.clear(hit.face);
    }
    view.hint("Pick an editable Pencil face, rectangle, box face or cap at an angle", "请斜视点选可编辑的铅笔闭合面、矩形面、盒体表面或直挤出封盖");
  }
  function dbl(e: MouseEvent) { if (swallowDoubleClick) consume(e); }
  function cancel(e: PointerEvent) { if (press?.pointerId === e.pointerId) end(); }
  canvas.addEventListener("keydown",key);
  canvas.addEventListener("pointerdown",down,true);
  canvas.addEventListener("pointermove",move,true);
  canvas.addEventListener("pointerup",up,true);
  canvas.addEventListener("pointercancel",cancel,true);
  canvas.addEventListener("lostpointercapture",cancel);
  canvas.addEventListener("dblclick",dbl,true);
  canvas.addEventListener("wheel",end,true);
  canvas.addEventListener("blur",end);
  window.addEventListener("blur",end);
  function dispose() {
    end();
    canvas.removeEventListener("keydown",key);
    canvas.removeEventListener("pointerdown",down,true);
    canvas.removeEventListener("pointermove",move,true);
    canvas.removeEventListener("pointerup",up,true);
    canvas.removeEventListener("pointercancel",cancel,true);
    canvas.removeEventListener("lostpointercapture",cancel);
    canvas.removeEventListener("dblclick",dbl,true);
    canvas.removeEventListener("wheel",end,true);
    canvas.removeEventListener("blur",end);
    window.removeEventListener("blur",end);
  }
  return {start, dispose};
}
