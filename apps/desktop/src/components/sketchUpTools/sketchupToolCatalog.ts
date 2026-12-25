import type {SketchupToolGlyphName} from "./SketchupToolGlyphs";

type Label=readonly [en:string,zh:string];
export const SKETCHUP_TOOL_PRESETS={
  camera:[
    {name:["Perspective","透视图"],command:"Perspective"},
    {name:["Isometric","轴测图"],command:"Isometric"},
    {name:["Top","顶视图"],command:"Top"},
    {name:["Bottom","底视图"],command:"Bottom"},
    {name:["Front","前视图"],command:"Front"},
    {name:["Back","后视图"],command:"Back"},
    {name:["Right","右视图"],command:"Right"},
    {name:["Left","左视图"],command:"Left"},
  ],
  cplane:[
    {name:["World Top","世界顶面"],command:"CPlaneWorldTop"},
    {name:["World Front","世界前面"],command:"CPlaneWorldFront"},
    {name:["World Right","世界右面"],command:"CPlaneWorldRight"},
  ],
} as const satisfies Record<string,readonly {name:Label;command:string}[]>;
export type SketchupToolPreset=keyof typeof SKETCHUP_TOOL_PRESETS;
export type SketchupToolAction="select"|"pull"|"layers"|"materials"|"components";
type Common={id:SketchupToolGlyphName;name:Label;key?:string;help?:Label};
export type SketchupTool=Common & ({command:string}|{action:SketchupToolAction;missing:Label}|{preset:SketchupToolPreset}|{unavailable:Label});
export type SketchupToolGroup={id:string;name:Label;tools:SketchupTool[]};

function cmd(id:Common["id"],name:Label,command:string,key?:string,help?:Label):SketchupTool {
  return {id,name,command,key,help};
}
function hook(id:Common["id"],name:Label,action:SketchupToolAction,missing:Label,key?:string,help?:Label):SketchupTool {
  return {id,name,action,missing,key,help};
}
function off(id:Common["id"],name:Label,unavailable:Label):SketchupTool {
  return {id,name,unavailable};
}
const modeled=["This modeling interaction is not available yet.","尚未接入此建模交互。"] as const;
const camera=["This camera tool does not have a click-to-activate control yet.","尚未接入此相机工具的点击操作。"] as const;
const unidentified=["Reference icon not identified. It has no action here.","参考图标未确认，没有绑定命令。"] as const;

// Order is the Windows 2025 Quick Reference Large Tool Set; enabling a
// button requires either a real host callback or a matching existing command.
export const SKETCHUP_MAIN_TOOL_GROUPS:SketchupToolGroup[]=[
  {id:"principal",name:["Selection and objects","选择与对象"],tools:[
    hook("select",["Select","选择"],"select",modeled,"Space"),
    off("lasso",["Lasso","套索选择"],["Freehand viewport lasso is not connected.","尚未接入视口手绘套索。"]),
    hook("paint",["Paint bucket","材质桶"],"materials",["No click-to-paint material tool is connected.","尚未接入点选面上材质的工具。"],undefined,["Choose a finish in Materials to paint a face.","在材质面板选择色块后点击面上色。"]),
    off("eraser",["Eraser","橡皮擦"],["No click-to-erase tool is connected. To delete selected objects, use Delete.","尚未接入点擦工具；删除选中对象可用 Delete。"]),
    hook("component",["Components","组件"],"components",["Local component tools are not available in this view.","当前视图没有本工程组件工具。"],undefined,["Create from the selection or pick a local definition to place in the model.","从选中对象创建，或选择本工程定义后在模型中放置。"]),
    hook("tag",["Tags","标签"],"layers",["Tag paint/assignment is not connected.","尚未接入点选分配标签。"],undefined,["Open Layers. Does not assign tags by clicking geometry.","打开图层，不会点击几何分配标签。"]),
  ]},
  {id:"drawing",name:["Drawing","绘制"],tools:[
    cmd("line",["SuperLine","SuperLine"],"Line","L"),
    off("freehand",["Freehand","手绘线"],["Continuous freehand stroke is not connected.","尚未接入连续手绘。"]),
    cmd("rectangle",["Rectangle","矩形"],"Rectangle","R"),
    off("rotated",["Rotated rectangle","旋转矩形"],["The three-pick angled rectangle is not connected.","尚未接入三点旋转矩形。"]),
    cmd("circle",["Circle","圆"],"Circle","C"),
    cmd("polygon",["Polygon","多边形"],"Polygon"),
    cmd("arcCenter",["Center arc","圆心弧"],"ArcCenter",undefined,["Pick center, start and end direction on the construction plane.","在施工平面依次拾取圆心、起点与末端方向。"]),
    cmd("arc",["2-point arc","两点圆弧"],"Arc","A",["Pick start, end, then bulge point.","依次拾取起点、终点和弧上点。"]),
    off("arcThree",["3-point arc","三点圆弧"],["This start–through–end picking order is not connected.","尚未接入起点—中间点—终点的取点顺序。"]),
    off("pie",["Pie","扇形"],["The pie sector tool is not connected.","尚未接入闭合扇形。"]),
  ]},
  {id:"edit",name:["Editing","编辑"],tools:[
    cmd("move",["Move","移动"],"Move","M"),
    hook("push",["Push/Pull","推拉"],"pull",["Face push/pull is not available in this viewport.","当前视口没有可用的面推拉。"],"P"),
    cmd("rotate",["Rotate","旋转"],"Rotate","Q"),
    off("sweep",["Follow Me","路径跟随"],["Face-to-path Follow Me is not connected.","尚未接入面的沿路径跟随。"]),
    cmd("scale",["Scale","缩放"],"Scale","S"),
    off("offset",["Offset","偏移"],["Interactive face offset is not connected. Use Offset Distance=… for one supported curve.","尚未接入交互式面偏移；单条受支持曲线可使用 Offset Distance=…。"]),
  ]},
  {id:"measure",name:["Measurements and construction","度量与辅助"],tools:[
    cmd("tape",["Tape measure","卷尺"],"Distance","T",["Measure point-to-point distance; does not create guides.","两点量距，不创建辅助线。"]),
    cmd("dimension",["Dimensions","标注"],"Dim",undefined,["Pick both endpoints and the location of the dimension line.","拾取两个端点，再放置尺寸线。"]),
    cmd("angle",["Angular dimension","角度标注"],"DimAngle",undefined,["Enter the vertex and two points. Creates a dimension, not guides.","输入顶点与另外两点，创建角度标注而非辅助线。"]),
    cmd("text",["Text","文字"],"Text",undefined,["Set Text=… then pick the annotation point.","输入 Text=… 再拾取文字标注位置。"]),
    {id:"axes",name:["Construction plane presets","施工平面预设"],preset:"cplane",help:["Choose a world work plane; no free placement of axes.","选择世界坐标系中的工作平面，不自由布置坐标轴。"]},
    off("text3",["3D text","三维文字"],["The existing flat lettering is not extruded 3D text.","现有平面字形并非实体三维文字。"]),
  ]},
  {id:"camera",name:["Camera and section","相机与截面"],tools:[
    off("flip",["Flip plane","翻转"],["The dedicated object flip planes are not connected.","尚未接入可拾取的物体翻转面。"]),
    off("fov",["Field of view","视野"],camera),
    {id:"orbit",name:["Camera views","相机视图"],preset:"camera",help:["Choose a fixed view. Middle-mouse drag orbits the live view.","选择固定视图。按住鼠标中键拖动可自由环绕。"]},
    off("pan",["Pan","平移"],["Use Shift + middle-mouse drag to pan.","使用 Shift + 鼠标中键拖动平移。"]),
    cmd("zoom",["Zoom to selection","缩放至选中"],"ZoomSelected",undefined,["Frame the selected geometry. Use the wheel for continuous zoom.","让选中几何铺满视图。连续缩放请使用滚轮。"]),
    off("zoomWindow",["Zoom window","框选缩放"],camera),
    cmd("zoomAll",["Zoom extents","缩放至全部"],"ZoomExtents"),
    off("previous",["Previous view","上一个视图"],["Orbit and pan history is not available to this button.","此按钮尚未接入环绕和平移的历史。"]),
    off("camera",["Position camera","定位相机"],camera),
    off("walk",["Walk","漫游"],camera),
    off("look",["Look around","环视"],camera),
    cmd("section",["Section plane","截面"],"ClippingPlane",undefined,["Toggle the axis-aligned clip plane; no plane placement step.","切换世界轴对齐裁剪截面，不进入拾取平面。"]),
  ]},
];

export const SKETCHUP_SECONDARY_TOOL_GROUPS:SketchupToolGroup[]=[
  {id:"extensions",name:["Extension reference slots","扩展参考位"],tools:[
    off("grid",["Unidentified extension grid","未确认的网格图标"],unidentified),
    off("dots",["Unidentified extension dots","未确认的点阵图标"],unidentified),
    off("library",["External extension library","第三方插件库"],["The reference extension library is not installed or integrated.","参考图中的第三方插件库未安装或连接。"]),
    off("model",["External model library","第三方模型库"],["The reference model library is not connected.","参考图中的第三方模型库未连接。"]),
  ]},
  {id:"solids",name:["Solid tools","实体工具"],tools:[
    off("shell",["Outer shell","外壳"],["Outer-only shell extraction is not the same as Boolean Union and is not connected.","仅保留外壳与布尔并集不同，此工具尚未接入。"]),
    cmd("intersect",["Intersect solids","实体交集"],"BooleanIntersection",undefined,["Select two independent closed meshes first.","请先选两个独立闭合网格。"]),
    cmd("union",["Union solids","实体并集"],"BooleanUnion",undefined,["Select two independent closed meshes first.","请先选两个独立闭合网格。"]),
    off("subtract",["Subtract solids","实体减去"],["The existing subtraction uses scene order, not SketchUp cutter-first picks. This slot will not guess.","现有减法按场景顺序，不是先选刀具；此处不猜测对象顺序。"]),
    off("trim",["Trim solids (keep cutter)","修剪实体（保留刀具）"],["A verified two-solid trim preserving the cutter is not connected.","尚未接入保留刀具的双实体修剪。"]),
    off("split",["Split overlapping solids","分割重叠实体"],["A verified multi-part solid split is not connected.","尚未接入经过核验的多结果实体分割。"]),
  ]},
  {id:"unidentified",name:["Unidentified reference slots","未确认的参考位"],tools:[
    off("letters",["Unidentified AR mark","未确认的 AR 标记"],unidentified),
    off("unknownView",["Unidentified lower icon 1","未确认的底部图标 1"],unidentified),
    {...off("unknownView",["Unidentified lower icon 2","未确认的底部图标 2"],unidentified)},
    {...off("unknownView",["Unidentified lower icon 3","未确认的底部图标 3"],unidentified)},
  ]},
];
