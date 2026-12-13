import { expect, it } from "vitest";
import { explicitExtrusionHeight } from "../rhino/extrusionDistance";
import { applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession } from "../rhino/interactive";
import type { CurveData, TriMeshData } from "../types/blueprint";

const grid: CurveData = {id:"plaza",kind:"Polyline",closed:true,points:[
  {x:0,y:0,z:2},{x:6,y:0,z:2},{x:6,y:3,z:2},{x:0,y:3,z:2},
]};

function checkShell(m: TriMeshData) {
  const subtract = (a:number[],b:number[])=>a.map((v,i)=>v-b[i]);
  const cross = (a:number[],b:number[])=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
  const dot = (a:number[],b:number[])=>a.reduce((s,v,i)=>s+v*b[i],0);
  let volume=0;
  const incidence=new Map<string,number[]>();
  for (let j=0;j<m.indices.length;j+=3) {
    const [a,b,c]=m.indices.slice(j,j+3).map(i=>m.positions[i]);
    const face=cross(subtract(b,a),subtract(c,a));
    expect(dot(face,m.normals[m.indices[j]])).toBeGreaterThan(0);
    volume+=dot(a,cross(b,c))/6;
    for (const [u,v] of [[a,b],[b,c],[c,a]]) {
      const from=u.join(","),to=v.join(",");
      const key=[from,to].sort().join(":");
      incidence.set(key,[...(incidence.get(key)??[]),from<to?1:-1]);
    }
  }
  for (const signs of incidence.values()) expect(signs.sort()).toEqual([-1,1]);
  expect(volume).toBeCloseTo(2.7,10);
}

it.each([[1,false],[-1,false],[1,true],[-1,true]] as const)(
  "keeps the 6×3 m shell consistently oriented: sign %s, reverse %s", (sign,reverse)=>{
    const curve=structuredClone(grid);
    if(reverse) curve.points.reverse();
    const snapshot=structuredClone(curve);
    const session=startInteractiveSession("ExtrudeCrv",{},[],curve);
    const cursor:[number,number,number]=[0,0,2+sign*0.15];
    const preview=computeInteractivePreview(session,cursor,[]);
    const result=applyInteractiveTextInput(session,"150mm",cursor,"Grid",[],"mm");
    checkShell(result.newMeshes![0]);
    expect(preview.meshes[0].positions).toEqual(result.newMeshes![0].positions);
    expect(curve).toEqual(snapshot);
    expect(result.logMessage).toContain(sign>0?"0.15 m":"-0.15 m");
    expect(preview.dimensionLabel).toContain(sign>0?"0.15 m":"-0.15 m");
  });

it("parses inline distances in document units, including separated suffixes, without parseFloat fallbacks",()=>{
  expect(explicitExtrusionHeight("Height=150mm","m")).toBe(0.15);
  expect(explicitExtrusionHeight("Height=150","mm")).toBe(0.15);
  expect(explicitExtrusionHeight("-150 mm","m")).toBe(-0.15);
  expect(explicitExtrusionHeight("Distance = 0.15 m","mm")).toBe(0.15);
  for(const args of ["0","Height=150bad","H=Infinity","Height=1e309m","Height=0.1 Height=5"]) {
    expect(explicitExtrusionHeight(args,"mm")).toBeNull();
  }
});
