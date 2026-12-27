import {expect,it} from "vitest";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {collectDrawingScope} from "./make2dWorkbenchB1";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

it("preserves drawing-only occurrence ids on mixed selection, add/subtract and invalidates across projection replacement",()=>{
 const view:KernelReadProjectionV2={documentId:"test",revision:1,caches:[],unavailable:[],undoDepth:0,redoDepth:0};
 const picks=createExactInteractionSelectionV2();
 picks.marquee(view,{bodies:[],curves:[],drawingOccurrences:["block-a"]},"replace");
 expect(picks.get().group).toBeUndefined();expect(picks.get().body).toBeUndefined();
 expect(collectDrawingScope(picks.get(),view,[])).toEqual({ids:["block-a"]});
 picks.marquee(view,{bodies:[],curves:[],drawingOccurrences:["block-b"]},"add");
 expect(collectDrawingScope(picks.get(),view,["loose"])).toEqual({ids:["block-a","block-b","loose"]});
 picks.marquee(view,{bodies:[],curves:[],drawingOccurrences:["block-a"]},"remove");
 expect(collectDrawingScope(picks.get(),view,[])).toEqual({ids:["block-b"]});
 expect(collectDrawingScope(picks.get(),{...view,revision:2},[])).toEqual({ids:[]});
 picks.clear();expect(collectDrawingScope(picks.get(),view,[])).toBeUndefined();
});
