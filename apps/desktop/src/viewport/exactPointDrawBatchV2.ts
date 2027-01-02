import * as T from "three";

type Row={source:T.Points;id:string;position:T.Vector3;material:T.PointsMaterial;color:T.Color};
type Tile={anchor:T.Vector3;material:T.PointsMaterial;rows:Row[]};
const TILE=1024;
const CAP=65536;
const knownPoint=(p:T.Points):p is T.Points<T.BufferGeometry,T.PointsMaterial>=>{
  const m=p.material,a=p.geometry.getAttribute("position");
  return m instanceof T.PointsMaterial&&p.matrixAutoUpdate&&p.visible&&m.visible&&!m.transparent&&m.opacity===1&&m.colorWrite&&m.depthWrite&&m.depthTest&&
    !m.map&&!m.alphaMap&&!m.vertexColors&&!m.clippingPlanes?.length&&a?.count===1&&a.getX(0)===0&&a.getY(0)===0&&a.getZ(0)===0;
};

/** Exact native survey points remain individual editable/pickable residents.
 * During paint only, opaque identical marker styles use anchored geometry
 * containing every original point. No proxy can mint a native point pick. */
export class ExactPointDrawBatchV2{
  #dirty=true;
  #drawObjects:T.Points[]=[];
  #replaced=new Set<T.Object3D>();
  #rows:Row[]=[];
  #drawChildren=new WeakMap<T.Object3D[],T.Object3D[]>();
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
      const key=[...anchor.toArray(),m.color.r,m.color.g,m.color.b,m.size,m.sizeAttenuation,m.depthFunc,m.toneMapped,m.fog,source.layers.mask,source.renderOrder].join(":");
      let chunks=tiles.get(key);if(!chunks){chunks=[];tiles.set(key,chunks);}
      let tile=chunks[chunks.length-1];if(!tile||tile.rows.length===CAP){tile={anchor,material:m,rows:[]};chunks.push(tile);}
      tile.rows.push({source,id:cache.entityId,position:p.clone(),material:m,color:m.color.clone()});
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
      proxy.layers.mask=rows[0].source.layers.mask;proxy.renderOrder=rows[0].source.renderOrder;
      proxy.parent=this.parent;proxy.raycast=()=>{};this.#drawObjects.push(proxy);
    }
  }
  render<TOutput>(get:()=>Iterable<{object:T.Points;cache:{entityId:string}}>,draw:()=>TOutput):TOutput{
    if(this.#dirty)this.#prepare(get);
    if(!this.#drawObjects.length)return draw();
    // Editing can transiently move or hide an original ahead of a native read.
    // Use the live original geometry until the authoritative refresh arrives.
    for(const r of this.#rows)if(r.source.parent!==this.parent||!knownPoint(r.source)||!r.source.position.equals(r.position)||
      r.source.material!==r.material||!r.material.color.equals(r.color))return draw();
    const originals=this.parent.children;
    let children=this.#drawChildren.get(originals);if(!children){children=[...originals.filter(o=>!this.#replaced.has(o)),...this.#drawObjects];this.#drawChildren.set(originals,children);}
    this.parent.children=children;try{return draw();}finally{this.parent.children=originals;}
  }
}
