/** An uncommitted preview is disposable; an in-flight exact write isn't. */
export function runExactWorldFront(isSubmitting:()=>boolean,cancelPreview:()=>void,applyFront:()=>void) {
  if (isSubmitting()) return false;
  cancelPreview();
  applyFront(); // Existing CPlane handler owns the document checkpoint.
  return true;
}
