import * as THREE from "three";
import type {DisplayMode} from "../types/blueprint";
import {styleExactPresentation,type ExactPresentationRole} from "./exactDisplayModes";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";

type RGBA=readonly [number,number,number,number];
type Owner=Readonly<{kind:"model"}|{kind:"definition";id:string}>;
type Row=Readonly<{id:string;owner:Owner;mode:string;layer:string;material:string|null;material_source:string}>;
type Layer=Readonly<{id:string;visible:boolean;locked:boolean;parent:string|null;material:string|null;color:RGBA}>;
type Material=Readonly<{id:string;diffuse:RGBA;transparency:number}>;
export type DisplayGraphV2=Readonly<{
  layers:readonly Layer[]; materials:readonly Material[];
  definitions:readonly Readonly<{id:string;members:readonly string[]}>[];
  objects:readonly (Row&Readonly<{entityId:string}>)[];
  instances:readonly (Row&Readonly<{definition:string;metre_transform:readonly (readonly number[])[]}>) [];
  definitionViews:readonly Readonly<{objectId:string;cache:KernelRenderCacheV2|KernelCurveRenderCacheV2}>[];
}>;
type Style=Readonly<{hidden:boolean;locked:boolean;color:RGBA;transparency:number}>;
const defaultColor:RGBA=[187,199,218,0],budget=4096;
const axis=(v:{x:number;y:number;z:number})=>new THREE.Vector3(v.x,v.y,v.z);
function placement(p:KernelDisplayPlacementV2){
  return new THREE.Matrix4().makeBasis(axis(p.x_axis),axis(p.y_axis),axis(p.normal)).setPosition(axis(p.origin));
}
function position(rows:KernelRenderCacheV2["positions"]){
  return new THREE.Float32BufferAttribute(rows.flatMap(p=>[...p]),3);
}

/** Only Three caches. The already validated Rust graph remains the owner of
 * each reference; a definition is not inserted into the root pick registry. */
export function nativeDocumentDisplayV2(graph:DisplayGraphV2,surface:THREE.MeshStandardMaterial,wire:THREE.LineBasicMaterial,initialMode:DisplayMode="shaded"){
  const root=new THREE.Group(),occluders:THREE.Mesh[]=[];
  root.name="Exact native block instances";
  const layers=new Map(graph.layers.map(x=>[x.id,x])),materials=new Map(graph.materials.map(x=>[x.id,x]));
  const defs=new Map(graph.definitions.map(x=>[x.id,x])),objects=new Map(graph.objects.map(x=>[x.id,x]));
  const instances=new Map(graph.instances.map(x=>[x.id,x])),views=new Map(graph.definitionViews.map(x=>[x.objectId,x.cache]));
  const owners=new Map(graph.objects.filter(x=>x.owner.kind==="model").map(x=>[x.entityId,x]));
  const usedGeometry=new Set<THREE.BufferGeometry>(),usedMaterial=new Set<THREE.Material>();
  const roles=new Map<THREE.Material,{kind:ExactPresentationRole;opacity:number}>();
  let mode=initialMode;
  const surfaces=new Map<string,THREE.MeshStandardMaterial>(),wires=new Map<string,THREE.LineBasicMaterial>();
  const reusable=new Map<string,{fill?:THREE.BufferGeometry;lines:THREE.BufferGeometry;placement:THREE.Matrix4;chain:boolean}>();
  let count=0,complete=true;
  function style(row:Row,parent?:Style):Style{
    const layer=layers.get(row.layer);
    let hidden=row.mode==="hidden"||!!parent?.hidden,locked=row.mode==="locked"||!!parent?.locked;
    for(let x=layer,n=0;x&&n<64;x=x.parent===null?undefined:layers.get(x.parent),n++){
      hidden||=!x.visible;locked||=x.locked;
    }
    const source=row.material_source;
    if(source==="parent"&&parent)return {hidden,locked,color:parent.color,transparency:parent.transparency};
    const material=materials.get((source==="object"?row.material:layer?.material)??"");
    const color=material?.diffuse??layer?.color??defaultColor;
    return {hidden,locked,color,transparency:Math.max(0,Math.min(1,material?.transparency??color[3]/255))};
  }
  function material(s:Style,fill:boolean,curve=false){
    const {color:[r,g,b],transparency}=s,key=[r,g,b,transparency,curve].join(",");
    const color=new THREE.Color().setRGB(r/255,g/255,b/255,THREE.SRGBColorSpace);
    if(fill){
      let mat=surfaces.get(key);if(mat)return mat;
      mat=surface.clone();mat.color=color;
      roles.set(mat,{kind:"surface",opacity:1-transparency});
      styleExactPresentation(mat,mode,"surface",1-transparency);
      surfaces.set(key,mat);usedMaterial.add(mat);return mat;
    }
    let mat=wires.get(key);if(mat)return mat;
    mat=wire.clone();mat.color=color;
    roles.set(mat,{kind:curve?"curve":"edge",opacity:1-transparency});
    styleExactPresentation(mat,mode,curve?"curve":"edge",1-transparency);
    wires.set(key,mat);usedMaterial.add(mat);return mat;
  }
  function asset(id:string){
    const prior=reusable.get(id);if(prior)return prior;
    const v=views.get(id);if(!v)return;
    const chain="entityId" in v;
    const lines=new THREE.BufferGeometry().setAttribute("position",position(chain?v.positions:v.edges));
    const fill=chain?undefined:new THREE.BufferGeometry()
      .setAttribute("position",position(v.positions)).setAttribute("normal",position(v.normals)).setIndex([...v.indices]);
    usedGeometry.add(lines);if(fill)usedGeometry.add(fill);
    const found={fill,lines,placement:placement(v.placement),chain};reusable.set(id,found);return found;
  }
  function instance(holder:THREE.Group,item:DisplayGraphV2["instances"][number],parent?:Style,depth=0){
    if(++count>budget||depth>32){complete=false;return;}
    const inherited=style(item,parent);if(inherited.hidden)return;
    const def=defs.get(item.definition);if(!def){complete=false;return;}
    const body=new THREE.Group();body.name="Native block "+item.id;body.matrixAutoUpdate=false;
    const t=item.metre_transform;
    body.matrix.set(t[0][0],t[0][1],t[0][2],t[0][3],t[1][0],t[1][1],t[1][2],t[1][3],
      t[2][0],t[2][1],t[2][2],t[2][3],0,0,0,1);
    holder.add(body);
    for(const id of def.members){
      const child=instances.get(id);if(child){instance(body,child,inherited,depth+1);continue;}
      if(++count>budget){complete=false;return;}
      const member=objects.get(id);if(!member){complete=false;continue;}
      const appearance=style(member,inherited);if(appearance.hidden)continue;
      const geo=asset(id);if(!geo){complete=false;continue;}
      const local=new THREE.Group();local.matrixAutoUpdate=false;local.matrix.copy(geo.placement);body.add(local);
      if(geo.fill){
        const mesh=new THREE.Mesh(geo.fill,material(appearance,true));local.add(mesh);occluders.push(mesh);
      }
      local.add(geo.chain?new THREE.Line(geo.lines,material(appearance,false,true)):new THREE.LineSegments(geo.lines,material(appearance,false)));
    }
  }
  for(const item of graph.instances)if(item.owner.kind==="model")instance(root,item);
  return {root,occluders,complete,
    modelStyle:(entityId:string)=>{const row=owners.get(entityId);return row?style(row):undefined;},
    material,
    setMode:(next:DisplayMode)=>{
      mode=next;
      for(const [mat,{kind,opacity}] of roles){
        if(mat instanceof THREE.MeshStandardMaterial)mat.roughness=next==="rendered"?.42:.75;
        styleExactPresentation(mat,mode,kind,opacity);
      }
    },
    setClipping:(planes:THREE.Plane[])=>{for(const mat of usedMaterial){mat.clippingPlanes=planes;mat.needsUpdate=true;}},
    dispose:()=>{root.removeFromParent();for(const g of usedGeometry)g.dispose();for(const m of usedMaterial)m.dispose();},
  };
}
