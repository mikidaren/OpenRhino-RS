import * as THREE from "three";
import {describe,expect,it} from "vitest";
import {bindKernelViewportV2,buildKernelViewportResidentV2} from "../app/kernelViewportV2";
import {bindExactSubobjectEditV2} from "../app/exactSubobjectEditV2";
import {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import {collectExactSubMarquee} from "./exactSubMarquee";

function fixture(){
  const cache={bodyId:"box",placement:{origin:{x:1,y:0,z:0},x_axis:{x:0,y:1,z:0}, y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[1,0,0],[1,1,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]] as const,indices:[0,1,2,0,2,3],
    triangleFaceIds:["wall","wall"],edges:[[0,0,0],[.5,0,0],[.5,0,0],[1,0,0],[1,1,0],[0,1,0]] as const,edgeSegmentIds:["right","right","left"]};
  const lease={documentId:"d",revision:7},view={...lease,caches:[cache],unavailable:[],undoDepth:0,redoDepth:0};
  let live:typeof lease|undefined=lease;
  const port=bindKernelViewportV2(view,()=>live),binding={...port,...bindExactSubobjectEditV2(port,()=>live),picked:()=>{}};
  const material=new THREE.MeshBasicMaterial(),resident=buildKernelViewportResidentV2(cache,material,material)!;
  const pane={left:0,top:0,width:400,height:400},camera=new THREE.OrthographicCamera(-1,3,3,-1,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();
  const select=(startX:number,startY:number,curX:number,curY:number,allow=()=>true)=>collectExactSubMarquee(binding,[resident],
    {startX,startY,curX,curY},camera,pane,allow,o=>o.visible);
  return {select,binding,view,resident,camera,expire:()=>{live=undefined;}};
}
describe("exact topology marquee",()=>{
  it("crossing a triangulated face interior mints only the face, never its body or a synthetic edge",()=>{
    const h=fixture(),hits=h.select(160,230,140,250);
    expect(hits.map(p=>[p.kind,p.id])).toEqual([["face","wall"]]);
    expect(h.binding.owns(hits[0]!)).toBe(true);
    expect(h.binding.ownsBody(hits[0]!)).toBe(false);
    h.expire();expect(h.select(160,230,140,250)).toEqual([]);
  });
  it("window requires the entire authored component, including all segments; crossing uses any part",()=>{
    const h=fixture();
    expect(h.select(185,245,215,312)).toEqual([]);
    expect(h.select(215,245,185,312).map(p=>p.id)).toEqual(["wall","right"]);
    const full=h.select(90,190,210,310);
    expect(full.map(p=>p.id)).toEqual(["wall","right","left"]);
    const selection=createExactInteractionSelectionV2();
    selection.components(h.view,full);selection.components(h.view,h.select(215,245,185,312));
    expect(selection.get().subObjects).toEqual(full);
    expect(selection.get().group).toBeUndefined();expect(selection.get().body).toBeUndefined();
  });
  it("obeys entity/visibility filter and camera clipping planes",()=>{
    const h=fixture();expect(h.select(90,190,210,310,()=>false)).toEqual([]);
    h.resident.wire.visible=false;expect(h.select(90,190,210,310).map(p=>p.id)).toEqual(["wall"]);
    h.camera.position.z=-8;expect(h.select(90,190,210,310)).toEqual([]);
  });
});
