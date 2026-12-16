import { isSoftwareRenderer } from "./softwareRenderer";

type PilotGl=Pick<WebGL2RenderingContext,"getExtension"|"getParameter"|"isContextLost"|
  "MAX_TEXTURE_IMAGE_UNITS"|"MAX_COMBINED_TEXTURE_IMAGE_UNITS"|"MAX_ARRAY_TEXTURE_LAYERS"|"MAX_TEXTURE_SIZE">;

/** Conservative, local-only check. No identifier leaves the call, and a
 * blocked debug extension is not positive evidence of hardware rendering. */
export function admitsCadPilotGpu(gl:PilotGl):boolean {
  try {
    if(gl.isContextLost())return false;
    const debug=gl.getExtension("WEBGL_debug_renderer_info");
    const driver=debug&&gl.getParameter(debug.UNMASKED_RENDERER_WEBGL);
    if(typeof driver!=="string"||isSoftwareRenderer(gl)||/\bwarp\b|software|\bswr\b/i.test(driver)||
        !/nvidia|geforce|quadro|\bradeon\b|\bamd\b|\bintel\b|\bapple\b|adreno|mali|powervr|vivante|videocore|tegra/i.test(driver))return false;
    const aniso=gl.getExtension("EXT_texture_filter_anisotropic");
    const atLeast=(parameter:number,minimum:number)=>{
      const value=gl.getParameter(parameter);
      return typeof value==="number"&&Number.isSafeInteger(value)&&value>=minimum;
    };
    return !!aniso&&atLeast(aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT,4)&&
      atLeast(gl.MAX_TEXTURE_IMAGE_UNITS,6)&&atLeast(gl.MAX_COMBINED_TEXTURE_IMAGE_UNITS,6)&&
      atLeast(gl.MAX_TEXTURE_SIZE,2048)&&atLeast(gl.MAX_ARRAY_TEXTURE_LAYERS,128);
  }catch{
    return false;
  }
}
