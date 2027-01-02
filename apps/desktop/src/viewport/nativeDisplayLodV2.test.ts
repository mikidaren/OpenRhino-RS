import * as T from "three";
import {expect,it,vi} from "vitest";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {QUALITY_PRESETS} from "./graphicsQuality";
import {nativeProjectedDiameterV2} from "./nativeDisplayLodV2";

const cache=(id:string,x:number):KernelRenderCacheV2=>({bodyId:id,
  placement:{origin:{x,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],triangleFaceIds:["face"],
  edges:[[0,0,0],[1,0,0],[1,0,0],[0,1,0],[0,1,0],[0,0,0]],edgeSegmentIds:["a","b","c"]});
const frame=(caches:KernelRenderCacheV2[]):KernelReadProjectionV2=>({documentId:"native-lod",revision:1,undoDepth:1,redoDepth:0,unavailable:[],caches});
const quality={...QUALITY_PRESETS.high,lodEdgeCullPx:16,lodSmallFeatureCullPx:2};
const ortho=(span:number)=>{const c=new T.OrthographicCamera(-span/2,span/2,span/2,-span/2,.1,10000);c.position.z=8;c.updateMatrixWorld(true);return c;};
const visibleCounts=(group:T.Group)=>{let meshes=0,edges=0,triangles=0,shadows=0;group.traverseVisible(o=>{
  if(o instanceof T.Mesh){meshes++;triangles+=(o.geometry.index?.count??0)/3*(o instanceof T.InstancedMesh?o.count:1);if(o.castShadow)shadows++;}
  else if(o instanceof T.LineSegments)edges++;
});return {meshes,edges,triangles,shadows};};

it("reduces actual submitted tile detail without changing resident geometry, selection or the next pane",()=>{
  const display=new KernelReadDisplay(),view=frame(Array.from({length:200},(_,i)=>cache(`body-${i}`,Math.floor(i/20)*16+ (i%20)/100)));
  display.sync(undefined,view);
  const original=display.renderSurface("body-0")!,geometry=original.geometry;
  const full=()=>display.renderBodies(()=>visibleCounts(display.group));
  const baseline=full();expect(baseline.triangles).toBe(200);expect(baseline.edges).toBe(10);
  const draw=(span:number,height=600)=>display.renderBodies(()=>visibleCounts(display.group),{camera:ortho(span),viewportHeightPx:height,quality});
  expect(draw(150)).toEqual({...baseline,edges:0,shadows:0});
  expect(draw(5000)).toEqual({meshes:0,edges:0,triangles:0,shadows:0});
  expect(draw(15)).toEqual(baseline);
  expect(draw(150,1200)).toEqual({...baseline,edges:0,shadows:0});
  expect(draw(150,2400)).toEqual(baseline);
  const disabled={...quality,lodEnabled:false};
  expect(display.renderBodies(()=>visibleCounts(display.group),{camera:ortho(5000),viewportHeightPx:600,quality:disabled})).toEqual(baseline);
  expect(original.visible).toBe(true);expect(original.geometry).toBe(geometry);
  expect(full()).toEqual(baseline);
  const hit=display.pickV2({...bindKernelViewportV2(view,()=>view),picked:vi.fn()},
    new T.Raycaster(new T.Vector3(.001,.5,8),new T.Vector3(0,0,-1)),ortho(15),[],true,0)?.pick;
  expect(hit).toBeDefined();
  display.setExactSelectionV2(view,hit,undefined,"subObject");
  display.renderBodies(()=>{
    expect(display.renderSurface(hit!.bodyId)?.visible).toBe(true);
    expect(display.group.getObjectByName("exact-selected-face")?.visible).toBe(true);
  },{camera:ortho(5000),viewportHeightPx:600,quality});
  display.setExactSelectionV2(view,hit);
  display.renderBodies(()=>expect(display.renderSurface(hit!.bodyId)?.visible).toBe(true),{camera:ortho(5000),viewportHeightPx:600,quality});
  display.setExactSelectionV2(view);
  expect(()=>display.renderBodies(()=>{throw Error("paint failed");},{camera:ortho(5000),viewportHeightPx:600,quality})).toThrow("paint failed");
  expect(full()).toEqual(baseline);
  display.setMode("ghosted");expect(draw(5000).triangles).toBe(200);
  display.setMode("xray");expect(draw(5000).triangles).toBe(200);
  display.setMode("wireframe");expect(draw(5000).edges).toBe(200);
  display.dispose();
});

it("uses actual active native occurrence bounds, retains selection and hidden layer ownership",()=>{
  const display=new KernelReadDisplay(),prototype=cache("prototype",0),base=frame([]);
  const layer={id:"layer",name:"Layer",parent:null,visible:true,locked:false,material:null,color:[37,67,97,0] as const,
    plot_color:[0,0,0,0] as const,plot_weight_mm:0,expanded:true};
  const style={name:"Member",mode:"normal" as const,layer:"layer",material:null,material_source:"layer" as const};
  const instance=(n:number)=>({...style,id:"root-"+n,owner:{kind:"model" as const},definition:"unit",
    native_transform:[[1,0,0,n*.25],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const,
    metre_transform:[[1,0,0,n*.25],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const});
  const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],groups:[],layers:[layer],
    definitions:[{id:"unit",name:"Unit",description:"",url:"",url_tag:"",units:0,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
    instances:Array.from({length:12},(_,i)=>instance(i)),objects:[{...style,id:"member",owner:{kind:"definition",id:"unit"},mode:"definition_member",entityId:prototype.bodyId}],
    definitionViews:[{objectId:"member",cache:prototype}]};
  const view={...base,documentGraph:graph};display.sync(undefined,view);
  const draw=(span:number)=>display.renderBodies(()=>visibleCounts(display.group),{camera:ortho(span),viewportHeightPx:600,quality});
  expect(draw(15).triangles).toBe(12);expect(draw(10000).triangles).toBe(0);
  display.setExactSelectionV2(view,undefined,undefined,"body",[],["root-0"]);
  expect(draw(10000).triangles).toBe(1);
  display.setExactSelectionV2(view);expect(draw(15).triangles).toBe(12);
  const hidden={...view,revision:2,documentGraph:{...graph,layers:[{...layer,visible:false}]}};display.sync(undefined,hidden);
  expect(draw(15).triangles).toBe(0);
  display.sync(undefined,{...view,revision:3});expect(draw(15).triangles).toBe(12);
  display.dispose();
});

it("uses perspective zoom and protects near-plane or uncertain geometry",()=>{
  const camera=new T.PerspectiveCamera(45,1,.1,10000);camera.position.z=10;camera.updateMatrixWorld(true);camera.updateProjectionMatrix();
  const sphere=new T.Sphere(new T.Vector3(),1),first=nativeProjectedDiameterV2(sphere,camera,600);
  camera.zoom=2;camera.updateProjectionMatrix();expect(nativeProjectedDiameterV2(sphere,camera,600)).toBeCloseTo(2*first);
  sphere.center.z=9.5;expect(nativeProjectedDiameterV2(sphere,camera,600)).toBe(Infinity);
});

it("refreshes cached bounds on native movement and preserves active masks, clipping and exact pick",()=>{
  const display=new KernelReadDisplay(),body=cache("one",0),view=frame([body]);display.sync(undefined,view);
  const camera=new T.PerspectiveCamera(45,1,.1,10000);camera.position.z=1000;camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const paint=()=>display.renderBodies(()=>visibleCounts(display.group),{camera,viewportHeightPx:600,quality});
  expect(paint().triangles).toBe(0);
  const next={...view,revision:2,caches:[{...body,placement:{...body.placement,origin:{x:0,y:0,z:995}}}]};
  const resident=display.renderSurface("one");display.sync(undefined,next);
  expect(display.renderSurface("one")).toBe(resident);expect(paint().triangles).toBe(1);
  const mask=display.maskV2(next,"one")!;mask.hide();expect(paint().triangles).toBe(0);mask.restore();expect(paint().triangles).toBe(1);
  display.sync(undefined,{...view,revision:3});expect(paint().triangles).toBe(0);
  display.clip([new T.Plane(new T.Vector3(1,0,0),0)]);expect(paint().triangles).toBe(1);
  display.clip([]);expect(paint().triangles).toBe(0);
  expect(resident?.visible).toBe(true);display.dispose();
});


it("temporarily omits only small distant whole-selection edges while navigating, preserving all yellow fills and exact picks",()=>{
  const display=new KernelReadDisplay(),view=frame(Array.from({length:200},(_,i)=>cache(`body-${i}`,Math.floor(i/20)*16+(i%20)/100)));
  display.sync(undefined,view);
  const picks=view.caches.map(({bodyId})=>({bodyId,documentId:view.documentId,revision:view.revision,kind:"face" as const,id:"face"}));
  display.setExactSelectionV2(view,picks[0],{bodies:picks,curves:[]},"body");
  const originals=display.group.children,source=display.renderSurface("body-0")!,geometry=source.geometry;
  const draw=(span:number,navigation:boolean,q=quality)=>display.renderBodies(()=>{
    const visible=visibleCounts(display.group);
    const yellow: number[]=[];display.group.traverseVisible(o=>{if(o instanceof T.Mesh&&(o.material as T.MeshStandardMaterial).color.getHex()===0xffd43b)yellow.push(o.geometry.index!.count/3);});
    expect(yellow.reduce((a,b)=>a+b,0)).toBe(200);return visible;
  },{camera:ortho(span),viewportHeightPx:600,quality:q,navigation});
  const rest=draw(150,false);expect(rest.triangles).toBe(200);expect(rest.edges).toBe(10);
  expect(draw(150,true)).toEqual({...rest,edges:0});
  expect(draw(5000,true)).toEqual({...rest,edges:0}); // all selected fills remain, even below ordinary small-feature culling
  expect(draw(15,true)).toEqual(rest); // near details remain
  expect(draw(150,true,{...quality,lodEnabled:false})).toEqual(rest);
  expect(draw(150,true,{...quality,lodEdgeCullPx:1})).toEqual(rest);
  expect(draw(150,false)).toEqual(rest); // pointer release restores requested selection appearance
  expect(display.group.children).toBe(originals);expect(source.geometry).toBe(geometry);expect(source.parent!.children[1].visible).toBe(true);
  const hit=display.pickV2({...bindKernelViewportV2(view,()=>view),picked:vi.fn()},new T.Raycaster(new T.Vector3(.001,.5,8),new T.Vector3(0,0,-1)),ortho(15),[],true,0)?.pick;
  expect(hit).toMatchObject({bodyId:"body-0",id:"face"});
  display.setExactSelectionV2(view,hit,undefined,"subObject");
  display.renderBodies(()=>{expect(display.group.getObjectByName("exact-selected-face")?.visible).toBe(true);expect(source.parent!.children[1].visible).toBe(true);},{camera:ortho(5000),viewportHeightPx:600,quality,navigation:true});
  display.dispose();
});


it("retains native SubD cage strokes in mixed whole-selection tiles during orbit",()=>{
  const display=new KernelReadDisplay(),view=frame(Array.from({length:200},(_,i)=>{const row=cache(`body-${i}`,Math.floor(i/20)*16+(i%20)/100);
    return i===0?{...row,bodyClass:"subd" as const,subdFlat:true,subdCage:{vertexCount:4,edgeCount:4,faceCount:1}}:row;}));
  display.sync(undefined,view);const picks=view.caches.map(({bodyId})=>({bodyId,documentId:view.documentId,revision:view.revision,kind:"face" as const,id:"face"}));
  display.setExactSelectionV2(view,picks[0],{bodies:picks,curves:[]},"body");
  const source=display.renderSurface("body-0")!,geom=source.geometry,rows=display.renderBodies(()=>display.group.children.filter(o=>o instanceof T.LineSegments&&o.visible),
    {camera:ortho(150),viewportHeightPx:600,quality,navigation:true});
  expect(rows).toHaveLength(1);expect((rows[0] as T.LineSegments).geometry.getAttribute("position").count).toBe(20*6);
  expect(source.geometry).toBe(geom);expect(source.parent!.children[1].visible).toBe(true);
  display.dispose();
});
