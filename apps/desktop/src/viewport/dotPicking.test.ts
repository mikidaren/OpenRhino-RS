import * as THREE from "three";
import { expect, it, vi } from "vitest";
import { buildDraftingGroup } from "./drafting";
import { pickLightOrAnnotationAt, type ViewportPickHost } from "./viewportPicking";

it("hits a newly rebuilt Dot in an orthographic viewport before any rendered frame", () => {
  vi.stubGlobal("document", {createElement: () => ({getContext: () => ({
    fillText() {}, measureText: () => ({width:64}),
  })})});
  try {
    const result = buildDraftingGroup([{kind:"dot",id:"riser",text:"Riser",position:{x:3,y:0,z:6},radius:.5}]);
    const camera = new THREE.OrthographicCamera(-10,10,10,-10,.1,80);
    camera.up.set(0,0,1); camera.position.set(0,-20,0); camera.lookAt(0,0,0);
    camera.updateProjectionMatrix(); camera.updateMatrixWorld();
    const ndc = new THREE.Vector3(3,0,6).project(camera);
    const width=1000,height=1000;
    const host = {
      panes:new Map([["front",{camera}]]), containerRect:()=>({left:0,top:0,width,height}), layout:()=>"single",
      draftingGroup:result,
    } as unknown as ViewportPickHost;
    const hit = pickLightOrAnnotationAt(host,(ndc.x+1)*width/2,(1-ndc.y)*height/2,"front");
    expect(hit).toEqual({lightId:null,annotationId:"riser",dotOverlay:true});
  } finally { vi.unstubAllGlobals(); }
});

it("prioritizes only the drawn continuous-dimension labels even over rendered model geometry",()=>{
  vi.stubGlobal("document",{createElement:()=>({getContext:()=>({fillText(){},measureText:()=>({width:80})})})});
  try {
    const result=buildDraftingGroup([{kind:"dim_chain",id:"chain",points:[{x:0,y:0,z:0},{x:3,y:0,z:0},{x:6,y:0,z:0}],axis:{x:1,y:0,z:0},side:{x:0,y:1,z:0},baseline:{x:0,y:1,z:0}}]);
    const owner=result.children[0],label=owner.children.filter(o=>o instanceof THREE.Sprite)[1];
    expect(label.userData.dotOverlay).toBe(true);
    expect(owner.children.filter(o=>!(o instanceof THREE.Sprite)).every(o=>!o.userData.dotOverlay)).toBe(true);
    const camera=new THREE.OrthographicCamera(-10,10,10,-10,.1,80);
    camera.position.set(0,0,20);camera.lookAt(0,0,0);camera.updateProjectionMatrix();camera.updateMatrixWorld();
    const ndc=label.position.clone().project(camera),width=1000,height=1000;
    const host={panes:new Map([["top",{camera}]]),containerRect:()=>({left:0,top:0,width,height}),layout:()=>"single",draftingGroup:result} as unknown as ViewportPickHost;
    expect(pickLightOrAnnotationAt(host,(ndc.x+1)*width/2,(1-ndc.y)*height/2,"top")).toEqual({lightId:null,annotationId:"chain",dotOverlay:true});
  }finally{vi.unstubAllGlobals();}
});
