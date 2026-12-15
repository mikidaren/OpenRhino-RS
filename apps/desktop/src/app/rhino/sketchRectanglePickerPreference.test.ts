import {expect,it} from "vitest";
import {DocumentStore} from "../documentStore";
import {buildSketchRectangleMesh,decodeSketchRectangleOwners} from "../sketchRectangleOwners";
import {createSketchRectanglePicker} from "./sketchRectanglePicker";
import {createSketchRectangleRegionStore} from "./sketchRectangleRegionStore";

it("invalidates a rendered native R pull across preference off/on without blur or a document change",()=>{
  const store=new DocumentStore<number>(),capture=()=>0,publish=()=>{};
  const owners=decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/1",owners:[{meshId:"sheet",outer:{regionId:"parent",
    boundary:{corners:[[0,0,0],[4,0,0],[4,3,0],[0,3,0]],edgeIds:["a","b","c","d"]}}}]});
  const mesh=buildSketchRectangleMesh(owners[0]!,{name:"Rectangle",layer:"Default",color:[210,180,90]});
  expect(store.commit({sceneMeshes:[mesh],sketchRectangleOwners:owners},capture,publish)).toBe(true);
  const before=store.getSnapshot(),source=before.sceneMeshes[0]!;
  let live={enabled:true};
  function pick(){
    const token=live;
    const still=()=>token===live&&live.enabled;
    const adapter=createSketchRectangleRegionStore({store,capture,publish,enabled:still,editable:()=>true,
      allocateId:()=>"new",project:sceneMeshes=>({meshes:sceneMeshes,curves:[]})});
    return createSketchRectanglePicker({store,capture,publish,editable:()=>true,busy:()=>false,profile:()=>"sketchup",
      adapter:()=>adapter,supported:still})(source,0,"centerPull");
  }
  const first=pick();if(first.kind!=="editable")throw Error("Native R must arm whole-face P");
  const ghost=first.tool.preview(2)!;expect(first.tool.markRendered(ghost)).toBe(true);
  const {marker,revision,session}=store;
  live={enabled:false};live={enabled:true}; // Cross-tab revoke and reenable before any pointer or RAF event.
  expect([store.marker,store.revision,store.session]).toEqual([marker,revision,session]);
  expect(first.tool.closed).toBe(true);
  expect(first.tool.confirm(ghost)).toBe(false);
  expect(store.getSnapshot()).toBe(before);
  const second=pick();if(second.kind!=="editable")throw Error("Fresh gesture must still arm");
  const fresh=second.tool.preview(2)!;expect(second.tool.markRendered(fresh)).toBe(true);
  expect(second.tool.confirm(fresh)).toBe(true);
  expect(store.getSnapshot().sketchRectangleOwners).toHaveLength(0);
});
