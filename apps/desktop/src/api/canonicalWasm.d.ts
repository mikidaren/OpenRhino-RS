declare const __CANONICAL_KERNEL__: boolean;
declare const __CANONICAL_ARCHIVE_READ__: boolean;

declare module "tomo-body-wasm" {
  export default function init(): Promise<unknown>;
  export function body_command(input: string): string;
  export function body_archive_read(input: string): string;
  export function session_command(input: string): string;
  export function session_command_v2(input: string): string;
}
