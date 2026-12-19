type Codec = Pick<typeof import("../core/sketchRectangleProject"),"serializeSketchRectangleProject"|"deserializeSketchRectangleProject">;
let ready:Codec|undefined;
let loading:Promise<Codec>|undefined;

/** Opt-in is prepared before activating the gesture; pointer callbacks stay synchronous. */
export function preloadSketchRectangleProjectCodec():Promise<Codec> {
  return loading ??= import("../core/sketchRectangleProject").then(codec=>{
    ready=codec;
    return codec;
  }).catch(error=>{loading=undefined;throw error;});
}
export const readySketchRectangleProjectCodec=()=>ready;
