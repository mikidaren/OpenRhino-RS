/** Content is still validated by the project codec. A reserved name must never
 * fall back to the geometry importer on a decode error. Keep this module light
 * so the viewport does not eagerly load projectIO. */
export function isTomo3DProjectFileName(name:string):boolean {
  return /(?:\.(?:tomo(?:3d)?|orbp)|\.(?:tomo3d|openrhino|blueprint)\.json)$/i.test(name);
}

export function probesProjectFile(name:string):boolean {
  return /\.(?:json|tomo|tomo3d|orbp)$/i.test(name);
}
