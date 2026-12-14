// Default builds have no generated assets and no substitute implementation.
export function prism_command(): never { throw Error("Prism WASM not built"); }
export default prism_command;
export const body_command = prism_command;
export class KernelSession { constructor() { prism_command(); } }
