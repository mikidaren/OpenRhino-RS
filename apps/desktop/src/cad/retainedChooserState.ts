/** React may apply this after a replacement picker has already opened.
 * Clear the same chooser's busy flag even if its document lease expired. */
export function finishRetainedChooser<T extends {retainedSource?: object; retainedBusy?: boolean; retainedProblem?: string}>(
  current: T | null, source: object, restart?: string,
): T | null {
  if (!current || current.retainedSource!==source || !current.retainedBusy) return current;
  return {...current,retainedBusy:false,...(restart ? {retainedProblem:restart}: {})};
}
