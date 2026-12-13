import {it,expect} from 'vitest';
import type {CurveData} from "../types/blueprint";
import {loftCage,closingProfileIssue} from "../rhino/loftSubDGeometry";
import {beginLoftSubD,reduceLoftSubD} from "../rhino/loftSubDWorkflow";
import {subdCageToMesh} from "../core/geometry/subd";
import {serializeOpenRhinoProjectStrict,deserializeOpenRhinoProject} from "../core/projectIO";
function ring(i:number):CurveData{
  const [u,v]=[[1,0],[0,1],[-1,0],[0,-1]][i];
  const points=[[3,-1],[5,-1],[5,1],[3,1]].map(([r,z])=>({x:u*r,y:v*r,z}));
  return {id:"profile"+i,kind:"Polyline",closed:true,points:[...points,points[0]]};
}
const four=[0,1,2,3].map(ring);
function draft(curves:CurveData[]){
  const d=curves.reduce((s,c)=>reduceLoftSubD(s,{type:"pick",profile:{id:c.id!,closed:c.closed}}),beginLoftSubD()).draft;
  return {...d,options:{...d.options,closed:true}};
}
it("joins exactly one last-to-first span and keeps authored rows after IO",()=>{
  const cage=loftCage(draft(four),four)!;
  expect(cage.vertices).toHaveLength(16);
  expect(new Set(cage.vertices.map(p=>p.join()))).toHaveLength(16);
  expect(cage.faces).toHaveLength(16);
  expect(cage.faces[15]).toEqual([15,12,0,3]);
  const doc=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({meshes:[subdCageToMesh(cage,"id")],subdCages:[{meshId:"id",cage}]}));
  if(!doc.ok)throw Error(doc.error);
  expect(doc.project.subdCages![0].cage).toEqual(cage);
});
it("blocks rotated and reversed copies before resampling, never silently drops a station",()=>{
  const start=four[0].points;
  for(const ids of [[2,3,0,1],[2,1,0,3,2]]){
    const copy={...four[0],id:"copy",points:ids.map(i=>start[i])};
    const curves=[...four,copy], d=draft(curves);
    expect(closingProfileIssue(d,curves)).toBe("duplicate");
    expect(loftCage(d,curves)).toBeNull();
    expect(loftCage({...d,options:{...d.options,shapeSegments:6}},curves)).toBeNull();
    expect(closingProfileIssue({...d,options:{...d.options,closed:false}},curves)).toBeNull();
    expect(copy.points.length).toBe(ids.length);
  }
});
it("does not treat a small deliberate offset or an open polyline rotation as a copy",()=>{
  const curves=[...four,{...four[0],id:'near',points:four[0].points.map(p=>({...p,z:p.z+1e-7}))}];
  expect(closingProfileIssue(draft(curves),curves)).toBeNull();
  const open=curves.map(c=>({...c,closed:false,points:c.points.slice(0,4)}));
  const last=open[open.length-1];
  last.points=[...open[0].points].reverse();
  expect(closingProfileIssue(draft(open),open)).toBe("duplicate");
  last.points.push(last.points.shift()!);
  expect(closingProfileIssue(draft(open),open)).toBeNull();
});

it("accepts three true stations after removing the seam-shifted copy, with strict project roundtrip",()=>{
  const trio=[0,1,2].map(i=>{
    const angle=i*2*Math.PI/3;
    return {...ring(i),points:ring(0).points.map(({x,z})=>({x:x*Math.cos(angle),y:x*Math.sin(angle),z}))};
  });
  const copy={...trio[0],id:"extra",points:[2,3,0,1].map(i=>({...trio[0].points[i],y:0.5e-9}))};
  expect(closingProfileIssue(draft([...trio,copy]),[...trio,copy])).toBe("duplicate");
  const cage=loftCage(draft(trio),trio)!;
  expect(cage.vertices).toHaveLength(12);
  expect(cage.faces).toHaveLength(12);
  expect(cage.faces[11]).toEqual([11,8,0,3]);
  const doc=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({curves:trio,meshes:[subdCageToMesh(cage,"tri")],subdCages:[{meshId:"tri",cage}]}));
  if(!doc.ok)throw Error(doc.error);
  expect(doc.project.subdCages![0].cage).toEqual(cage);
});
