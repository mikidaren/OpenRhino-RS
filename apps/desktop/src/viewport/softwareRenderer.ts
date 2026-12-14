interface RendererInfoContext {
  getExtension(name: "WEBGL_debug_renderer_info"): { UNMASKED_RENDERER_WEBGL: number } | null;
  getParameter(parameter: number): unknown;
}

/** Report confirmed fallback only. Unknown driver information is not proof of GPU rendering. */
export function isSoftwareRenderer(gl: RendererInfoContext): boolean {
  try {
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    if (!info) return false;
    const name = gl.getParameter(info.UNMASKED_RENDERER_WEBGL);
    return typeof name === "string" &&
      /swiftshader|llvmpipe|softpipe|software rasterizer|microsoft basic render driver|gdi generic/i.test(name);
  } catch {
    return false;
  }
}
