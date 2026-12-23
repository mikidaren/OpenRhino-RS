import {expect,it} from "vitest";
import * as THREE from "three";
import {nativeDocumentDisplayV2,sameBlockAddressV2,type DisplayGraphV2} from "./nativeDocumentDisplayV2";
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

const pickCamera=()=>{
  const camera=new THREE.OrthographicCamera(-2,2,2,-2,.1,50);
  camera.position.set(0,0,10);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);return camera;
};
const rayAt=(x:number)=>new THREE.Raycaster(new THREE.Vector3(x,0,10),new THREE.Vector3(0,0,-1));
const pointGraph:DisplayGraphV2={
  layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[0,0,0,0]}],materials:[],
  definitions:[{id:"unit",members:["anchor"]}],objects:[{...style,id:"anchor",mode:"definition_member",owner,entityId:"point-42"}],
  instances:[{...style,id:"root",owner:model,definition:"unit",metre_transform:m(0)}],
  definitionViews:[{objectId:"anchor",cache:{entityId:"point-42",point:{x:.04,y:0,z:0}}}],
};
it("checks point visibility at its native glyph centre, not just the cursor ray",()=>{
  const d=nativeDocumentDisplayV2(pointGraph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  d.root.updateMatrixWorld(true);
  const camera=pickCamera(),ray=rayAt(0),cover=new THREE.Mesh(new THREE.PlaneGeometry(.025,.025),new THREE.MeshBasicMaterial());
  cover.position.set(.04,0,1);cover.updateMatrixWorld();
  expect(d.pickInstance(ray,camera,[],.05)?.pick?.objectId).toBe("anchor");
  expect(d.pickInstance(ray,camera,[cover],.05)).toEqual({claimed:true});
  d.dispose();cover.geometry.dispose();cover.material.dispose();
});
it("preserves nested occurrence addresses; coincident shared members cannot mint a choice",()=>{
  const graph:DisplayGraphV2={...pointGraph,definitions:[...pointGraph.definitions,{id:"outer",members:["left","right"]}],
    instances:[{...style,id:"root",owner:model,definition:"outer",metre_transform:m(0)},
      ...["left","right"].map((id,i)=>({...style,id,mode:"definition_member",owner:{kind:"definition" as const,id:"outer"},definition:"unit",metre_transform:m(i)}))]};
  const display=(g:DisplayGraphV2)=>{const d=nativeDocumentDisplayV2(g,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());d.root.updateMatrixWorld(true);return d;};
  const d=display(graph),camera=pickCamera();
  expect(d.pickInstance(rayAt(1.04),camera,[],.01)?.pick).toEqual({instanceId:"root",objectId:"anchor",instancePath:["root","right"]});
  d.dispose();
  const coincident=display({...graph,instances:graph.instances.map(i=>({...i,metre_transform:m(0)}))});
  expect(coincident.pickInstance(rayAt(.04),camera,[],.01)).toEqual({claimed:true});
  coincident.dispose();
});

it("accepts repeat clicks only on the same native occurrence path and member",()=>{
  const direct={instanceId:"block",objectId:"anchor"};
  const nested={...direct,instancePath:["block","east"]};
  expect(sameBlockAddressV2(direct,{...direct})).toBe(true);
  expect(sameBlockAddressV2(nested,{...direct,instancePath:["block","east"]})).toBe(true);
  expect(sameBlockAddressV2(nested,{...direct,instancePath:["block","west"]})).toBe(false);
  expect(sameBlockAddressV2(direct,nested)).toBe(false);
});
