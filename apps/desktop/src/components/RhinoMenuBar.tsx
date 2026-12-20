import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { AppLanguage } from "../i18n/index";
import { t } from "../i18n/index";
import { setGumballSettings, useGumballSettings } from "../viewport/gumballSettings";
import { ProductUpdates } from "./ProductUpdates";

export interface RhinoMenuBarProps {
  exactDocument?: boolean;
  onRunCommand: (cmd: string) => void;
  onOpenOptions?: () => void;
  onOpenShortcuts?: () => void;
  onOpenIceHall?: () => void;
  /** Wave C-1G: CAD import/export actions for the File menu. */
  onImportCad?: () => void;
  onOpenReferenceImages?: () => void;
  onExportCad?: () => void;
  onExportSelectedCad?: () => void;
  /** Wave SKP-3: SketchUp import/export actions for the File menu. */
  onImportSkp?: () => void;
  onExportSkp?: () => void;
  language?: AppLanguage;
  blueprintOpen?: boolean;
  onToggleBlueprint?: () => void;
  /** Compact workspace controls rendered at the right end of the 22px menu bar
   *  (authentic Rhino 9 3-bar chrome: no separate 4th topbar row). */
  rightSlot?: ReactNode;
  profileControl?: ReactNode;
}

type MenuAction = "world" | "object" | "angleSnap" | "options" | "shortcuts" | "blueprint" | "importCad" | "exportCad" | "exportSelectedCad" | "importSkp" | "exportSkp" | "productUpdates" | "iceHall" | "referenceImages";

interface MenuItemSpec {
  en: string;
  zh: string;
  command?: string;
  action?: MenuAction;
  shortcut?: string;
  hint?: { en: string; zh: string };
  scopeNote?: { en: string; zh: string };
  divider?: boolean;
  /** Inline disclosure drawer grouping (File, Drafting, Render). */
  group?:
    | "import"
    | "export"
    | "dimensions"
    | "annotations"
    | "projection"
    | "layout"
    | "selection"
    | "display"
    | "lights"
    | "mapping"
    | "output";
}

const topProjectionHint = {
  en: "World XY top view, scaled to fit the page. All visible document geometry, including locked objects, regardless of selection. No previews or annotations. Command: View=Top|Front|Right.",
  zh: "世界 XY 俯视图，等比适配页面，导出全部可见正式几何（含锁定对象），不受选择影响，不含预览或标注。命令参数：View=Top|Front|Right。",
};

const modelDxfUnits = {
  en: "Coordinates use metres ($INSUNITS=6), even when the project displays mm.",
  zh: "即使项目显示为毫米，导出坐标仍以米为单位（$INSUNITS=6）。",
};

interface MenuSpec {
  id: string;
  en: string;
  zh: string;
  items: MenuItemSpec[];
}

const MENUS: MenuSpec[] = [
  {
    id: "File",
    en: "File",
    zh: "文件",
    items: [
      { en: "New", zh: "新建", command: "New", shortcut: "Ctrl+N" },
      { en: "Open", zh: "打开", command: "Open", shortcut: "Ctrl+O" },
      { en: "Example · Songhua Ice Hall", zh: "工程案例 · 雪汀冰场", action: "iceHall" },
      { en: "Import file…", zh: "导入文件…", command: "Import", group: "import", hint: { en: "Rhino 3DM import: lines, polylines and meshes only", zh: "导入 Rhino 3DM 的直线、折线与网格" } },
      { en: "Save", zh: "保存", command: "Save", shortcut: "Ctrl+S" },
      { en: "Reference images…", zh: "图片底图…", action: "referenceImages" },
      { en: "Export STEP", zh: "导出 STEP", command: "ExportSTEP", group: "export" },
      { en: "Export OBJ", zh: "导出 OBJ", command: "ExportOBJ", group: "export" },
      { en: "Export STL", zh: "导出 STL", command: "ExportSTL", group: "export" },
      { en: "Export IGES", zh: "导出 IGES", command: "ExportIGES", group: "export" },
      { en: "Export glTF", zh: "导出 glTF", command: "ExportGLTF", group: "export" },
      { en: "Export GLB", zh: "导出 GLB", command: "ExportGLB", group: "export" },
      { en: "Export PLY", zh: "导出 PLY", command: "ExportPLY", group: "export" },
      { en: "Export SVG", zh: "导出 SVG", command: "ExportSVG", group: "export", hint: topProjectionHint },
      { en: "Export PDF", zh: "导出 PDF", command: "ExportPDF", group: "export", hint: topProjectionHint },
      { en: "TOMO exchange (not native Rhino 3DM)", zh: "TOMO 交换格式（非 Rhino 原生 3DM）", command: "Export3DM", group: "export" },
      { en: "Export SketchUp (.skp)…", zh: "导出 SketchUp (.skp)…", action: "exportSkp", group: "export", hint: { en: "SketchUp 2021+ VFF (.skp) in inches. Exact B-Rep solids require TessellateExact=Yes.", zh: "导出 SketchUp 2021+ VFF (.skp)。精确实体需显式开启 TessellateExact=Yes。" } },
      { en: "Import DXF", zh: "导入 DXF", command: "ImportDXF", group: "import" },
      { en: "Import PLY", zh: "导入 PLY", command: "ImportPLY", group: "import" },
      {
        en: "Import DXF / Check DWG…", zh: "导入 DXF / 检查 DWG…", action: "importCad", group: "import",
        scopeNote: {
          en: "Default: DWG header only. Save as ASCII DXF to import geometry.",
          zh: "默认只检查 DWG 文件头。另存为 ASCII DXF 后可导入几何。",
        },
      },
      { en: "Import SketchUp (.skp)…", zh: "导入 SketchUp (.skp)…", action: "importSkp", group: "import", hint: { en: "SketchUp 3–2025 (.skp) meshes, loose edges and tags converted to metres", zh: "导入 SketchUp 3–2025 (.skp) 网格、独立边线与图层并换算为米" } },
      {
        en: "DXF · Selection only", zh: "DXF · 仅选中", action: "exportSelectedCad", group: "export",
        scopeNote: { en: "Includes selected text and points. No selection, no file.", zh: "含选中文字和点。未选中不出图。" },
        hint: {
          en: modelDxfUnits.en + " Export selected document geometry, text and points. No selection means no file.",
          zh: modelDxfUnits.zh + "仅导出选中的正式几何、文字和点。未选中时不生成文件。",
        },
      },
      {
        en: "DXF R12 · Selection first", zh: "DXF R12 · 优先导出选中几何", command: "ExportDXF", group: "export",
        scopeNote: { en: "If none selected: visible geometry. No text.", zh: "未选几何时导出可见几何。不含文字。" },
        hint: {
          en: modelDxfUnits.en + " Export selected geometry, or visible document geometry if none is selected (including locked objects). Curves become polylines. No text.",
          zh: modelDxfUnits.zh + "有选中几何时仅导出选中部分，否则导出当前可见的正式几何（含锁定对象）。曲线转为折线，不含文字。",
        },
      },
      {
        en: "DXF · Full drawing + text", zh: "DXF · 导出全图（含文字）", action: "exportCad", group: "export",
        scopeNote: { en: "Includes hidden objects. Ignores selection.", zh: "含隐藏对象，不受选择影响。" },
        hint: {
          en: modelDxfUnits.en + " Export the full drawing including hidden geometry and text, regardless of selection.",
          zh: modelDxfUnits.zh + "不受选择影响，导出全图，含隐藏几何和文字。",
        },
      },
      { en: "", zh: "", divider: true },
      { en: "Options…", zh: "选项…", action: "options", shortcut: "Ctrl+," },
    ],
  },
  {
    id: "Edit",
    en: "Edit",
    zh: "编辑",
    items: [
      { en: "Undo", zh: "撤销", command: "Undo", shortcut: "Ctrl+Z" },
      { en: "Redo", zh: "重做", command: "Redo", shortcut: "Ctrl+Y" },
      { en: "Copy", zh: "复制", command: "Copy", shortcut: "Ctrl+C" },
      { en: "Delete", zh: "删除", command: "Delete", shortcut: "Del" },
      { en: "Join", zh: "连接", command: "Join" },
      { en: "Explode", zh: "炸开", command: "Explode" },
      { en: "Select All", zh: "全选", command: "SelAll", shortcut: "Ctrl+A" },
      { en: "Select None", zh: "取消全选", command: "SelNone" },
      { en: "Invert Selection", zh: "反选", command: "Invert" },
      { en: "Control Points On", zh: "控制点开", command: "PointsOn" },
      { en: "Control Points Off", zh: "控制点关", command: "PointsOff" },
    ],
  },
  {
    id: "View",
    en: "View",
    zh: "视图",
    items: [
      { en: "Perspective", zh: "透视", command: "Perspective" },
      { en: "Top", zh: "顶视图", command: "Top" },
      { en: "Front", zh: "前视图", command: "Front" },
      { en: "Right", zh: "右视图", command: "Right" },
      { en: "4 Viewports", zh: "四视口", command: "4View" },
      { en: "Named Views", zh: "命名视图", command: "NamedView" },
      { en: "Zoom Extents", zh: "缩放至全图", command: "ZoomExtents", shortcut: "ZE" },
      { en: "Zoom Selected", zh: "缩放至选择", command: "ZoomSelected", shortcut: "ZS" },
      { en: "Shaded", zh: "着色", command: "Shaded" },
      { en: "Wireframe", zh: "线框图", command: "Wireframe" },
      { en: "Rendered", zh: "渲染", command: "Rendered" },
      { en: "Arctic", zh: "Arctic", command: "Arctic" },
      { en: "Pen", zh: "Pen", command: "Pen" },
      { en: "Artistic", zh: "艺术模式", command: "Artistic" },
      { en: "Monochrome", zh: "单色模式", command: "Monochrome" },
      { en: "Concept (Rhino 9)", zh: "概念模式 (Rhino 9)", command: "Concept" },
      { en: "Batch Render Named Views", zh: "批量渲染命名视图", command: "BatchRenderNamedViews" },
      { en: "Clipping Plane (Section Cut)", zh: "剖切平面 (截面切割)", command: "ClippingPlane" },
      { en: "Clipping Sections (Rhino 8)", zh: "剖切截面 (Rhino 8)", command: "ClippingSections" },
      { en: "Clipping Drawings (Rhino 8)", zh: "剖切图纸 (Rhino 8)", command: "ClippingDrawings" },
      { en: "Update Clipping Drawings", zh: "更新剖切图纸", command: "UpdateClippingDrawings" },
      { en: "View Clipping Sections", zh: "显示剖切截面", command: "ViewClippingSections" },
      { en: "Save Clipping Section Views", zh: "保存截面视图", command: "SaveClippingSectionViews" },
      { en: "Save Clipping Section CPlanes", zh: "保存截面工作平面", command: "SaveClippingSectionCPlanes" },
      { en: "Select Clipping Plane", zh: "选择剖切平面", command: "SelClippingPlane" },
      { en: "Clear Clipping Sections", zh: "清除剖切截面", command: "ClearClippingSections" },
      { en: "AutoCPlane (Rhino 8)", zh: "自动工作平面 (Rhino 8)", command: "AutoCPlane" },
      { en: "Turntable (Orbit Presentation)", zh: "转盘展示 (轨道演示)", command: "Turntable" },
      { en: "Make2D", zh: "二维投影", command: "Make2D" },
      { en: "Layout…", zh: "图纸布局…", command: "Layout" },
      { en: "Graphics & LOD…", zh: "画质与体积云…", action: "options" },
    ],
  },
  {
    id: "Curve",
    en: "Curve",
    zh: "曲线",
    items: [
      { en: "Line", zh: "直线", command: "Line" },
      { en: "Polyline", zh: "折线", command: "Polyline" },
      { en: "Arc", zh: "圆弧", command: "Arc" },
      { en: "Circle", zh: "圆", command: "Circle" },
      { en: "Rectangle", zh: "矩形", command: "Rectangle" },
      { en: "Polygon", zh: "多边形", command: "Polygon" },
      { en: "NURBS Curve", zh: "NURBS 曲线", command: "InterpCrv" },
      { en: "Helix", zh: "螺旋线", command: "Helix" },
      { en: "Point", zh: "点", command: "Point" },
      { en: "Inflate Curve (Rhino 9)", zh: "扩张曲线 (Rhino 9)", command: "InflateCrv" },
      { en: "Stretch Curve (Rhino 9)", zh: "拉伸曲线 (Rhino 9)", command: "StretchCrv" },
    ],
  },
  {
    id: "Surface",
    en: "Surface",
    zh: "曲面",
    items: [
      { en: "Plane", zh: "平面", command: "Plane" },
      { en: "Loft", zh: "放样", command: "Loft" },
      { en: "Extrude Curve", zh: "曲线拉伸", command: "ExtrudeCrv" },
      { en: "Revolve", zh: "旋转成体", command: "Revolve" },
      { en: "Pipe", zh: "管道", command: "Pipe" },
      { en: "Make2D", zh: "二维投影", command: "Make2D" },
    ],
  },
  {
    id: "Solid",
    en: "Solid",
    zh: "实体",
    items: [
      { en: "Box", zh: "长方体", command: "Box" },
      { en: "Cylinder", zh: "圆柱", command: "Cylinder" },
      { en: "Sphere", zh: "球体", command: "Sphere" },
      { en: "Cone", zh: "圆锥", command: "Cone" },
      { en: "Torus", zh: "圆环", command: "Torus" },
      { en: "Loft", zh: "放样", command: "Loft" },
      { en: "Sweep", zh: "扫掠", command: "Pipe" },
      { en: "Boolean Union", zh: "布尔并集", command: "BooleanUnion" },
      { en: "Boolean Difference", zh: "布尔差集", command: "BooleanDifference" },
      { en: "Boolean Intersection", zh: "布尔交集", command: "BooleanIntersection" },
      { en: "Slice Plane", zh: "切片平面", command: "SlicePlane" },
      { en: "PushPull", zh: "推拉", command: "PushPull" },
      { en: "Inset", zh: "内缩", command: "Inset" },
      { en: "ShrinkWrap (Rhino 8)", zh: "收缩包裹 (Rhino 8)", command: "ShrinkWrap" },
    ],
  },
  {
    id: "SubD",
    en: "SubD",
    zh: "SubD",
    items: [
      { en: "SubD Box", zh: "SubD 长方体", command: "SubDBox" },
      { en: "SubD Sphere", zh: "SubD 球体", command: "SubDSphere" },
      { en: "SubD Cylinder", zh: "SubD 圆柱", command: "SubDCylinder" },
      { en: "SubD Torus", zh: "SubD 圆环", command: "SubDTorus" },
      { en: "SubD Plane", zh: "SubD 平面", command: "SubDPlane" },
      { en: "SubD Cone", zh: "SubD 圆锥", command: "SubDCone" },
      { en: "LoftSubD", zh: "SubD 放样", command: "LoftSubD" },
      { en: "Extract SubD edges and joints", zh: "提取 SubD 边线与分缝", command: "SubDSeams" },
      { en: "SubD Sweep1", zh: "SubD 单轨扫掠", command: "SubDSweep1" },
      { en: "MultiPipe", zh: "多重管道", command: "MultiPipe" },
      { en: "", zh: "", divider: true },
      { en: "Extrude SubD", zh: "拉伸 SubD", command: "ExtrudeSubD" },
      { en: "Bevel", zh: "倒角", command: "Bevel" },
      { en: "Bridge", zh: "桥接", command: "Bridge" },
      { en: "Crease", zh: "硬折痕", command: "Crease" },
      { en: "Remove Crease", zh: "移除折痕", command: "RemoveCrease" },
      { en: "Delete Faces", zh: "删除面", command: "DeleteFaces" },
      { en: "Fill Boundary (Single Face)", zh: "封补裸边环（单面）", command: "Fill" },
      { en: "Pick Face / Edge / Vertex", zh: "切换拾取面 / 边 / 点", command: "ToggleSubDFaceEdgeVertex" },
      { en: "Extract Control Polygon", zh: "提取控制笼网格", command: "ExtractControlPolygon" },
      { en: "Extract Render Mesh", zh: "提取平滑网格", command: "ExtractRenderMesh" },
      { en: "Insert Edge", zh: "插入边", command: "InsertEdge" },
      { en: "Slide", zh: "滑动顶点", command: "Slide" },
      { en: "Stitch", zh: "缝合", command: "Stitch" },
      { en: "Reflect", zh: "反射", command: "Reflect" },
      { en: "Offset SubD", zh: "偏移 SubD", command: "OffsetSubD" },
      { en: "", zh: "", divider: true },
      { en: "Box / Smooth Display (Tab)", zh: "方框/平滑显示 (Tab)", command: "ToggleSubDDisplay" },
      { en: "Tab Smooth", zh: "Tab 平滑", command: "TabSmooth" },
      { en: "Knife", zh: "刀切", command: "Knife" },
      { en: "Match SubD", zh: "匹配 SubD", command: "MatchSubD" },
      { en: "Soft Transform", zh: "柔性变换", command: "SoftTransform" },
      { en: "Soft Transform Surface (Rhino 9)", zh: "柔性变换曲面 (Rhino 9)", command: "SoftTransformSrf" },
      { en: "Fill SubD (Rhino 9)", zh: "填充 SubD (Rhino 9)", command: "FillSubD" },
      { en: "Elmo Edge Loop (Rhino 9)", zh: "Elmo 边环 (Rhino 9)", command: "Elmo" },
      { en: "QuadRemesh", zh: "四边重网格", command: "QuadRemesh" },
      { en: "", zh: "", divider: true },
      { en: "To NURBS", zh: "转 NURBS", command: "ToNURBS" },
      { en: "To SubD", zh: "转 SubD", command: "ToSubD" },
      { en: "To Mesh", zh: "转网格", command: "ToMesh" },
      { en: "Select SubD", zh: "选择 SubD", command: "SelSubD" },
    ],
  },
  {
    id: "Mesh",
    en: "Mesh",
    zh: "网格",
    items: [
      { en: "Recessed plaza and terrain", zh: "下沉广场与场地", command: "RecessedSite" },
      { en: "Mesh from Box", zh: "由长方体建网格", command: "Box" },
      { en: "ShrinkWrap (Rhino 8)", zh: "收缩包裹 (Rhino 8)", command: "ShrinkWrap" },
      { en: "QuadRemesh", zh: "四边重网格", command: "QuadRemesh" },
      { en: "Bounding Box", zh: "包围盒", command: "BoundingBox" },
      { en: "Object Info (What)", zh: "对象信息", command: "What" },
      { en: "Volume", zh: "体积", command: "Volume" },
      { en: "Area", zh: "面积", command: "Area" },
      { en: "Export OBJ", zh: "导出 OBJ", command: "ExportOBJ" },
      { en: "Export STL", zh: "导出 STL", command: "ExportSTL" },
    ],
  },
  {
    id: "Transform",
    en: "Transform",
    zh: "变换",
    items: [
      { en: "Move", zh: "移动", command: "Move" },
      { en: "Copy", zh: "复制", command: "Copy" },
      { en: "Rotate", zh: "旋转", command: "Rotate" },
      { en: "Scale", zh: "缩放", command: "Scale" },
      { en: "Scale 1D", zh: "单轴缩放", command: "Scale1D" },
      { en: "Mirror", zh: "镜像", command: "Mirror" },
      { en: "Twist", zh: "扭转", command: "Twist" },
      { en: "Linear Array", zh: "线性阵列", command: "ArrayLinear" },
      { en: "Polar Array", zh: "极坐标阵列", command: "ArrayPolar" },
    ],
  },
  {
    id: "Tools",
    en: "Tools",
    zh: "工具",
    items: [
      { en: "TOMO AI Assistant", zh: "TOMO AI 助手", command: "TomoAI", shortcut: "AI" },
      { en: "Gumball", zh: "Gumball 控制器", command: "Gumball" },
      { en: "Gumball: World axes", zh: "Gumball 世界轴", action: "world" },
      { en: "Gumball: Object axes", zh: "Gumball 物体轴", action: "object" },
      { en: "Gumball: 45° snap", zh: "Gumball 45° 角度捕捉", action: "angleSnap" },
      { en: "Grid", zh: "网格", command: "Grid" },
      { en: "Ortho", zh: "正交", command: "Ortho" },
      { en: "Osnap", zh: "对象捕捉", command: "Osnap" },
      { en: "Toggle Blueprint Panel", zh: "切换蓝图面板", action: "blueprint" },
      { en: "Keyboard Shortcuts", zh: "键盘快捷键", action: "shortcuts" },
      { en: "Options…", zh: "选项…", action: "options", shortcut: "Ctrl+," },
    ],
  },
  {
    id: "Drafting",
    en: "Drafting",
    zh: "草绘",
    items: [
      { en: "Line", zh: "直线", command: "Line" },
      { en: "Dim", zh: "线性标注", command: "Dim", group: "dimensions" },
      { en: "DimAligned", zh: "对齐标注", command: "DimAligned", group: "dimensions" },
      { en: "DimRotated", zh: "旋转标注", command: "DimRotated", group: "dimensions" },
      { en: "DimAngle", zh: "角度标注", command: "DimAngle", group: "dimensions" },
      { en: "DimRadius", zh: "半径标注", command: "DimRadius", group: "dimensions" },
      { en: "DimDiameter", zh: "直径标注", command: "DimDiameter", group: "dimensions" },
      { en: "DimOrdinate", zh: "坐标标注", command: "DimOrdinate", group: "dimensions" },
      { en: "DimArea", zh: "面积标注", command: "DimArea", group: "dimensions" },
      { en: "DimVolume", zh: "体积标注", command: "DimVolume", group: "dimensions" },
      { en: "DimCurveLength", zh: "曲线长度标注", command: "DimCurveLength", group: "dimensions" },
      { en: "Leader", zh: "领线", command: "Leader", group: "annotations" },
      { en: "Text", zh: "文字", command: "Text", group: "annotations" },
      { en: "Dot", zh: "标记点", command: "Dot", group: "annotations" },
      { en: "Hatch", zh: "图案填充", command: "Hatch", group: "annotations" },
      { en: "HatchScale", zh: "图案比例", command: "HatchScale", group: "annotations" },
      { en: "Centermark", zh: "中心标记", command: "Centermark", group: "annotations" },
      { en: "RevCloud", zh: "修订云", command: "RevCloud", group: "annotations" },
      { en: "Make2D", zh: "二维投影", command: "Make2D", group: "projection" },
      { en: "Contour", zh: "等高线", command: "Contour", group: "projection" },
      { en: "Section", zh: "剖面", command: "Section", group: "projection" },
      { en: "Silhouette", zh: "轮廓", command: "Silhouette", group: "projection" },
      { en: "Extract Clipping Sections", zh: "提取剖切截面", command: "ExtractClippingSections", group: "projection" },
      { en: "Extract Clipping Slices", zh: "提取剖切切片", command: "ExtractClippingSlices", group: "projection" },
      { en: "Clipping Drawings (Rhino 8)", zh: "剖切图纸 (Rhino 8)", command: "ClippingDrawings", group: "projection" },
      { en: "Layout…", zh: "图纸布局…", command: "Layout", group: "layout" },
      { en: "Detail", zh: "细节视口", command: "Detail", group: "layout" },
      { en: "Layout Properties", zh: "布局属性", command: "LayoutProperties", group: "layout" },
      { en: "Print Preview", zh: "打印预览", command: "PrintPreview", group: "layout" },
      { en: "Select Dimensions", zh: "选择标注", command: "SelDim", group: "selection" },
      { en: "Select Text", zh: "选择文字", command: "SelText", group: "selection" },
      { en: "Select Dot", zh: "选择标记点", command: "SelDot", group: "selection" },
      { en: "Select Hatch", zh: "选择填充", command: "SelHatch", group: "selection" },
      { en: "Select Leader", zh: "选择引线", command: "SelLeader", group: "selection" },
      { en: "Clear Annotations", zh: "清除标注", command: "ClearAnnotations", group: "selection" },
    ],
  },
  {
    id: "Analyze",
    en: "Analyze",
    zh: "分析",
    items: [
      { en: "Distance", zh: "距离", command: "Distance" },
      { en: "Area", zh: "面积", command: "Area" },
      { en: "Volume", zh: "体积", command: "Volume" },
      { en: "Object Info (What)", zh: "对象信息", command: "What" },
      { en: "Bounding Box", zh: "包围盒", command: "BoundingBox" },
      { en: "Global Edge Continuity (Rhino 9)", zh: "整体边缘连续性 (Rhino 9)", command: "GlobalEdgeContinuity" },
    ],
  },
  {
    id: "Render",
    en: "Render",
    zh: "渲染",
    items: [
      { en: "Shaded", zh: "着色", command: "Shaded" },
      { en: "Rendered", zh: "渲染", command: "Rendered" },
      { en: "Wireframe", zh: "线框图", command: "Wireframe" },
      { en: "TOMO AI Assistant", zh: "TOMO AI 助手", command: "TomoAI" },
      { en: "Arctic", zh: "Arctic", command: "Arctic", group: "display" },
      { en: "Pen", zh: "Pen", command: "Pen", group: "display" },
      { en: "Artistic", zh: "艺术模式", command: "Artistic", group: "display" },
      { en: "Monochrome", zh: "单色模式", command: "Monochrome", group: "display" },
      { en: "Concept (Rhino 9)", zh: "概念模式 (Rhino 9)", command: "Concept", group: "display" },
      { en: "Point Light", zh: "点光源", command: "PointLight", group: "lights" },
      { en: "Spot Light", zh: "聚光灯", command: "Spotlight", group: "lights" },
      { en: "Directional Light", zh: "方向光", command: "DirectionalLight", group: "lights" },
      { en: "Linear Light", zh: "线光源", command: "LinearLight", group: "lights" },
      { en: "Rectangular Light", zh: "矩形面光源", command: "RectangularLight", group: "lights" },
      { en: "Lights…", zh: "光源列表…", command: "Lights", group: "lights" },
      { en: "Select Light", zh: "选择光源", command: "SelLight", group: "lights" },
      { en: "Clear Lights", zh: "清除光源", command: "ClearLights", group: "lights" },
      { en: "Apply Box Mapping", zh: "应用盒映射", command: "ApplyBoxMapping", group: "mapping" },
      { en: "Apply Planar Mapping", zh: "应用平面映射", command: "ApplyPlanarMapping", group: "mapping" },
      { en: "Apply Cylindrical Mapping", zh: "应用柱面映射", command: "ApplyCylindricalMapping", group: "mapping" },
      { en: "Apply Spherical Mapping", zh: "应用球面映射", command: "ApplySphericalMapping", group: "mapping" },
      { en: "Apply Surface Mapping", zh: "应用曲面映射", command: "ApplySurfaceMapping", group: "mapping" },
      { en: "Mapping Widget", zh: "映射控件", command: "MappingWidget", group: "mapping" },
      { en: "Mapping Widget Off", zh: "关闭映射控件", command: "MappingWidgetOff", group: "mapping" },
      { en: "Clear Mapping", zh: "清除映射", command: "ClearMapping", group: "mapping" },
      { en: "Batch Render Named Views", zh: "批量渲染命名视图", command: "BatchRenderNamedViews", group: "output" },
      { en: "Sun Study", zh: "太阳研究", command: "Sun", group: "output" },
      { en: "Capture View", zh: "捕捉视图", command: "ViewCaptureToFile", group: "output" },
      { en: "Set Material (PBR)", zh: "设置材质 (PBR)", command: "SetMaterial", group: "output" },
    ],
  },
  {
    id: "Grasshopper",
    en: "Grasshopper",
    zh: "Grasshopper",
    items: [
      { en: "Open Grasshopper", zh: "打开 Grasshopper", command: "Grasshopper" },
      { en: "Build Blueprint", zh: "编译蓝图", command: "Build" },
      { en: "Toggle Blueprint Panel", zh: "切换蓝图面板", action: "blueprint" },
    ],
  },
  {
    id: "Help",
    en: "Help",
    zh: "帮助",
    items: [
      { en: "Rhino Help", zh: "Rhino 帮助", command: "Help" },
      { en: "TOMO3D updates & progress", zh: "TOMO3D 更新日志与进度", action: "productUpdates" },
      { en: "Keyboard Shortcuts", zh: "键盘快捷键", action: "shortcuts" },
      { en: "Rhino Options…", zh: "Rhino 选项…", action: "options", shortcut: "Ctrl+," },
    ],
  },
];

type MenuGroup = NonNullable<MenuItemSpec["group"]>;

type MenuEntry =
  | { kind: "divider"; key: string }
  | { kind: "group"; group: MenuGroup; members: MenuItemSpec[] }
  | { kind: "item"; item: MenuItemSpec };

const GROUP_LABELS: Record<MenuGroup, { en: string; zh: string }> = {
  import: { en: "Import", zh: "导入" },
  export: { en: "Export", zh: "导出" },
  dimensions: { en: "Dimensions", zh: "标注" },
  annotations: { en: "Annotation", zh: "注释" },
  projection: { en: "Projection & Sections", zh: "投影与剖切" },
  layout: { en: "Layout & Print", zh: "图纸布局与打印" },
  selection: { en: "Selection", zh: "选择" },
  display: { en: "Display Modes", zh: "显示模式" },
  lights: { en: "Lights", zh: "灯光" },
  mapping: { en: "Texture Mapping", zh: "贴图映射" },
  output: { en: "Render Output", zh: "渲染输出" },
};

function buildMenuEntries(menu: MenuSpec): MenuEntry[] {
  const grouped = new Map<MenuGroup, MenuItemSpec[]>();
  menu.items.forEach((item) => {
    if (item.group) grouped.set(item.group, [...(grouped.get(item.group) ?? []), item]);
  });
  const seen = new Set<MenuGroup>();
  const entries: MenuEntry[] = [];
  menu.items.forEach((item, index) => {
    if (item.divider) {
      entries.push({ kind: "divider", key: `divider-${menu.id}-${index}` });
      return;
    }
    if (item.group) {
      if (seen.has(item.group)) return;
      seen.add(item.group);
      entries.push({ kind: "group", group: item.group, members: grouped.get(item.group) ?? [] });
      return;
    }
    entries.push({ kind: "item", item });
  });
  return entries;
}

export function RhinoMenuBar(props: RhinoMenuBarProps): JSX.Element {
  const { onRunCommand, onOpenOptions, onOpenShortcuts, onImportCad, onExportCad, onImportSkp, onExportSkp, language, blueprintOpen, onToggleBlueprint, rightSlot, profileControl } = props;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const [openId, setOpenId] = useState<string | null>(null);
  const [productUpdatesOpenRequest, setProductUpdatesOpenRequest] = useState(0);
  const [menuAnchor, setMenuAnchor] = useState<{ id: string; top: number; left: number } | null>(null);
  const [drawerTop, setDrawerTop] = useState(0);
  const [openGroup, setOpenGroup] = useState<MenuGroup | null>(null);
  const barRef = useRef<HTMLDivElement | null>(null);

  // Reset any open disclosure drawer whenever the menu changes or closes.
  useEffect(() => {
    setOpenGroup(null);
  }, [openId]);

  useEffect(() => {
    if (!openId) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (target && barRef.current?.contains(target)) return;
      setOpenId(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.isComposing || e.keyCode === 229) return;
      const target = e.target;
      if (!(target instanceof HTMLElement) || !target.closest(".rhino-menu")) {
        setOpenId(null);
        return;
      }
      // Escape belongs to the disclosure first, not the modeling session.
      e.preventDefault();
      e.stopPropagation();
      if (openGroup) {
        barRef.current?.querySelector<HTMLButtonElement>(".rhino-menu__item--group.is-open")?.focus();
        setOpenGroup(null);
      } else {
        barRef.current?.querySelector<HTMLButtonElement>(".rhino-menu__top.is-open")?.focus();
        setOpenId(null);
      }
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [openId, openGroup]);

  const gumball = useGumballSettings();
  const activate = (item: MenuItemSpec) => {
    setOpenId(null);
    if (item.action === "world" || item.action === "object") {
      setGumballSettings({ space: item.action });
      return;
    }
    if (item.action === "angleSnap") {
      setGumballSettings({ angleSnap: !gumball.angleSnap });
      return;
    }
    if (item.action === "referenceImages") {
      props.onOpenReferenceImages?.();
      return;
    }
    if (item.action === "iceHall") {
      props.onOpenIceHall?.();
      return;
    }
    if (item.action === "options") {
      if (onOpenOptions) onOpenOptions();
      else onRunCommand("Options");
      return;
    }
    if (item.action === "shortcuts") {
      if (onOpenShortcuts) onOpenShortcuts();
      else onRunCommand("Help");
      return;
    }
    if (item.action === "blueprint") {
      if (onToggleBlueprint) onToggleBlueprint();
      else onRunCommand("Grasshopper");
      return;
    }
    if (item.action === "importCad") {
      if (onImportCad) onImportCad();
      else onRunCommand("ImportCAD");
      return;
    }
    if (item.action === "importSkp") {
      if (onImportSkp) onImportSkp();
      else onRunCommand("ImportSKP");
      return;
    }
    if (item.action === "exportSkp") {
      if (onExportSkp) onExportSkp();
      else onRunCommand("ExportSKP");
      return;
    }
    if (item.action === "exportSelectedCad") {
      if (props.onExportSelectedCad) props.onExportSelectedCad();
      else onRunCommand("ExportCAD SelectedOnly=Yes");
      return;
    }
    if (item.action === "exportCad") {
      if (onExportCad) onExportCad();
      else onRunCommand("ExportCAD");
      return;
    }
    if (item.action === "productUpdates") {
      // Same dialog as the brand button, reachable at any width (the brand
      // is CSS-hidden under 920px). Counter bump = open request.
      setProductUpdatesOpenRequest((n) => n + 1);
      return;
    }
    if (item.command) onRunCommand(item.command);
  };

  const itemRole = ({ action }: MenuItemSpec) =>
    action === "world" || action === "object" ? "menuitemradio" :
    action === "angleSnap" ? "menuitemcheckbox" : "menuitem";
  const isChecked = ({ action }: MenuItemSpec): boolean => {
    if (action === "world" || action === "object") return action === gumball.space;
    if (action === "angleSnap") return gumball.angleSnap;
    return action === "blueprint" && Boolean(blueprintOpen);
  };

  const renderItem = (item: MenuItemSpec, indented = false, compact = false): JSX.Element => (
    <button
      key={`${item.en}-${item.command ?? item.action ?? ""}`}
      type="button"
      role={itemRole(item)}
      title={item.hint?.[lang === "zh-CN" ? "zh" : "en"]}
      aria-checked={itemRole(item) === "menuitem" ? undefined : isChecked(item)}
      className="rhino-menu__item"
      aria-label={compact ? (props.exactDocument && item.command==="Export3DM" ? t(lang,"feature.native3dmMenu") : lang === "zh-CN" ? item.zh : item.en) : undefined}
      style={compact ? { paddingInline: 4, minWidth: 0, justifyContent: "center" } : indented ? { paddingLeft: 26 } : undefined}
      onClick={() => activate(item)}
    >
      {!compact && <span className="rhino-menu__item-check" aria-hidden="true">
        {isChecked(item) ? "✓" : ""}
      </span>}
      <span className="rhino-menu__item-label" style={item.scopeNote ? {whiteSpace:"normal"} : undefined}>
        {props.exactDocument && item.command==="Export3DM" ? t(lang,"feature.native3dmMenu") : compact ? item.en.slice("Export ".length) : lang === "zh-CN" ? item.zh : item.en}
        {item.scopeNote && <small style={{display:"block",fontSize:11,fontWeight:400,opacity:0.85}}>
          {lang === "zh-CN" ? item.scopeNote.zh : item.scopeNote.en}
        </small>}
      </span>
      {item.shortcut && <span className="rhino-menu__item-shortcut">{item.shortcut}</span>}
    </button>
  );

  const renderGroup = (group: MenuGroup, members: MenuItemSpec[], menuId: string): JSX.Element[] => {
    const isOpen = openGroup === group;
    const label = GROUP_LABELS[group][lang === "zh-CN" ? "zh" : "en"];
    const back = isOpen && menuId === "File";
    return [
      <button
        key={`group-${menuId}-${group}`}
        type="button"
        role="menuitem"
        aria-haspopup="menu"
        aria-expanded={isOpen}
        className={`rhino-menu__item rhino-menu__item--group${isOpen ? " is-open" : ""}`}
        onClick={() => {
          if (!isOpen && menuId === "File") {
            const bottom = document.querySelector(".command-bar__row")?.getBoundingClientRect().bottom ?? 0;
            setDrawerTop(bottom > 0 && bottom < window.innerHeight / 2 ? bottom + 2 : 0);
          }
          setOpenGroup(isOpen ? null : group);
        }}
      >
        <span className="rhino-menu__item-check" aria-hidden="true">{back ? "‹" : ""}</span>
        <span className="rhino-menu__item-label">{label}</span>
        <span
          className="rhino-menu__item-shortcut"
          aria-hidden="true"
          style={{ display: "inline-block", transform: isOpen && !back ? "rotate(90deg)" : "none" }}
        >
          {back ? (lang === "zh-CN" ? "返回" : "Back") : "▸"}
        </span>
      </button>,
      ...(isOpen && menuId === "File" && group === "export" ? [
        <div key="export-formats" role="group" aria-label={label}
          style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", paddingLeft: 16 }}>
          {members.map(member => /^Export [a-zA-Z0-9]+$/.test(member.en) && member.command
            ? renderItem(member, false, true)
            : <div key={member.en} style={{ gridColumn: "1 / -1" }}>{renderItem(member)}</div>)}
        </div>,
      ] : isOpen ? members.map((member) => renderItem(member, true)) : []),
    ];
  };

  const anchorFor = (id: string, el: HTMLElement): { id: string; top: number; left: number } => {
    const rect = el.getBoundingClientRect();
    const vw = window.innerWidth || rect.left + 216;
    return { id, top: rect.bottom + 1, left: Math.max(0, Math.min(rect.left, Math.max(0, vw - 216))) };
  };

  return (
    <div
      ref={barRef}
      className="rhino-menu-bar"
      role="menubar"
      aria-label={t(lang, "menubar.aria", "Rhino menu bar")}
    >
      <div className="rhino-menu-bar__rail">
      {MENUS.map((menu) => {
        const open = openId === menu.id;
        const label = lang === "zh-CN" ? menu.zh : menu.en;
        const entries = open ? buildMenuEntries(menu) : [];
        const drawer = menu.id === "File" && (openGroup === "import" || openGroup === "export");
        const anchorTop = menuAnchor?.id === menu.id
          ? (drawer ? Math.max(drawerTop, menuAnchor.top) : menuAnchor.top)
          : undefined;
        return (
          <div key={menu.id} className="rhino-menu"
            onKeyDown={(e) => {
              // Preserve native button activation and tab order. Otherwise
              // App repeats the last command or toggles the active SubD.
              if (!e.ctrlKey && !e.metaKey && !e.altKey &&
                  (e.key === "Enter" || e.key === " " || e.key === "Tab")) e.stopPropagation();
            }}
          >
            <button
              type="button"
              role="menuitem"
              aria-haspopup="menu"
              aria-expanded={open}
              className={`rhino-menu__top${open ? " is-open" : ""}`}
              onClick={(e) => {
                if (open) {
                  setOpenId(null);
                  setMenuAnchor(null);
                } else {
                  setMenuAnchor(anchorFor(menu.id, e.currentTarget));
                  setOpenId(menu.id);
                }
              }}
              onMouseEnter={(e) => {
                if (openId && openId !== menu.id) {
                  setMenuAnchor(anchorFor(menu.id, e.currentTarget));
                  setOpenId(menu.id);
                }
              }}
            >
              {label}
            </button>
            {open && (
              <div
                className="rhino-menu__dropdown"
                role="menu"
                aria-label={label}
                style={{
                  ...(menuAnchor?.id === menu.id
                    ? { position: "fixed" as const, top: anchorTop, left: menuAnchor.left }
                    : null),
                  maxHeight: anchorTop === undefined ? "min(70vh, 560px)" :
                    `min(70vh, 560px, max(0px, calc(100dvh - ${anchorTop}px - 8px)))`,
                  overflowY: "auto" as const,
                }}
              >
                {entries.map((entry) => {
                  if (drawer && (entry.kind !== "group" || entry.group !== openGroup)) return null;
                  if (entry.kind === "divider") {
                    return (
                      <div
                        key={entry.key}
                        role="separator"
                        aria-hidden="true"
                        style={{ height: 1, background: "rgba(255,255,255,0.16)", margin: "5px 8px" }}
                      />
                    );
                  }
                  if (entry.kind === "group") {
                    return renderGroup(entry.group, entry.members, menu.id);
                  }
                  return renderItem(entry.item);
                })}
              </div>
            )}
          </div>
        );
      })}
      <span className="rhino-menu-bar__spacer" />
      {rightSlot ? <div className="rhino-menu-bar__right-slot">{rightSlot}</div> : null}
      </div>
      {profileControl && <div className="rhino-menu-bar__profile">{profileControl}</div>}
      <ProductUpdates language={lang} openRequest={productUpdatesOpenRequest} />
    </div>
  );
}

export default RhinoMenuBar;
