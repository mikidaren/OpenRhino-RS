import type {ExactPushPullOptionsV2} from "../app/exactPushPullOptionsV2";
import type {CameraPreset} from "../types/blueprint";
import { Plane, Ray, Vector3 } from "three";
import type { armSketchPushPull } from "../app/rhino/sketchPushPull";
import { isCommandImeKey } from "../rhino/commandPhysicalKeys";
import type { SubObjectSelection, TriMeshData } from "../types/blueprint";
import { createSketchPullPaintLease, sketchPullNumericKey } from "./sketchPullNumeric";
import { sketchRectangleOffsetProjection } from "./sketchRectangleProjection";
import type { Vec3 } from "../types/blueprint";
import type { RectangleRim } from "./rectanglePencilRim";
import type { PointerOwner } from "./pointerOwner";
import type { KernelDisplayPickV2, KernelRenderCacheV2 } from "../app/kernelReadProjectionV2";

type Tool = NonNullable<ReturnType<typeof armSketchPushPull>>;
type Sample = ReturnType<Tool["preview"]>;
export type SketchPullPoint={clientX:number; clientY:number};
type Point=SketchPullPoint;
type RegionOperation = "offset" | "centerPull";
export type RectangleRegionReceipt = { mesh: TriMeshData; distance: number };
interface ArmedRectangleRegion {
  corners: readonly Vec3[];
  normal: [number,number,number];
  get closed(): boolean;
  preview(distance: number | null): RectangleRegionReceipt | undefined;
  markRendered(receipt: RectangleRegionReceipt): boolean;
  confirm(receipt: RectangleRegionReceipt): boolean;
  cancel(): void;
}
export interface SketchExactPullLease {
  readonly closed: boolean;
  preview(distance:number|null):Promise<RectangleRegionReceipt|undefined>;
  markRendered(receipt:RectangleRegionReceipt):boolean;
  confirm(receipt:RectangleRegionReceipt):Promise<boolean>;
  cancel():void;
}
export type SketchPullV2Receipt = Readonly<{cache:KernelRenderCacheV2;linked?:readonly KernelRenderCacheV2[];distance:number;mode?:"offset"|"pull"|"edge"}>;
export interface SketchPullV2Lease {
  readonly closed: boolean;
  readonly failure?:string;
  preview(distance:number|null):Promise<SketchPullV2Receipt|undefined>;
  markRendered(receipt:SketchPullV2Receipt):boolean;
  confirm(receipt:SketchPullV2Receipt):Promise<boolean>;
  cancel():void;
}
export type ExactFrontV2 = {kind:"claimed"} | {kind:"face";pick:KernelDisplayPickV2;point:Vector3;normal:Vector3};
type RectangleRegionPick = {kind:"ordinary"|"denied"} | {kind:"editable"; tool:ArmedRectangleRegion};

export type SketchPullHost = {
  begin(viewReady: boolean): Tool | undefined;
  select(face: SubObjectSelection, source: TriMeshData): boolean;
  allowOffset?(): boolean;
  registryScope?():"exclusive"|"mixed"|undefined;
  hitOwner?(source:TriMeshData):"ordinary"|"exact"|"denied";
  beginExact?(viewReady:boolean):boolean;
  beginV2?(viewReady:boolean):boolean;
  exactV2Target?(pick:KernelDisplayPickV2,viewCurrent:()=>boolean,options?:ExactPushPullOptionsV2):SketchPullV2Lease|undefined;
  exactTarget?(face:SubObjectSelection,source:TriMeshData,viewCurrent:()=>boolean):SketchExactPullLease|undefined;
  rectangleRegion?(source:TriMeshData,triangle:number,operation:RegionOperation):RectangleRegionPick;
  rectangleRim?(source:TriMeshData):RectangleRim|undefined;
  clear(face: SubObjectSelection): void;
};
type View = {
  owner: PointerOwner;
  host(): SketchPullHost | undefined;
  profile?(): "rhino"|"sketchup";
  paneAt?(point:Point):CameraPreset|undefined;
  key(starting?: boolean,point?:Point): string;
  ray(p: Point): Ray | undefined;
  pick(p: Point): {face: SubObjectSelection; source: TriMeshData} | undefined;
  frameV2?():object|undefined;
  pickV2?(p:Point):ExactFrontV2|undefined;
  selectedV2?():Extract<ExactFrontV2,{kind:"face"}>|undefined;
  hoverV2?(hit:Extract<ExactFrontV2,{kind:"face"}>|undefined):void;
  paintV2?(receipt:SketchPullV2Receipt,rendered:()=>void,point?:Point):void;
  front?(p: Point): {kind:"denied"} | {kind:"bound";source:TriMeshData;triangle:number} | undefined;
  region?(source:TriMeshData,triangle:number,operation:RegionOperation): RectangleRegionPick;
  paint(source: TriMeshData, mesh: TriMeshData, rendered: () => void, point?: Point): void;
  clear(): void;
  parseDistance?(text:string): number|null;
  hint(en: string, zh: string, distance?: number): void;
};

const typedOnly=(_ray:Ray):null=>null;

// Closest point of the cursor ray on the signed normal through the actual
// hit (not the face centroid). An end-on axis has no reliable screen span.
export function pullProjection(face: Pick<SubObjectSelection,"normal"|"centroid">, ray: Ray, canType=false) {
  const n = new Vector3(...face.normal).normalize();
  const anchor = ray.intersectPlane(new Plane().setFromNormalAndCoplanarPoint(n, new Vector3(...face.centroid)), new Vector3());
  if (!anchor || !anchor.toArray().every(Number.isFinite) || !(n.lengthSq() >= .99)) return;
  // End-on picking still identifies a face. A typed length is independent
  // of projection; never infer a drag distance for this entire gesture.
  if (1 - n.dot(ray.direction) ** 2 < .01) return canType ? typedOnly : undefined;
  return (next: Ray) => {
    const dot = n.dot(next.direction), denom = 1 - dot * dot;
    if (denom < .01) return null;
    const v = next.origin.clone().sub(anchor);
    const d = (v.dot(n) - dot * v.dot(next.direction)) / denom;
    return Number.isFinite(d) && d * dot - v.dot(next.direction) > 0 ? d : null;
  };
}

function nativePullProjection(point:Vector3,normal:Vector3){
  if(![...point.toArray(),...normal.toArray()].every(Number.isFinite)||normal.lengthSq()<1e-12)return;
  const n=normal.clone().normalize(),anchor=point.clone();
  return (ray:Ray)=>{
    const dot=n.dot(ray.direction),denom=1-dot*dot;
    if(denom<.01)return null;
    const v=ray.origin.clone().sub(anchor),d=(v.dot(n)-dot*v.dot(ray.direction))/denom;
    return Number.isFinite(d)&&d*dot-v.dot(ray.direction)>0?d:null;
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

// Installed only on the focused model canvas. No document-level
// key mapping: P in the command bar still belongs to the command parser.
export function installSketchPull(canvas: HTMLCanvasElement, view: View) {
  let exact=false, exactConfirming=false;
  let exactRegion:SketchExactPullLease|undefined, exactV2:SketchPullV2Lease|undefined;
  let v2Ready=false,v2Displayed:SketchPullV2Receipt|undefined,pressV2Frame:object|undefined;
  let v2Options:ExactPushPullOptionsV2|undefined,confirmQueued=false,pressPane:CameraPreset|undefined,pressKey="";
  let v2PaintKey="";
  const lastDistance: Partial<Record<RegionOperation, number>> = {};
  let armedAt = 0, armedPoint: Point | undefined;
  const rhino=()=>view.profile?.()==="rhino";
  let tool: Tool | undefined, region:ArmedRectangleRegion|undefined, mode:RegionOperation|undefined, press: PointerEvent | undefined, frame = 0;
  let target: { face?: SubObjectSelection; source?: TriMeshData; v2?: {bodyId:string;frame:object}; start?: Point; distance: (r:Ray)=>number|null; key: string } | undefined;
  let pending: Point | undefined, sampled: Point | undefined, displayed: Sample;
  let regionDisplayed:RectangleRegionReceipt|undefined;
  let swallowDoubleClick = false, consumedEnter = false, dragged = false;
  let numeric="", numericDirty=false;
  let hoverKey="",hoverFrame:object|undefined,hoverView="",mouseDirection=1;
  function clearHover(){if(hoverKey){hoverKey="";hoverFrame=undefined;hoverView="";view.hoverV2?.(undefined);}}
  const paintLease=createSketchPullPaintLease();
  const distanceHint=()=>mode==="offset"
    ? view.hint("Move inward or type an offset · Esc cancels","沿面向内移动或输入偏移量 · Esc 取消")
    : target?.distance===typedOnly
    ? view.hint("Type a height · Esc cancels", "正视该面时请输入高度 · Esc 取消")
    : view.hint("Move along the normal or type a height · Esc cancels","沿法线移动鼠标，或输入高度 · Esc 取消");

  function end() {
    if (!mode) return;
    clearHover();mouseDirection=1;
    tool?.cancel();region?.cancel();exactRegion?.cancel();exactV2?.cancel();
    exactRegion=exactV2=v2Displayed=pressV2Frame=undefined;
    exact=exactConfirming=v2Ready=false;
    tool=region=mode=regionDisplayed=undefined;
    cancelAnimationFrame(frame);
    paintLease.invalidate();
    numeric="";numericDirty=false;confirmQueued=false;v2Options=undefined;pressPane=undefined;pressKey="";v2PaintKey="";
    armedAt = 0; armedPoint = undefined;
    if (press) {
      view.owner.end("canvas", press.pointerId);
      if (canvas.hasPointerCapture(press.pointerId)) canvas.releasePointerCapture(press.pointerId);
    }
    press = pending = sampled = displayed = undefined;
    view.clear();
    view.hint("", "");
    if (target?.face) view.host()?.clear(target.face);
    target = undefined;
  }
  function current() {
    if (!mode) return false;
    const key = view.key();
    if(hoverKey&&(hoverFrame!==view.frameV2?.()||!sameSketchPullView(hoverView,key)))clearHover();
    if (!key || exactRegion?.closed || exactV2?.closed || region?.closed || (!region && tool?.phase === "closed") ||
        (target && !target.v2 && !sameSketchPullView(target.key, key)) || (target?.v2 && target.v2.frame!==view.frameV2?.())) {
      end();
      return false;
    }
    return true;
  }
  function confirm() {
    if (!current())return;
    const confirmedMode = mode;
    if(exactV2) {
      if(exactConfirming)return;
      if(pending||numericDirty||!v2Displayed){confirmQueued=true;return;}
      confirmQueued=false;
      if(!sameSketchPullView(v2PaintKey,view.key(false,sampled??target?.start))){
        v2Displayed=undefined;confirmQueued=true;
        if(numeric)numericDirty=true;
        else if(sampled)pending=sampled;
        return;
      }
      const owned=exactV2;
      const dist = v2Displayed.distance;
      exactConfirming=true;
      void owned.confirm(v2Displayed).then(ok=>{
        if(exactV2!==owned)return;
        if(ok){
          if(confirmedMode&&Number.isFinite(dist)&&dist!==0)lastDistance[confirmedMode]=dist;
          exactV2=undefined;
        }
        end();
      },()=>{if(exactV2===owned)end();});
    } else if(pending||numericDirty)return;
    else if(exactRegion) {
      if(!regionDisplayed||exactConfirming)return;
      const owned=exactRegion;
      const dist = regionDisplayed.distance;
      exactConfirming=true;
      void owned.confirm(regionDisplayed).then(ok=>{
        if(ok&&confirmedMode&&Number.isFinite(dist)&&dist!==0)lastDistance[confirmedMode]=dist;
      }).finally(()=>{
        if(exactRegion===owned)end();
      });
    } else if(region) {
      if(regionDisplayed){
        const dist = regionDisplayed.distance;
        const ok = region.confirm(regionDisplayed);
        if(ok&&confirmedMode&&Number.isFinite(dist)&&dist!==0)lastDistance[confirmedMode]=dist;
        if(ok||region.closed)end();
      }
    } else if(displayed&&tool?.confirm(displayed)){
      const dist = displayed.kind === "shell" ? displayed.distance : undefined;
      if(confirmedMode&&dist!==undefined&&Number.isFinite(dist)&&dist!==0)lastDistance[confirmedMode]=dist;
      end();
    }
  }
  function paint(distance:number|null, typed:boolean) {
    if(!target||(!region&&!tool&&!exactRegion&&!exactV2)||exactConfirming)return;
    const valid=paintLease.begin(), selectedRegion=region;
    const selectedV2=exactV2;
    if(selectedV2) {
      const bodyId=target.v2?.bodyId;
      v2Displayed=undefined;
      view.clear();
      const point=sampled??target?.start,paintKey=view.key(false,point);
      v2PaintKey=paintKey;
      if(!paintKey){confirmQueued=false;void selectedV2.preview(null);return;}
      void selectedV2.preview(distance).then(sample=>{
        if(!valid()||pending||numericDirty||!current()||exactV2!==selectedV2||!sameSketchPullView(paintKey,view.key(false,point)))return;
        if(!sample||sample.cache.bodyId!==bodyId||!Number.isFinite(sample.distance)||sample.distance!==distance) {
          confirmQueued=false;
          const reason=selectedV2.failure;
          if(distance!==null)view.hint(reason?reason+" · Change distance or Esc":"Choose another distance for this face · Esc cancels",
            reason?reason+" · 修改距离或 Esc":"请选择其他推拉距离 · Esc 取消");
          else distanceHint();
          return;
        }
        view.paintV2?.(sample,()=>{
          if(!valid()||pending||numericDirty||!current()||exactV2!==selectedV2||!sameSketchPullView(paintKey,view.key(false,point))||!selectedV2.markRendered(sample))return;
          v2Displayed=sample;
          view.hint("Click or Enter to confirm · Esc cancels","单击或 Enter 确认 · Esc 取消",sample.distance);
          if(confirmQueued)confirm();
        },point);
      },()=>{if(valid()&&exactV2===selectedV2)end();});
      return;
    }
    const selectedExact=exactRegion;
    if(selectedExact){
      const source=target.source;
      if(!source)return;
      regionDisplayed=undefined;
      view.clear();
      void selectedExact.preview(distance).then(sample=>{
        if(!valid()||pending||numericDirty||!current()||exactRegion!==selectedExact)return;
        if(!sample){
          confirmQueued=false;
          if(typed)view.hint("Enter a valid box height change · Esc cancels","请输入有效的盒体高度改变量 · Esc 取消");
          else distanceHint();
          return;
        }
        view.paint(source,sample.mesh,()=>{
          if(!valid()||pending||numericDirty||!current()||exactRegion!==selectedExact||!selectedExact.markRendered(sample))return;
          regionDisplayed=sample;
          if(typed)view.hint(`Typed preview (${numeric}) · Enter to confirm · Esc cancels`,`数字预览（${numeric}）· Enter 确认 · Esc 取消`,sample.distance);
          else view.hint("Click or Enter to confirm · Esc cancels","单击或 Enter 确认 · Esc 取消",sample.distance);
          if(confirmQueued)confirm();
        },sampled??target?.start);
      });
      return;
    }
    const regionSample=selectedRegion?.preview(distance);
    const sample=selectedRegion?undefined:tool?.preview(distance);
    const mesh=regionSample?.mesh??(sample?.kind==="shell"?sample.mesh:undefined);
    view.clear();
    if(!mesh) {
      confirmQueued=false;
      if(typed)view.hint(`Height: ${numeric} · enter a valid nonzero length`,`高度：${numeric} · 请输入有效的非零长度`);
      else distanceHint();
      return;
    }
    if(!target.source)return;
    view.paint(target.source,mesh,()=>{
      if(!valid()||pending||numericDirty||!current())return;
      if(selectedRegion) {
        if(!regionSample||region!==selectedRegion||!selectedRegion.markRendered(regionSample))return;
        regionDisplayed=regionSample;
      } else displayed=sample;
      const amount=regionSample?.distance??(sample?.kind==="shell"?sample.distance:undefined);
      if(typed)view.hint(`Typed preview (${numeric}) · Enter to confirm · Esc cancels`,`数字预览（${numeric}）· Enter 确认 · Esc 取消`,amount);
      else view.hint("Click or Enter to confirm · Esc cancels","单击或 Enter 确认 · Esc 取消",amount);
      if(confirmQueued)confirm();
    },sampled??target?.start);
  }
  function tick() {
    if (!current()) return;
    frame = requestAnimationFrame(tick);
    if(exactV2&&!exactConfirming&&!pending&&!numericDirty&&v2PaintKey&&
        !sameSketchPullView(v2PaintKey,view.key(false,sampled??target?.start))){
      v2Displayed=undefined;paintLease.invalidate();view.clear();
      if(numeric)numericDirty=true;
      else if(sampled)pending=sampled;
      else {v2PaintKey="";void exactV2.preview(null);}
    }
    if(numericDirty) {
      numericDirty=false;
      if(numeric){
        const value=view.parseDistance?.(numeric)??null;
        // Rhino interactive unsigned input follows the picked drag side.
        // Explicit signed text and command Distance remain normal-relative.
        paint(value!==null&&exactV2&&rhino()&&v2Options?.distance===undefined&&!/^[+-]/.test(numeric)?value*mouseDirection:value,true);
      }
      else distanceHint();
      return;
    }
    if (!pending || !target || numeric) return;
    sampled = pending;
    pending = undefined;
    const ray = view.ray(sampled);
    const distance = ray && (!target.start||delta(sampled,target.start)>=3) ? target.distance(ray) : null;
    if(distance!==null&&distance!==0)mouseDirection=Math.sign(distance);
    paint(distance,false);
  }
  function armV2(hit:Extract<ExactFrontV2,{kind:"face"}>,ownerFrame:object,start?:Point){
    const distance=nativePullProjection(hit.point,hit.normal);
    if(!distance)return false;
    const lease=view.host()?.exactV2Target?.(hit.pick,
      ()=>mode==="centerPull"&&ownerFrame===view.frameV2?.()&&!!view.key(),v2Options);
    if(!lease)return false;
    clearHover();mouseDirection=1;
    tool?.cancel();tool=undefined;exactV2=lease;
    target={v2:{bodyId:hit.pick.bodyId,frame:ownerFrame},start,distance,key:view.key(false,start)};
    if(start){armedAt=(start as SketchPullPoint & {timeStamp?:number}).timeStamp??0;armedPoint=start;}
    if(v2Options?.distance!==undefined&&Number.isFinite(v2Options.distance)&&v2Options.distance!==0){
      numeric=String(v2Options.distance)+"m";numericDirty=true;confirmQueued=true;
    }
    distanceHint();return true;
  }
  function start(operation:RegionOperation="centerPull",options?:ExactPushPullOptionsV2) {
    if (mode || view.owner.mode !== "idle" || document.activeElement !== canvas ||
        document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) return false;
    const host = view.host();
    if(operation==="offset") {
      if(rhino())return false;
      if(!view.region||!view.front||!view.key()||!host?.allowOffset?.())return false;
      mode="offset";
      view.hint("Pick a certified rectangle face near an edge · Esc cancels","靠近边线拾取矩形面 · Esc 取消");
      frame=requestAnimationFrame(tick);return true;
    }
    if (!host) return false;
    const ready=!!view.key(true);
    v2Ready=!!(view.pickV2&&view.frameV2?.()&&host.beginV2?.(ready));
    if(rhino()&&!v2Ready){
      if(host.registryScope?.()==="exclusive"){view.hint("Select a visible editable exact face in a model view.","请在模型视图选择可编辑精确面。");return true;}
      return false;
    }
    if(host.registryScope?.()==="exclusive"&&!v2Ready) {
      if(!host.beginExact?.(!!view.key(true)))return true;
      mode="centerPull";exact=true;
      view.hint("Pick the top of an exact box · Esc cancels","拾取精确盒体的顶面 · Esc 取消");
      frame=requestAnimationFrame(tick);return true;
    }
    v2Options=options;
    tool = v2Ready&&(rhino()||host.registryScope?.()==="exclusive")?undefined:host.begin(ready);
    if (tool||v2Ready) {
      mode="centerPull";
      view.hint(v2Ready?"Pick an editable face · Esc cancels":"Pick a Pencil or rectangle face, box face or extrusion cap · Esc cancels",
        v2Ready?"选取可编辑表面 · Esc 取消":"选择铅笔闭合面、矩形面、盒体表面或直挤出封盖 · Esc 取消");
      const selected=v2Ready?view.selectedV2?.():undefined,ownerFrame=selected?view.frameV2?.():undefined;
      if(selected&&ownerFrame)armV2(selected,ownerFrame);
      frame = requestAnimationFrame(tick);
    }
    return true;
  }
  function key(e: KeyboardEvent) {
    if (document.activeElement !== canvas || e.defaultPrevented || isCommandImeKey(e)) return;
    if (e.key === "Enter" && e.repeat && consumedEnter) { consume(e); return; }
    consumedEnter = false;
    const owned=tool||region||exactRegion||exactV2;
    if(e.key==="Shift" && owned && target && view.parseDistance) return; // allow the physical + key
    const nextNumber=owned && target && view.parseDistance && !press ? sketchPullNumericKey(numeric,e.key):undefined;
    if (e.ctrlKey || e.metaKey || e.altKey || (e.shiftKey && nextNumber===undefined)) { end(); return; }
    if (!mode) {
      if (e.key.toLowerCase() === "f" && !e.repeat && start("offset")) consume(e);
      if (e.key.toLowerCase() === "p" && !e.repeat && start()) consume(e);
      return;
    }
    if(nextNumber===undefined&&!e.repeat&&(mode==="offset"||region||exact||exactV2)&&/^[fp]$/i.test(e.key)) {
      end();if(start(e.key.toLowerCase()==="f"?"offset":"centerPull"))consume(e);return;
    }
    if(nextNumber===undefined&&!e.repeat&&(mode||tool||region||exact||exactV2)&&/^[lrcamqstegbk]$/i.test(e.key)){end();return;}
    consume(e);
    if (e.repeat || (exactConfirming && e.key!=="Escape" && e.key!==" ")) return;
    if(nextNumber!==undefined) {
      confirmQueued=false;numeric=nextNumber;
      numericDirty=true;pending=sampled=displayed=regionDisplayed=v2Displayed=undefined;
      paintLease.invalidate();view.clear();tool?.preview(null);region?.preview(null);
      void exactRegion?.preview(null);void exactV2?.preview(null).catch(()=>{});
      if(numeric)view.hint(`Height: ${numeric} · updating preview`,`高度：${numeric} · 正在更新预览`);
      else distanceHint();
      return;
    }
    if (e.key === "Escape") end();
    if (e.key === " ") {
      if (view.profile?.() === "rhino" && target) { consumedEnter = true; if (!press) confirm(); }
      else end();
    }
    if (e.key === "Enter") { consumedEnter = true; if (!press) confirm(); }
  }
  function down(e: PointerEvent) {
    swallowDoubleClick = false;
    if (!mode) return;
    if (e.button === 2) { if(!exactV2)consume(e); return; }
    if (e.button !== 0 || e.pointerType !== "mouse") { end(); return; }
    consume(e);
    if (!current() || !view.owner.begin("picking", e.pointerId)) return;
    dragged = false;
    press = e;
    pressV2Frame=view.frameV2?.();pressPane=view.paneAt?.(e);pressKey=view.key(false,e);
    canvas.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (press) {
      if (!dragged && press.pointerId === e.pointerId && delta(press,e) >= 4) {
        dragged = true;
        if (target) {
          // Dragging is not confirmation. Revoke the old receipt even
          // when the pointer returns to its starting pixel before release.
          confirmQueued=false;pending=sampled=displayed=regionDisplayed=v2Displayed=undefined;
          paintLease.invalidate();numericDirty=Boolean(numeric);
          tool?.preview(null);region?.preview(null);void exactRegion?.preview(null);
          void exactV2?.preview(null).catch(()=>{});
          view.clear();
          view.hint("Move to preview again · Esc cancels", "移动鼠标重新预览 · Esc 取消");
        }
      }
      return;
    }
    if(mode==="centerPull"&&v2Ready&&!target&&view.hoverV2&&current()){
      const hit=view.pickV2?.(e),ownerFrame=view.frameV2?.();
      const face=hit?.kind==="face"?hit:undefined;
      const key=face?JSON.stringify([face.pick.documentId,face.pick.revision,face.pick.bodyId,face.pick.id]):"";
      if(key!==hoverKey||ownerFrame!==hoverFrame){
        hoverKey=key;hoverFrame=ownerFrame;hoverView=view.key();
        view.hoverV2(face);
      }
      consume(e);return;
    }
    if (!mode || !target || numeric || exactConfirming || (sampled && !pending && delta(e,sampled) === 0)) return;
    consume(e);
    confirmQueued=false;displayed=regionDisplayed=v2Displayed=undefined;
    paintLease.invalidate();pending=e;
  }
  function up(e: PointerEvent) {
    if (!press || press.pointerId !== e.pointerId) return;
    consume(e);
    const start = press,downV2Frame=pressV2Frame;
    press = pressV2Frame = undefined;
    if (!view.owner.end("canvas", e.pointerId) || !current() || e.button !== 0 || dragged || delta(start,e) >= 4) return;
    if(downV2Frame!==view.frameV2?.())return;
    if(v2Ready&&((view.paneAt&&pressPane!==view.paneAt(e))||!sameSketchPullView(pressKey,view.key(false,e))))return;
    swallowDoubleClick = true;
    if (target) {
      const repeat = mode ? lastDistance[mode] : undefined;
      const elapsed = armedPoint ? e.timeStamp - armedAt : Infinity;
      if ((!sampled || (armedPoint && delta(sampled, armedPoint) < 5)) && !numeric && !exactConfirming && repeat !== undefined && Number.isFinite(repeat) && repeat !== 0 &&
          armedPoint && delta(e, armedPoint) < 5 && elapsed >= 0 && elapsed <= 450) {
        confirmQueued = true;
        sampled = e;
        paint(repeat, false);
        return;
      }
      if(exactV2){
        if(!numeric&&(!sampled||delta(sampled,e)>=2)){pending=e;v2Displayed=undefined;paintLease.invalidate();}
        confirm();
      }else if (sampled && delta(sampled, e) < 2) confirm();
      return;
    }
    const ray=view.ray(e),host=view.host();
    const exactHit=mode==="centerPull"?view.pickV2?.(e):undefined;
    if(exactHit) {
      if(v2Ready&&downV2Frame&&exactHit.kind==="face"&&ray&&armV2(exactHit,downV2Frame,e))return;
      view.hint("The front exact face is not available for Push/Pull","最前方精确面当前不可推拉");
      return;
    }
    if(v2Ready&&(rhino()||host?.registryScope?.()==="exclusive")){
      view.hint("Pick a visible editable exact face","选取可见可编辑的精确面");return;
    }
    // Mixed documents route the same certified front hit to exactly one
    // backend. A rejected exact cap must not fall through to a mesh edit.
    let mixedHit:ReturnType<View["pick"]>;
    if(mode==="centerPull"&&(exact||host?.registryScope?.()==="mixed")){
      const hit=view.pick(e),kind=hit&&host?.hitOwner?.(hit.source);
      const hintExactFace=()=>host?.registryScope?.()==="mixed"
        ? view.hint("Pick the visible, unlocked top or side of an exact box","请拾取可见且未锁定的精确盒体顶面或侧面")
        : view.hint("Pick the visible, unlocked top of an exact box","请拾取可见且未锁定的精确盒体顶面");
      if(kind==="exact"&&hit){
        const key=view.key();
        if(!exact&&!host?.beginExact?.(!!key))return;
        const distance=ray&&pullProjection(hit.face,ray,!!view.parseDistance);
        const lease=distance&&host?.exactTarget?.(hit.face,hit.source,
          ()=>exact&&mode==="centerPull"&&sameSketchPullView(key,view.key()));
        if(distance&&lease){
          exact=true;tool?.cancel();tool=undefined;
          exactRegion=lease;target={...hit,start:e,distance,key};
          armedAt=e.timeStamp;armedPoint=e;distanceHint();
        }else hintExactFace();
        return;
      }
      if(exact||kind!=="ordinary"){
        if(exact)hintExactFace();
        else view.hint("Pick one visible, unlocked Push/Pull face","请拾取一个可见且未锁定的推拉面");
        return;
      }
      mixedHit=hit;
    }
    const front=view.front?.(e);
    if(front?.kind==="denied") {
      view.hint("Cannot edit the front face. It is locked or still updating.","无法编辑最前面的面：对象已锁定或正更新。");
      return;
    }
    const result=mode&&front&&view.region?.(front.source,front.triangle,mode);
    if(result?.kind==="editable"&&front&&ray) {
      const next=result.tool,[a]=next.corners;
      const distance=mode==="offset"?sketchRectangleOffsetProjection(next.corners,ray):
        a&&pullProjection({normal:next.normal,centroid:[a.x,a.y,a.z]},ray,!!view.parseDistance);
      if(distance) {
        region=next;tool?.cancel();tool=undefined;
        target={source:front.source,start:e,distance,key:view.key()};
        armedAt=e.timeStamp;armedPoint=e;paint(null,false);return;
      }
      next.cancel();
    }
    if(mode==="offset"||(result&&result.kind!=="ordinary")) {
      view.hint(mode==="offset"?"Offset needs an unsplit, editable rectangle face":"Push/Pull needs the editable inset center, not its surrounding ring",
        mode==="offset"?"偏移需要未分区且可编辑的矩形面":"推拉请选择可编辑的偏移中心面，不是环带");
      return;
    }
    const hit = mixedHit ?? view.pick(e);
    const distance = hit && ray && pullProjection(hit.face, ray, !!view.parseDistance);
    if (tool && hit && distance && host?.select(hit.face, hit.source)) {
      try {
        if (tool.select(hit.source)) {
          target = { ...hit, start:e, distance, key:view.key() };
          armedAt=e.timeStamp;armedPoint=e;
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
  canvas.addEventListener("pointerleave",clearHover);
  canvas.addEventListener("pointerup",up,true);
  canvas.addEventListener("pointercancel",cancel,true);
  canvas.addEventListener("lostpointercapture",cancel);
  canvas.addEventListener("dblclick",dbl,true);
  const wheel=()=>{};
  canvas.addEventListener("wheel",wheel,true);
  canvas.addEventListener("blur",end);
  window.addEventListener("blur",end);
  function dispose() {
    end();
    delete lastDistance.centerPull;
    delete lastDistance.offset;
    canvas.removeEventListener("keydown",key);
    canvas.removeEventListener("pointerdown",down,true);
    canvas.removeEventListener("pointermove",move,true);
    canvas.removeEventListener("pointerleave",clearHover);
    canvas.removeEventListener("pointerup",up,true);
    canvas.removeEventListener("pointercancel",cancel,true);
    canvas.removeEventListener("lostpointercapture",cancel);
    canvas.removeEventListener("dblclick",dbl,true);
    canvas.removeEventListener("wheel",wheel,true);
    canvas.removeEventListener("blur",end);
    window.removeEventListener("blur",end);
  }
  return {start, cancel: end, dispose};
}
