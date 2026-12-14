declare const __CANONICAL_HANDLES__: boolean;
declare module "tomo-handles-wasm" {
  export default function init(): Promise<unknown>;
  export class KernelSession {
    constructor(snapshot: string);
    handles(): string;
    snapshot(): string;
    preview(handle: string, face: string, distance: number): {
      metadata(): string; positions(): Float32Array; normals(): Float32Array;
      edges(): Float32Array; indices(): Uint32Array; free(): void;
    };
    cancel(lease: string): void;
    commit(lease: string): string;
  }
}
