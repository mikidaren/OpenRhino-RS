// Keeps the document's fast authority check separate from the lazy parser.
const certified = new WeakSet<object>();

export function isCertifiedRetainedDxf(value: object): boolean {
  return certified.has(value);
}

// The archive reader calls this only after validation and deep freeze.
export function sealRetainedDxf(value: object): void {
  certified.add(value);
}
