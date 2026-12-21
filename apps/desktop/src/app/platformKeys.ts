/** Identify physical function keys, independently of any routing policy. */
const functionKey = /^F(?:[1-9]|1[0-2])$/;

export function isPlatformFunctionKey(event: Pick<KeyboardEvent,"key"|"code">): boolean {
  return functionKey.test(event.key) || functionKey.test(event.code);
}

const webRhinoFunctions = {
  F2: "CommandHistory",
  F3: "Properties",
  F6: "CameraToggle",
  F7: "ToggleGrid",
  F8: "Ortho",
  F9: "Snap",
  F10: "PointsOn",
} as const;
const desktopRhinoFunctions = {F1:"Help", F11:"PointsOff"} as const;
const desktopRhinoControl = {
  F1:"MaxTop", F2:"MaxFront", F3:"MaxRight", F4:"MaxPerspective",
  KeyT:"Trim", KeyW:"ZoomWindow", KeyN:"New", Tab:"NextViewport",
} as const;

type Values<T> = T[keyof T];
export type RhinoPlatformShortcut =
  | Values<typeof webRhinoFunctions> | Values<typeof desktopRhinoFunctions>
  | Values<typeof desktopRhinoControl> | "PreviousViewport";

type ShortcutKey = Pick<KeyboardEvent,"key"|"code"|"ctrlKey"|"altKey"|"metaKey"|"shiftKey">;

function mapped<T extends Readonly<Record<string,string>>>(map:T,key:string): Values<T>|undefined {
  return Object.prototype.hasOwnProperty.call(map,key) ? map[key as keyof T] : undefined;
}

/** The Rhino profile/focus guard belongs to the caller, not pointer consumers. */
export function resolveRhinoPlatformShortcut(event:ShortcutKey,nativeDesktop:boolean): RhinoPlatformShortcut|undefined {
  if (event.altKey || event.metaKey) return;
  const code = event.code || (/^[nNtTwW]$/.test(event.key) ? "Key"+event.key.toUpperCase() : event.key);
  if (event.ctrlKey) {
    if (!nativeDesktop) return;
    return event.shiftKey ? (code==="Tab" ? "PreviousViewport" : undefined) : mapped(desktopRhinoControl,code);
  }
  if (event.shiftKey) return;
  return mapped(webRhinoFunctions,code) ?? (nativeDesktop ? mapped(desktopRhinoFunctions,code) : undefined);
}
