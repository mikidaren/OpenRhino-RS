import {it,expect} from "vitest";
import {createSubDPlaneCage as plane,subdCageToMesh,type SubDCage} from "../core/geometry/subd";
import {seamCurves,type SubDSeamEdge as Edge} from "../core/geometry/subdSeams";
import {matchSubDEdges} from "../core/geometry/matchSubDEdges";
import {boundaryCurtain} from "../core/geometry/subdBoundaryCurtain";
import {serializeOpenRhinoProjectStrict,deserializeOpenRhinoProject} from "../core/projectIO";

function reopen(a:SubDCage,b:SubDCage){
  const subdCages=[{meshId:"shell",cage:a},{meshId:"curtain",cage:b}];
  const meshes=subdCages.map(({meshId,cage})=>subdCageToMesh(cage,meshId));
  const json=serializeOpenRhinoProjectStrict({meshes,subdCages});
  const loaded=deserializeOpenRhinoProject(json);
  if (!loaded.ok) throw Error(loaded.error);
  expect(loaded.project.subdCages).toHaveLength(2);
  return loaded.project.subdCages!.map(x=>x.cage);
}
function samples(c:SubDCage,e:readonly Edge[]){
  return seamCurves(c,e).flatMap(({points},i)=>{
    if(e[i][0]>e[i][1]) points.reverse();
    return points.slice(i?1:0);
  });
}
function ring(){
 const s=plane(12,12,3,3,[0,0,7]);
 s.faces.splice(4,1);
 s.vertices[5][2]=5.3;
 s.vertices[10][2]=8.1;
 return s;
}
const loop=[[5,6],[10,9],[9,5],[6,10]] as const;

it("quantifies the gap from open-chain endpoint neighbors even with coincident controls",()=>{
 const shell=plane(8,4,1,1,[0,0,8]);
 const wall=plane(8,4,1,1);
 wall.vertices=[[-4,-2,8],[4,-2,8],[-4,-2,0],[4,-2,0]];
 const [a,b]=reopen(shell,wall);
 const result=matchSubDEdges(a,[[0,1]],b,[[0,1]]);
 expect(result.cage.vertices.slice(0,2)).toEqual(b.vertices.slice(0,2));
 expect(result.sample?.maxGap).toBeCloseTo(Math.hypot(4,8)*5/32,10);
 console.log("matched controls, open-chain residual",result.sample);
});
it("uses the actual open edge descendants and strict file roundtrip without re-smoothing",()=>{
 const s=ring(), before=structuredClone(s);
 const r=boundaryCurtain(s,[[10,6],[5,6]],"displayPanels",p=>p[0]/4);
 expect(r.samples).toBe(9);
 expect(r.maxGap).toBe(0);
 const [a,b]=reopen(s,r.cage);
 expect(samples(a,r.path)).toEqual(samples(b,r.rim));
 expect(b.faces.length).toBe(8);
 expect(s).toEqual(before);
 s.vertices[5][2]++;
 expect(samples(s,r.path)).not.toEqual(samples(b,r.rim));
 expect(r.linked).toBe(false);
});
it("preserves closed naked loops after reopening at all matching display levels",()=>{
 const r=boundaryCurtain(ring(),loop,"smoothLoop",0);
 const [a,b]=reopen(ring(),r.cage);
 expect(b.faces).toHaveLength(4);
 for(let level=0;level<=4;level++){
   a.level=b.level=level;
   expect(samples(a,r.path)).toEqual(samples(b,r.rim));
 }
});
it("rejects unrelated edges, unsafe sharpness and bad elevations",()=>{
 const s=ring();
 expect(()=>boundaryCurtain(s,[[5,6]],"smoothLoop",0)).toThrow(/closed/);
 expect(()=>boundaryCurtain(s,[[5,6],[10,9]],"displayPanels",0)).toThrow();
 expect(()=>boundaryCurtain(s,[[1,5]],"displayPanels",0)).toThrow();
 expect(()=>boundaryCurtain(s,loop,"smoothLoop",7)).toThrow(/elevation/);
 s.creases=[[5,1],[5,4]];
 expect(()=>boundaryCurtain(s,loop,"smoothLoop",0)).toThrow(/Crease/);
 expect(boundaryCurtain(s,loop,"displayPanels",0).maxGap).toBe(0);
});

it("rejects crossings of the projected walls even when the head has zero drift",()=>{
 const shell=plane(4,4,1,1);
 shell.vertices=[[0,0,5],[4,4,5],[4,0,9],[0,4,9]];
 const edges=[[0,1],[1,3],[3,2],[2,0]] as const;
 const before=structuredClone(shell);
 expect(()=>boundaryCurtain(shell,edges,"smoothLoop",0)).toThrow(/intersect/);
 shell.smooth=false;
 expect(()=>boundaryCurtain(shell,edges.slice(0,3),"displayPanels",0)).toThrow(/intersect/);
 expect({...shell,smooth:true}).toEqual(before);
});
it("distinguishes ordinary adjacent stations from overlap, contact and a close return",()=>{
 const s=plane(4,4,1,1);
 s.smooth=false;
 const chain=[[0,1],[1,3],[3,2]] as const;
 s.vertices=[[0,0,6],[2,0,6],[3,3,7],[1,0,8]];
 expect(()=>boundaryCurtain(s,chain.slice(0,2),"displayPanels",0)).toThrow(/intersect/);
 s.vertices[3]=[4,0,8];
 expect(boundaryCurtain(s,chain,"displayPanels",0).maxGap).toBe(0);
 s.vertices[3]=[2,2,8];
 s.vertices[2]=[1,0,7];
 expect(()=>boundaryCurtain(s,chain,"displayPanels",0)).toThrow(/intersect/);
 s.vertices[2]=[1,0.0001,7];
 expect(boundaryCurtain(s,chain,"displayPanels",0).maxGap).toBe(0);
});
