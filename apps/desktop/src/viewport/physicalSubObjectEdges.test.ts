import { describe, expect, it } from "vitest";
import { extrudeCurveMesh, makeBox } from "../core/geometry/meshBuilders";
import { makeRectangleSurface } from "../core/geometry/rectangleSurface";
import type { TriMeshData, Vec3 } from "../types/blueprint";
import { physicalSubObjectEdges } from "./physicalSubObjectEdges";

const ring: Vec3[] = [{x:0,y:0,z:0},{x:4,y:0,z:0},{x:4,y:3,z:0},{x:0,y:3,z:0}];
const box=()=>makeBox(4,3,2,{x:2,y:1.5,z:1});
const extrusion=(height: number, cap: boolean, x=0, points=ring)=>
  extrudeCurveMesh({points,closed:true,kind:"Polyline"},{x,y:0,z:height},cap);

function share(mesh: TriMeshData): TriMeshData {
  const positions: TriMeshData["positions"]=[], indices=new Map<string,number>();
  const remap=mesh.positions.map(p=>{
    const key=p.join(",");
    if (!indices.has(key)) {indices.set(key,positions.length);positions.push(p);}
    return indices.get(key)!;
  });
  return {...mesh,positions,indices:mesh.indices.map(i=>remap[i])};
}

function rotate(mesh: TriMeshData, angles: readonly [number,number,number], offset = [10000.2,25000.2,-112.1]): TriMeshData {
  const [r,p,y]=angles;
  const [cr,sr,cp,sp,cy,sy]=[Math.cos(r),Math.sin(r),Math.cos(p),Math.sin(p),Math.cos(y),Math.sin(y)];
  return {...mesh, positions:mesh.positions.map(([x,y,z])=>{
    const v=y*cr-z*sr,w=y*sr+z*cr,u=x*cp+w*sp;
    return [u*cy-v*sy+offset[0],u*sy+v*cy+offset[1],w*cp-x*sp+offset[2]];
  })};
}

function verifyOriginalEdges(mesh: TriMeshData, axial=false) {
  const old=JSON.stringify(mesh), marked=physicalSubObjectEdges(mesh);
  const sides: [number,number][]=[];
  for(let i=0;i<mesh.indices.length;i+=3) for(let j=0;j<3;j++){
    const x=mesh.indices[i+j],y=mesh.indices[i+((j+1)%3)];
    sides.push([Math.min(x,y),Math.max(x,y)]);
  }
  sides.sort((a,b)=>a[0]-b[0] || a[1]-b[1]);
  const key=(a: readonly number[], b: readonly number[])=>[a.join(","),b.join(",")].sort().join("/");
  expect(marked).toHaveLength(12);
  const unique=new Set<string>();
  for(const {edge:[a,b],a:p,b:q} of marked){
    expect(p).toEqual(mesh.positions[a]);expect(q).toEqual(mesh.positions[b]);
    if (axial) expect(p.filter((v,i)=>v!==q[i])).toHaveLength(1);
    const k=key(p,q);unique.add(k);
    expect(sides.find(([x,y])=>key(mesh.positions[x],mesh.positions[y])===k)).toEqual([a,b]);
  }
  expect(unique.size).toBe(12);
  expect(JSON.stringify(mesh)).toBe(old);
  return marked.map(x=>x.edge);
}

describe("certified physical subobject edges",()=>{
  it("selects 12 true original box edges for shared or duplicated indices, not declared diagonals",()=>{
    const mesh=box();mesh.edges=[[0,0,0],[4,3,0]];
    verifyOriginalEdges(mesh,true);verifyOriginalEdges(share(mesh),true);
    verifyOriginalEdges(makeBox(.25,.5,.75,{x:1e9+.125,y:-1e9+.25,z:21.125}),true);
  });
  it("certifies uncapped rectangular sides along all three axes and signed heights",()=>{
    for(const h of [-2,2]){
      const xy=extrusion(h,false);
      const yz=extrudeCurveMesh({points:ring.map(({x,y})=>({x:0,y:x,z:y})),closed:true,kind:"Polyline"},{x:h,y:0,z:0},false);
      const zx=extrudeCurveMesh({points:ring.map(({x,y})=>({x:y,y:0,z:x})),closed:true,kind:"Polyline"},{x:0,y:h,z:0},false);
      for(const m of [xy,yz,zx]){verifyOriginalEdges(m,true);verifyOriginalEdges(share(m),true);}
    }
  });
  it("preserves exact edge identities when a real box or open shell is rotated at survey scale",()=>{
    for(const m of [box(),share(box()),extrusion(2,false),share(extrusion(-2,false))]){
      const ids=verifyOriginalEdges(m,true);
      for(const angles of [[0,0,.71],[.33,-.48,1.63],[-1.3,.7,.4]] as const)
        expect(verifyOriginalEdges(rotate(m,angles))).toEqual(ids);
    }
  });
  it("certifies actual center-fan extrusions in both height directions and with caps listed first",()=>{
    for(const h of [-2,2]){
      const raw=extrusion(h,true);expect(raw.indices).toHaveLength(48);
      for(const m of [raw,share(raw)]){
        const ids=verifyOriginalEdges(m,true);
        const capsFirst={...m,indices:[...m.indices.slice(24),...m.indices.slice(0,24)]};
        expect(verifyOriginalEdges(rotate(capsFirst,[.33,-.48,1.63]))).toEqual(ids);
        expect(physicalSubObjectEdges(m).every(({a,b})=>[a,b].every(p=>p[0]!==2&&p[1]!==1.5))).toBe(true);
      }
    }
  });
  it("rejects false walls, planarity, winding breaks, skipped faces and cracked duplicates",()=>{
    const mesh=box();
    const adjacent={...mesh,indices:mesh.indices.filter((_,i)=>(i<6||i>=12)&&(i<18||i>=24))};
    const warped=rotate(box(),[.33,-.48,1.63]);warped.positions[0][0]+=1e-12;
    const film={...mesh,positions:mesh.positions.map(([x,y,z]):[number,number,number]=>[x+z/2,y+z/8,0])};
    const reversed=extrusion(2,false); [reversed.indices[0],reversed.indices[1]]=[reversed.indices[1],reversed.indices[0]];
    for(const fake of [makeRectangleSurface(ring)!,adjacent,warped,rotate(film,[.33,-.48,1.63]),reversed,
      rotate(extrusion(2,false,1e-7),[.33,-.48,1.63]),{...mesh,indices:[-1,...mesh.indices.slice(1)]}])
      expect(physicalSubObjectEdges(fake)).toEqual([]);
  });
  it("rejects off-center, raised or duplicate cap triangles instead of selecting spokes",()=>{
    const raw=extrusion(2,true);
    const shift=(dx:number,dz:number)=>({...raw,positions:raw.positions.map(([x,y,z]):[number,number,number]=>
      x===2&&y===1.5&&z===2?[x+dx,y,z+dz]:[x,y,z])});
    const double={...raw,indices:[...raw.indices.slice(0,45),...raw.indices.slice(42,45)]};
    for(const bad of [shift(.01,0),shift(0,.01),double]){
      expect(physicalSubObjectEdges(bad)).toEqual([]);
      expect(physicalSubObjectEdges(rotate(bad,[.2,.7,-.3]))).toEqual([]);
    }
  });
});
