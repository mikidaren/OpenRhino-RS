import * as THREE from "three";
import {sameNativeClipPlanesV2} from "./nativeClipVisibilityV2";
import {ExactPointDrawBatchV2} from "./exactPointDrawBatchV2";
import {EDIT_VEIL_EDGE_COLOR,EDIT_VEIL_EDGE_OPACITY} from "./editIsolationStyle";
import type {KernelPointCacheV2,KernelReadLeaseV2,KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {PaneRect} from "./osnap";
import {marqueeProjection} from "./marqueeMesh";
import {marqueeRectFromState,type MarqueeState} from "./marqueeSelect";

export type ExactPointPickV2=KernelReadLeaseV2 & Readonly<{kind:"point";entityId:string}>;
type Style={hidden:boolean;locked:boolean;color:readonly [number,number,number,number];transparency:number};
type Row={cache:KernelPointCacheV2;object:THREE.Points;material:THREE.PointsMaterial;locked:boolean};
type Lease=()=>KernelReadLeaseV2|undefined;
function shown(o:THREE.Object3D):boolean{
  const mat=(o as THREE.Mesh).material;
  return o.visible&&(!mat||(Array.isArray(mat)?mat.some(m=>m.visible):mat.visible))&&(!o.parent||shown(o.parent));
}
export class ExactPointResidentsV2{
  private rows=new Map<string,Row>();
  private geometry=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([0,0,0],3));
  private receipts=new WeakMap<ExactPointPickV2,Row>();
  private frame?:KernelReadProjectionV2;
  private clipped=false;
  private rootClipPlanes:THREE.Plane[]=[];
  private highlighted=new Set<Row>();
  private isolated?:ReadonlySet<string>;
  private pointResting=new Map<Row,{color:THREE.Color;opacity:number;transparent:boolean}>();
  private readonly drawBatch:ExactPointDrawBatchV2;
  constructor(private readonly parent:THREE.Group,private readonly resting:THREE.Color,private readonly highlightColor:THREE.Color){this.drawBatch=new ExactPointDrawBatchV2(parent);}
  render<T>(draw:()=>T):T{return this.clipped||this.isolated?draw():this.drawBatch.render(()=>this.rows.values(),draw);}
  sync(view:KernelReadProjectionV2|undefined,style:(id:string)=>Style|undefined){
    this.drawBatch.invalidate();this.frame=view;this.receipts=new WeakMap();this.highlight([]);this.setIsolation(undefined);
    const next=new Map<string,Row>();
    for(const cache of view?.pointCaches??[]){
      const id=cache.entityId,s=style(id),{x,y,z}=cache.point;
      let row=this.rows.get(id);
      if(!row){
        const material=new THREE.PointsMaterial({size:6,sizeAttenuation:false});
        row={cache,object:new THREE.Points(this.geometry,material),material,locked:false};
        row.object.name="Exact point "+id;this.parent.add(row.object);
      }
      row.cache=cache;row.locked=!!s?.locked;row.object.visible=!s?.hidden;
      row.material.color.copy(s?new THREE.Color().setRGB(s.color[0]/255,s.color[1]/255,s.color[2]/255,THREE.SRGBColorSpace):this.resting);
      row.material.opacity=1-(s?.transparency??0);row.material.transparent=row.material.opacity<1;
      row.material.depthWrite=true;
      row.object.position.set(x,y,z);row.object.updateWorldMatrix(true,false);next.set(id,row);
    }
    for(const [id,r] of this.rows)if(!next.has(id)){r.object.removeFromParent();r.material.dispose();}
    this.rows=next;
  }
  setIsolation(activeIds?:ReadonlySet<string>){
    this.drawBatch.invalidate();
    for(const [row,saved] of this.pointResting){
      row.material.color.copy(saved.color);
      row.material.opacity=saved.opacity;
      row.material.transparent=saved.transparent;
      row.material.depthWrite=true;
      row.material.needsUpdate=true;
    }
    this.pointResting.clear();
    this.isolated=activeIds;
    if(!activeIds)return;
    for(const [id,row] of this.rows){
      if(activeIds.has(id)||this.highlighted.has(row))continue;
      this.pointResting.set(row,{
        color:row.material.color.clone(),
        opacity:row.material.opacity,
        transparent:row.material.transparent,
      });
      row.material.color.setHex(EDIT_VEIL_EDGE_COLOR);
      row.material.opacity=Math.min(row.material.opacity,EDIT_VEIL_EDGE_OPACITY);
      row.material.transparent=true;
      row.material.depthWrite=false;
      row.material.needsUpdate=true;
    }
  }
  clipping(planes:THREE.Plane[]){
    if(!sameNativeClipPlanesV2(this.rootClipPlanes,planes)){
      this.receipts=new WeakMap();this.highlight([]);
      this.rootClipPlanes=planes.map(p=>p.clone());
    }
    this.clipped=!!planes.length;
    for(const r of this.rows.values())r.material.clippingPlanes=planes;
  }
  object(id:string){return this.rows.get(id)?.object;}
  cache(id:string){return this.rows.get(id)?.cache;}
  editable(id:string){const row=this.rows.get(id);return !!row&&!this.clipped&&!row.locked&&shown(row.object);}
  rootEditable(id:string){
    const row=this.rows.get(id);if(!row||row.locked||!shown(row.object))return false;
    const world=row.object.getWorldPosition(new THREE.Vector3());
    return this.rootClipPlanes.every(p=>p.distanceToPoint(world)>=-1e-9);
  }
  private rootCurrent(view:KernelReadProjectionV2,read:Lease){
    const now=read();return this.frame===view&&now?.documentId===view.documentId&&now.revision===view.revision;
  }
  /** Whole-object command receipts are distinct from clipped ray/point edit
   * routes; an actually visible native point can still be selected. */
  rootReceipt(id:string,view:KernelReadProjectionV2,read:Lease){
    const row=this.rows.get(id);if(!row||!this.rootCurrent(view,read)||!this.rootEditable(id))return;
    const pick=Object.freeze({kind:"point" as const,entityId:id,documentId:view.documentId,revision:view.revision});
    this.receipts.set(pick,row);return pick;
  }
  ownsRoot(p:ExactPointPickV2,view:KernelReadProjectionV2,read:Lease){
    return this.rootCurrent(view,read)&&this.rootEditable(p.entityId)&&this.receipts.get(p)===this.rows.get(p.entityId);
  }
  private current(view:KernelReadProjectionV2,read:Lease){
    const now=read();return !this.clipped&&this.frame===view&&now?.documentId===view.documentId&&now.revision===view.revision;
  }
  receipt(id:string,view:KernelReadProjectionV2,read:Lease){
    const row=this.rows.get(id);if(!row||!this.current(view,read)||!this.editable(id))return;
    const pick=Object.freeze({kind:"point" as const,entityId:id,documentId:view.documentId,revision:view.revision});
    this.receipts.set(pick,row);return pick;
  }
  owns(p:ExactPointPickV2,view:KernelReadProjectionV2,read:Lease){
    return this.current(view,read)&&this.editable(p.entityId)&&this.receipts.get(p)===this.rows.get(p.entityId);
  }
  highlight(picks:readonly ExactPointPickV2[]){
    const next=new Set(picks.map(p=>this.receipts.get(p)).filter((r):r is Row=>!!r&&this.rootEditable(r.cache.entityId)));
    for(const row of this.highlighted)if(!next.has(row))row.material.color.copy(row.object.userData.resting);
    for(const row of next)if(!this.highlighted.has(row)){
      row.object.userData.resting=row.material.color.clone();row.material.color.copy(this.highlightColor);
    }
    if(next.size!==this.highlighted.size||[...next].some(r=>!this.highlighted.has(r)))this.drawBatch.invalidate();
    this.highlighted=next;
    if(this.isolated)this.setIsolation(this.isolated);
  }
  marquee(view:KernelReadProjectionV2,lease:Lease,m:MarqueeState,camera:THREE.Camera,pane:PaneRect){
    const matrix=marqueeProjection(camera,pane,marqueeRectFromState(m));
    if(!matrix||!this.current(view,lease))return [];
    const f=new THREE.Frustum().setFromProjectionMatrix(matrix);
    return [...this.rows].flatMap(([id,row])=>{
      const center=row.object.getWorldPosition(new THREE.Vector3());
      const pick=f.containsPoint(center)&&this.receipt(id,view,lease);
      return pick?[pick]:[];
    });
  }
  pick(view:KernelReadProjectionV2,lease:Lease,ray:THREE.Raycaster,camera:THREE.Camera,radius:number,blockers:THREE.Object3D[]){
    if(!this.rows.size||!Number.isFinite(radius)||radius<=0||!this.current(view,lease))return;
    if(!(camera instanceof THREE.OrthographicCamera||camera instanceof THREE.PerspectiveCamera))return;
    const hits=[...this.rows.values()].filter(r=>shown(r.object)).flatMap(row=>{
      const world=row.object.getWorldPosition(new THREE.Vector3()),ndc=world.clone().project(camera);
      const d=world.clone().sub(ray.ray.origin).dot(ray.ray.direction);
      if(d<ray.near||d>ray.far||![ndc.x,ndc.y,ndc.z].every(v=>Math.abs(v)<=1)||ray.ray.distanceSqToPoint(world)>radius*radius)return [];
      return [{row,id:row.cache.entityId,d,ndc,world}];
    }).sort((a,b)=>a.d-b.d);
    const h=hits[0];if(!h)return;
    const actual=new THREE.Raycaster(undefined,undefined,ray.near,ray.far);actual.layers.mask=ray.layers.mask;
    actual.setFromCamera(new THREE.Vector2(h.ndc.x,h.ndc.y),camera);
    const occluders=blockers.filter(shown);
    const intersections=(r:THREE.Raycaster)=>{
      const prior=r.params.Line.threshold;r.params.Line.threshold=radius;
      try{return r.intersectObjects(occluders,false).filter(hit=>Math.abs(hit.point.clone().project(camera).z)<=1);}
      finally{r.params.Line.threshold=prior;}
    };
    const eps=1e-8,depth=actual.ray.origin.distanceTo(h.world),center=intersections(actual);
    if(center.some(hit=>hit.distance<depth-eps))return;
    // Subpixel rounding on a sloped source segment can land a little in
    // front of its own cutter. Only waive that *same* segment when the center
    // ray proved it passes through the actual authored point.
    const coincident=center.filter(hit=>(hit.object as THREE.Line).isLine&&hit.point.distanceTo(h.world)<=eps);
    if(intersections(ray).some(hit=>hit.distance<h.d-eps&&
      !coincident.some(c=>c.object===hit.object&&c.index===hit.index)))return;
    if(hits[1]&&Math.abs(hits[1].d-h.d)<1e-8)return {claimed:true as const};
    return {claimed:true as const,pick:this.receipt(h.id,view,lease)};
  }
  dispose(){this.sync(undefined,()=>undefined);this.drawBatch.dispose();this.geometry.dispose();}
}
