import { describe,it,expect } from "vitest";
import * as THREE from "three";
import { createIceHall } from "../examples/songhuaIceHall";
import { computeMarqueeMeshSelection } from "../viewport/marqueeSelect";

const project=createIceHall();
const entry=project.layerStates!.find(x=>x.name==="Entry")!;
const view=project.namedViews!.find(x=>x.name.startsWith("04"))!;
const camera=new THREE.PerspectiveCamera(45,1200/800,0.1,5000);
camera.position.fromArray(view.position);
camera.up.set(0,0,1);
camera.lookAt(...view.target);
camera.updateMatrixWorld();
const pane={left:0,top:0,width:1200,height:800};
const record=(id:string)=>{
  const mesh=project.meshes.find(m=>m.id===id)!;
  expect(entry.layers.some(l=>l.name===mesh.layer && l.visible)).toBe(true);
  const geometry=new THREE.BufferGeometry();
  geometry.setAttribute("position",new THREE.Float32BufferAttribute(mesh.positions.flat(),3));
  geometry.setIndex(mesh.indices);
  geometry.computeBoundingBox();
  const object=new THREE.Mesh(geometry,new THREE.MeshBasicMaterial({side:THREE.DoubleSide}));
  object.name=id;
  return {id,object,box:geometry.boundingBox!};
};
const fins=["P01","P02","P03"].map(record);
const facade=["F-glass-07","F-post-07"].map(record);
const pick=(records:typeof fins,x:number,y:number,X:number,Y:number,locked:string[]=[]) =>
  computeMarqueeMeshSelection(records,{startX:x,startY:y,curX:X,curY:Y},camera,pane,new Set(locked));

describe("U2 Songhua Entry, view 04 · south door",()=>{
  it("contains P01, grazes P02; reversing exactly the same rectangle adds P02",()=>{
    expect(pick(fins,270,270,594,530)).toEqual(["P01"]);
    expect(pick(fins,594,530,270,270)).toEqual(["P01","P02"]);
    expect(pick(fins,594,530,270,270,["P02"])).toEqual(["P01"]);
  });
  it("does not mistake an empty opening in the mullions for a crossing",()=>{
    expect(pick(facade,549,319,545,315)).toEqual(["F-glass-07"]);
    expect(pick([...fins,...facade],589,322,585,318)).toEqual(["P02","F-glass-07","F-post-07"]);
  });
  it("skips a hidden record even if still retained by the viewport",()=>{
    const hidden=record("P02");
    hidden.object.visible=false;
    expect(pick([hidden],600,450,580,340)).toEqual([]);
  });
});

it("crosses indexed and unindexed faces, respects near clipping and avoids re-uploading buffers",()=>{
  const geo=new THREE.BufferGeometry();
  geo.setAttribute("position",new THREE.Float32BufferAttribute([-1,-1,0,1,-1,0,0,1,0],3));
  geo.computeBoundingBox();
  const object=new THREE.Mesh(geo,new THREE.MeshBasicMaterial());
  const rec={id:"triangle",object,box:geo.boundingBox!};
  const attr=geo.getAttribute("position") as THREE.BufferAttribute;
  const version=attr.version;
  object.position.fromArray(view.target);
  object.quaternion.copy(camera.quaternion);
  expect(pick([rec],603,403,597,397)).toEqual(["triangle"]);
  expect(pick([rec],690,315,680,320)).toEqual([]);
  object.position.copy(camera.position).addScaledVector(camera.getWorldDirection(new THREE.Vector3()),0.05);
  expect(pick([rec],603,403,597,397)).toEqual([]);
  expect(geo.getAttribute("position")).toBe(attr);
  expect(attr.version).toBe(version);
});

it("Entry 04: an actual sight line encounters P02 in front of a mullion and glazing",()=>{
  const ray=new THREE.Raycaster();
  ray.setFromCamera(new THREE.Vector2(587/600-1,1-320/400),camera);
  const hits=ray.intersectObjects([...fins,...facade].map(r=>r.object),false);
  const ids=[...new Set(hits.map(h=>h.object.name))];
  expect(ids[0]).toBe("P02");
  expect(ids).toContain("F-post-07");
  expect(ids).toContain("F-glass-07");
});
