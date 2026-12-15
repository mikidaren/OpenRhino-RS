import { CanvasTexture, LinearFilter, LinearMipmapLinearFilter, SRGBColorSpace } from "three";
import { afterEach,beforeEach,describe,expect,it,vi } from "vitest";
import { buildReadOnlyTextAtlas, type TextAtlasScope } from "./layeredTextAtlas";

class TestCanvas {
  reads=0;
  colorSpace="srgb";
  readonly rgba:Uint8ClampedArray;
  constructor(public width=3,public height=2,public marker=60){
    this.rgba=new Uint8ClampedArray(width*height*4);
    this.rgba[width*4]=marker;this.rgba[width*4+3]=112; // bottom edge, straight-alpha color
  }
  getContext(){return {
    getContextAttributes:()=>({colorSpace:this.colorSpace}),
    getImageData:()=>{this.reads++;return {colorSpace:this.colorSpace,data:this.rgba.slice()};},
  };}
}

const limits={maxSide:64,maxLayers:3,maxPages:4,maxSourceRasters:16,maxBytes:65536};
const receipt = ():TextAtlasScope => ({generation:{},selectedAnnotationId:null,ordinaryUnselectedTextOnly:true});
function raster(id:string,width=3,height=2,marker=60){
  const canvas=new TestCanvas(width,height,marker);
  const texture=new CanvasTexture(canvas as unknown as HTMLCanvasElement);
  texture.colorSpace=SRGBColorSpace;texture.anisotropy=4;
  return {id,canvas,texture};
}

beforeEach(()=>vi.stubGlobal("HTMLCanvasElement",TestCanvas));
afterEach(()=>vi.unstubAllGlobals());

describe("read-only layered drafting atlas lifetime",()=>{
  it("banks real Texture objects by full size, retains native sampler and texture source bytes",()=>{
    const a=raster("a"),b=raster("b",7,3,100),c=raster("c",3,2,200),ticket=receipt();
    const result=buildReadOnlyTextAtlas([a,b,c],ticket,limits);
    expect(result.kind).toBe("atlas");
    if(result.kind!=="atlas")throw Error(result.reason);
    const {atlas}=result;
    expect(atlas.pages.map(({width,height,ids})=>[width,height,ids])).toEqual([[3,2,["a","c"]],[7,3,["b"]]]);
    expect(atlas.bindings.get("c")).toEqual({binding:atlas.pages[0].binding,layer:1});
    const page=atlas.pages[0].texture;
    expect(page).toMatchObject({colorSpace:SRGBColorSpace,magFilter:LinearFilter,minFilter:LinearMipmapLinearFilter,
      flipY:false,premultiplyAlpha:false,generateMipmaps:true,anisotropy:4,unpackAlignment:1});
    const packed=page.image.data as Uint8Array;
    expect([...packed.slice(0,4)]).toEqual([60,0,0,112]);
    expect([...packed.slice(24,28)]).toEqual([200,0,0,112]);
    expect([...a.canvas.rgba.slice(12,16)]).toEqual([60,0,0,112]);
    expect(atlas.use(ticket)).toBe(true);
    atlas.dispose();
  });
  it("does not start readbacks if a label is selected or the plan cannot fit",()=>{
    const a=raster("safe"),ticket=receipt();
    expect(buildReadOnlyTextAtlas([a],{...ticket,selectedAnnotationId:"tag-1"},limits)).toEqual({kind:"native",reason:"selected"});
    expect(buildReadOnlyTextAtlas([a],{...ticket,ordinaryUnselectedTextOnly:false},limits)).toEqual({kind:"native",reason:"source"});
    expect(buildReadOnlyTextAtlas([a],ticket,{...limits,maxBytes:4})).toEqual({kind:"native",reason:"budget"});
    expect(a.canvas.reads).toBe(0);
  });
  it("retires pages once on a source update and never disposes either input texture",()=>{
    const a=raster("a"),b=raster("b"),ticket=receipt();
    const result=buildReadOnlyTextAtlas([a,b],ticket,limits);
    if(result.kind!=="atlas")throw Error(result.reason);
    const {atlas}=result, inputDispose=vi.fn(), outputDispose=vi.fn();
    a.texture.addEventListener("dispose",inputDispose);b.texture.addEventListener("dispose",inputDispose);
    const page=atlas.pages[0].texture;
    page.addEventListener("dispose",outputDispose);
    a.texture.needsUpdate=true;
    expect(atlas.use(ticket)).toBe(false);
    expect(atlas.use(ticket)).toBe(false);
    atlas.dispose();
    expect(outputDispose).toHaveBeenCalledTimes(1);
    expect(inputDispose).not.toHaveBeenCalled();
    expect(atlas.bindings.size).toBe(0);
    expect(page.image.data?.byteLength).toBe(0);
  });
  it("retires across document generations, source disposal/resize and annotation selection",()=>{
    for(const why of ["generation","dispose","resize","selection"]){
      const a=raster("a"),ticket=receipt();
      const result=buildReadOnlyTextAtlas([a],ticket,limits);
      if(result.kind!=="atlas")throw Error(result.reason);
      if (why==="dispose")a.texture.dispose();
      if (why==="resize")a.canvas.width=4;
      const next=why==="generation"?receipt():why==="selection"?{...ticket,selectedAnnotationId:"a"}:ticket;
      expect(result.atlas.use(next)).toBe(false);
      expect(result.atlas.bindings.size).toBe(0);
    }
  });
  it("rejects custom UV, sampler, shared or wide-gamut input without overwriting it",()=>{
    const ticket=receipt(), altered=raster("tint");
    altered.texture.offset.x=.01;
    expect(buildReadOnlyTextAtlas([altered],ticket,limits)).toEqual({kind:"native",reason:"source"});
    const nearest=raster("nearest");nearest.texture.minFilter=LinearFilter;
    expect(buildReadOnlyTextAtlas([nearest],ticket,limits)).toEqual({kind:"native",reason:"source"});
    const alias=raster("alias");
    expect(buildReadOnlyTextAtlas([alias,{...alias,id:"same input"}],ticket,limits)).toEqual({kind:"native",reason:"source"});
    const p3=raster("wide");p3.canvas.colorSpace="display-p3";
    expect(buildReadOnlyTextAtlas([p3],ticket,limits)).toEqual({kind:"native",reason:"readback"});
    expect(p3.canvas.reads).toBe(0);
  });
});
