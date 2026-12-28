import {expect,it} from "vitest";
import {mergeFloorUnderlay} from "./useDwgFloorUnderlays";
import type {ReferenceImage} from "../core/referenceImage";
import {placeDwgFloorRaster} from "../core/floorReferenceBinding";
const make=(id:string,source:string,level:string)=>{
  const image:ReferenceImage={id,name:id,dataUrl:"data:image/png;base64,",mimeType:"image/png",pixelWidth:100,pixelHeight:100,origin:{x:0,y:0,z:0},width:1,height:1,plane:"top",opacity:.65,visible:true};
  return placeDwgFloorRaster(image,{pixels_per_source_unit:1,pixel_offset_xy:[0,0],source_origin_xy:[0,100],y_direction:"negative"},
    {sourceSha256:source.repeat(64),sheetId:"sheet",pngSha256:"c".repeat(64),rasterSha256:"d".repeat(64),level,elevationM:3,sourceUnits:"Meters",nominalUnit:"m",sourceRegionXY:[0,0,100,100],sourceAnchors:[[0,0],[1,0]],worldAnchorsM:[[0,0],[1,0]]})!;
};
it("keeps independently visible same-floor disciplines and different levels, rebinds only the matching source crop",()=>{
 const a=make("architect","a","L1"),b=make("services","b","L1"),c=make("upper","a","L2");
 const combined=mergeFloorUnderlay(mergeFloorUnderlay([a],b),c);
 expect(combined.map(x=>[x.id,x.visible])).toEqual([["architect",true],["services",true],["upper",true]]);
 const next=mergeFloorUnderlay(combined,{...a,id:"rebind",opacity:.4});
 expect(next.map(x=>x.id)).toEqual(["services","upper","architect"]);
 expect(next[2].opacity).toBe(.4);expect(next[0]).toBe(combined[1]);
});
it("retains two separately bound layers from one drawing and replaces only the same layer on a floor",()=>{
  const walls=make("walls","a","L2"),grid={...make("grid","a","L2"),visible:false,opacity:.3};
  grid.dwgFloorBinding={...grid.dwgFloorBinding!,sheetId:"native-dxf-linework:grid-id"};
  const first=mergeFloorUnderlay([walls],grid);
  expect(first.map(x=>[x.id,x.visible,x.opacity])).toEqual([["walls",true,.65],["grid",false,.3]]);
  const second=mergeFloorUnderlay(first,{...walls,opacity:.2});
  expect(second.map(x=>[x.id,x.visible,x.opacity])).toEqual([["grid",false,.3],["walls",true,.2]]);
  expect(second[0]).toBe(first[1]);
});
