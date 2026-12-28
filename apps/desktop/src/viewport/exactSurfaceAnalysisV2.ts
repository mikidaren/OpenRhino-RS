import * as THREE from "three";
import {readNativeSurfaceCurvatureV2,type NativeSurfaceCurvatureV2,type PrincipalCurvatureV2} from "../app/kernelSurfaceCurvatureV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import type {DisplayMode} from "../types/blueprint";
import {createAnalysisMaterial} from "./analysisModes";

type CurvatureMode="curvature-gaussian"|"curvature-mean"|"curvature-minimum"|"curvature-maximum";
function curvatureMode(mode:DisplayMode):mode is CurvatureMode{
  return mode==="curvature-gaussian"||mode==="curvature-mean"||mode==="curvature-minimum"||mode==="curvature-maximum";
}
type Resident={cache:KernelRenderCacheV2;surface:THREE.Mesh};
function metric([lo,hi]:PrincipalCurvatureV2,mode:CurvatureMode){
  switch(mode){
    case "curvature-gaussian":return lo*hi;
    case "curvature-mean":return (lo+hi)/2;
    case "curvature-minimum":return lo;
    case "curvature-maximum":return hi;
  }
}

function curvatureGeometry(source:THREE.BufferGeometry, data:NativeSurfaceCurvatureV2,mode:CurvatureMode){
  const positions=source.getAttribute("position"),srcIndex=source.getIndex();
  if(!(positions instanceof THREE.BufferAttribute)||!srcIndex)return;
  const rgb=new Float32Array(positions.count*3);
  const uniform=typeof data[0]==="number";
  const baseline=new THREE.Color(0xf1f5f9),negative=new THREE.Color(0x1664df),positive=new THREE.Color(0xe54816),scratch=new THREE.Color();
  const known=new Uint8Array(positions.count);
  for(let i=0;i<positions.count;i++){
    const row=uniform?data as PrincipalCurvatureV2:(data as readonly (PrincipalCurvatureV2|null)[])[i];
    if(!row)continue;
    const value=metric(row,mode);
    const scale=Math.abs(Math.atan(value))*2/Math.PI;
    scratch.copy(baseline).lerp(value<0?negative:positive,scale).toArray(rgb,i*3);
    known[i]=1;
  }
  // Share CPU array values, not Three's GPU attribute identities: retiring
  // an analysis overlay must not evict the resident's rendered buffers.
  const geometry=new THREE.BufferGeometry()
    .setAttribute("position",new THREE.BufferAttribute(positions.array,3))
    .setAttribute("color",new THREE.BufferAttribute(rgb,3));
  if(known.every(Boolean))geometry.setIndex(new THREE.BufferAttribute(srcIndex.array,1));
  else{
    // No synthesized color on unsupported/singular samples.
    const indices:number[]=[];
    for(let i=0;i<srcIndex.count;i+=3){
      const a=srcIndex.getX(i),b=srcIndex.getX(i+1),c=srcIndex.getX(i+2);
      if(known[a]&&known[b]&&known[c])indices.push(a,b,c);
    }
    if(!indices.length){geometry.dispose();return;}
    geometry.setIndex(indices);
  }
  geometry.boundingSphere=source.boundingSphere;
  return geometry;
}

/** Analysis paints a render-only child of each exact resident, keeping its
 * original mesh, native hit authority, visibility and material unchanged. */
export class ExactSurfaceAnalysisV2 {
  #mode:DisplayMode="shaded";
  #view?:KernelReadProjectionV2;
  #rows:readonly Resident[]=[];
  #planes:THREE.Plane[]|null=null;
  #pending?:AbortController;
  #data?:ReadonlyMap<string,NativeSurfaceCurvatureV2>;
  #overlays:{mesh:THREE.Mesh;ownsGeometry:boolean}[]=[];
  #material?:THREE.Material;
  #suppressed=new Set<THREE.Mesh>();

  constructor(private readonly onPaint?:()=>void){}

  sync(mode:DisplayMode,view:KernelReadProjectionV2|undefined,rows:Iterable<Resident>){
    const changed=view!==this.#view;
    if(changed||!curvatureMode(mode)){
      this.#pending?.abort();
      this.#pending=undefined;
    }
    if(changed)this.#data=undefined;
    this.#mode=mode;this.#view=view;
    if(mode!=="zebra"&&!curvatureMode(mode)){
      this.#rows=[];this.#clear();return;
    }
    this.#rows=[...rows];
    this.#paint();
    if(!view||!curvatureMode(mode)||this.#data||this.#pending||!this.#rows.length)return;
    const abort=this.#pending=new AbortController();
    void readNativeSurfaceCurvatureV2(view,this.#rows.map(row=>row.cache.bodyId),abort.signal)
      .then(result=>{
        if(this.#pending!==abort||abort.signal.aborted||this.#view!==view)return;
        this.#pending=undefined;
        this.#data=result;this.#paint();this.onPaint?.();
      },()=>{
        if(this.#pending===abort)this.#pending=undefined;
      });
  }
  clipping(planes:THREE.Plane[]){
    this.#planes=planes;
    if(this.#material)this.#material.clippingPlanes=planes;
  }
  suppress(surface:THREE.Mesh){
    this.#suppressed.add(surface);
    for(const {mesh} of this.#overlays)if(mesh.parent===surface)mesh.visible=false;
    return ()=>{
      this.#suppressed.delete(surface);
      for(const {mesh} of this.#overlays)if(mesh.parent===surface)mesh.visible=true;
    };
  }
  #clear(){
    for(const {mesh,ownsGeometry} of this.#overlays){
      mesh.removeFromParent();
      if(ownsGeometry)mesh.geometry.dispose();
    }
    this.#overlays=[];
    this.#material?.dispose();this.#material=undefined;
  }
  #paint(){
    this.#clear();
    const mode=this.#mode;
    const zebra=mode==="zebra";
    if(!zebra&&(!curvatureMode(mode)||!this.#data?.size))return;
    const material=this.#material=zebra?createAnalysisMaterial("zebra"):
      new THREE.MeshBasicMaterial({vertexColors:true,side:THREE.DoubleSide});
    material.polygonOffset=true;
    material.polygonOffsetFactor=-1;
    material.polygonOffsetUnits=-1;
    material.clippingPlanes=this.#planes;
    for(const {cache,surface} of this.#rows){
      const data=this.#data?.get(cache.bodyId);
      const geometry=zebra?surface.geometry:
        data&&curvatureMode(mode)?curvatureGeometry(surface.geometry,data,mode):undefined;
      if(!geometry)continue;
      const mesh=new THREE.Mesh(geometry,material);
      mesh.name=zebra?"native-zebra-analysis":"native-curvature-analysis";
      mesh.visible=!this.#suppressed.has(surface);
      mesh.raycast=()=>{}; // derive no new selectable object
      surface.add(mesh);
      this.#overlays.push({mesh,ownsGeometry:!zebra});
    }
  }
}
