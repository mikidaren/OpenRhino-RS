import * as THREE from "three";
import {renderToStaticMarkup} from "react-dom/server";
import {describe,expect,it} from "vitest";
import {extractReviewRows,reviewCount,reviewRoots,selectedReviewRoot,type NativeAppendReview} from "./nativeTomoAiRootReview";
import {NativeTomoAIRootReview} from "../components/NativeTomoAIRootReview";
import {createNativeReviewPickIndex} from "../viewport/nativeTomoAiReviewPicking";
import type {NativeBatchGhostV2} from "../viewport/nativeBatchGhostV2";
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const mesh={bodyId:"entity-id",placement,positions:[[0,0,0],[1,0,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]};
const style={mode:"normal" as const,layer:"normal",material:null,material_source:"layer" as const};
const m=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
const raw={read:{result:{documentGraph:{objects:[{id:"native-object",entityId:"entity-id",name:"Wall"},{id:"original",entityId:"old",name:"Original"}],instances:[{id:"instance-a",name:"Window"},{id:"instance-b",name:"Window"},{id:"original-block",name:"Original block"}]}}},addedRootObjectIds:["native-object"],addedRootInstanceIds:["instance-a","instance-b"]};
const rows=extractReviewRows(raw),review:NativeAppendReview={id:"review-token",rows,roots:reviewRoots(rows,()=>true)};
const ghost:NativeBatchGhostV2={lease:{documentId:"doc",revision:4},bodies:[mesh],curves:[],points:[],graph:{
  layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[1,2,3,0]}],materials:[],definitions:[{id:"unit",members:["member"]}],
  objects:[{...style,id:"member",owner:{kind:"definition",id:"unit"},entityId:"definition-entity"}],
  instances:[{...style,id:"instance-a",owner:{kind:"model"},definition:"unit",metre_transform:m(3)},{...style,id:"instance-b",owner:{kind:"model"},definition:"unit",metre_transform:m(6)}],
  definitionViews:[{objectId:"member",cache:{...mesh,bodyId:"definition-entity"}}]
}};
describe("Selective native review root behavior",()=>{
  it("distinguishes stable root IDs from entity IDs and equal display names; never includes existing roots",()=>{
    expect(rows.map(r=>[r.id,r.name])).toEqual([["native-object","Wall"],["instance-a","Window"],["instance-b","Window"]]);
    const wanted=reviewRoots(rows,r=>r.id!=="instance-a");
    expect(wanted).toEqual({rootObjectIds:["native-object"],rootInstanceIds:["instance-b"]});
    expect(reviewCount(wanted)).toBe(2);expect(selectedReviewRoot(wanted,rows[1])).toBe(false);
    expect(reviewRoots(rows,()=>false)).toEqual({rootObjectIds:[],rootInstanceIds:[]});
  });
  it("lists identical-name block instances separately, with checkbox state and no source geometry write controls",()=>{
    const html=renderToStaticMarkup(<NativeTomoAIRootReview review={{...review,roots:reviewRoots(rows,r=>r.kind==="instance")}} language="en" disabled={false} picking={false} setPicking={()=>{}} change={()=>{}}/>);
    expect(html).toContain("(2/3)");expect(html).toContain('title="instance-a"');expect(html).toContain('title="instance-b"');expect(html).not.toContain('title="original-block"');
    expect(html.match(/checked=""/g)).toHaveLength(2);
  });
  it("picks actual detached native object and each shared-block instance; marquee returns native root IDs",()=>{
    const index=createNativeReviewPickIndex(ghost,review),camera=new THREE.OrthographicCamera(-6,6,3,-3,.1,50);
    camera.position.set(3,0,10);camera.lookAt(3,0,0);camera.updateProjectionMatrix();camera.updateMatrixWorld(true);
    const ray=(x:number)=>new THREE.Raycaster(new THREE.Vector3(x,.2,10),new THREE.Vector3(0,0,-1));
    // Wide camera allows both instance transforms and the original object to be hit.
    expect(index.pick(ray(.2),camera,.05).map(r=>r.id)).toEqual(["native-object"]);
    expect(index.pick(ray(3.2),camera,.05).map(r=>r.id)).toEqual(["instance-a"]);
    expect(index.pick(ray(6.2),camera,.05).map(r=>r.id)).toEqual(["instance-b"]);
    expect(index.marquee({startX:0,startY:0,curX:1000,curY:600},camera,{left:0,top:0,width:1000,height:600}).map(r=>r.id)).toEqual(["native-object","instance-a","instance-b"]);
    index.dispose();
  });
  it("omits unchecked rows from the review pick scope; an empty selector never expands to all",()=>{
    const r={...review,roots:reviewRoots(rows,x=>x.id==="instance-a")};
    const filtered={...ghost,bodies:[],graph:{...ghost.graph!,instances:ghost.graph!.instances.filter(x=>x.id==="instance-a")}};
    const index=createNativeReviewPickIndex(filtered,r),camera=new THREE.OrthographicCamera(-10,10,10,-10,.1,50);camera.position.set(0,0,10);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
    const ray=new THREE.Raycaster(new THREE.Vector3(6.2,.2,10),new THREE.Vector3(0,0,-1));
    expect(index.pick(ray,camera,.05)).toEqual([]);index.dispose();
  });
});
