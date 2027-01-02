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

it("renders ten thousand shared solid leaves, incrementally moves/hides them, and retains high-ID pick and marquee",()=>{
  const geometry=new THREE.BoxGeometry(1,1,1),edgeGeometry=new THREE.EdgesGeometry(geometry);
  const rows=(g:THREE.BufferGeometry,key:string)=>{
    const a=g.getAttribute(key);return Array.from({length:a.count},(_,i)=>[a.getX(i),a.getY(i),a.getZ(i)] as const);
  };
  const solid={...mesh,positions:rows(geometry,"position"),normals:rows(geometry,"normal"),
    indices:Array.from(geometry.index!.array),edges:rows(edgeGeometry,"position"),
    triangleFaceIds:Array.from({length:geometry.index!.count/3},(_,i)=>"face-"+i),
    edgeSegmentIds:Array.from({length:edgeGeometry.getAttribute("position").count/2},(_,i)=>"edge-"+i)};
  geometry.dispose();edgeGeometry.dispose();
  const layers=[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0] as const}];
  const graph:DisplayGraphV2={
    layers,materials:[],definitions:[{id:"unit",members:["member"]}],
    objects:[{...style,id:"member",owner,entityId:"native-member"}],
    instances:Array.from({length:10_000},(_,i)=>{
      const matrix=m((i%100)*3);matrix[1][3]=Math.floor(i/100)*3;
      return {...style,id:"root-"+i,owner:model,definition:"unit",metre_transform:matrix};
    }),definitionViews:[{objectId:"member",cache:solid}],
  };
  const surface=new THREE.MeshStandardMaterial(),wire=new THREE.LineBasicMaterial();
  const d=nativeDocumentDisplayV2(graph,surface,wire);
  expect(d.complete).toBe(true);
  expect(d.occluders).toHaveLength(1);
  const rendered=d.occluders[0] as THREE.InstancedMesh;
  expect(rendered).toBeInstanceOf(THREE.InstancedMesh);expect(rendered.count).toBe(10_000);
  expect(rendered.boundingBox!.max.toArray()).toEqual([297.5,297.5,.5]);
  const matrices=rendered.instanceMatrix,prototype=rendered.geometry;
  const merged=rendered.parent!.children.find(o=>o instanceof THREE.LineSegments) as THREE.LineSegments;
  const vertices=merged.geometry.getAttribute("position");
  const camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,50);
  camera.position.set(297,297,10);camera.lookAt(297,297,0);camera.updateMatrixWorld(true);
  const ray=(x=297,y=297)=>new THREE.Raycaster(new THREE.Vector3(x,y,10),new THREE.Vector3(0,0,-1));
  const pane={left:0,top:0,width:200,height:200};
  expect(d.pickInstance(ray(),camera,[],.05)).toEqual({claimed:true,pick:{instanceId:"root-9999",objectId:"member"}});
  expect(d.drawingMarquee({startX:88,curX:112,startY:88,curY:112},camera,pane)).toEqual(["root-9999"]);
  const locked={...graph,instances:[...graph.instances.slice(0,-1),{...graph.instances[9999],mode:"locked"}]};
  d.sync(locked);
  expect(d.occluders[0]).toBe(rendered);expect(rendered.instanceMatrix).toBe(matrices);
  expect(d.pickInstance(ray(),camera,[],.05)).toEqual({claimed:true});
  expect(d.drawingMarquee({startX:88,curX:112,startY:88,curY:112},camera,pane)).toEqual([]);
  d.sync(graph,{layers:{normal:false}});
  expect(d.occluders).toHaveLength(0);expect(rendered.count).toBe(0);
  d.sync(graph);
  expect(d.occluders[0]).toBe(rendered);expect(rendered.geometry).toBe(prototype);
  expect(rendered.instanceMatrix).toBe(matrices);expect(merged.geometry.getAttribute("position")).toBe(vertices);
  expect(d.pickInstance(ray(),camera,[],.05)).toEqual({claimed:true,pick:{instanceId:"root-9999",objectId:"member"}});
  const moved=m(300);moved[1][3]=297;
  d.sync({...graph,instances:[...graph.instances.slice(0,-1),{...graph.instances[9999],metre_transform:moved}]});
  expect(d.occluders[0]).toBe(rendered);expect(rendered.instanceMatrix).toBe(matrices);
  expect(d.pickInstance(ray(),camera,[],.05)).toBeUndefined();
  expect(d.pickInstance(ray(300),camera,[],.05)).toEqual({claimed:true,pick:{instanceId:"root-9999",objectId:"member"}});
  const cover=new THREE.Mesh(new THREE.PlaneGeometry(1,1),new THREE.MeshBasicMaterial());
  cover.position.set(300,297,2);cover.updateMatrixWorld(true);
  expect(d.pickInstance(ray(300),camera,[cover],.05)).toBeUndefined();
  cover.geometry.dispose();cover.material.dispose();d.dispose();surface.dispose();wire.dispose();
});

it("keeps ordinary fallback for reflected, sheared and transparent presentation and nested occurrence IDs",()=>{
  const g:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],
    materials:[],definitions:[{id:"unit",members:["member"]},{id:"nested",members:["nested-child"]}],
    objects:[{...style,id:"member",owner,entityId:"native-member"}],
    instances:[...Array.from({length:4},(_,i)=>({...style,id:"r"+i,owner:model,definition:"nested",metre_transform:m(i*3)})),
      {...style,id:"nested-child",owner:{kind:"definition",id:"nested"},definition:"unit",metre_transform:m(0)},
      {...style,id:"reflection",owner:model,definition:"unit",metre_transform:[[-1,0,0,12],[0,1,0,0],[0,0,1,0],[0,0,0,1]]},
      {...style,id:"shear",owner:model,definition:"unit",metre_transform:[[1,.5,0,15],[0,1,0,0],[0,0,1,0],[0,0,0,1]]}],
    definitionViews:[{objectId:"member",cache:{...mesh,edges:[[0,0,0],[1,0,0],[1,0,0],[0,1,0],[0,1,0],[0,0,0]]}}],
  };
  const surface=new THREE.MeshStandardMaterial(),wire=new THREE.LineBasicMaterial(),d=nativeDocumentDisplayV2(g,surface,wire);
  expect(d.occluders.filter(o=>o instanceof THREE.InstancedMesh)).toHaveLength(1);
  expect(d.occluders).toHaveLength(3);
  const camera=new THREE.OrthographicCamera(-20,20,20,-20,.1,50);
  camera.position.z=10;camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  expect(d.pickInstance(new THREE.Raycaster(new THREE.Vector3(9.1,.1,10),new THREE.Vector3(0,0,-1)),camera,[],.05))
    .toEqual({claimed:true,pick:{instanceId:"r3",objectId:"member"}});
  d.setMode("ghosted");
  expect(d.occluders).toHaveLength(6);expect(d.occluders.every(o=>!(o instanceof THREE.InstancedMesh))).toBe(true);
  d.setMode("shaded");
  expect(d.occluders).toHaveLength(3);
  d.dispose();surface.dispose();wire.dispose();
});

it("keeps six staged translucent root placements individually drawable rather than opaque-batching the preview",()=>{
  const graph:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],
    materials:[],definitions:[{id:"unit",members:["member"]}],
    objects:[{...style,id:"member",owner,entityId:"native-member"}],
    instances:Array.from({length:6},(_,i)=>({...style,id:"preview-"+i,owner:model,definition:"unit",metre_transform:m(i*3)})),
    definitionViews:[{objectId:"member",cache:{...mesh,edges:[[0,0,0],[1,0,0]],edgeSegmentIds:["e"]}}],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial(),"shaded",undefined,false);
  expect(d.complete).toBe(true);
  expect(d.occluders).toHaveLength(6);
  expect(d.occluders.every(o=>!(o instanceof THREE.InstancedMesh))).toBe(true);
  expect(graph.instances.map(r=>d.root.getObjectByName("Native block "+r.id)!.getWorldPosition(new THREE.Vector3()).x)).toEqual([0,3,6,9,12,15]);
  expect(d.occluders.every(o=>o.geometry===d.occluders[0].geometry)).toBe(true);
  d.dispose();
});

it("renders a complex repeated edge prototype with shared fallback geometry instead of expanding over the draw-buffer budget",()=>{
  const edges=Array.from({length:16_384},(_,i)=>[i%128,Math.floor(i/128),0] as const);
  const graph:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],
    materials:[],definitions:[{id:"unit",members:["member"]}],
    objects:[{...style,id:"member",owner,entityId:"native-member"}],
    instances:Array.from({length:1024},(_,i)=>{const t=m((i%32)*3);t[1][3]=Math.floor(i/32)*3;return {...style,id:"complex-"+i,owner:model,definition:"unit",metre_transform:t};}),
    definitionViews:[{objectId:"member",cache:{...mesh,edges,edgeSegmentIds:Array.from({length:edges.length/2},(_,i)=>"e"+i)}}],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  expect(d.complete).toBe(true);expect(d.occluders).toHaveLength(1024);
  expect(d.occluders.every(o=>!(o instanceof THREE.InstancedMesh)&&o.geometry===d.occluders[0].geometry)).toBe(true);
  const wires:THREE.LineSegments[]=[];d.root.traverse(o=>{if(o instanceof THREE.LineSegments)wires.push(o);});
  expect(wires).toHaveLength(1024);expect(wires.every(o=>o.geometry===wires[0].geometry)).toBe(true);
  expect(wires[0].geometry.getAttribute("position").count).toBe(edges.length);
  d.dispose();
});

it("retains the actual local placement of a nested fallback under a far rotated nonuniform root",()=>{
  const rz=Math.PI/6,c=Math.cos(rz),s=Math.sin(rz);
  const rootMatrix=[[c*.001,-s*1000,0,1e8+.125],[s*.001,c*1000,0,-1e8+.25],[0,0,1,1e8+1],[0,0,0,1]];
  const childMatrix=[[1,0,0,.001],[0,1,0,.002],[0,0,1,.003],[0,0,0,1]];
  const graph:DisplayGraphV2={
    layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],
    materials:[],definitions:[{id:"unit",members:["child"]},{id:"nested",members:["member"]}],
    objects:[{...style,id:"member",owner:{kind:"definition",id:"nested"},entityId:"native-member"}],
    instances:[{...style,id:"root",owner:model,definition:"unit",metre_transform:rootMatrix},
      {...style,id:"child",owner,definition:"nested",metre_transform:childMatrix}],
    definitionViews:[{objectId:"member",cache:mesh}],
  };
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial(),"shaded",undefined,false);
  expect(d.complete).toBe(true);
  const holder=d.root.getObjectByName("Native block root")!;
  expect(holder.children[0].matrix.elements.slice(12,15)).toEqual([.001,.002,.003]);
  d.dispose();
});

it("draws selected opaque Block leaves in temporary instance buckets without replacing holders, exact picks, or mixed curve members",()=>{
  const body={...mesh,edges:[[0,0,0],[1,0,0],[1,0,0],[0,1,0],[0,1,0],[0,0,0]] as const,edgeSegmentIds:["a","b","c"]};
  const graph:DisplayGraphV2={layers:[{id:"normal",visible:true,locked:false,parent:null,material:null,color:[37,67,97,0]}],materials:[],
    definitions:[{id:"unit",members:["member","curve-member"]}],objects:[{...style,id:"member",owner,entityId:body.bodyId},{...style,id:"curve-member",owner,entityId:"line-member"}],
    instances:Array.from({length:128},(_,i)=>({...style,id:`root-${i}`,owner:model,definition:"unit",metre_transform:m(i*2)})),
    definitionViews:[{objectId:"member",cache:body},{objectId:"curve-member",cache:{entityId:"line-member",representation:"line",placement:body.placement,positions:[[0,0,2],[1,0,2]]}}]};
  const d=nativeDocumentDisplayV2(graph,new THREE.MeshStandardMaterial(),new THREE.LineBasicMaterial());
  d.setSelectedInstances(new Set(graph.instances.map(r=>r.id)));
  const original=d.root.children,holder=d.instanceGroup("root-0")!,children=holder.children,bodyMesh=children[0].children[0] as THREE.Mesh;
  const camera=new THREE.OrthographicCamera(-300,300,300,-300,.1,100);camera.position.set(0,0,10);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const ray=new THREE.Raycaster(new THREE.Vector3(.1,.1,10),new THREE.Vector3(0,0,-1));
  const hit=d.pickInstance(ray,camera,[],.01);expect(hit).toMatchObject({pick:{instanceId:"root-0",objectId:"member"}});
  const draw=()=>{const instances:THREE.InstancedMesh[]=[],curves:THREE.Line[]=[];d.root.traverse(o=>{if(o instanceof THREE.InstancedMesh&&o.count)instances.push(o);if(o instanceof THREE.Line&&! (o instanceof THREE.LineSegments)&&o.parent?.parent?.name.startsWith("Native block "))curves.push(o);});return {instances,curves};};
  const ordinary=draw();expect(ordinary.instances).toHaveLength(0);
  holder.matrix.makeTranslation(2,0,0);expect(d.renderSelected(draw).instances).toHaveLength(0);holder.matrix.makeTranslation(0,0,0);
  const batch=d.renderSelected(draw);expect(batch.instances.reduce((n,o)=>n+o.count,0)).toBe(128);expect(batch.instances).toHaveLength(1);expect(batch.curves).toHaveLength(128); // native curve leaves remain
  expect(batch.instances[0].geometry).toBe(bodyMesh.geometry);expect(batch.instances[0].material).toBe(bodyMesh.material);
  expect((batch.instances[0].material as THREE.MeshStandardMaterial).color.getHex()).toBe(0xffd43b);
  expect(d.renderSelected(draw).instances).toEqual(batch.instances);expect(d.root.children).toBe(original);expect(holder.children).toBe(children);expect(d.instanceGroup("root-0")).toBe(holder);
  expect(d.pickInstance(ray,camera,[],.01)).toEqual(hit);expect(d.instanceBounds("root-0")?.min.x).toBe(0);
  // The Gumball operates on the same real holder outside the paint. No proxy
  // leaks into its geometry; the following authoritative graph update rebases.
  holder.matrix.makeTranslation(3,0,0);holder.updateWorldMatrix(true,true);expect(d.instanceBounds("root-0")?.min.x).toBe(3);expect(d.renderSelected(draw).instances).toHaveLength(0);holder.matrix.makeTranslation(0,0,0);holder.updateWorldMatrix(true,true);
  expect(d.renderSelected(draw).instances).toEqual(batch.instances);
  holder.visible=false;expect(d.renderSelected(draw).instances).toHaveLength(0);holder.visible=true;
  const moved={...graph,instances:graph.instances.map((r,i)=>i?r:{...r,metre_transform:m(300)})};d.sync(moved);
  const next=d.renderSelected(draw);const placement=new THREE.Matrix4();next.instances[0].getMatrixAt(0,placement);expect(placement.elements[12]).toBe(300);
  expect(d.instanceBounds("root-0")?.min.x).toBe(300);
  d.setClipping([new THREE.Plane(new THREE.Vector3(1,0,0),0)]);expect(d.renderSelected(draw).instances).toHaveLength(0);d.setClipping([]);
  d.sync({...moved,layers:[{...graph.layers[0],visible:false}]});expect(d.renderSelected(draw).instances).toHaveLength(0);expect(d.renderSelected(draw).curves).toHaveLength(0);expect(d.instanceGroup("root-0")).toBeUndefined();
  d.dispose();
});
