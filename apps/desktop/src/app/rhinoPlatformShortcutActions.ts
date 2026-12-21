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
    case "PointsOff": p.hidePoints(); break;
    case "PointsOn": {
      const selection=p.pointsSelection();
      if(selection==="eligible")p.execute(id);
      else if(selection==="exact")p.notice(p.zh ? "PointsOn：当前精确对象的控制点编辑尚未支持。模型未改动。" :
        "PointsOn: control-point editing is not supported for this exact selection. No geometry changed.");
      else p.notice(p.zh ? "PointsOn：请先选取可编辑的曲线或 SubD。" :
        "PointsOn: first select an editable curve or SubD.");
      break;
    }
    case "CameraToggle":
      if (!p.cameraToggle?.()) p.notice(p.zh ? "显示摄像机：请在四视图中使用 F6。" : "Show camera: use F6 in the four-view layout.");
      break;
    case "Trim":
      p.notice(p.zh ? "修剪：先选切割物件的交互尚未支持。模型未改动。" :
        "Trim: selecting cutting objects first is not supported yet. No geometry changed.");
      break;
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
