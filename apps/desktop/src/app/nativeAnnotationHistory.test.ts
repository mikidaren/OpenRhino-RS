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
