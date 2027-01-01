import {expect,it} from "vitest";
import {DocumentStore} from "./documentStore";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {DraftingAnnotation} from "../viewport/drafting";

it("interleaves annotations with native undo and redo without replacing the native read",()=>{
  const store=new DocumentStore<DraftingAnnotation[]>(),binding=store.bindKernelReadProjectionV2("native-dimension")!;
  let annotations:DraftingAnnotation[]=[];
  const capture=()=>annotations.map(a=>structuredClone(a));
  const restore=(a:DraftingAnnotation[],scope:string)=>{expect(scope).toBe("annotations");annotations=a;};
  const read=(revision:number,undoDepth:number,redoDepth:number):KernelReadProjectionV2=>({documentId:"native-dimension",revision,undoDepth,redoDepth,caches:[],unavailable:[]});
  const publish=(view:KernelReadProjectionV2,direction?:"undo"|"redo")=>{
    const previous=store.getKernelReadProjectionV2();const clear=previous&&direction?store.expectNativeHistoryTravelV2(direction,previous):undefined;
    expect(binding.holdAuthoring()).toBe(true);expect(binding.accept(view,view)).toBe(true);binding.releaseAuthoring();clear?.();
  };
  expect(binding.accept(read(0,0,0),read(0,0,0))).toBe(true);
  const annotation:DraftingAnnotation={kind:"dot",id:"first",position:{x:0,y:0,z:0},radius:.2,text:"one"};
  publish(read(1,1,0));
  const add=(a:DraftingAnnotation)=>{const next=[...annotations,a];expect(store.commit({annotations:next},capture,()=>annotations=next)).toBe(true);};
  add(annotation);expect(store.canTravelNativeAnnotations("undo")).toBe(true);
  publish(read(2,2,0));expect(store.canTravelNativeAnnotations("undo")).toBe(false);
  publish(read(3,1,1),"undo");const native=store.getKernelReadProjectionV2();
  expect(store.undo(capture,restore)).toBe(true);expect(annotations).toEqual([]);expect(store.getKernelReadProjectionV2()).toBe(native);
  publish(read(4,0,2),"undo");expect(store.canTravelNativeAnnotations("redo")).toBe(false);
  publish(read(5,1,1),"redo");const nativeAgain=store.getKernelReadProjectionV2();
  expect(store.redo(capture,restore)).toBe(true);expect(annotations).toEqual([annotation]);expect(store.getKernelReadProjectionV2()).toBe(nativeAgain);
  publish(read(6,2,0),"redo");expect(store.canTravelNativeAnnotations("redo")).toBe(false);
  // Undo native and then change annotation metadata: old native redo must not
  // be exposed even if the native carrier still retains a redo transition.
  publish(read(7,1,1),"undo");expect(store.undo(capture,restore)).toBe(true);
  add({...annotation,id:"replacement"});expect(store.canRedoNativeHistoryV2()).toBe(false);expect(store.canTravelNativeAnnotations("redo")).toBe(false);
  expect(store.undo(capture,restore)).toBe(true);expect(store.canRedoNativeHistoryV2()).toBe(false);
  expect(store.redo(capture,restore)).toBe(true);expect(annotations[0].id).toBe("replacement");
  publish(read(8,2,0));expect(store.canRedoNativeHistoryV2()).toBe(true);
});


it("uses one native-depth host journal for a light, annotation, light move and deletion",()=>{
  type State={lights:import("../core/sceneLightModel").SceneLight[];annotations:DraftingAnnotation[]};
  const store=new DocumentStore<State>(),binding=store.bindKernelReadProjectionV2("lights")!;
  let state:State={lights:[],annotations:[]};
  const capture=()=>structuredClone(state),restore=(next:State,scope:string)=>{expect(scope).toBe("annotations");state=next;};
  const read=(revision:number,undoDepth:number,redoDepth:number):KernelReadProjectionV2=>({documentId:"lights",revision,undoDepth,redoDepth,caches:[],unavailable:[]});
  const publish=(revision:number,depth:number,redo:number,direction?:"undo"|"redo")=>{
    const previous=store.getKernelReadProjectionV2();const clear=previous&&direction?store.expectNativeHistoryTravelV2(direction,previous):undefined;
    const view=read(revision,depth,redo);expect(binding.holdAuthoring()).toBe(true);expect(binding.accept(view,view)).toBe(true);binding.releaseAuthoring();clear?.();
  };
  const light:State["lights"][number]={id:"lamp",name:"Lamp",kind:"PointLight",position:[0,0,3],target:[0,0,0],color:"#ffffff",intensity:1,distance:0,angleDeg:45,enabled:true,castShadow:false};
  const patch=(lights:State["lights"])=>store.commit({sceneLights:lights},capture,()=>{state={...state,lights};});
  expect(binding.accept(read(0,0,0),read(0,0,0))).toBe(true);
  publish(1,1,0);expect(patch([light])).toBe(true);
  const dot:DraftingAnnotation={kind:"dot",id:"dot",position:{x:1,y:1,z:0},radius:.2,text:"one"};
  expect(store.commit({annotations:[dot]},capture,()=>{state={...state,annotations:[dot]};})).toBe(true);
  publish(2,2,0);const moved={...light,position:[1,0,3] as [number,number,number]};
  expect(patch([moved])).toBe(true);expect(patch([])).toBe(true);
  const native=store.getKernelReadProjectionV2();
  expect(store.undo(capture,restore)).toBe(true);expect(state.lights).toEqual([moved]);
  expect(store.undo(capture,restore)).toBe(true);expect(state.lights).toEqual([light]);expect(store.getKernelReadProjectionV2()).toBe(native);
  expect(store.undo(capture,restore)).toBe(false);
  publish(3,1,1,"undo");expect(store.undo(capture,restore)).toBe(true);expect(state.annotations).toEqual([]);expect(state.lights).toEqual([light]);
  expect(store.undo(capture,restore)).toBe(true);expect(state.lights).toEqual([]);
  expect(store.redo(capture,restore)).toBe(true);expect(state.lights).toEqual([light]);
  expect(store.redo(capture,restore)).toBe(true);expect(state.annotations).toEqual([dot]);
  publish(4,2,0,"redo");expect(store.redo(capture,restore)).toBe(true);expect(state.lights).toEqual([moved]);expect(store.redo(capture,restore)).toBe(true);expect(state.lights).toEqual([]);
  expect(binding.holdAuthoring()).toBe(true);expect(patch([light])).toBe(false);binding.releaseAuthoring();
});


it("does not seize an ordinary document's existing history when a light is authored",()=>{
  type Row=import("../core/sceneLightModel").SceneLight;
  const store=new DocumentStore<Row[]>();let lights:Row[]=[];
  const capture=()=>structuredClone(lights);
  expect(store.commit({sceneMeshes:[],sceneCurves:[]},capture,()=>{})).toBe(true);
  const lamp:Row={id:"ordinary",name:"Ordinary",kind:"PointLight",position:[0,0,2],target:[0,0,0],color:"#fff",intensity:1,distance:0,angleDeg:45,enabled:true,castShadow:false};
  expect(store.commit({sceneLights:[lamp]},capture,()=>{lights=[lamp];})).toBe(true);
  expect(store.bindKernelReadProjectionV2("not-allowed")).toBeUndefined();
  expect(store.undo(capture,next=>{lights=next;})).toBe(true);expect(lights).toEqual([]);
  expect(store.redo(capture,next=>{lights=next;})).toBe(true);expect(lights).toEqual([lamp]);
});
