// The closed workspace can warm code/WASM, never a GPU surface or animation loop.
export const loadRenderPane = () => import("./RenderPane");
export function warmRenderPane() {
  void loadRenderPane().then(module => module.warmRenderModule()).catch(() => {
    // The actual open path reports failures and can retry initialization.
  });
}
