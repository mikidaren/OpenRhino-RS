/** Leave the physical top row to the browser and OS, with or without modifiers.
 * The letter F and other text are not function keys. */
const functionKey = /^F(?:[1-9]|1[0-2])$/;

export function isPlatformFunctionKey(event: Pick<KeyboardEvent,"key"|"code">): boolean {
  return functionKey.test(event.key) || functionKey.test(event.code);
}
