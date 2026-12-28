import type {ViewportCameraActionPort} from "../viewport/viewportCameraActions";
import type { RhinoPlatformShortcut } from "./platformKeys";

export interface RhinoPlatformShortcutPorts {
  history():void;
  properties():void;
  pointsSelection():"eligible"|"exact"|"none";
  hidePoints():void;
  toggleAid(key:"showGrid"|"ortho"|"gridSnap"):void;
  execute(command:string):void;
  camera:ViewportCameraActionPort;
  cameraToggle?():boolean;
  notice(message:string):void;
  zh:boolean;
}

export function runRhinoPlatformShortcut(id:RhinoPlatformShortcut,p:RhinoPlatformShortcutPorts):boolean {
  switch(id){
    case "CommandHistory": p.history(); break;
    case "Properties": p.properties(); break;
    case "ToggleGrid": p.toggleAid("showGrid"); break;
    case "Ortho": p.toggleAid("ortho"); break;
    case "Snap": p.toggleAid("gridSnap"); break;
    case "PointsOff": p.execute(id); break;
    case "PointsOn": p.execute(id); break;
    case "CameraToggle":
      if (!p.cameraToggle?.()) p.notice(p.zh ? "显示摄像机：请在四视图中使用 F6。" : "Show camera: use F6 in the four-view layout.");
      break;
    case "Trim": p.execute("Trim"); break;
    case "ZoomWindow": return p.camera("zoomWindow");
    case "NextViewport": return p.camera("nextPane");
    case "PreviousViewport": return p.camera("previousPane");
    case "MaxTop": return p.camera("maximizeTop");
    case "MaxFront": return p.camera("maximizeFront");
    case "MaxRight": return p.camera("maximizeRight");
    case "MaxPerspective": return p.camera("maximizePerspective");
    default: p.execute(id);
  }
  return true;
}
