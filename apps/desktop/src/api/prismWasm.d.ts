declare const __PRISM_WASM__: boolean;

declare module "tomo-prism-wasm" {
  export default function init(): Promise<unknown>;
  export function prism_command(input: string): string;
}
