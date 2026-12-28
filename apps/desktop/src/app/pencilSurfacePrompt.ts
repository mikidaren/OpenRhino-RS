import type {InteractiveSessionState} from "../types/blueprint";

export function pencilSurfacePrompt(session:InteractiveSessionState,zh:boolean){
  const mode=session.pencilSurfaceMode;
  if(!mode)return session.prompt;
  if(mode==="ring")return zh?"环切 · 在圆柱侧面点取楼层标高":"Ring · Pick a level on the cylinder wall";
  const end=session.pickedPoints.length>0;
  if(mode==="direction"||mode==="slopesplit"){
    const title=mode==="slopesplit"?(zh?"斜投分面":"SlopeSplit"):(zh?"定向投影":"Direction");
    const part=session.pencilDirectionReady?(zh?"投影线":"source line"):(zh?"方向":"direction");
    return zh?title+" · 指定"+part+(end?"终点":"起点"):title+" · Pick "+part+(end?" end":" start");
  }
  if(mode==="splitface")return zh?"分面 · 沿局部 Z 投影，跨越两边界指定"+(end?"终点":"起点"):"SplitFace · Project along local Z across both boundaries · Pick "+(end?"end":"start");
  if(mode==="project")return zh
    ? "沿局部 Z 投影 · 指定"+(end?"终点":"起点")
    : "Project along local Z · Pick "+(end?"end":"start");
  return zh?"贴面 · 在同一曲面上指定"+(end?"终点":"起点")
    :"OnSurface · Pick "+(end?"end":"start")+" on the same surface";
}
