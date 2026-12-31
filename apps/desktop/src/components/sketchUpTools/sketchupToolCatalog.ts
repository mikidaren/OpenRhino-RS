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
export type SketchupToolAction="select"|"pull"|"layers"|"materials"|"components"|"zoomWindow"|"previousView"|"pan"|"fov"|"look";
type Common={id:SketchupToolGlyphName;name:Label;key?:string;help?:Label};
export type SketchupTool=Common & ({command:string;args?:string}|{action:SketchupToolAction;missing:Label}|{preset:SketchupToolPreset}|{unavailable:Label});
export type SketchupToolGroup={id:string;name:Label;tools:SketchupTool[]};

function cmd(id:Common["id"],name:Label,command:string,key?:string,help?:Label,args?:string):SketchupTool {
  return args?{id,name,command,args,key,help}:{id,name,command,key,help};
}
function hook(id:Common["id"],name:Label,action:SketchupToolAction,missing:Label,key?:string,help?:Label):SketchupTool {
  return {id,name,action,missing,key,help};
}
function off(id:Common["id"],name:Label,unavailable:Label):SketchupTool {
  return {id,name,unavailable};
}
const modeled=["This modeling interaction is not available yet.","尚未接入此建模交互。"] as const;
const camera=["This camera tool does not have a click-to-activate control yet.","尚未接入此相机工具的点击操作。"] as const;

// Order is the Windows 2025 Quick Reference Large Tool Set; enabling a
// button requires either a real host callback or a matching existing command.
export const SKETCHUP_MAIN_TOOL_GROUPS:SketchupToolGroup[]=[
  {id:"principal",name:["Selection and objects","选择与对象"],tools:[
    hook("select",["Select","选择"],"select",modeled,"Space"),
    off("lasso",["Lasso","套索选择"],["Freehand viewport lasso is not connected.","尚未接入视口手绘套索。"]),
    hook("paint",["Paint bucket","材质桶"],"materials",["No click-to-paint material tool is connected.","尚未接入点选面上材质的工具。"],"B",["Choose a finish in Materials to paint a face (B).","在材质面板选择色块后点击面上色（B）。"]),
    cmd("eraser",["Eraser (Delete)","删除选中"],"Delete","E",["Delete selected objects (Delete / E).","删除当前选中对象（Delete / E）。"]),
    hook("component",["Components","组件"],"components",["Local component tools are not available in this view.","当前视图没有本工程组件工具。"],undefined,["Create from the selection or pick a local definition to place in the model.","从选中对象创建，或选择本工程定义后在模型中放置。"]),
    hook("tag",["Tags","标签"],"layers",["Tag paint/assignment is not connected.","尚未接入点选分配标签。"],undefined,["Open Layers. Does not assign tags by clicking geometry.","打开图层，不会点击几何分配标签。"]),
  ]},
  {id:"drawing",name:["Drawing","绘制"],tools:[
    cmd("line",["SuperLine","SuperLine"],"Line","L"),
    off("freehand",["Freehand","手绘线"],["Continuous freehand stroke is not connected.","尚未接入连续手绘。"]),
    cmd("rectangle",["Rectangle","矩形"],"Rectangle","R"),
    cmd("rotated",["Rotated rectangle","旋转矩形"],"Rectangle",undefined,["Pick first edge start, end, then opposite width.","依次拾取第一条边起点、终点与宽度方向。"],"_3Point"),
    cmd("circle",["Circle","圆"],"Circle","C"),
    cmd("polygon",["Polygon","多边形"],"Polygon"),
    cmd("arcCenter",["Center arc","圆心弧"],"ArcCenter",undefined,["Pick center, start and end direction on the construction plane.","在施工平面依次拾取圆心、起点与末端方向。"]),
    cmd("arc",["2-point arc","两点圆弧"],"Arc","A",["Pick start, end, then bulge point.","依次拾取起点、终点和弧上点。"]),
    cmd("arcThree",["3-point arc","三点圆弧"],"Arc",undefined,["Pick start, point on arc, then end.","依次拾取起点、弧上中间点与终点。"],"_StartPoint _ThroughPoint"),
    cmd("pie",["Pie","扇形"],"Pie",undefined,["Pick center, start and end direction on the construction plane to draw a closed pie sector.","在施工平面依次拾取圆心、起点与末端方向绘制闭合扇形。"]),
  ]},
  {id:"edit",name:["Editing","编辑"],tools:[
    cmd("move",["Move","移动"],"Move","M"),
    hook("push",["Push/Pull","推拉"],"pull",["Face push/pull is not available in this viewport.","当前视口没有可用的面推拉。"],"P"),
    cmd("rotate",["Rotate","旋转"],"Rotate","Q"),
    cmd("sweep",["Follow Me (Sweep1)","路径跟随 (Sweep1)"],"Sweep1",undefined,["Sweep a profile curve along a rail path (Sweep1).","沿路径曲线扫掠截面轮廓（Sweep1）。"]),
    cmd("scale",["Scale","缩放"],"Scale","S"),
    cmd("offset",["Offset","偏移"],"Offset","F",["Offset a selected curve or edge with live preview.","交互式偏移选中曲线或边，带实时预览。"]),
  ]},
  {id:"measure",name:["Measurements and construction","度量与辅助"],tools:[
    cmd("tape",["Tape measure","卷尺"],"Distance","T",["Measure point-to-point distance; does not create guides.","两点量距，不创建辅助线。"]),
    cmd("dimension",["Dimensions","标注"],"Dim",undefined,["Pick both endpoints and the location of the dimension line.","拾取两个端点，再放置尺寸线。"]),
    cmd("angle",["Angular dimension","角度标注"],"DimAngle",undefined,["Enter the vertex and two points. Creates a dimension, not guides.","输入顶点与另外两点，创建角度标注而非辅助线。"]),
    cmd("text",["Text","文字"],"Text",undefined,["Enter and format text, then pick its placement point.","输入并设置文字格式，再拾取放置点。"]),
    {id:"axes",name:["Construction plane presets","施工平面预设"],preset:"cplane",help:["Choose a world work plane; no free placement of axes.","选择世界坐标系中的工作平面，不自由布置坐标轴。"]},
    off("text3",["3D text","三维文字"],["The existing flat lettering is not extruded 3D text.","现有平面字形并非实体三维文字。"]),
  ]},
  {id:"camera",name:["Camera and section","相机与截面"],tools:[
    cmd("flip",["Flip (Mirror)","翻转（镜像）"],"Mirror",undefined,["Mirror selected objects across a two-point plane.","通过两点定义镜像平面翻转选中对象。"]),
    hook("fov",["Field of view","视野"],"fov",camera,undefined,["In perspective, use one left-button drag up/down to change focal length without moving the camera.","在透视视口按左键上下拖动一次，改变镜头焦距而不移动相机。"]),
    {id:"orbit",name:["Camera views","相机视图"],preset:"camera",help:["Choose a fixed view. Middle-mouse drag orbits the live view.","选择固定视图。按住鼠标中键拖动可自由环绕。"]},
    hook("pan",["Pan","平移"],"pan",camera,undefined,["Drag with the left button to pan once; Shift + middle-mouse drag still works.","按住鼠标左键拖动一次平移；Shift+中键仍可平移。"]),
    cmd("zoom",["Zoom to selection","缩放至选中"],"ZoomSelected",undefined,["Frame the selected geometry. Use the wheel for continuous zoom.","让选中几何铺满视图。连续缩放请使用滚轮。"]),
    hook("zoomWindow",["Zoom window","框选缩放"],"zoomWindow",camera,undefined,["Drag a marquee in the viewport to zoom in.","在视口拖框放大局部区域。"]),
    cmd("zoomAll",["Zoom extents","缩放至全部"],"ZoomExtents"),
    hook("previous",["Previous view","上一个视图"],"previousView",["Camera view history is unavailable in this viewport.","当前视口没有相机历史。"],"Home",["Step back to the previous camera view.","返回上一个相机视角。"]),
    off("camera",["Position camera","定位相机"],camera),
    off("walk",["Walk","漫游"],camera),
    hook("look",["Look around","环视"],"look",camera,undefined,["In perspective, use one left-button drag to turn your gaze from the same camera position.","在透视视口按左键拖动一次，从原相机位置改变观察方向。"]),
    cmd("section",["Section plane","截面"],"ClippingPlane",undefined,["Toggle the axis-aligned clip plane; no plane placement step.","切换世界轴对齐裁剪截面，不进入拾取平面。"]),
  ]},
];

export const SKETCHUP_SECONDARY_TOOL_GROUPS:SketchupToolGroup[]=[
  {id:"organization",name:["Model organization","模型组织"],tools:[
    cmd("group",["Make group","建立群组"],"Group",undefined,["Group the selected objects.","将选中的物件编组。"]),
    cmd("ungroup",["Ungroup","解除群组"],"Ungroup",undefined,["Dissolve the selected group without changing its geometry.","解除选中群组，不改变其中几何。"]),
    cmd("hide",["Hide selection","隐藏选中物件"],"Hide",undefined,["Hide the selected objects without deleting them.","隐藏选中物件，不删除。"]),
    cmd("show",["Show hidden objects","显示隐藏物件"],"Show",undefined,["Show hidden objects using the document visibility command.","使用文档可见性命令显示隐藏物件。"]),
  ]},
  {id:"solids",name:["Solid tools","实体工具"],tools:[
    off("shell",["Outer shell","外壳"],["Outer-only shell extraction is not the same as Boolean Union and is not connected.","仅保留外壳与布尔并集不同，此工具尚未接入。"]),
    cmd("intersect",["Intersect solids","实体交集"],"BooleanIntersection",undefined,["Select two independent closed meshes first.","请先选两个独立闭合网格。"]),
    cmd("union",["Union solids","实体并集"],"BooleanUnion",undefined,["Select two independent closed meshes first.","请先选两个独立闭合网格。"]),
    cmd("subtract",["Subtract solids","实体减去"],"BooleanDifference",undefined,["Select target solid(s), press Enter, then select cutting solid(s).","先选被减实体按 Enter，再选刀具实体按 Enter 预览确认。"]),
    off("trim",["Trim solids (keep cutter)","修剪实体（保留刀具）"],["A verified two-solid trim preserving the cutter is not connected.","尚未接入保留刀具的双实体修剪。"]),
    cmd("split",["Split overlapping solids","分割重叠实体"],"BooleanSplit",undefined,["Select target solid(s), press Enter, then select cutting solid(s) to split.","先选目标实体按 Enter，再选切割实体按 Enter 分割。"]),
  ]},
  {id:"selectionHistory",name:["Selection and history","选择与历史"],tools:[
    cmd("selectAll",["Select all","全选"],"SelAll",undefined,["Select all eligible visible objects. Native documents containing groups or block occurrences currently need direct selection.","选择所有可选的可见物件；含群组或块实例的原生文档当前需直接点选。"]),
    cmd("selectNone",["Deselect all","取消全选"],"SelNone",undefined,["Clear the current selection.","清除当前选区。"]),
    cmd("undo",["Undo","撤销"],"Undo",undefined,["Undo the last document edit.","撤销上一次文档编辑。"]),
    cmd("redo",["Redo","重做"],"Redo",undefined,["Redo the last undone document edit.","重做上一次撤销的文档编辑。"]),
  ]},
];
