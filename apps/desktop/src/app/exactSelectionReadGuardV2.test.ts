import {describe,it,expect} from "vitest";
import * as THREE from "three";
import {exactBodyDownloadGuardV2,exactCurveReadGuardV2} from "./exactSelectionReadGuardV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {projectKernelReadReplyV2,type KernelReadLeaseV2} from "./kernelReadProjectionV2";
import {KernelReadDisplay,type ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import type {ExactV2PickSelection} from "./exactAppSessionV2";

const lease={documentId:"current",revision:3};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body={kind:"body",status:"ready",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["native-face"],edgeSegmentIds:["native-edge"]};
type Ports=Parameters<typeof exactBodyDownloadGuardV2>[0];
function fixture(){
  let current:KernelReadLeaseV2|undefined=lease,allowed=true,ready=true;
  const view=projectKernelReadReplyV2({ok:true,protocolVersion:2,...lease,result:{op:"read",undoDepth:1,redoDepth:0,views:[
    {entityId:"native-body",display:body},
    {entityId:"native-curve",display:{kind:"curve",status:"ready",representation:"line",placement:{...placement,origin:{x:3,y:0,z:0}},positions:[[0,0,0],[1,0,0]]}},
  ]}},lease)!;
  const binding={...bindKernelViewportV2(view,()=>current),picked:()=>{},curve:{readLease:()=>current,picked:()=>{}}};
  const scene=new THREE.Scene(),display=new KernelReadDisplay();scene.add(display.group);display.sync(undefined,view);
  const camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,100);camera.position.z=10;camera.updateMatrixWorld(true);
  const hits=display.computeExactMarqueeSelection(binding,{startX:0,startY:0,curX:100,curY:100},camera,{left:0,top:0,width:100,height:100},()=>true,()=>true);
  expect(hits.bodies).toHaveLength(1);expect(hits.curves).toHaveLength(1);
  let selectedBody:ExactV2PickSelection|undefined={intent:"body",pick:hits.bodies[0]},selectedCurve:ExactCurvePickV2|undefined=hits.curves[0];
  const owner={controller:{canSave:()=>ready}} as unknown as Ports["owner"];
  let active=owner;
  const ports:Ports={operation:{current:()=>current,active:()=>active},owner,lease,view:binding,authorized:()=>allowed};
  const pinnedBody=selectedBody,pinnedCurve=selectedCurve;
  const bodyCurrent=exactBodyDownloadGuardV2(ports,pinnedBody,()=>selectedBody),
    curveCurrent=exactCurveReadGuardV2(ports,pinnedCurve,()=>selectedCurve);
  return {ports,display,pinnedBody,pinnedCurve,bodyCurrent,curveCurrent,
    changeBody:()=>{selectedBody={...pinnedBody};},clearBody:()=>{selectedBody=undefined;},
    changeCurve:()=>{selectedCurve={...pinnedCurve};},clearCurve:()=>{selectedCurve=undefined;},
    switchOwner:()=>{active={...owner};},switchDoc:()=>{current={...lease,documentId:"different"};},
    changeRevision:()=>{current={...lease,revision:4};},revoke:()=>{allowed=false;},busy:()=>{ready=false;},retire:()=>{current=undefined;}};
}
describe("exact selected curve/STEP read guard",()=>{
  it("accepts real current whole body and curve receipts, never copied/forged handles or missing selection reread",()=>{
    const f=fixture();
    expect(f.bodyCurrent()).toBe(true);expect(f.curveCurrent()).toBe(true);
    const fakeBody={...f.pinnedBody,pick:{...f.pinnedBody.pick}},fakeCurve={...f.pinnedCurve};
    expect(exactBodyDownloadGuardV2(f.ports,fakeBody,()=>fakeBody)()).toBe(false);
    expect(exactCurveReadGuardV2(f.ports,fakeCurve,()=>fakeCurve)()).toBe(false);
    expect(exactBodyDownloadGuardV2(f.ports,f.pinnedBody)()).toBe(false);
    expect(exactCurveReadGuardV2(f.ports,f.pinnedCurve)()).toBe(false);
    const multi={...f.pinnedBody,previous:f.pinnedBody.pick};
    expect(exactBodyDownloadGuardV2(f.ports,multi,()=>multi)()).toBe(false);
    f.display.dispose();
  });
  it("requires the identical live selection, even if a reselection has identical values",()=>{
    for(const op of ["changeBody","clearBody"] as const){
      const f=fixture();f[op]();expect(f.bodyCurrent()).toBe(false);expect(f.curveCurrent()).toBe(true);f.display.dispose();
    }
    for(const op of ["changeCurve","clearCurve"] as const){
      const f=fixture();f[op]();expect(f.curveCurrent()).toBe(false);expect(f.bodyCurrent()).toBe(true);f.display.dispose();
    }
  });
  it("rejects owner replacement at same revision, switch doc/rev, cancellation, busy and retired owner",()=>{
    for(const op of ["switchOwner","switchDoc","changeRevision","revoke","busy","retire"] as const){
      const f=fixture();expect(f.bodyCurrent()).toBe(true);expect(f.curveCurrent()).toBe(true);
      f[op]();expect(f.bodyCurrent()).toBe(false);expect(f.curveCurrent()).toBe(false);f.display.dispose();
    }
  });
  it("re-checks a formerly minted curve proof against the actual renderer after clipping/replacement",()=>{
    const f=fixture();
    f.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),0)]);expect(f.curveCurrent()).toBe(false);
    f.display.clip([]);expect(f.curveCurrent()).toBe(false);
    f.display.dispose();
  });
});
