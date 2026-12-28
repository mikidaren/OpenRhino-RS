import * as THREE from "three";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {CameraPreset} from "../types/blueprint";
import type {PointerFlowHost} from "./viewportPointerPorts";

type XYZ=readonly [number,number,number];
export type ExactGripPickModeV2="replace"|"add"|"remove";
export type ExactControlGripV2=Readonly<{key:string;entityId:string;position:XYZ;kind:"pole"|"edit"|"cage";links?:readonly string[]}>;
export type ExactControlDragV2={current():boolean;hover(delta:XYZ):void;finish(delta:XYZ):void;cancel():void};
export type ExactControlGripPortV2=Readonly<{
  view:KernelReadProjectionV2;grips:readonly ExactControlGripV2[];selected:readonly string[];
  current():boolean;pickingTarget?():boolean;select(keys:readonly string[],mode:ExactGripPickModeV2):void;
  begin(key:string):ExactControlDragV2|undefined;
}>;

/** World-space native grip locations only. Point marks are fixed-pixel squares,
 * and optional links show the actual authored control net, not tessellation. */
export function mountExactControlGripsV2(parent:THREE.Group,port:ExactControlGripPortV2){
  const group=new THREE.Group();group.name="exact-native-control-grips";
  const selected=new Set(port.selected),byKey=new Map(port.grips.map(g=>[g.key,g]));
  const resources:(THREE.BufferGeometry|THREE.Material)[]=[];
  for(const kind of ["pole","edit","cage"] as const){
    const grips=port.grips.filter(g=>g.kind===kind),positions:number[]=[],colors:number[]=[];
    for(const g of grips){
      positions.push(...g.position);
      const c=new THREE.Color(selected.has(g.key)?0xf59e0b:kind==="cage"?0x8ff6ff:kind==="edit"?0xabd8ff:0xffffff);
      colors.push(c.r,c.g,c.b);
    }
    if(!positions.length)continue;
    const geo=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute(positions,3))
      .setAttribute("color",new THREE.Float32BufferAttribute(colors,3));
    const mat=new THREE.PointsMaterial({size:9,sizeAttenuation:false,vertexColors:true,depthTest:false,depthWrite:false});
    const points=new THREE.Points(geo,mat);points.name="native-control-"+kind;points.renderOrder=35;points.raycast=()=>{};
    group.add(points);resources.push(geo,mat);
  }
  const links:number[]=[],seen=new Set<string>();
  for(const g of port.grips)for(const key of g.links??[]){
    const other=byKey.get(key),id=JSON.stringify([g.key,key].sort());
    if(!other||g.kind==="edit"||other.kind!==g.kind||seen.has(id))continue;
    seen.add(id);links.push(...g.position,...other.position);
  }
  if(links.length){
    const geo=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute(links,3));
    const mat=new THREE.LineDashedMaterial({color:0xb8bfcc,dashSize:.12,gapSize:.08,depthTest:false,depthWrite:false});
    const lines=new THREE.LineSegments(geo,mat);lines.computeLineDistances();lines.renderOrder=34;lines.raycast=()=>{};
    group.add(lines);resources.push(geo,mat);
  }
  parent.add(group);
  return {dispose(){group.removeFromParent();for(const r of resources)r.dispose();group.clear();}};
}

type Projected={key:string;x:number;y:number;z:number;position:XYZ};
type PointHost=Pick<PointerFlowHost,"exactBinding"|"rendererRef"|"paneAtClient"|"paneRectForPreset"|"panesRef"|
  "pointerOwner"|"setMarquee"|"setActivePanePreset"|"updateControlsEnabled"|"modelRayAt">;
type Press={port:ExactControlGripPortV2;pane:CameraPreset;id:number;x:number;y:number;mode:ExactGripPickModeV2;
  hit?:Projected;plane?:THREE.Plane;origin?:THREE.Vector3;drag?:ExactControlDragV2;attempted?:boolean;moved:boolean;delta?:XYZ};
const mods=(e:PointerEvent):ExactGripPickModeV2=>e.ctrlKey||e.metaKey?"remove":e.shiftKey?"add":"replace";
export function gripScreenPickV2(rows:readonly Projected[],x:number,y:number){
  return rows.filter(g=>Math.hypot(g.x-x,g.y-y)<=8).sort((a,b)=>
    Math.hypot(a.x-x,a.y-y)-Math.hypot(b.x-x,b.y-y)||a.z-b.z)[0];
}
export function gripMarqueeKeysV2(rows:readonly Projected[],a:readonly [number,number],b:readonly [number,number]){
  const crossing=b[0]<a[0],margin=crossing?4:-4;
  return rows.filter(g=>g.x>=Math.min(a[0],b[0])-margin&&g.x<=Math.max(a[0],b[0])+margin&&
    g.y>=Math.min(a[1],b[1])-margin&&g.y<=Math.max(a[1],b[1])+margin).map(g=>g.key);
}

/** Independent native input owner. Existing legacy grip mutation is never called. */
export function createExactControlPointerV2(host:PointHost,wrap:HTMLDivElement){
  let press:Press|undefined;
  const active=()=>{const p=host.exactBinding.current?.controls;return p?.current()?p:undefined;};
  function project(port:ExactControlGripPortV2,pane:CameraPreset):Projected[]{
    const camera=host.panesRef.current.get(pane)?.camera;if(!camera)return [];
    const r=wrap.getBoundingClientRect(),pr=host.paneRectForPreset(pane,r.width,r.height);
    return port.grips.flatMap(g=>{
      const p=new THREE.Vector3(...g.position).project(camera);
      return p.z>=-1&&p.z<=1&&Math.abs(p.x)<=1&&Math.abs(p.y)<=1?
        [{key:g.key,x:r.left+pr.left+(p.x+1)*pr.width/2,y:r.top+pr.top+(1-p.y)*pr.height/2,z:p.z,position:g.position}]:[];
    });
  }
  const same=(s:Press)=>s.port.current()&&active()?.view===s.port.view;
  function clear(cancel:boolean){
    const s=press;press=undefined;if(!s)return;
    if(cancel)s.drag?.cancel();
    host.pointerOwner.end("canvas",s.id);host.setMarquee(null);host.updateControlsEnabled();
  }
  const consume=(e:PointerEvent)=>{e.preventDefault();e.stopImmediatePropagation();};
  function down(e:PointerEvent){
    const port=active(),pane=host.paneAtClient(e.clientX,e.clientY),canvas=host.rendererRef.current?.domElement;
    if(!port||port.pickingTarget?.()||!pane||e.button!==0||e.altKey||e.target!==canvas||host.pointerOwner.mode!=="idle")return false;
    if(!host.pointerOwner.begin("selecting",e.pointerId))return false;
    const hit=gripScreenPickV2(project(port,pane),e.clientX,e.clientY);
    const s:Press={port,pane,id:e.pointerId,x:e.clientX,y:e.clientY,mode:mods(e),hit,moved:false};press=s;
    if(hit){
      const camera=host.panesRef.current.get(pane)?.camera,ray=host.modelRayAt(e.clientX,e.clientY,pane);
      if(camera&&ray){s.plane=new THREE.Plane().setFromNormalAndCoplanarPoint(camera.getWorldDirection(new THREE.Vector3()),new THREE.Vector3(...hit.position));
        s.origin=ray.ray.intersectPlane(s.plane,new THREE.Vector3())??undefined;}
    }
    host.setActivePanePreset(pane);canvas?.focus({preventScroll:true});consume(e);return true;
  }
  function move(e:PointerEvent){
    const s=press;if(!s)return false;
    if(e.pointerId!==s.id)return true;
    if(!same(s)){clear(true);return true;}
    if(Math.hypot(e.clientX-s.x,e.clientY-s.y)<4&&!s.moved)return true;
    s.moved=true;
    if(s.hit&&s.mode!=="remove"){
      if(!s.attempted){
        s.attempted=true;const p=active()!;
        if(!p.selected.includes(s.hit.key))p.select([s.hit.key],s.mode);
        s.drag=p.begin(s.hit.key);
      }
      if(s.drag&&s.plane&&s.origin&&s.drag.current()){
        const ray=host.modelRayAt(e.clientX,e.clientY,s.pane),hit=ray?.ray.intersectPlane(s.plane,new THREE.Vector3());
        if(hit){const d=hit.sub(s.origin);s.delta=[d.x,d.y,d.z];s.drag.hover(s.delta);}
      }
    }else if(!s.hit){
      const r=wrap.getBoundingClientRect();
      host.setMarquee({startX:s.x-r.left,startY:s.y-r.top,curX:e.clientX-r.left,curY:e.clientY-r.top});
    }
    consume(e);return true;
  }
  function up(e:PointerEvent,cancel=false){
    const s=press;if(!s)return false;if(e.pointerId!==s.id)return true;
    const qualified=!cancel&&same(s);
    if(qualified){
      const p=active()!;
      if(s.drag){
        if(s.plane&&s.origin){
          const hit=host.modelRayAt(e.clientX,e.clientY,s.pane)?.ray.intersectPlane(s.plane,new THREE.Vector3());
          if(hit){const d=hit.sub(s.origin);s.delta=[d.x,d.y,d.z];}
        }
        if(s.delta&&s.drag.current())s.drag.finish(s.delta);else s.drag.cancel();
      }
      else if(!s.moved)p.select(s.hit?[s.hit.key]:[],s.mode);
      else if(!s.hit)p.select(gripMarqueeKeysV2(project(p,s.pane),[s.x,s.y],[e.clientX,e.clientY]),s.mode);
    }
    clear(!qualified);consume(e);return true;
  }
  return {down,move,up,cancel:()=>clear(true),active:()=>!!press};
}
