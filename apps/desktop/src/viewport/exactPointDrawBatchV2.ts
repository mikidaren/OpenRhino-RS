import * as T from "three";

type Row={source:T.Points;id:string;position:T.Vector3;geometry:T.BufferGeometry;material:T.PointsMaterial;color:T.Color;
  size:number;sizeAttenuation:boolean;depthFunc:T.DepthModes;toneMapped:boolean;fog:boolean;layerMask:number;renderOrder:number;frustumCulled:boolean};
type CachedChildren={members:T.Object3D[];draw:T.Object3D[]};
type Tile={anchor:T.Vector3;material:T.PointsMaterial;rows:Row[]};
const TILE=1024;
const CAP=65536;
const opaqueMarker=(m:T.PointsMaterial)=>m.visible&&!m.transparent&&m.opacity===1&&m.colorWrite&&m.depthWrite&&m.depthTest&&
  !m.map&&!m.alphaMap&&!m.vertexColors&&!m.clippingPlanes?.length;
const knownPoint=(p:T.Points):p is T.Points<T.BufferGeometry,T.PointsMaterial>=>{
  const m=p.material,a=p.geometry.getAttribute("position");
  return m instanceof T.PointsMaterial&&p.matrixAutoUpdate&&p.visible&&opaqueMarker(m)&&a?.count===1&&a.getX(0)===0&&a.getY(0)===0&&a.getZ(0)===0;
};

/** Exact native survey points remain individual editable/pickable residents.
 * During paint only, opaque identical marker styles use anchored geometry
 * containing every original point. No proxy can mint a native point pick. */
export class ExactPointDrawBatchV2{
  #dirty=true;
  #drawObjects:T.Points[]=[];
  #replaced=new Set<T.Object3D>();
  #rows:Row[]=[];
  #drawChildren=new WeakMap<T.Object3D[],CachedChildren>();
  constructor(private readonly parent:T.Group){}
  invalidate(){this.#dirty=true;}
  dispose(){
    for(const obj of this.#drawObjects){obj.parent=null;obj.geometry.dispose();}
    this.#drawObjects=[];this.#replaced.clear();this.#rows=[];this.#drawChildren=new WeakMap();this.#dirty=true;
  }
  #prepare(get:()=>Iterable<{object:T.Points;cache:{entityId:string}}>){
    this.dispose();this.#dirty=false;
    const tiles=new Map<string,Tile[]>();
    for(const {object:source,cache} of get()){
      if(source.parent!==this.parent||!knownPoint(source))continue;
      const p=source.position,m=source.material;
      const anchor=new T.Vector3(...p.toArray().map(n=>Math.round(n/TILE)*TILE) as [number,number,number]);
      const local=p.clone().sub(anchor);
      if(!local.toArray().every(n=>Number.isFinite(n)&&Math.abs(Math.fround(n)-n)<=1e-3))continue;
      const key=[...anchor.toArray(),m.color.r,m.color.g,m.color.b,m.size,m.sizeAttenuation,m.depthFunc,m.toneMapped,m.fog,source.layers.mask,source.renderOrder,source.frustumCulled].join(":");
      let chunks=tiles.get(key);if(!chunks){chunks=[];tiles.set(key,chunks);}
      let tile=chunks[chunks.length-1];if(!tile||tile.rows.length===CAP){tile={anchor,material:m,rows:[]};chunks.push(tile);}
      tile.rows.push({source,id:cache.entityId,position:p.clone(),geometry:source.geometry,material:m,color:m.color.clone(),
        size:m.size,sizeAttenuation:m.sizeAttenuation,depthFunc:m.depthFunc,toneMapped:m.toneMapped,fog:m.fog,
        layerMask:source.layers.mask,renderOrder:source.renderOrder,frustumCulled:source.frustumCulled});
    }
    for(const chunks of tiles.values())for(const {anchor,material,rows} of chunks){
      if(rows.length<2)continue;
      const xyz=new Float32Array(rows.length*3);
      for(let i=0;i<rows.length;i++){
        const r=rows[i];xyz.set([r.position.x-anchor.x,r.position.y-anchor.y,r.position.z-anchor.z],3*i);
        this.#replaced.add(r.source);this.#rows.push(r);
      }
      const geometry=new T.BufferGeometry().setAttribute("position",new T.BufferAttribute(xyz,3));geometry.computeBoundingSphere();
      const proxy=new T.Points(geometry,material);proxy.name="native-exact-point-batch";
      proxy.userData.exactPointSources=Object.freeze(rows.map(r=>r.id));proxy.position.copy(anchor);
      proxy.layers.mask=rows[0].layerMask;proxy.renderOrder=rows[0].renderOrder;proxy.frustumCulled=rows[0].frustumCulled;
      proxy.parent=this.parent;proxy.raycast=()=>{};this.#drawObjects.push(proxy);
    }
  }
  render<TOutput>(get:()=>Iterable<{object:T.Points;cache:{entityId:string}}>,draw:()=>TOutput):TOutput{
    if(this.#dirty)this.#prepare(get);
    if(!this.#drawObjects.length)return draw();
    // Editing can transiently move or hide an original ahead of a native read.
    // Use the live original geometry until the authoritative refresh arrives.
    for(const r of this.#rows){
      const {source:s,material:m}=r;
      if(s.parent!==this.parent||!s.visible||!s.matrixAutoUpdate||s.geometry!==r.geometry||!s.position.equals(r.position)||s.material!==m||
        !opaqueMarker(m)||!m.color.equals(r.color)||m.size!==r.size||m.sizeAttenuation!==r.sizeAttenuation||m.depthFunc!==r.depthFunc||
        m.toneMapped!==r.toneMapped||m.fog!==r.fog||s.layers.mask!==r.layerMask||s.renderOrder!==r.renderOrder||s.frustumCulled!==r.frustumCulled)return draw();
    }
    const originals=this.parent.children;
    let cached=this.#drawChildren.get(originals);
    // Three mutates children in place on add/remove/reorder; preserve actual
    // mixed nonpoint overlays even when native point data did not refresh.
    if(!cached||cached.members.length!==originals.length||originals.some((o,i)=>o!==cached!.members[i])){
      cached={members:[...originals],draw:[...originals.filter(o=>!this.#replaced.has(o)),...this.#drawObjects]};this.#drawChildren.set(originals,cached);
    }
    this.parent.children=cached.draw;try{return draw();}finally{this.parent.children=originals;}
  }
}
