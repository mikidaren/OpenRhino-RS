type Key=Pick<KeyboardEvent,"code"|"key"|"ctrlKey"|"metaKey"|"shiftKey"|"altKey">;
const arrows={ArrowLeft:"Left",ArrowRight:"Right",ArrowUp:"Up",ArrowDown:"Down"} as const;
type Direction=typeof arrows[keyof typeof arrows];
type CameraKeyAction=`rotate${Direction}`|`pan${Direction}`|"zoomIn"|"zoomOut"|"dollyIn"|"dollyOut"|
  "lensIn"|"lensOut"|"tiltLeft"|"tiltRight"|"zoomExtents"|"zoomAllExtents";

export function rhinoCameraKey(e:Key):CameraKeyAction|undefined {
  if(e.ctrlKey&&e.metaKey)return;
  const key=e.code||e.key,control=e.ctrlKey||e.metaKey;
  if(control&&(key==="KeyE"||key.toUpperCase()==="E")&&(e.shiftKey!==e.altKey))
    return e.altKey?"zoomAllExtents":"zoomExtents";
  if(e.altKey)return;
  const arrow=Object.prototype.hasOwnProperty.call(arrows,key)?arrows[key as keyof typeof arrows]:undefined;
  if(arrow){
    if(control&&e.shiftKey)return;
    return control||e.shiftKey?`pan${arrow}`:`rotate${arrow}`;
  }
  const up=key==="PageUp";
  if(!up&&key!=="PageDown")return;
  if(control&&e.shiftKey)return up?"tiltLeft":"tiltRight";
  if(control)return up?"dollyIn":"dollyOut";
  if(e.shiftKey)return up?"lensIn":"lensOut";
  return up?"zoomIn":"zoomOut";
}
