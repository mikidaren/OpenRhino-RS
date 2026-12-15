import { describe, expect, it, vi } from "vitest";
import { admitsCadPilotGpu } from "./cadPilotGpu";

type PilotGl=Parameters<typeof admitsCadPilotGpu>[0];
function context({driver="ANGLE (NVIDIA RTX)"}:{driver?:string|null}={}){
  const gl={
    MAX_TEXTURE_IMAGE_UNITS:1,MAX_COMBINED_TEXTURE_IMAGE_UNITS:2,MAX_ARRAY_TEXTURE_LAYERS:3,MAX_TEXTURE_SIZE:4,
    isContextLost:vi.fn(()=>false),
    getExtension:vi.fn((name:string)=>name==="WEBGL_debug_renderer_info"
      ? driver===null?null:{UNMASKED_RENDERER_WEBGL:6}
      : name==="EXT_texture_filter_anisotropic"?{MAX_TEXTURE_MAX_ANISOTROPY_EXT:5}:null),
    getParameter:vi.fn((key:number)=>[0,32,64,2048,8192,16,driver][key]),
  };
  return gl;
}
const accepts=(gl:ReturnType<typeof context>)=>admitsCadPilotGpu(gl as unknown as PilotGl);

describe("local CAD pilot GPU capability",()=>{
  it("does not classify absent driver information or software as certified hardware",()=>{
    expect(accepts(context())).toBe(true);
    for(const driver of [null,"","   ","Generic Renderer","ANGLE (Intel, WARP)","ANGLE (Vulkan SwiftShader Device)","llvmpipe","Microsoft Basic Render Driver"])
      expect(accepts(context({driver}))).toBe(false);
  });
  it("denies lost GL, absent required sampler support or insufficient budget",()=>{
    const lost=context();lost.isContextLost.mockReturnValue(true);
    expect(accepts(lost)).toBe(false);
    expect(lost.getExtension).not.toHaveBeenCalled();
    const low=context();
    low.getParameter.mockImplementation(key=>key===6?"Intel Iris":4);
    expect(accepts(low)).toBe(false);
    const shortArrays=context();
    shortArrays.getParameter.mockImplementationOnce(()=> "Intel Iris").mockImplementationOnce(()=> "Intel Iris")
      .mockImplementationOnce(()=>16).mockImplementationOnce(()=>32).mockImplementationOnce(()=>64)
      .mockImplementationOnce(()=>8192).mockImplementationOnce(()=>127);
    expect(accepts(shortArrays)).toBe(false);
    const throws=context();throws.getExtension.mockImplementation(()=>{throw Error("driver privacy");});
    expect(accepts(throws)).toBe(false);
  });
});
