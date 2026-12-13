declare module "three/examples/jsm/libs/rhino3dm/rhino3dm.module.js" {
  export default function rhino3dm(options:{wasmBinary:Uint8Array}):Promise<import("./core/geometry/nativeExchange").Native3dmAPI>;
}
declare module "three/examples/jsm/libs/rhino3dm/rhino3dm.wasm?url" {
  const url:string;
  export default url;
}
