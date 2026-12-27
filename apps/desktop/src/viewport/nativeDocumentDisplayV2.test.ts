import {expect,it} from "vitest";
import * as THREE from "three";
import {nativeDocumentDisplayV2,type DisplayGraphV2} from "./nativeDocumentDisplayV2";
const owner={kind:"definition" as const,id:"unit"};
const model={kind:"model" as const};
const style={mode:"normal" as const,layer:"normal",material:null,material_source:"layer" as const};
const m=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
const mesh={
  bodyId:"native-member",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
  indices:[0,1,2],edges:[],triangleFaceIds:["f"],edgeSegmentIds:[],
};
it("renders reusable native block members under metre transforms but no loose member",()=>{
  const graph:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],
    materials:[],definitions:[{id:"unit",members:["member"]}],
    objects:[{...style,id:"member",owner,entityId:"native-member"}],
    instances:[
      {...style,id:"near",owner:model,definition:"unit",metre_transform:m(7)},
      {...style,id:"far",owner:model,definition:"unit",metre_transform:m(12)},
    ],
    definitionViews:[{objectId:"member",cache:mesh}],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  expect(d.occluders).toHaveLength(2);
  expect(d.occluders[0].geometry).toBe(d.occluders[1].geometry);
  d.root.updateMatrixWorld(true);
  expect(d.occluders.map(o=>o.getWorldPosition(new THREE.Vector3()).x)).toEqual([7,12]);
  expect(d.pencilSnaps("near").caches.map(c=>c.placement.origin.x)).toEqual([7]);
  expect(d.pencilSnaps("far").caches.map(c=>c.placement.origin.x)).toEqual([12]);
  expect(d.pencilSnaps("unknown").caches).toEqual([]);
  expect(d.modelStyle("native-member")).toBeUndefined();
  d.dispose();
});
it("honors inherited visibility and locks from the native layer tree",()=>{
  const graph:DisplayGraphV2={layers:[
      {id:"parent",visible:false,locked:true,parent:null,material:null,color:[0,0,0,0]},
      {id:"normal",visible:true,locked:false,parent:"parent",material:null,color:[1,2,3,0]},
    ],materials:[],definitions:[],
    objects:[{...style,id:"body",owner:model,entityId:"locked-body"}],instances:[],definitionViews:[],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  expect(d.modelStyle("locked-body")).toMatchObject({hidden:true,locked:true});
  expect(d.occluders).toHaveLength(0);
  d.dispose();
});

it("only picks current visible, unoccluded block leaves and claims a locked leaf without authorizing it",()=>{
  const graph:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],
    materials:[],definitions:[{id:"unit",members:["member"]}],
    objects:[{...style,id:"member",owner,entityId:"native-line"}],
    instances:[
      {...style,id:"editable",owner:model,definition:"unit",metre_transform:m(2)},
      {...style,id:"locked",mode:"locked",owner:model,definition:"unit",metre_transform:m(5)},
      {...style,id:"hidden",mode:"hidden",owner:model,definition:"unit",metre_transform:m(8)},
    ],
    definitionViews:[{objectId:"member",cache:{entityId:"native-line",representation:"line",placement:mesh.placement,
      positions:[[0,0,0],[1,0,0]]}}],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  d.root.updateMatrixWorld(true);
  const camera=new THREE.OrthographicCamera(-10,10,10,-10,.1,50);
  camera.position.set(0,0,10);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const ray=(x:number)=>new THREE.Raycaster(new THREE.Vector3(x,0,10),new THREE.Vector3(0,0,-1));
  expect(d.pickInstance(ray(2.5),camera,[],.05)).toEqual({claimed:true,pick:{instanceId:"editable",objectId:"member"}});
  expect(d.pickInstance(ray(5.5),camera,[],.05)).toEqual({claimed:true});
  expect(d.pickInstance(ray(8.5),camera,[],.05)).toBeUndefined();
  const cover=new THREE.Mesh(new THREE.PlaneGeometry(1,1),new THREE.MeshBasicMaterial());
  cover.position.set(2.5,0,1);cover.updateMatrixWorld();
  expect(d.pickInstance(ray(2.5),camera,[cover],.05)).toBeUndefined();
  cover.geometry.dispose();cover.material.dispose();d.dispose();
});

it("uses layer PBR plus exact face overrides without changing ray ordinals across display modes",()=>{
  const graph:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:"steel",color:[0,0,0,0]}],
    materials:[
      {id:"steel",diffuse:[130,142,156,0],reflectivity:.96,reflection_glossiness:.77,transparency:0},
      {id:"glass",diffuse:[159,201,218,0],reflectivity:.12,reflection_glossiness:.92,transparency:.62,
        face_bindings:[["object","front"]]},
    ],definitions:[],instances:[],definitionViews:[],
    objects:[{...style,id:"object",owner:model,entityId:"box"}],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  const base=d.material(d.modelStyle("box")!,true) as THREE.MeshStandardMaterial;
  const surface:THREE.Mesh=new THREE.Mesh(new THREE.BufferGeometry(),base);
  d.bindFaces(surface,{...mesh,bodyId:"box",triangleFaceIds:["back","front","front","bottom"]},base);
  const [,glass]=surface.material as THREE.MeshStandardMaterial[];
  expect(surface.geometry.groups.map(g=>[g.start,g.count,g.materialIndex])).toEqual([[0,3,0],[3,6,1],[9,3,0]]);
  d.setMode("rendered");
  expect(base.metalness).toBe(.96);
  expect(base.roughness).toBeCloseTo(.23);
  expect(glass.opacity).toBeCloseTo(.38);
  expect(glass.depthWrite).toBe(false);
  expect(glass.roughness).toBeCloseTo(.08);
  d.dispose();
});

it("collects visible root occurrences for drawing with Rhino window/crossing semantics, never definition member IDs",()=>{
  const graph:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],
    materials:[],definitions:[{id:"unit",members:["member"]}],
    objects:[{...style,id:"member",owner,entityId:"native-line"}],
    instances:[
      {...style,id:"a",owner:model,definition:"unit",metre_transform:m(2)},
      {...style,id:"b",owner:model,definition:"unit",metre_transform:m(5)},
      {...style,id:"hidden",mode:"hidden",owner:model,definition:"unit",metre_transform:m(8)},
    ],
    definitionViews:[{objectId:"member",cache:{entityId:"native-line",representation:"line",placement:mesh.placement,
      positions:[[0,0,0],[1,0,0]]}}],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  const camera=new THREE.OrthographicCamera(-10,10,10,-10,.1,50);
  camera.position.set(0,0,10);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const pane={left:0,top:0,width:200,height:200};
  expect(d.drawingMarquee({startX:118,curX:132,startY:90,curY:110},camera,pane)).toEqual(["a"]);
  expect(d.drawingMarquee({startX:128,curX:125,startY:90,curY:110},camera,pane)).toEqual(["a"]);
  expect(d.drawingMarquee({startX:125,curX:128,startY:90,curY:110},camera,pane)).toEqual([]);
  expect(d.drawingMarquee({startX:100,curX:200,startY:90,curY:110},camera,pane)).toEqual(["a","b"]);
  d.dispose();
});
