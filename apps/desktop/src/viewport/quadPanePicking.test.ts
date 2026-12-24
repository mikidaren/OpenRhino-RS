import {expect,it} from "vitest";
import {BoxGeometry,Mesh,MeshBasicMaterial,OrthographicCamera,Vector3} from "three";
import {contextHitAt,modelRayAt,pickMeshAndCurveAt,type ViewportPickHost} from "./viewportPicking";
import {findOsnapHit,type FindOsnapHitContext} from "./osnap";
import {DEFAULT_AIDS} from "../app/constants";
import {FOUR_PRESETS} from "./constants";
import {setQuadPaneSurface} from "./quadPaneSurface";
import {ndcForClient,paneAtClient,paneRectForPreset,viewportSurface} from "./cameraFitting";
const box={left:7,top:13,width:1171,height:559};
it.each([1,.75,1.1,1.25,1.3,1.5,2.5])("maps rendered buffer ownership and NDC exactly at ratio %s",ratio=>{
 const canvas={width:Math.floor(box.width*ratio),height:Math.floor(box.height*ratio),getBoundingClientRect:()=>box};
 const surface=viewportSurface(canvas,box)!;
 for(const preset of FOUR_PRESETS){
  let pixel:number[]=[];
  setQuadPaneSurface({domElement:canvas,getPixelRatio:()=>ratio,setViewport:(...v)=>pixel=v.map(n=>Math.round(n*ratio)),setScissor:()=>{ }},preset);
  const [x,y,w,h]=pixel;
  const area=paneRectForPreset("4view",preset,box.width,box.height,surface);
  expect(area.left).toBeCloseTo(x/canvas.width*box.width,12);
  expect(area.top).toBeCloseTo((canvas.height-y-h)/canvas.height*box.height,12);
  expect(area.width).toBeCloseTo(w/canvas.width*box.width,12);
  expect(area.height).toBeCloseTo(h/canvas.height*box.height,12);
  // Both first/last pixel centers must belong to this actually drawn pane.
  for(const [px,py] of [[x+.5,canvas.height-y-h+.5],[x+w-.5,canvas.height-y-.5]]){
   const cx=box.left+px/canvas.width*box.width,cy=box.top+py/canvas.height*box.height;
   expect(paneAtClient(cx,cy,box,"4view","top",surface)).toBe(preset);
   const ndc=ndcForClient(cx,cy,box,"4view",preset,surface)!;
   expect(ndc.x).toBeCloseTo((px-x)/w*2-1,11);
   expect(ndc.y).toBeCloseTo(1-(py-(canvas.height-y-h))/h*2,11);
  }
 }
});
it("routes the previously incorrect integer boundary to the physically drawn Right pane",()=>{
 const surface=viewportSurface({width:1171,height:559,getBoundingClientRect:()=>box},box)!;
 expect(paneAtClient(box.left+585,box.top+400,box,"4view","top",surface)).toBe("right");
 expect(paneAtClient(box.left+584,box.top+400,box,"4view","top",surface)).toBe("front");
 expect(paneAtClient(box.left+585,box.top+279.99,box,"4view","top",surface)).toBe("perspective");
 expect(paneAtClient(box.left+585,box.top+280,box,"4view","top",surface)).toBe("right");
});
it("accounts for actual canvas CSS inset, does not pick gutter and preserves single/no-renderer routes",()=>{
 const bounds={left:box.left+3,top:box.top+5,width:box.width-10,height:box.height-20};
 const surface=viewportSurface({width:501,height:301,getBoundingClientRect:()=>bounds},box)!;
 expect(paneAtClient(box.left+1,box.top+1,box,"4view","right",surface)).toBeNull();
 const left=paneRectForPreset("4view","top",box.width,box.height,surface);
 expect(left.left).toBe(3);expect(left.top).toBe(5);
 expect(paneAtClient(box.left+1,box.top+1,box,"single","front",surface)).toBe("front");
 expect(paneAtClient(box.left+585,box.top+400,box,"4view","top")).toBe("front");
});

it("ordinary visible object ray and context use the framebuffer seam and not CSS half dimensions",()=>{
 const surface=viewportSurface({width:1171,height:559,getBoundingClientRect:()=>box},box)!;
 const camera=new OrthographicCamera(-10,10,10,-10,0.1,100);
 camera.position.set(20,0,0);camera.up.set(0,0,1);camera.lookAt(0,0,0);
 camera.updateMatrixWorld();camera.updateProjectionMatrix();
 const x=box.left+585,y=box.top+400;
 // True physical right-pane x=0, y=120 pixels (top-origin).
 const point=new Vector3(-1,1-120/279*2,0).unproject(camera);
 const mesh=new Mesh(new BoxGeometry(.002,.002,.002),new MeshBasicMaterial());
 mesh.userData.meshId="actual-right";mesh.position.copy(point);mesh.updateMatrixWorld();
 const host={
  containerRect:()=>box,layout:()=>"4view",activePreset:()=>"right",
  panes:new Map([["right",{camera,target:new Vector3()}]]),records:[{id:"actual-right",object:mesh}],
  curveRecords:[],pickCurves:[],lockedIds:[],lockedCurveIds:[],
  passesSelectionFilter:()=>true,passesMeshSelectionFilter:()=>true,
  clippingEnabled:()=>false,gumballHit:()=>false,
  surface:()=>surface,
 } as unknown as ViewportPickHost;
 expect(pickMeshAndCurveAt(host,x,y,"right").meshId).toBe("actual-right");
 expect(pickMeshAndCurveAt({...host,surface:undefined},x,y,"right").meshId).toBeNull();
 expect(contextHitAt(host,x,y,"front")).toEqual({kind:"blocked"});
 expect(modelRayAt(host,x,y,"right")!.ray.distanceSqToPoint(point)).toBeLessThan(1e-20);
 mesh.geometry.dispose();mesh.material.dispose();
});
it("invalid backing dimensions fail closed in real four-view pick",()=>{
 const small={width:1,height:559,getBoundingClientRect:()=>box};
 expect(viewportSurface(small,box)).toBeNull();
 expect(paneAtClient(box.left+585,box.top+400,box,"4view","right",null)).toBeNull();
 expect(ndcForClient(box.left+585,box.top+400,box,"4view","right",null)).toBeNull();
});

it("actual Right pane boundary uses matching snap projection, not the old CSS miss",()=>{
 const surface=viewportSurface({width:1171,height:559,getBoundingClientRect:()=>box},box)!;
 const camera=new OrthographicCamera(-10,10,10,-10,0.1,100);
 camera.position.set(20,0,0);camera.up.set(0,0,1);camera.lookAt(0,0,0);
 camera.updateMatrixWorld();camera.updateProjectionMatrix();
 const point=new Vector3(-1+1/586,1-120/279*2,0).unproject(camera).toArray();
 const ctx:FindOsnapHitContext={
  aids:{...DEFAULT_AIDS,osnap:true},options:undefined,layout:"4view",
  panes:new Map([["right",{camera,target:new Vector3()}]]),
  canvasWrapEl:{getBoundingClientRect:()=>box} as HTMLDivElement,
  paneRectForPreset:(preset,w,h)=>paneRectForPreset("4view",preset,w,h,surface),
  snapCandidates:[{kind:"End",point}],
 };
 const x=box.left+585,y=box.top+400;
 expect(findOsnapHit(x,y,"right",{...ctx,paneRectForPreset:undefined})).toBeNull();
 expect(findOsnapHit(x,y,"right",ctx)).toMatchObject({kind:"End",point});
});
