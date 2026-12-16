// Only the synthetic App-runner test imports the CommonJS fixture generator.
// The desktop tsconfig is browser-only and doesn't otherwise need Node types.
declare module "node:module" {
  export function createRequire(filename: string | URL): (specifier: string) => unknown;
}
