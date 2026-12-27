// Exact order and identifiers from Rhino 9 UI PRD §5.2. Priority is not
// availability: a light slot only exists when App supplies a real panel port.
export const RHINO_RIGHT_PANELS = [
  ["DraftAngle", "拔模角度", "Draft Angle"],
  ["Zebra", "斑马纹", "Zebra"],
  ["EdgeAnalysis", "边缘分析", "Edge Analysis"],
  ["EdgeContinuity", "边缘连续性", "Edge Continuity"],
  ["Mark", "标记", "Mark"],
  ["Materials", "材质", "Materials"],
  ["Lights", "灯光", "Lights"],
  ["GroundPlane", "底平面", "Ground Plane"],
  ["PointDeviation", "点偏差值", "Point Deviation"],
  ["BoxEdit", "方块编辑", "Box Edit"],
  ["Direction", "方向分析", "Direction"],
  ["Worksession", "分工工作", "Worksession"],
  ["Notes", "附注", "Notes"],
  ["Thickness", "厚度分析", "Thickness"],
  ["Environments", "环境", "Environments"],
  ["EnvironmentMap", "环境贴图", "Environment Map"],
  ["Calculator", "计算器", "Calculator"],
  ["Tutorials", "教学", "Tutorials"],
  ["MacroEditor", "巨集编辑器", "Macro Editor"],
  ["Libraries", "库", "Libraries"],
  ["Snapshots", "快照", "Snapshots"],
  ["CurvatureAnalysis", "曲率分析", "Curvature Analysis"],
  ["CurvatureGraph", "曲率图形", "Curvature Graph"],
  ["SoftTransform", "柔性变动", "Soft Transform"],
  ["Properties", "属性", "Properties"],
  ["Help", "说明", "Help"],
  ["Sun", "太阳", "Sun"],
  ["Textures", "贴图", "Textures"],
  ["Notifications", "通知", "Notifications"],
  ["Layers", "图层", "Layers"],
  ["LayerStateManager", "图层状态", "Layer State Manager"],
] as const;

export const TOMO_RIGHT_EXTENSIONS = [
  ["TomoAI", "TOMOAI", "TOMOAI"],
  ["BlueprintParameters", "蓝图参数 (GH)", "Blueprint Parameters (GH)"],
  ["QuantityTakeoff", "算量与面积统计", "Quantity and Area Takeoff"],
  ["PluginExtensions", "插件扩展槽", "Plugin Extensions"],
  ["TomoAsset","TOMO Asset","TOMO Asset"],
  ["KineticTimeline", "动态建筑", "Kinetic"],
] as const;

export type RhinoRightPanelId = (typeof RHINO_RIGHT_PANELS | typeof TOMO_RIGHT_EXTENSIONS)[number][0];
export type RhinoRightPanelPorts = Partial<Record<RhinoRightPanelId, () => void>>;
export const DEFAULT_RHINO_RIGHT_PANELS = [
  "Properties", "Layers", "Materials", "Sun", "LayerStateManager", "BlueprintParameters", "TomoAI", "Help",
] as const;
export const RHINO_RAIL_PREFERENCES = "tomo3d.rhino9.panelRail.v2";
export const PANEL_RAIL_ORDER = [
  "Properties", "Layers", "Materials", "Sun", "BoxEdit", "LayerStateManager", "BlueprintParameters", "KineticTimeline", "TomoAI", "Help",
] as const satisfies readonly RhinoRightPanelId[];
