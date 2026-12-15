/** Numeric keys are added only to an already-owned face gesture. Starting
 * typing does not reinterpret ordinary tool letters as unit suffixes. */
export function sketchPullNumericKey(text:string,key:string):string|undefined {
  if(key==="Backspace")return text?text.slice(0,-1):undefined;
  if(!text && !/^[0-9.+-]$/.test(key))return;
  if(!/^[0-9.+\-emcftin]$/i.test(key)||key===" ")return;
  return text.length<32 ? text+key:text;
}

export function createSketchPullPaintLease() {
  let revision=0;
  return {invalidate(){revision++;},begin(){const own=++revision;return()=>own===revision;}};
}
