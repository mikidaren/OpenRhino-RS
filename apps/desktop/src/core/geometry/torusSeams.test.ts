import {it,expect} from "vitest";
import {makeTorus} from "./meshBuilders";
import {hasClosedTriangleShell} from "../meshVolumeGate";
import {computeMeshStats} from "./localOps";

it("samples both torus seams exactly while retaining individual triangle corners",()=>{
  for(const [u,v] of [[32,16],[27,13]] as const){
    const mesh=makeTorus(6,1,u,v,{x:0,y:0,z:0});
    expect(mesh.indices).toHaveLength(6*u*v);
    expect(mesh.positions).toHaveLength(6*u*v);
    expect(mesh.normals).toHaveLength(6*u*v);
    const vertices=new Map<string,string>();
    mesh.positions.forEach((p,i)=>{
      const k=p.join(","), n=mesh.normals[i]!.join(",");
      if(vertices.has(k) && vertices.get(k)!==n) throw Error("Split torus normal");
      vertices.set(k,n);
    });
    expect(vertices.size).toBe(u*v);
    expect(hasClosedTriangleShell(mesh)).toBe(true);
    const expected=6*u*v*Math.sin(2*Math.PI/u)*Math.sin(2*Math.PI/v)/2;
    expect(Math.abs(computeMeshStats(mesh).volume)).toBeCloseTo(expected,8);
    expect(mesh.edges[0]).toEqual(mesh.edges[4*u-3]);
    expect(mesh.edges[4*u]).toEqual(mesh.edges[4*u+2*v-1]);
  }
});
