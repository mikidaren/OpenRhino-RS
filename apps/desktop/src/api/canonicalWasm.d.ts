declare const __CANONICAL_KERNEL__: boolean;
declare const __CANONICAL_ARCHIVE_READ__: boolean;

declare module "tomo-body-wasm" {
  export default function init(input?: {module_or_path: Response}): Promise<unknown>;
  export function body_command(input: string): string;
  export function body_archive_read(input: string): string;
  export function session_command(input: string): string;
  export function session_command_v2(input: string): string;
  export function evaluate_exact_blueprint_v2(request: string): string;
  export function exact_blueprint_body_ports_v2(): string;
  export function describe_blueprint_parameters_v1(graph: string): string;
  export function remap_blueprint_parameter_formulas_v1(request: string): string;
  export function project_step_asset_v1(text: string): string;
  export function parse_dwg_v1(bytes: Uint8Array): string;
  export function preview_point_curve_v2(request: string): string;
}
