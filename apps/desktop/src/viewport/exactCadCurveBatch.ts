import * as THREE from "three";

const MIN_CURVES=512;
const TILE=16; // local metre origins keep Float32 offsets precise at survey coordinates
const MAX_DISPLAY_DRIFT=1e-6;
type Tile={origin:THREE.Vector3;material:THREE.LineBasicMaterial;rows:{wire:THREE.Line;xyz:number[]}[]};

/** Native display-only cache. Originals remain direct pick targets. The
 * parent is swapped only while Three submits the frame; no geometry or
 * ownership in the native ledger is touched. */
export class ExactCadCurveBatch {
  #dirty=true;
  #drawChildren?:THREE.Object3D[];
  #proxies:THREE.LineSegments[]=[];
  constructor(private readonly group:THREE.Group) {
    group.addEventListener("childadded",()=>this.invalidate());
    group.addEventListener("childremoved",()=>this.invalidate());
  }
  invalidate(){this.#dirty=true;}
  dispose(){
    for(const line of this.#proxies){line.parent=null;line.geometry.dispose();}
    this.#proxies=[];
    this.#drawChildren=undefined;
    this.#dirty=true;
  }
  #prepare(wires:readonly THREE.Line[]){
    this.dispose();
    this.#dirty=false;
    if(wires.length<MIN_CURVES)return;

    const byMaterial=new Map<THREE.LineBasicMaterial,Map<string,Tile>>();
    for(const wire of wires){
      const m=wire.material,g=wire.geometry,p=g.getAttribute("position");
      if(!wire.visible||wire.parent!==this.group||!(m instanceof THREE.LineBasicMaterial)||
        !m.visible||m.transparent||m.opacity!==1||!m.colorWrite||!m.depthWrite||!m.depthTest||
        m.vertexColors||m.clippingPlanes?.length||wire.renderOrder||wire.layers.mask!==1||
        wire.castShadow||wire.receiveShadow||!wire.frustumCulled||g.index||
        !wire.quaternion.equals(new THREE.Quaternion())||!wire.scale.equals(new THREE.Vector3(1,1,1))||
        !(p instanceof THREE.BufferAttribute)||p.itemSize!==3||p.count<2||
        g.drawRange.start!==0||g.drawRange.count!==Infinity||wire instanceof THREE.LineLoop)continue;
      const origin=new THREE.Vector3(
        Math.floor(wire.position.x/TILE)*TILE,Math.floor(wire.position.y/TILE)*TILE,Math.floor(wire.position.z/TILE)*TILE);
      const offset=wire.position.clone().sub(origin);
      const xyz:number[]=[];
      const append=(i:number)=>{
        for(const n of [p.getX(i)+offset.x,p.getY(i)+offset.y,p.getZ(i)+offset.z]){
          const f=Math.fround(n);
          if(!Number.isFinite(n)||Math.abs(f-n)>MAX_DISPLAY_DRIFT)return false;
          xyz.push(f);
        }
        return true;
      };
      let ok=true;
      const stride=wire instanceof THREE.LineSegments?2:1;
      for(let i=0;i+1<p.count;i+=stride){
        if(!append(i)||!append(i+1)){ok=false;break;}
      }
      if(!ok||!xyz.length)continue;
      let tiles=byMaterial.get(m);
      if(!tiles)byMaterial.set(m,tiles=new Map());
      const key=origin.toArray().join(",");
      let tile=tiles.get(key);
      if(!tile)tiles.set(key,tile={origin,material:m,rows:[]});
      tile.rows.push({wire,xyz});
    }
    const replaced=new Set<THREE.Line>();
    for(const tiles of byMaterial.values())for(const tile of tiles.values()){
      if(tile.rows.length<2)continue;
      const xyz=new Float32Array(tile.rows.reduce((sum,row)=>sum+row.xyz.length,0));
      let at=0;
      for(const {wire,xyz:row} of tile.rows){
        replaced.add(wire);xyz.set(row,at);at+=row.length;
      }
      const geometry=new THREE.BufferGeometry();
      geometry.setAttribute("position",new THREE.BufferAttribute(xyz,3));
      geometry.computeBoundingSphere();
      const line=new THREE.LineSegments(geometry,tile.material);
      line.position.copy(tile.origin);
      line.name="exact-cad-curve-display-batch";
      line.parent=this.group;
      this.#proxies.push(line);
    }
    if(this.#proxies.length)this.#drawChildren=[
      ...this.group.children.filter(child=>!replaced.has(child as THREE.Line)),...this.#proxies,
    ];
  }
  render<T>(wires:()=>readonly THREE.Line[],draw:()=>T):T{
    if(this.#dirty)this.#prepare(wires());
    if(!this.#drawChildren)return draw();
    const children=this.group.children;
    this.group.children=this.#drawChildren;
    try{return draw();}
    finally{this.group.children=children;}
  }
}
