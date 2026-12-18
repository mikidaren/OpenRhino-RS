declare const __PRISM_WASM__: boolean;
declare const __PRISM_ARCHIVE_READ__: boolean;

declare module "tomo-prism-wasm" {
  export default function init(): Promise<unknown>;
  export function prism_command(input: string): string;
  export function prism_archive_read(input: string): string;
}
