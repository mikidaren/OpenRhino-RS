import { describe,expect,it } from "vitest";
import { copyCanvasRowsIntoLayer,fullMipRgbaBytes,nativeDraftingRasterSampling,planLayeredTextAtlas } from "./layeredTextAtlasPlan";

const options={maxSide:512,maxLayers:2,maxPages:4,maxSourceRasters:16,maxBytes:32768};
const source=(id:string,width=8,height=6)=>({id,width,height,sampling:nativeDraftingRasterSampling});
describe("drafting layered atlas plan",()=>{
  it("keeps NPOT originals whole and banks by exact dimensions/layer limit, not by length or atlas shelf",()=>{
    const out=planLayeredTextAtlas([source("a"),source("b",7,6),source("c"),source("d")],options);
    expect(out.kind).toBe("pages");
    if(out.kind!=="pages")throw Error(out.reason);
    expect(out.pages.map(({width,height,ids})=>[width,height,ids])).toEqual([
      [8,6,["a","c"]],[8,6,["d"]],[7,6,["b"]],
    ]);
    expect(out.pages.map(page=>page.binding)).toEqual(["drafting-layer-page-0","drafting-layer-page-1","drafting-layer-page-2"]);
    expect(fullMipRgbaBytes(7,6)).toBe(4*(42+9+1));
    expect(out.bytes).toBe(out.pages.reduce((total,page)=>total+page.baseBytes+page.mipBytes,out.readbackBytes));
  });
  it("declines the complete attempt on GPU size, layer-pages, source count or CPU+GPU mip budget",()=>{
    const rasters=[source("a"),source("b"),source("c")];
    expect(planLayeredTextAtlas(rasters,{...options,maxPages:1})).toEqual({kind:"native",reason:"budget"});
    expect(planLayeredTextAtlas(rasters,{...options,maxSourceRasters:2})).toEqual({kind:"native",reason:"budget"});
    expect(planLayeredTextAtlas(rasters,{...options,maxSide:7})).toEqual({kind:"native",reason:"budget"});
    const bytes=3*(8*6*4+fullMipRgbaBytes(8,6))+8*6*4;
    expect(planLayeredTextAtlas(rasters,{...options,maxBytes:bytes-1})).toEqual({kind:"native",reason:"budget"});
    expect(planLayeredTextAtlas(rasters,{...options,maxBytes:bytes}).kind).toBe("pages");
  });
  it("never weakens an authored sampler or color/alpha representation",()=>{
    for(const patch of [{colorSpace:"linear"},{alpha:"premultiplied"},{wrap:"repeat"},{origin:"bottom-left"},
      {min:"linear"},{mag:"nearest"},{mipmaps:false},{anisotropy:1},{format:"rgb8"}]){
      const bad={...source("unsafe"),sampling:{...nativeDraftingRasterSampling,...patch}};
      expect(planLayeredTextAtlas([source("safe"),bad],options)).toEqual({kind:"native",reason:"sampling"});
    }
    expect(planLayeredTextAtlas([source("a"),source("a")],options)).toEqual({kind:"native",reason:"invalid"});
    expect(planLayeredTextAtlas([source("a",Number.NaN,6)],options)).toEqual({kind:"native",reason:"invalid"});
  });
  it("vertically reflects complete RGBA including see-through margins, without cross-layer writes",()=>{
    const row0=[0,0,0,0, 230,55,100,128, 0,0,0,0];
    const row1=[0,0,0,15, 230,55,100,240, 0,0,0,32];
    const raw=new Uint8ClampedArray([...row0,...row1]), packed=new Uint8Array(3*raw.length).fill(19);
    expect(copyCanvasRowsIntoLayer(packed,raw,3,2,1)).toBe(true);
    expect([...packed.slice(raw.length,2*raw.length)]).toEqual([...row1,...row0]);
    expect([...packed.slice(0,raw.length),...packed.slice(2*raw.length)]).toEqual(Array(2*raw.length).fill(19));
    expect([...raw]).toEqual([...row0,...row1]);
    const old=packed.slice();
    expect(copyCanvasRowsIntoLayer(packed,raw,3,2,3)).toBe(false);
    expect(copyCanvasRowsIntoLayer(packed,raw.subarray(1),3,2,1)).toBe(false);
    expect(packed).toEqual(old);
  });
});
