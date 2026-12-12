import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { AppLanguage } from "../i18n/index";
import { t } from "../i18n/index";
import type { ShowcaseId } from "../core/blueprint/showcase";
import { ProductUpdates } from "./ProductUpdates";

export interface RhinoMenuBarProps {
  onRunCommand: (cmd: string) => void;
  onLoadShowcase?: (id: ShowcaseId) => void;
  onOpenOptions?: () => void;
  /** Opens the visual Showcase Gallery. Optional for backward compatibility. */
  onOpenGallery?: () => void;
  onOpenFreeCad?: () => void;
  onOpenShortcuts?: () => void;
  /** Wave C-1G: CAD import/export actions for the File menu. */
  onImportCad?: () => void;
  onExportCad?: () => void;
  language?: AppLanguage;
  blueprintOpen?: boolean;
  onToggleBlueprint?: () => void;
  /** Compact workspace controls rendered at the right end of the 22px menu bar
   *  (authentic Rhino 9 3-bar chrome: no separate 4th topbar row). */
  rightSlot?: ReactNode;
}

type MenuAction = "options" | "freecad" | "shortcuts" | "blueprint" | "gallery" | "importCad" | "exportCad" | "productUpdates";

interface MenuItemSpec {
  en: string;
  zh: string;
  command?: string;
  showcase?: ShowcaseId;
  action?: MenuAction;
  shortcut?: string;
  divider?: boolean;
}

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
      { en: "Open", zh: "打开", command: "Import", shortcut: "Ctrl+O" },
      { en: "Import", zh: "导入", command: "Import" },
      { en: "Save", zh: "保存", command: "Save", shortcut: "Ctrl+S" },
      { en: "Export STEP", zh: "导出 STEP", command: "ExportSTEP" },
      { en: "Export OBJ", zh: "导出 OBJ", command: "ExportOBJ" },
      { en: "Export STL", zh: "导出 STL", command: "ExportSTL" },
      { en: "Export IGES", zh: "导出 IGES", command: "ExportIGES" },
      { en: "Export DXF", zh: "导出 DXF", command: "ExportDXF" },
      { en: "Export glTF", zh: "导出 glTF", command: "ExportGLTF" },
      { en: "Export GLB", zh: "导出 GLB", command: "ExportGLB" },
      { en: "Export PLY", zh: "导出 PLY", command: "ExportPLY" },
      { en: "Export SVG", zh: "导出 SVG", command: "ExportSVG" },
      { en: "Export PDF", zh: "导出 PDF", command: "ExportPDF" },
      { en: "Export 3DM", zh: "导出 3DM", command: "Export3DM" },
      { en: "Import DXF", zh: "导入 DXF", command: "ImportDXF" },
      { en: "Import PLY", zh: "导入 PLY", command: "ImportPLY" },
      { en: "Import CAD (.dxf / .dwg)…", zh: "导入 CAD (.dxf / .dwg)…", action: "importCad" },
      { en: "Export CAD (.dxf)…", zh: "导出 CAD (.dxf)…", action: "exportCad" },
      { en: "", zh: "", divider: true },
      { en: "Showcase Gallery", zh: "案例画廊", action: "gallery" },
      { en: "Tidal Hall", zh: "潮汐大厅", showcase: "tidal_hall" },
      { en: "Sky Terraces", zh: "云阶双塔", showcase: "sky_terraces" },
      { en: "Harbin Opera House (PBR Glass)", zh: "哈尔滨大剧院 (透明玻璃)", showcase: "harbin", command: "ShowcaseHarbin" },
      { en: "Showcase: Kinetic Stadium", zh: "案例：可动表皮体育场", showcase: "kinetic", command: "ShowcaseKinetic" },
      { en: "Showcase: Modernist Slab (Unité)", zh: "案例：现代主义集合住宅", showcase: "unite", command: "ShowcaseUnite" },
      { en: "Showcase: Fluted Tower (SOM 28&7)", zh: "案例：槽纹陶土商业塔楼", showcase: "som", command: "ShowcaseSom" },
      { en: "V9 Catenary Pavilion", zh: "V9 悬链线亭", showcase: "catenary_pavilion", command: "ShowcaseCatenaryPavilion" },
      { en: "V9 SubD MultiPipe Canopy", zh: "V9 SubD 多管天棚", showcase: "multipipe_canopy", command: "ShowcaseMultipipeCanopy" },
      { en: "Voronoi Geodesic Pavilion", zh: "Voronoi 测地线亭", showcase: "voronoi_pavilion", command: "ShowcaseVoronoiPavilion" },
      { en: "Diagrid Waffle Tower", zh: "斜格华夫塔楼", showcase: "diagrid_tower", command: "ShowcaseDiagridTower" },
      { en: "Research: Funicular Vault (ETH BRG)", zh: "研究案例：ETH 索网穹顶", showcase: "funicular_vault", command: "ShowcaseFunicularVault" },
      { en: "Research: Concert Hall Acoustics (ODEON)", zh: "研究案例：音乐厅声学射线追踪", showcase: "concert_hall_acoustics", command: "ShowcaseConcertHallAcoustics" },
      { en: "Research: 15-Min TOD District (Moreno)", zh: "研究案例：15分钟生活圈 TOD 城区", showcase: "fifteen_min_district", command: "ShowcaseFifteenMinDistrict" },
      { en: "Research: Kinetic Origami Facade (ETH/ICD)", zh: "研究案例：自适应折纸幕墙与木构机器人", showcase: "kinetic_facade_tower", command: "ShowcaseKineticFacadeTower" },
      { en: "Research: Transit Concourse Crowd (Helbing)", zh: "研究案例：交通枢纽社会力人群仿真", showcase: "transit_concourse_crowd", command: "ShowcaseTransitConcourseCrowd" },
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
      { en: "Control Points On (F10)", zh: "控制点开 (F10)", command: "PointsOn" },
      { en: "Control Points Off (F11)", zh: "控制点关 (F11)", command: "PointsOff" },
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
      { en: "SubD Loft", zh: "SubD 放样", command: "SubDLoft" },
      { en: "SubD Sweep1", zh: "SubD 单轨扫掠", command: "SubDSweep1" },
      { en: "MultiPipe", zh: "多重管道", command: "MultiPipe" },
      { en: "", zh: "", divider: true },
      { en: "Extrude SubD", zh: "拉伸 SubD", command: "ExtrudeSubD" },
      { en: "Bevel", zh: "倒角", command: "Bevel" },
      { en: "Bridge", zh: "桥接", command: "Bridge" },
      { en: "Crease", zh: "折痕", command: "SubDCrease" },
      { en: "Remove Crease", zh: "移除折痕", command: "RemoveCrease" },
      { en: "Insert Edge", zh: "插入边", command: "InsertEdge" },
      { en: "Slide", zh: "滑动顶点", command: "Slide" },
      { en: "Stitch", zh: "缝合", command: "Stitch" },
      { en: "Reflect", zh: "反射", command: "Reflect" },
      { en: "Offset SubD", zh: "偏移 SubD", command: "OffsetSubD" },
      { en: "", zh: "", divider: true },
      { en: "Box / Smooth Display (Tab)", zh: "方框/平滑显示 (Tab)", command: "SubDDisplayToggle" },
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
      { en: "RhinoAI Assistant (Rhino 9)", zh: "RhinoAI 助手 (Rhino 9)", command: "RhinoAI", shortcut: "AI" },
      { en: "Gumball", zh: "Gumball 控制器", command: "Gumball", shortcut: "F10" },
      { en: "Grid", zh: "网格", command: "Grid", shortcut: "F7" },
      { en: "Ortho", zh: "正交", command: "Ortho", shortcut: "F8" },
      { en: "Osnap", zh: "对象捕捉", command: "Osnap", shortcut: "F3" },
      { en: "Toggle Blueprint Panel", zh: "切换蓝图面板", action: "blueprint" },
      { en: "FreeCAD Bridge", zh: "FreeCAD 桥接", action: "freecad" },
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
      { en: "Dim", zh: "线性标注", command: "Dim" },
      { en: "DimAligned", zh: "对齐标注", command: "DimAligned" },
      { en: "DimRotated", zh: "旋转标注", command: "DimRotated" },
      { en: "DimAngle", zh: "角度标注", command: "DimAngle" },
      { en: "DimRadius", zh: "半径标注", command: "DimRadius" },
      { en: "DimDiameter", zh: "直径标注", command: "DimDiameter" },
      { en: "DimOrdinate", zh: "坐标标注", command: "DimOrdinate" },
      { en: "DimArea", zh: "面积标注", command: "DimArea" },
      { en: "DimVolume", zh: "体积标注", command: "DimVolume" },
      { en: "DimCurveLength", zh: "曲线长度标注", command: "DimCurveLength" },
      { en: "Leader", zh: "领线", command: "Leader" },
      { en: "Text", zh: "文字", command: "Text" },
      { en: "Dot", zh: "标记点", command: "Dot" },
      { en: "Hatch", zh: "图案填充", command: "Hatch" },
      { en: "HatchScale", zh: "图案比例", command: "HatchScale" },
      { en: "Centermark", zh: "中心标记", command: "Centermark" },
      { en: "RevCloud", zh: "修订云", command: "RevCloud" },
      { en: "Make2D", zh: "二维投影", command: "Make2D" },
      { en: "Contour", zh: "等高线", command: "Contour" },
      { en: "Section", zh: "剖面", command: "Section" },
      { en: "Silhouette", zh: "轮廓", command: "Silhouette" },
      { en: "Extract Clipping Sections", zh: "提取剖切截面", command: "ExtractClippingSections" },
      { en: "Extract Clipping Slices", zh: "提取剖切切片", command: "ExtractClippingSlices" },
      { en: "Clipping Drawings (Rhino 8)", zh: "剖切图纸 (Rhino 8)", command: "ClippingDrawings" },
      { en: "", zh: "", divider: true },
      { en: "Layout…", zh: "图纸布局…", command: "Layout" },
      { en: "Detail", zh: "细节视口", command: "Detail" },
      { en: "Layout Properties", zh: "布局属性", command: "LayoutProperties" },
      { en: "Print Preview", zh: "打印预览", command: "PrintPreview" },
      { en: "", zh: "", divider: true },
      { en: "Select Dimensions", zh: "选择标注", command: "SelDim" },
      { en: "Select Text", zh: "选择文字", command: "SelText" },
      { en: "Select Dot", zh: "选择标记点", command: "SelDot" },
      { en: "Select Hatch", zh: "选择填充", command: "SelHatch" },
      { en: "Select Leader", zh: "选择引线", command: "SelLeader" },
      { en: "Clear Annotations", zh: "清除标注", command: "ClearAnnotations" },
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
      { en: "Wireframe", zh: "线框图", command: "Wireframe" },
      { en: "Rendered", zh: "渲染", command: "Rendered" },
      { en: "Arctic", zh: "Arctic", command: "Arctic" },
      { en: "Pen", zh: "Pen", command: "Pen" },
      { en: "Artistic", zh: "艺术模式", command: "Artistic" },
      { en: "Monochrome", zh: "单色模式", command: "Monochrome" },
      { en: "Concept (Rhino 9)", zh: "概念模式 (Rhino 9)", command: "Concept" },
      { en: "Batch Render Named Views", zh: "批量渲染命名视图", command: "BatchRenderNamedViews" },
      { en: "RhinoAI Assistant", zh: "RhinoAI 助手", command: "RhinoAI" },
      { en: "Point Light", zh: "点光源", command: "PointLight" },
      { en: "Spot Light", zh: "聚光灯", command: "Spotlight" },
      { en: "Directional Light", zh: "方向光", command: "DirectionalLight" },
      { en: "Linear Light", zh: "线光源", command: "LinearLight" },
      { en: "Rectangular Light", zh: "矩形面光源", command: "RectangularLight" },
      { en: "Lights…", zh: "光源列表…", command: "Lights" },
      { en: "Select Light", zh: "选择光源", command: "SelLight" },
      { en: "Clear Lights", zh: "清除光源", command: "ClearLights" },
      { en: "Apply Box Mapping", zh: "应用盒映射", command: "ApplyBoxMapping" },
      { en: "Apply Planar Mapping", zh: "应用平面映射", command: "ApplyPlanarMapping" },
      { en: "Apply Cylindrical Mapping", zh: "应用柱面映射", command: "ApplyCylindricalMapping" },
      { en: "Apply Spherical Mapping", zh: "应用球面映射", command: "ApplySphericalMapping" },
      { en: "Apply Surface Mapping", zh: "应用曲面映射", command: "ApplySurfaceMapping" },
      { en: "Mapping Widget", zh: "映射控件", command: "MappingWidget" },
      { en: "Mapping Widget Off", zh: "关闭映射控件", command: "MappingWidgetOff" },
      { en: "Clear Mapping", zh: "清除映射", command: "ClearMapping" },
      { en: "Sun Study", zh: "太阳研究", command: "Sun" },
      { en: "Capture View", zh: "捕捉视图", command: "ViewCaptureToFile" },
      { en: "Set Material (PBR)", zh: "设置材质 (PBR)", command: "SetMaterial" },
    ],
  },
  {
    id: "Grasshopper",
    en: "Grasshopper",
    zh: "Grasshopper",
    items: [
      { en: "Open Grasshopper", zh: "打开 Grasshopper", command: "Grasshopper" },
      { en: "Build Blueprint", zh: "编译蓝图", command: "Build" },
      { en: "Sync to FreeCAD", zh: "同步到 FreeCAD", command: "SyncFreeCAD" },
      { en: "Toggle Blueprint Panel", zh: "切换蓝图面板", action: "blueprint" },
    ],
  },
  {
    id: "Help",
    en: "Help",
    zh: "帮助",
    items: [
      { en: "Rhino Help", zh: "Rhino 帮助", command: "Help", shortcut: "F1" },
      { en: "TOMO3D updates & progress", zh: "TOMO3D 更新日志与进度", action: "productUpdates" },
      { en: "Keyboard Shortcuts", zh: "键盘快捷键", action: "shortcuts" },
      { en: "Rhino Options…", zh: "Rhino 选项…", action: "options", shortcut: "Ctrl+," },
    ],
  },
];

export function RhinoMenuBar(props: RhinoMenuBarProps): JSX.Element {
  const { onRunCommand, onLoadShowcase, onOpenOptions, onOpenGallery, onOpenFreeCad, onOpenShortcuts, onImportCad, onExportCad, language, blueprintOpen, onToggleBlueprint, rightSlot } = props;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const [openId, setOpenId] = useState<string | null>(null);
  const [productUpdatesOpenRequest, setProductUpdatesOpenRequest] = useState(0);
  const [menuAnchor, setMenuAnchor] = useState<{ id: string; top: number; left: number } | null>(null);
  const barRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!openId) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (target && barRef.current?.contains(target)) return;
      setOpenId(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpenId(null);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [openId]);

  const activate = (item: MenuItemSpec) => {
    setOpenId(null);
    if (item.action === "options") {
      if (onOpenOptions) onOpenOptions();
      else onRunCommand("Options");
      return;
    }
    if (item.action === "freecad") {
      if (onOpenFreeCad) onOpenFreeCad();
      else onRunCommand("SyncFreeCAD");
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
    if (item.action === "gallery") {
      if (onOpenGallery) onOpenGallery();
      else onRunCommand("ShowcaseGallery");
      return;
    }
    if (item.action === "importCad") {
      if (onImportCad) onImportCad();
      else onRunCommand("ImportCAD");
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
    if (item.showcase) {
      onLoadShowcase?.(item.showcase);
      if (!onLoadShowcase && item.command) onRunCommand(item.command);
      return;
    }
    if (item.command) onRunCommand(item.command);
  };

  const isChecked = (item: MenuItemSpec): boolean => item.action === "blueprint" && Boolean(blueprintOpen);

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
      {MENUS.map((menu) => {
        const open = openId === menu.id;
        const label = lang === "zh-CN" ? menu.zh : menu.en;
        return (
          <div key={menu.id} className="rhino-menu">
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
                style={
                  menuAnchor?.id === menu.id
                    ? { position: "fixed" as const, top: menuAnchor.top, left: menuAnchor.left }
                    : undefined
                }
              >
                {menu.items.map((item, itemIndex) =>
                  item.divider ? (
                    <div
                      key={`divider-${menu.id}-${itemIndex}`}
                      role="separator"
                      aria-hidden="true"
                      style={{ height: 1, background: "rgba(255,255,255,0.16)", margin: "5px 8px" }}
                    />
                  ) : (
                  <button
                    key={`${item.en}-${item.command ?? item.action ?? ""}`}
                    type="button"
                    role="menuitem"
                    className="rhino-menu__item"
                    onClick={() => activate(item)}
                  >
                    <span className="rhino-menu__item-check" aria-hidden="true">
                      {isChecked(item) ? "✓" : ""}
                    </span>
                    <span className="rhino-menu__item-label">{lang === "zh-CN" ? item.zh : item.en}</span>
                    {item.shortcut && <span className="rhino-menu__item-shortcut">{item.shortcut}</span>}
                  </button>
                  ),
                )}
              </div>
            )}
          </div>
        );
      })}
      <span className="rhino-menu-bar__spacer" />
      {rightSlot ? <div className="rhino-menu-bar__right-slot">{rightSlot}</div> : null}
      <ProductUpdates language={lang} openRequest={productUpdatesOpenRequest} />
    </div>
  );
}

export default RhinoMenuBar;
