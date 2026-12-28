import * as THREE from "three";
import type {KernelCurveRenderCacheV2} from "../app/kernelReadProjectionV2";

type Row={wire:THREE.Line;cache:KernelCurveRenderCacheV2};

// Keep an indexed display strip per set of unchanged members. The line
// indices stop at each curve boundary, never connecting adjacent entities.
function pack(rows:Row[],material:THREE.Material){
  let vertices=0;
  for(const row of rows)vertices+=row.cache.positions.length;
  const xyz=new Float32Array(3*vertices);
  const pairs=new Uint32Array(2*(vertices-rows.length));
  const origin=rows[0].wire.position;
  let v=0,k=0;
  for(const {cache,wire} of rows){
    const dx=wire.position.x-origin.x,dy=wire.position.y-origin.y,dz=wire.position.z-origin.z;
    const first=v;
    for(const p of cache.positions){
      xyz[3*v]=p[0]+dx;xyz[3*v+1]=p[1]+dy;xyz[3*v+2]=p[2]+dz;
      if(v!==first){pairs[k++]=v-1;pairs[k++]=v;}
      v++;
    }
  }
  const geometry=new THREE.BufferGeometry();
  geometry.setAttribute("position",new THREE.BufferAttribute(xyz,3));
  geometry.setIndex(new THREE.BufferAttribute(pairs,1));
  const lines=new THREE.LineSegments(geometry,material);
  lines.position.copy(origin);
  lines.visible=false;
  return lines;
}

/** Visible only inside the synchronous renderer call. Picks, grips and
 * snapping still refer to the individual resident, never this display. */
export class PencilCurveBatch {
  private members:Row[]=[];
  private lines?:THREE.LineSegments;
  constructor(private group:THREE.Group,private material:THREE.Material){}
  sync(rows:Row[]){
    const sampled=rows.filter(r=>r.cache.representation!=="line"&&r.wire.material===this.material&&r.wire.visible);
    if(sampled.length===this.members.length&&sampled.every((r,i)=>r.cache===this.members[i].cache&&r.wire===this.members[i].wire))return;
    this.dispose();
    this.members=sampled.map(({wire,cache})=>({wire,cache}));
  }
  draw(render:()=>void){
    if(this.members.length<2)return render();
    const origin=this.members[0].wire.position;
    for(const {wire,cache} of this.members){
      const p=cache.placement.origin;
      if(!wire.visible||wire.material!==this.material||wire.position.x!==p.x||wire.position.y!==p.y||wire.position.z!==p.z)return render();
      // Preserve the precision of individually anchored survey data. A
      // translation must fit the same float exponent as the local extent.
      if(!wire.geometry.boundingSphere)wire.geometry.computeBoundingSphere();
      if(wire.position.distanceTo(origin)>wire.geometry.boundingSphere!.radius*2)return render();
    }
    if(!this.lines){
      this.lines=pack(this.members,this.material);
      this.group.add(this.lines);
    }
    for(const {wire} of this.members)wire.visible=false;
    this.lines.visible=true;
    try{render();}finally{
      this.lines.visible=false;
      for(const {wire} of this.members)wire.visible=true;
    }
  }
  dispose(){
    this.lines?.removeFromParent();
    this.lines?.geometry.dispose();
    this.lines=undefined;
    this.members=[];
  }
}
