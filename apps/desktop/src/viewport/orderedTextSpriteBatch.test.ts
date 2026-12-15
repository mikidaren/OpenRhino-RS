import { describe,expect,it,vi } from "vitest";
import { BatchResources,buildShaderProgramGuard,buildTextRangeMapShader,withTextDisplayProxy } from "./orderedTextSpriteBatch";

describe("experimental display-only text batches",()=>{
  it("takes uniform-flow gradients before statically named sampler branches",()=>{
    const shader=buildTextRangeMapShader(4)!;
    expect(shader.declarations.match(/sampler2DArray draftArray\d/g)).toHaveLength(4);
    expect(shader.mapChunk.match(/textureGrad\(draftArray\d,vec3\(vMapUv,vDraftLayer\),draftDx,draftDy\)/g)).toHaveLength(4);
    expect(shader.mapChunk.indexOf("dFdx(vMapUv)")).toBeLessThan(shader.mapChunk.indexOf("vDraftPage <="));
    expect(shader.mapChunk.indexOf("dFdy(vMapUv)")).toBeLessThan(shader.mapChunk.indexOf("vDraftPage <="));
    expect(shader.mapChunk).not.toMatch(/textureLod|texture2D\( map/);
    for(const count of [0,5,1.5,Infinity])expect(buildTextRangeMapShader(count)).toBeNull();
  });
  it("refuses missing/failed driver programs before any normal geometry or color is hidden",()=>{
    const material={};
    const link=vi.fn(()=>true), compile=vi.fn(()=>new Set([material])), lost=vi.fn(()=>false);
    const get=vi.fn(()=>({currentProgram:{program:{}}}));
    const gl={LINK_STATUS:1,getProgramParameter:link,isContextLost:lost};
    const check=()=>buildShaderProgramGuard(
      {compile,getContext:()=>gl,properties:{get}} as unknown as Parameters<typeof buildShaderProgramGuard>[0],
      {} as Parameters<typeof buildShaderProgramGuard>[1],{} as Parameters<typeof buildShaderProgramGuard>[2],
      {} as Parameters<typeof buildShaderProgramGuard>[3]);
    expect(check()).toBe(true);
    link.mockReturnValueOnce(false);
    expect(check()).toBe(false);
    get.mockImplementationOnce(()=>({currentProgram:{program:null}}) as never);
    expect(check()).toBe(false);
    lost.mockReturnValueOnce(true);
    expect(check()).toBe(false);
    compile.mockImplementationOnce(()=>{throw Error("unsupported compile");});
    expect(check()).toBe(false);
  });
  it("never leaves temporary visibility behind, including exceptional rendering",()=>{
    const native={visible:true},proxy={visible:false};
    expect(withTextDisplayProxy(native,proxy,()=>({native:native.visible,proxy:proxy.visible})))
      .toEqual({native:false,proxy:true});
    expect([native.visible,proxy.visible]).toEqual([true,false]);
    expect(()=>withTextDisplayProxy(native,proxy,()=>{throw Error("render");})).toThrow("render");
    expect([native.visible,proxy.visible]).toEqual([true,false]);
  });
  it("disposes each owned draw resource once, never the originals",()=>{
    const orig={dispose:vi.fn()}, texture={dispose:vi.fn()}, geometries=[{dispose:vi.fn()},{dispose:vi.fn()}];
    const batch=new BatchResources();
    batch.own(texture);batch.own(texture);
    for(const item of geometries)batch.own(item);
    batch.dispose();batch.dispose();
    expect(texture.dispose).toHaveBeenCalledTimes(1);
    expect(geometries.every(x=>x.dispose.mock.calls.length===1)).toBe(true);
    expect(orig.dispose).not.toHaveBeenCalled();
    expect(()=>batch.own(orig)).toThrow("released");
  });
});
