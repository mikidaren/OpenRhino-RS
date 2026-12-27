// Artifact-free development has no substitute for the Rust kernel.
export function prism_command(): never { throw Error("Prism WASM not built"); }
export default prism_command;
export const prism_archive_read = prism_command;
export const body_command = prism_command;
export const session_command = prism_command;
export const session_command_v2 = prism_command;
export const preview_point_curve_v2 = prism_command;
export const body_archive_read = prism_command;
export class KernelSession { constructor() { prism_command(); } }
export const project_step_asset_v1 = prism_command;
