import { commandCatalogPromptZh } from "./commandCatalogPromptZh";
import { t, type AppLanguage } from "../i18n";
import { findCommandTooltipEntry } from "../rhino/commandTooltipCatalog";
import { toolIconHelp } from "../rhino/toolIconHelp";
import type { RhinoCommandSpec } from "../rhino/commands";

// Presentation only. The English source, command names, option keys, values,
// document IDs and command history remain the authoritative input/replay data.
// Unknown diagnostics are displayed verbatim, not replaced by a generic apology.
const phrases = new Map<string,string>([
  ["Open dimension settings", "\u6253\u5f00\u6807\u6ce8\u8bbe\u7f6e"],
  ["Pick reference points, Enter to finish, then pick the common dimension line","\u9009\u53d6\u53c2\u8003\u70b9\uff0c\u6309 Enter\uff0c\u7136\u540e\u653e\u7f6e\u5171\u540c\u6807\u6ce8\u7ebf"],
  ["Pick dimension reference point","\u6307\u5b9a\u6807\u6ce8\u53c2\u8003\u70b9"],
  ["Pick additional reference points, then Enter or right-click to place the chain","\u7ee7\u7eed\u9009\u70b9\uff0c\u6309 Enter \u6216\u53f3\u952e\uff0c\u7136\u540e\u653e\u7f6e\u6807\u6ce8\u94fe"],
  ["Pick the common dimension line location","\u6307\u5b9a\u5171\u540c\u6807\u6ce8\u7ebf\u4f4d\u7f6e"],
  ["Choose a distinct reference point","\u8bf7\u9009\u62e9\u4e0d\u540c\u7684\u53c2\u8003\u70b9"],
  ["The references have no distinct projected intervals","\u53c2\u8003\u70b9\u6ca1\u6709\u4e0d\u540c\u7684\u6295\u5f71\u8ddd\u79bb"],
  ["Creating exact geometry; please wait", "正在创建精确几何，请稍候"],
  ["use the native viewport command", "请使用原生视口命令"],
  ["choose a current native layer and try again", "请选择当前原生图层后重试"],
  ["choose a writable layer and try again", "请选择可写图层后重试"],
  ["use standalone exact Rhino input", "请单独使用 Rhino 精确命令输入"],
  ["select geometry in a writable exact document first", "请先在可写精确文档中选择几何"],
  ["use standalone Rhino viewport input. No geometry changed", "请单独使用 Rhino 视口输入；几何未改变"],
  ["select an exact object in a Rust document first", "请先在 Rust 文档中选择一个精确物件"],
  ["exact document tools are unavailable. No state changed", "精确文档工具不可用；状态未改变"],
  ["use the standalone Rhino viewport selection. No state changed", "请单独使用 Rhino 视口选择；状态未改变"],
  ["use standalone Rhino viewport picks to choose the retained sides. No geometry changed", "请单独使用 Rhino 视口点选要保留的两侧；几何未改变"],
  ["use standalone exact Rhino input on a supported writable layer. No geometry changed", "请在支持的可写图层上单独使用 Rhino 精确输入；几何未改变"],
  ["use standalone viewport picks; ArrayPolar may specify Count, Angle, and Axis. No geometry changed", "请单独使用视口点选；ArrayPolar 可指定 Count、Angle 和 Axis。几何未改变"],
  ["nothing selected. No file was written", "未选择物件；未写入文件"],
  ["selection is stale or not an editable whole object. No file was written", "选择已失效或并非可编辑完整物件；未写入文件"],
  ["use a standalone viewport curve pick", "请在视口单独点选曲线"],
  ["use a writable exact Rhino document with a closed planar curve", "请使用包含闭合平面曲线的可写 Rhino 精确文档"],
  ["draw or select exact curves first. No geometry changed", "请先绘制或选择精确曲线；几何未改变"],
  ["select editable exact bodies or curves", "选择可编辑的精确实体或曲线"],
  ["the selected topology cannot be removed without an invalid body", "移除所选拓扑会使实体无效，不能执行"],
  ["queued coordinates cancelled; document or drawing context changed. No geometry changed", "已取消排队坐标；文档或绘图环境已改变。几何未改变"],
  ["queued coordinates cancelled; the active layer changed. No geometry changed", "已取消排队坐标；活动图层已改变。几何未改变"],
  ["Line queue stopped. Check the current document before retrying", "直线队列已停止。重试前请检查当前文档"],
  ["open an editable exact model to draw", "打开一个可编辑精确模型进行绘制"],
  ["click an editable face in a model viewport", "在模型视口点击可编辑面"],
  ["Could not update surface analysis", "无法更新曲面分析"],
  ["This exact command is not connected to the Rust session. Nothing changed", "此精确命令尚未接入 Rust 会话；模型未改变"],
  ["cancelled. No command sent", "已取消；未发送命令"],
  ["Select at least one object first (Shift+click to add, Esc to cancel)", "请先至少选择一个物件（Shift+点击加选，Esc 取消）"],
  ["arc created", "已创建圆弧"],
  ["Mirror plane defined", "已定义镜像平面"],
  ["review the certified native step preview, Enter or click to apply, Esc to cancel", "检查已验证的原生步进预览，按 Enter 或点击应用，Esc 取消"],
  ["all exact copies must draw before confirmation. Zoom out if needed, then press Enter or click again", "所有精确副本均须绘制完成后才可确认。必要时缩小视图，再按 Enter 或点击确认"],
  ["confirmed native step", "已确认原生步进"],
  ["select whole exact objects, then press Enter to preview the supplied world step", "选择完整精确物件，然后按 Enter 预览指定的世界坐标步长"],
  ["Selection, revision, units or workplane changed. No geometry changed", "选择、版本、单位或工作平面已改变；几何未改变"],
  ["Native preview is unavailable. No geometry changed", "原生预览不可用；几何未改变"],
  ["Could not stage a certified native preview", "无法生成已验证的原生预览"],
  ["select rail", "选择轨道曲线"],
  ["select first rail", "选择第一条轨道曲线"],
  ["select second rail", "选择第二条轨道曲线"],
  ["select one open section", "选择一条开放截面曲线"],
  ["one section selected. Enter to review the native sweep; Esc cancels", "已选择一条截面曲线。按 Enter 预览原生扫掠；Esc 取消"],
  ["only the shown native default is supported. Select Confirm to create or Esc to cancel", "仅支持当前显示的原生默认模式。选择 Confirm 创建，或按 Esc 取消"],
  ["waiting for the complete native surface to draw. Confirm again after it is visible", "等待完整原生曲面绘制。显示后再次确认"],
  ["published one exact sweep", "已生成一个精确扫掠曲面"],
  ["native preview commit not verified. No fallback used", "未能验证原生预览提交；未使用替代几何"],
  ["native preview release could not be verified", "未能验证原生预览已释放"],
  ["unsupported input. No option was applied; select each role or Esc", "不支持该输入。未应用选项；请依次选择各参照，或按 Esc"],
  ["select one curve at a time to preserve role and order", "请逐一选择曲线，以保持类型和顺序"],
  ["remove the last pick first, or Esc to reselect the rails", "请先移除最后选取的曲线，或按 Esc 重新选择轨道"],
  ["multiple sections are not supported. No geometry changed", "不支持多个截面；几何未改变"],
  ["ordered rails and exactly one section are required", "需要按顺序选择轨道及恰好一条截面曲线"],
  ["run alone and pick rails and one section in order. Additional options are not supported", "请单独运行命令并依次选择轨道及一条截面曲线；不支持其他选项"],
  ["native sweep review unavailable. No geometry changed", "原生扫掠预览不可用；几何未改变"],
  ["another viewport presentation owns the review. No geometry changed", "另一视口操作正占用预览；几何未改变"],
  ["cannot review these rail and section directions or output", "无法预览所选轨道、截面方向或结果"],
  ["review expired", "预览已失效"],
  ["native preview release or selection expired. No geometry changed", "原生预览释放或选择已失效；几何未改变"],
  ["direction review is unavailable or expired. No geometry changed", "方向预览不可用或已失效；几何未改变"],
  ["select Normal to create; other styles and ClosedLoft are not supported", "选择 Normal 创建；不支持其他样式和 ClosedLoft"],
  ["inspect the arrows, then accept Directions. Reversing sections is not supported", "检查方向箭头后确认 Directions；不支持反转截面"],
  ["Confirm Normal (native open loft). Loose, Tight, StraightSections and ClosedLoft are unavailable. Esc cancels", "确认 Normal（原生开放放样）。Loose、Tight、StraightSections 和 ClosedLoft 不可用。Esc 取消"],
  ["select 2–8 ordered open sections. No geometry changed", "按顺序选择 2–8 条开放截面；几何未改变"],
  ["click 2–8 curves in order, then press Enter. Esc cancels", "依次点选 2–8 条曲线，按 Enter 确认；Esc 取消"],
  ["1 section selected; click 1+ more curves in order, then press Enter. Esc cancels", "已选 1 条截面；继续按顺序选择至少 1 条曲线，按 Enter 确认；Esc 取消"],
  ["click 1+ closed coplanar curves, then press Enter. Esc cancels", "点选至少 1 条共面闭合曲线，按 Enter 确认；Esc 取消"],
  ["select at least 1 closed coplanar curve before pressing Enter", "按 Enter 前至少选择 1 条共面闭合曲线"],
  ["select at least 2 curves in order before pressing Enter", "按 Enter 前按顺序选择至少 2 条曲线"],
  ["run the command alone, then click the curves and press Enter", "请单独运行命令，然后点选曲线并按 Enter"],
  ["open an exact document containing the source curves first", "请先打开包含源曲线的精确模型文档"],
  ["selection cancelled. No geometry changed", "已取消选择；几何未改变"],
  ["selection expired. No geometry changed", "选择已失效；几何未改变"],
  ["document changed. No geometry changed by this command", "文档已改变；本命令未修改几何"],
  ["could not verify the edit. No mesh fallback was used", "未能验证编辑结果；未使用网格降级"],
  ["could not verify the edit", "未能验证编辑结果"],
  ["published", "已提交"],
  ["cancelled", "已取消"],
  ["cancelled. No geometry changed", "已取消；几何未改变"],
  ["no geometry changed", "几何未改变"],
  ["no geometry changes", "几何未改变"],
  ["model unchanged", "模型未改变"],
  ["selection changed; choose the solids again", "选择已改变；请重新选择实体"],
  ["cannot display the native replacement; select the solids and retry", "无法显示原生替换结果；请重新选择实体再试"],
  ["select whole editable exact solids", "选择完整的可编辑精确实体"],
  ["select two or more exact solids, then press Enter to preview", "选择两个或更多精确实体，按 Enter 预览"],
  ["select the solid(s) to subtract FROM, then press Enter", "选择要保留的目标实体，然后按 Enter"],
  ["select the target solid(s), then press Enter", "选择目标实体，然后按 Enter"],
  ["select the cutting solid(s) to subtract, then press Enter to preview", "选择要减去的切割实体，然后按 Enter 预览"],
  ["select the cutting solid(s), then press Enter to preview", "选择切割实体，按 Enter 预览"],
  ["Select curves or surfaces to join; Enter confirms", "选择要连接的曲线或曲面；Enter 确认"],
  ["Select curves or polysurfaces to explode; press Enter", "选择要炸开的曲线或多重曲面；按 Enter"],
  ["Select objects to split; press Enter before picking cutters", "选择要分割的物件；选取切割物件前按 Enter"],
  ["Select cutters; press Enter", "选择切割物件；按 Enter"],
  ["Click one boundary, or window-select boundaries and press Enter", "点选一条边界，或框选边界后按 Enter"],
  ["Select the curve to offset", "选择要偏移的曲线"],
  ["Select cutting objects, or type Point; Enter splits and keeps all pieces", "选择切割物件，或输入 Point；按 Enter 分割并保留所有部分"],
  ["Click pieces to remove; U undoes the last pick, Enter applies the edit", "点选要移除的部分；U 撤销上一次选择，Enter 应用编辑"],
  ["Click near the end of the curve to extend to the boundary", "在曲线端部附近点选，延伸到边界"],
  ["Pick or enter split coordinates; U removes the last point, Enter confirms", "点选或输入分割坐标；U 移除上一个点，Enter 确认"],
  ["Enter a positive offset distance or choose ThroughPoint", "输入正偏移距离，或选择 ThroughPoint"],
  ["Click to accept the capped offset preview", "点选确认封端偏移预览"],
  ["Click the offset side", "点选偏移方向"],
  ["Pick the block insertion base point (optional Name=)", "指定块插入基准点（可选 Name=）"],
  ["use a nonempty name of at most 128 characters", "请输入不超过 128 个字符的非空名称"],
  ["that name is already in use. Enter a different Name=", "该名称已被使用。请输入其他 Name="],
  ["enter a valid Name= before picking the base point", "请在指定基准点前输入有效的 Name="],
  ["Pick the block insertion base point", "指定块插入基准点"],
  ["Enter the block name", "输入块名称"],
  ["Enter the name of an existing block", "输入已有块的名称"],
  ["Pick the insertion point", "指定插入点"],
  ["Pick the insertion point for this component", "指定此构件的插入点"],
  ["Enter the scale (Enter = 1)", "输入比例（Enter = 1）"],
  ["Enter rotation in degrees (Enter = 0)", "输入旋转角度（Enter = 0）"],
  ["Start of edge", "指定边的起点"], ["End of edge or length", "指定边的终点或输入长度"], ["Width point or width", "指定宽度点或输入宽度"],
  ["Center point of rectangle", "指定矩形中心点"], ["First corner of rectangle", "指定矩形第一个角点"], ["Other corner of rectangle", "指定矩形对角点"], ["Other corner or length", "指定对角点或输入长度"],
  ["Center point of base", "指定底面中心点"], ["First corner of base", "指定底面第一个角点"], ["Other corner of base", "指定底面对角点"], ["Other corner of base or length", "指定底面对角点或输入长度"], ["Width of base (Enter for square)", "输入底面宽度（Enter 为正方形）"],
  ["Height", "指定高度"], ["Center of circle", "指定圆心"], ["Center of sphere", "指定球心"], ["Center of torus", "指定环体中心"], ["Radius point or radius", "指定半径点或输入半径"], ["Major radius point or radius", "指定大半径点或输入大半径"], ["Center of base of cylinder", "指定圆柱底面中心"], ["Center of base of cone", "指定圆锥底面中心"],
  ["Center point of plane", "指定平面中心点"], ["First corner of plane", "指定平面第一个角点"], ["Other corner of plane", "指定平面对角点"], ["Other corner of plane or length", "指定平面对角点或输入长度"],
  ["pick a start point", "指定起点"], ["pick an endpoint", "指定终点"], ["start point", "指定起点"], ["next point", "指定下一点"], ["end point", "指定终点"],
  ["Start point of line", "指定直线起点"], ["End point of line", "指定直线终点"], ["Start of line", "指定直线起点"], ["End of line", "指定直线终点"], ["Midpoint of line", "指定直线中点"], ["End point or half-length", "指定端点或输入半长"], ["Height or end point along CPlane Z", "沿工作平面 Z 轴指定高度或终点"],
  ["Start point of polyline", "指定多重直线起点"], ["Next point of polyline", "指定多重直线下一点"], ["Start point of curve", "指定曲线起点"], ["Next point of curve", "指定曲线下一点"],
  ["OnFace · Next point (Close)", "OnFace · 指定下一点（Close 闭合）"], ["OnFace · Start point on selected face", "OnFace · 在选定面上指定起点"],
  ["Center of arc", "指定圆弧中心"], ["Arc start point", "指定圆弧起点"], ["Arc end direction", "指定圆弧终点方向"], ["Center point of arc", "指定圆弧中心点"], ["Start point of arc", "指定圆弧起点"], ["End point of arc", "指定圆弧终点"], ["Point on arc", "指定弧上点"], ["Center of pie", "指定扇形中心"], ["Pie start point", "指定扇形起点"], ["Pie end direction", "指定扇形终点方向"],
  ["Center point of polygon", "指定多边形中心点"], ["Vertex point or radius", "指定顶点或输入半径"], ["Point to move from", "指定移动基准点"], ["Point to move to", "指定移动目标点"],
  ["Center of rotation", "指定旋转中心"], ["Angle or first reference point", "输入角度或指定第一个参考点"], ["Second reference point", "指定第二个参考点"], ["Start of rotation axis", "指定旋转轴起点"], ["End of rotation axis", "指定旋转轴终点"],
  ["Base point (origin of scale)", "指定缩放基准点"], ["Scale factor or first reference point", "输入缩放比例或指定第一个参考点"], ["Second reference point or target length", "指定第二个参考点或输入目标长度"], ["Base point (origin of 1D scale)", "指定单轴缩放基准点"], ["First reference point (point to stretch) or scale factor", "指定第一个参考点（拉伸点）或输入缩放比例"], ["Second reference point (target point) or target length", "指定第二个参考点（目标点）或输入目标长度"], ["Base point (construction plane scale)", "指定工作平面缩放基准点"], ["Base point (world XY scale; Z unchanged)", "指定世界 XY 平面缩放基准点（Z 不变）"], ["Enter one scale factor or pick the first reference point", "输入一个缩放比例或指定第一个参考点"],
  ["Mirror plane origin point", "指定镜像平面原点"], ["Second point on mirror plane", "指定镜像平面第二点"], ["Extrusion distance or height", "指定挤出距离或高度"], ["Start point of distance", "指定测距起点"], ["End point of distance", "指定测距终点"], ["Start point", "指定起点"], ["End point", "指定终点"],
  ["Start point of first angle line", "指定第一条角度线起点"], ["End point of first angle line", "指定第一条角度线终点"], ["Start point of second angle line", "指定第二条角度线起点"], ["End point of second angle line", "指定第二条角度线终点"],
  ["First reference point (array direction start)", "指定第一个参考点（阵列方向起点）"], ["Second reference point (direction and spacing)", "指定第二个参考点（方向及间距）"], ["Enter or click to apply, Esc to cancel", "按 Enter 或点击应用，Esc 取消"], ["select editable objects to start rectangular counts", "选择可编辑物件，开始矩形阵列数量设置"],
  ["Enter the new Dot text", "输入新标记文字"], ["Pick the Dot location (object snaps are available)", "指定文字标记位置（可使用物件捕捉）"], ["Enter the Dot text", "输入文字标记内容"], ["Enter Dot text or pick its location", "输入文字标记内容或指定位置"], ["Pick point to place Text", "指定文字放置点"], ["Pick point to place Text (type Text=... or click point)", "指定文字放置点（输入 Text=... 或点选）"], ["Leader arrowhead point", "指定引线箭头点"], ["Leader landing point", "指定引线落点"],
  ["Pick light source position", "指定光源位置"], ["Pick light target point", "指定光源目标点"],
  ["Pick linear light start", "指定线性灯起点"], ["Pick linear light end", "指定线性灯终点"],
  ["Pick rectangular light first corner", "指定矩形灯首角"], ["Pick rectangular light edge end", "指定矩形灯边端点"], ["Pick rectangular light width point", "指定矩形灯宽度点"],
  ["Pick distinct light points", "请指定不同的光源点"], ["Pick distinct non-collinear light points", "请指定不同且不共线的光源点"],
  ["First dimension point", "指定第一个标注点"], ["Second dimension point", "指定第二个标注点"], ["Dimension line location (or Enter)", "指定尺寸线位置（或按 Enter）"], ["Pick PointLight position (Z height or CPlane point)", "指定点光源位置（Z 高度或工作平面上的点）"], ["Pick Spotlight target point", "指定聚光灯目标点"], ["Pick Spotlight light position", "指定聚光灯位置"],
  ["Start of plane edge", "指定平面边线起点"], ["End of plane edge", "指定平面边线终点"], ["Height of vertical plane", "指定垂直平面高度"], ["Opposite side of plane", "指定平面另一侧"], ["First corner of surface", "指定曲面第一个角点"], ["Second corner of surface", "指定曲面第二个角点"], ["Third corner of surface", "指定曲面第三个角点"], ["Fourth corner of surface (Enter for triangle)", "指定曲面第四个角点（Enter 创建三角面）"],
  ["Center of vertical circle", "指定垂直圆的圆心"], ["Center of circle (Vertical/2Point/3Point/FitPoints/Deformable/Circumference/Area)", "指定圆心（Vertical/2Point/3Point/FitPoints/Deformable/Circumference/Area）"], ["End of vertical diameter (pick point or type a length along cursor)", "指定垂直直径终点（点选或沿光标方向输入长度）"], ["End of diameter (pick point or type a length along cursor)", "指定直径终点（点选或沿光标方向输入长度）"], ["Start of vertical diameter", "指定垂直直径起点"], ["Start of diameter", "指定直径起点"], ["First point on circle", "指定圆上第一点"], ["Second point on circle", "指定圆上第二点"], ["Third point on circle", "指定圆上第三点"],
  ["Center of arc (StartPoint)", "指定圆弧中心（StartPoint）"], ["Start of arc (pick point or type radius)", "指定圆弧起点（点选或输入半径）"], ["End of arc or angle in degrees", "指定圆弧终点或输入角度"], ["Start of arc", "指定圆弧起点"], ["End of arc (Direction)", "指定圆弧终点（Direction）"], ["Point on arc (Direction/Radius)", "指定弧上点（Direction/Radius）"], ["End of arc", "指定圆弧终点"], ["Tangent direction at start", "指定起始切线方向"], ["Pick the desired arc", "点选所需圆弧"], ["Type the arc radius", "输入圆弧半径"],
  ["select curve(s)", "选择曲线"], ["select surfaces or open polysurfaces", "选择曲面或开放多重曲面"], ["select more surfaces or press Enter", "继续选择曲面，或按 Enter"], ["select edges", "选择边缘"], ["select more edges or press Enter", "继续选择边缘，或按 Enter"], ["press Enter to duplicate the selected objects' edges, or select individual edges", "按 Enter 复制所选物件的边缘，或逐一选择边缘"], ["pick a new seam on the curve or enter a fraction (0–1), then press Enter", "在曲线上指定新接缝，或输入比例（0–1），然后按 Enter"], ["select the plan curve", "选择平面图曲线"], ["select the elevation curve", "选择立面图曲线"], ["select first curve", "选择第一条曲线"], ["select second curve", "选择第二条曲线"], ["select surface(s) to inspect or flip normal direction", "选择曲面，检查或翻转法线方向"], ["select surface/body", "选择曲面或实体"],
  ["select object(s) to set point(s)", "选择要设置点坐标的物件"], ["enable at least one axis (SetX, SetY, or SetZ)", "至少启用一个坐标轴（SetX、SetY 或 SetZ）"], ["pick or enter a target point, or press Enter to accept the preview", "点选或输入目标点，或按 Enter 确认预览"], ["pick a target or press Enter to accept the preview", "指定目标点，或按 Enter 确认预览"], ["Pick a new control point or use Parameter for knot-only refinement; Enter applies the preview", "指定新控制点，或用 Parameter 仅细化节点；Enter 应用预览"], ["Select the curve or surface to insert into", "选择要插入控制点的曲线或曲面"], ["Select native geometry", "选择原生几何"], ["Select a point or set an option; Enter applies the preview", "选择一个点或设置选项；Enter 应用预览"], ["Drag selected control points or set a transform", "拖动选定控制点或设置变换"],
  ["pick the axis end (Enter for CPlane normal)", "指定轴终点（Enter 使用工作平面法线）"], ["pick the axis start", "指定轴起点"], ["adjust options or press Enter to accept the native preview", "调整选项，或按 Enter 确认原生预览"], ["pick the first corner", "指定第一个角点"], ["pick the centre", "指定中心点"], ["pick the opposite corner, or enter dimensions", "指定对角点，或输入尺寸"], ["pick the radius point, or enter dimensions", "指定半径点，或输入尺寸"], ["pick or enter the height", "指定或输入高度"],
  ["Surface analysis: choose a display mode, Off, or Enter to close the controls", "曲面分析：选择显示模式，使用 Off 关闭分析，或按 Enter 关闭控制项"], ["select a curve or surface", "选择曲线或曲面"], ["type the target layer name", "输入目标图层名称"], ["select objects on the layers to keep visible, then press Enter", "选择要保持可见图层上的物件，然后按 Enter"], ["select objects to explode, then press Enter", "选择要炸开的物件，然后按 Enter"], ["select exact objects, then press Enter", "选择精确物件，然后按 Enter"],
  ["pick a different endpoint", "请指定不同的终点"], ["Pick a direction away from the base point", "指定远离基准点的方向"], ["Pick a reference distinct from the base point", "指定不同于基准点的参考点"], ["Pick a reference distinct from the base point in XY", "在 XY 平面指定不同于基准点的参考点"], ["Pick another point", "请指定另一个点"], ["Pick at least three distinct vertices before closing", "闭合前请至少指定三个不同顶点"], ["Pick on the selected face", "请在选定面上点选"], ["pick a different direction on the construction plane", "请在工作平面上指定不同方向"], ["pick a finite point", "请指定有限坐标点"], ["pick an axis end point distinct from the start point", "指定不同于起点的轴终点"], ["pick a reference point off the rotation axis", "指定旋转轴之外的参考点"], ["pick a target point off the rotation axis", "指定旋转轴之外的目标点"], ["pick a second corner with nonzero width and depth", "指定宽度及进深均非零的第二角点"], ["pick a second corner coplanar with the first corner (same Z)", "指定与第一角点共面的第二角点（同一 Z）"],
]);
const exact = new Map([...phrases].map(([en,zh]) => [en.toLowerCase(), zh]));
function literal(text: string): string | undefined {
  const m = /^(.*?)([.:]?)$/.exec(text.trim());
  const translated = m && exact.get(m[1].toLowerCase());
  return translated ? translated + (m![2] === ":" ? "：" : m![2] === "." ? "。" : "") : undefined;
}

// Recognized grammar from the ordinary command catalog. Option spellings are
// kept literally, as the same text is accepted in the English command input.
const nouns: Readonly<Record<string,string>> = {
  "a mesh":"一个网格", "meshes":"网格物件", "a curve":"一条曲线", "curves":"曲线", "objects":"物件", "a surface":"一个曲面", "two curves":"两条曲线", "two meshes":"两个网格", "a SubD object":"一个细分物件", "a closed curve":"一条闭合曲线", "a curve/mesh":"曲线或网格", "curves or meshes":"曲线或网格", "a light":"一个灯光", "a profile curve":"一条轮廓曲线", "a mesh/curve":"网格或曲线", "profile curves":"轮廓曲线", "two curves, or one cornered curve":"两条曲线，或一条有折角的曲线", "a surface and a path curve":"一个曲面及一条路径曲线", "profile curve + path curve":"轮廓曲线及路径曲线", "two curves or two surfaces":"两条曲线或两个曲面", "source + target surfaces":"源曲面及目标曲面", "a curve and a surface":"一条曲线及一个曲面", "rail curve + profile curve":"轨道曲线及轮廓曲线", "two curves, or curve + mesh":"两条曲线，或曲线及网格", "curve + object":"曲线及物件", "curve + surface + object":"曲线、曲面及物件", "surface + guide curve":"曲面及导引曲线", "curve + target surface":"曲线及目标曲面", "guide curve + objects":"导引曲线及物件", "object + surface":"物件及曲面", "a closed solid":"一个封闭实体", "block contents":"块内容", "an object":"一个物件", "a cage":"一个控制笼", "source + target meshes":"源网格及目标网格", "a profile":"一条轮廓", "a path curve":"一条路径曲线", "blocks":"块", "text + block":"文字及块", "a polyline":"一条多重直线", "curve + mesh":"曲线及网格", "points/curve/mesh":"点、曲线或网格", "point curves":"点曲线", "instances":"实例", "two surfaces":"两个曲面", "1+ boundary curves":"至少一条边界曲线", "profile + path curves":"轮廓及路径曲线", "two rail curves":"两条轨道曲线", "two solids":"两个实体", "a curve or mesh":"曲线或网格", "a curve or surface":"曲线或曲面", "meshes/curves":"网格或曲线", "a surface or mesh":"曲面或网格", "SubD faces":"细分面", "source curves in order":"源曲线（按顺序）", "SubD objects":"细分物件", "a polysurface":"一个多重曲面", "whole exact objects":"完整精确物件", "one exact curve":"一条精确曲线", "one exact solid":"一个精确实体", "a point":"一个点", "a curve, or cursor grid":"曲线或光标网格", "a curve, or cursor":"曲线或光标", "a mesh, or cursor":"网格或光标",
};
const optionNames: Readonly<Record<string,string>> = {
  Radius:"半径", Diameter:"直径", Height:"高度", Width:"宽度", Depth:"进深", Length:"长度", Distance:"距离", Distances:"距离", Angle:"角度", StartAngle:"起始角", EndAngle:"终止角", Center:"中心", Origin:"原点", From:"起点", To:"终点", Axis:"轴向", Direction:"方向", Copy:"复制", Solid:"实体", Cap:"封端", Closed:"闭合", DeleteInput:"删除输入", BothSides:"双侧", ThroughPoint:"通过点", Flip:"翻转", Seam:"接缝", Trim:"修剪", Factor:"比例", Factors:"缩放比例", Count:"数量", Items:"数量", Segments:"分段数", PointCount:"控制点数", Degree:"阶数", UCount:"U 向数量", VCount:"V 向数量", UDegree:"U 向阶数", VDegree:"V 向阶数", XCount:"X 向数量", YCount:"Y 向数量", ZCount:"Z 向数量", Tolerance:"容差", Thickness:"厚度", Offset:"偏移", Corner:"转角", Normal:"法线", AlignTo:"对齐基准", SetX:"设置 X", SetY:"设置 Y", SetZ:"设置 Z", Confirm:"确认", Directions:"方向", Parameter:"参数", Reference:"参考", ProfileCount:"轮廓数量", Flat:"平面", Smooth:"光滑", KeepAll:"全部保留", Name:"名称", Text:"文字", Point:"点", Points:"点组", Layer:"图层", Unit:"单位", Format:"格式", Scale:"比例", Rotation:"旋转", Delta:"位移", Sides:"边数", Seed:"种子", Color:"颜色", Mode:"模式", Start:"开始", End:"结束", Plane:"平面", View:"视图", Type:"类型", Sweep:"扫掠角", LengthMode:"长度模式", Precision:"精度", RadiusStart:"起始半径", RadiusEnd:"终止半径", Turns:"圈数",
};
export function commandOptionLabel(lang: AppLanguage,key:string):string {
  const zh=optionNames[key];return lang === "zh-CN" && zh ? `${zh} ${key}` : key;
}
const terms: Readonly<Record<string,string>>={radius:"半径",radii:"半径",diameter:"直径",height:"高度",width:"宽度",depth:"进深",length:"长度",distance:"距离",thickness:"厚度",angle:"角度",angles:"角度",turns:"圈数",rotation:"旋转角度",sides:"边数",dimensions:"尺寸",count:"数量",step:"步长",factor:"比例",axis:"轴向",end:"端点",direction:"方向",delta:"位移",segments:"分段数",segmentLength:"分段长度",tolerance:"容差", "segment length":"分段长度", "angle in degrees":"角度（度）", "plane point/normal":"平面点/法线", "plane point":"平面点",normal:"法线", "Grid=<checker density>":"Grid=<棋盘格密度>", "crease angle (deg)":"折痕角度（度）", "Angle in degrees":"Angle（度）", "target Z":"目标 Z"};
function options(text:string):string {
  return text.split(/(\s+\/\s+|\/|\s+and\s+|\s+or\s+|,\s*)/).map(part=>{
    if (/^\s+and\s+$/.test(part))return " 和 "; if(/^\s+or\s+$/.test(part))return " 或 ";
    const v=part.trim();return terms[v]??part;
  }).join("");
}
const contexts:Readonly<Record<string,string>>={cursor:"光标位置", "current scene meshes become obstacles":"当前场景网格用作障碍物", "after RoundHole":"在 RoundHole 后使用", "cursor, select a curve":"光标位置，选择曲线", "cursor, select a mesh":"光标位置，选择网格", "probe = cursor when omitted":"未指定时使用光标作为探针", "nearest face":"最近的面", "nearest vertex":"最近的顶点", "current layer":"当前图层", "first selected is source":"先选择源物件", "unhides selection":"取消隐藏选择", "points or select a curve":"指定点或选择曲线", "uses cursor or selected line":"使用光标或选中直线", "select path curve last":"最后选择路径曲线", "selected centroid or cursor":"选中物件的质心或光标", "selection listed, else whole document":"列出所选物件；无选择时列出整个文档", "selected/first spotlight":"选中或第一个聚光灯", "selection or whole document":"选中物件或整个文档"};
function context(text:string):string {
  if(contexts[text])return contexts[text];
  const m=/^(?:or )?select (.+)$/.exec(text);if(m&&nouns[m[1]])return (text.startsWith("or ")?"或选择":"选择")+nouns[m[1]];
  return text;
}
const outcomes:Readonly<Record<string,string>>={accept:"确认",toggle:"切换",finish:"完成",convert:"转换",close:"关闭",list:"列出",apply:"应用",join:"连接",explode:"炸开",delete:"删除",confirm:"确认",preview:"预览"};
function optionPrompt(text:string):string|undefined {
  const m=/^([A-Za-z][\w]*) options\s*[-—:]\s*(.*)$/i.exec(text);if(!m)return;
  const body=m[2];const standard=/^(.*?)(?:\s+or\s+press\s+(Enter(?:\/Space)?)(?:\s+to\s+([a-z]+))?)(?:\s*\(([^)]*)\))?\.?$/i.exec(body);
  if(standard){const [,raw,key,verb,ctx]=standard;const option=options(raw.replace(/^enter\s+/i,""));return `${m[1]} 选项：输入 ${option}，或按 ${key}${verb?" "+(outcomes[verb]??verb):" 确认"}${ctx?`（${context(ctx)}）`:""}。`;}
  // The remaining explicit options are displayed as authored. Translate only
  // the recognized option grammar, not unknown prose or parameter identifiers.
  if(/^[A-Za-z0-9_=|/,.\[\] :+;()-]+$/.test(body)&&!/[a-z]{2,}\s+[a-z]{2,}/.test(body))return `${m[1]} 选项：${options(body)}`;
  return undefined;
}
function catalogSelection(text:string):string|undefined {
  const m=/^(?:(\w+)\s*[-—:]\s*)?select (.+?),?\s+(?:then\s+)?press (Enter(?:\/Space)?)(?: to ([a-z]+))?\.?$/i.exec(text);if(!m||!nouns[m[2]])return;
  return `${m[1]?m[1]+"：":""}选择${nouns[m[2]]}，按 ${m[3]}${m[4]?" "+(outcomes[m[4]]??m[4]):" 确认"}。`;
}
function translateBody(text:string):string|undefined {
  const direct=literal(text);if(direct)return direct;
  let m:RegExpExecArray|null;
  if(m=/^Unknown command “([^”]*)”\.(?: Did you mean: (.+)\?| Type Help for the command list\.)$/.exec(text))return `未知命令“${m[1]}”。${m[2]?`是否要使用：${m[2]}？`:"输入 Help 查看命令列表。"}`;
  if(m=/^Exact ([A-Za-z][\w]*) needs ordered viewport picks, not a macro\.$/.exec(text))return `精确 ${m[1]} 需要按顺序在视口点选，不支持命令宏。`;
  if(m=/^(\d+) points(?: \(closed\))?$/.exec(text))return `${m[1]} 个点${text.endsWith("(closed)")?"（已闭合）":""}`;
  if(m=/^(\d+) cop(?:y|ies) placed\.$/.exec(text))return `已放置 ${m[1]} 个副本。`;
  if(m=/^(\d+) items(?: (.+))?$/.exec(text))return `${m[1]} 个物件${m[2]?" "+m[2]:""}`;
  if(m=/^Review the native swept surface and arrows: (.+)\. Open section: no seam\. Native default only; no rail\/section flips or alternative fitting modes\. Confirm or Esc\.$/.exec(text)){
    const roleLabels:Record<string,string>={"rail 1":"轨道 1 ","rail 2":"轨道 2 ",rail:"轨道 ",section:"截面 "};
    const roles=m[1].split(" → ").map(row=>row.replace(/^(rail 1|rail 2|rail|section) /,(_,role:string)=>roleLabels[role])).join(" → ");
    return `检查原生扫掠曲面及方向箭头：${roles}。开放截面无接缝。仅支持原生默认模式；不支持轨道/截面翻转或其他拟合模式。选择 Confirm 确认或按 Esc。`;
  }
  if(m=/^Select open sections in order \((\d+)\/8\)\. Enter to review section directions; Esc cancels\.$/.exec(text))return `按顺序选择开放截面（${m[1]}/8）。按 Enter 检查截面方向；Esc 取消。`;
  if(m=/^Review start markers and direction arrows in section order (.+)\. Open sections have no seam\. Accept Directions or Esc to reselect\.$/.exec(text))return `按截面顺序检查起点标记与方向箭头：${m[1]}。开放截面没有接缝。确认 Directions 或按 Esc 重新选择。`;
  if(m=/^(\d+) (curve|curves|section|sections) selected( in order)?; press Enter to (build|review section directions)\. Esc cancels\.$/.exec(text))return `已${m[3]?"按顺序":""}选择 ${m[1]} 条${m[2].startsWith("curve")?"曲线":"截面"}；按 Enter ${m[4]==="build"?"构建":"检查截面方向"}。Esc 取消。`;
  if(m=/^click the (rail|profile|first rail|second rail|section)\. Esc cancels\.$/.exec(text))return `点选${({rail:"轨道曲线",profile:"轮廓曲线","first rail":"第一条轨道曲线","second rail":"第二条轨道曲线",section:"截面曲线"})[m[1] as "rail"]}。Esc 取消。`;
  if(m=/^Select objects for ([A-Za-z][\w]*) \(Shift\+click add, Ctrl\+click remove\), press Enter\/Space when done: (.+)$/i.exec(text))return `选择 ${m[1]} 的物件（Shift+点击加选，Ctrl+点击减选），完成后按 Enter/Space：${translateBody(m[2])??m[2]}`;
  if(m=/^Select objects for Array \((\d+) selected; Shift\+click add, Ctrl\+click remove\)\. Enter when ready\.$/.exec(text))return `选择阵列物件（已选 ${m[1]}；Shift+点击加选，Ctrl+点击减选）。就绪后按 Enter。`;
  if(m=/^(\d+) (?:object\(s\) locked — )(.+)$/.exec(text))return `已锁定 ${m[1]} 个物件 — ${translateBody(m[2])??m[2]}`;
  if(m=/^(\d+)( curve\(s\)| surface\/body)? selected — (adjust options or press Enter|Enter to finish selecting)\.?$/.exec(text))return `已选 ${m[1]} ${m[2]?.includes("curve")?"条曲线":m[2]?"个曲面/实体":"个物件"}；${m[3].startsWith("adjust")?"调整选项或按 Enter":"按 Enter 完成选择"}。`;
  if(m=/^(\d+) surface selected — click Flip or press Enter to flip normals$/.exec(text))return `已选 ${m[1]} 个曲面；选择 Flip 或按 Enter 翻转法线。`;
  if(m=/^pick point\(s\) in viewport or press Enter for CPlane default \((\d+) picked\)$/.exec(text))return `在视口点选，或按 Enter 使用默认工作平面（已选 ${m[1]} 点）。`;
  if(m=/^enter total count \(([^)]+)\):$/.exec(text))return `输入总数量（${m[1]}）：`;
  if(m=/^Center of polar array \((.+)\):$/.exec(text))return `指定环形阵列中心（${m[1]}）：`;
  if(m=/^Number of items \(including original\) <([^>]+)>( or Enter to confirm preview)?:$/.exec(text))return `输入总数量（含原物件）<${m[1]}>${m[2]?" 或按 Enter 确认预览":""}：`;
  if(m=/^Angle to fill <([^>]+)>:$/.exec(text))return `输入填充角度 <${m[1]}>：`;
  if(m=/^Pick direction for factor ×(.+):$/.exec(text))return `指定缩放方向 ×${m[1]}：`;
  if(m=/^(Radius|Diameter|Circumference|Area) \(pick point or type (length|area)\):$/.exec(text))return `${commandOptionLabel("zh-CN",m[1])}（点选或输入${m[2]==="area"?"面积":"长度"}）：`;
  if(m=/^Pick point (\d+) to fit circle \((\d+) picked, at least 3\):$/.exec(text))return `指定拟合圆的第 ${m[1]} 点（已选 ${m[2]}，至少 3 点）：`;
  if(m=/^Pick more points or press Enter to fit circle \((\d+) picked\):$/.exec(text))return `继续选点，或按 Enter 拟合圆（已选 ${m[1]} 点）：`;
  if(m=/^(Center|Radius|Diameter|Area|Circumference) of deformable circle \(PointCount=(\d+)\):$/.exec(text))return `指定可变形圆的 ${commandOptionLabel("zh-CN",m[1])}（PointCount=${m[2]}）：`;
  if((m=/^select (.+), then press Enter\.$/.exec(text))&&nouns[m[1]])return `选择${nouns[m[1]]}，然后按 Enter。`;
  if((m=/^select (.+)\.?$/i.exec(text))&&nouns[m[1].replace(/\.$/,"")])return `选择${nouns[m[1].replace(/\.$/,"")]}。`;
  if(m=/^enter ([A-Za-z][A-Za-z0-9_]*)(\.)?$/i.exec(text))return `输入 ${commandOptionLabel("zh-CN",m[1])}${m[2]?"。":""}`;
  if(m=/^press (Enter(?:\/Space)?)(?: to ([a-z]+))?(?: \(([^)]*)\))?\.?$/i.exec(text))return `按 ${m[1]}${m[2]?" "+(outcomes[m[2]]??m[2]):" 确认"}${m[3]?`（${context(m[3])}）`:""}。`;
  return catalogSelection(text);
}

export function localizeCommandText(lang:AppLanguage,text:string):string {
  if(lang!=="zh-CN"||!text)return text;
  const blockRotation=/^Insert: enter rotation in degrees \(Enter = 0; CPlane=(.*)\)\.$/s.exec(text);
  if(blockRotation)return `Insert：输入旋转角度（度，Enter = 0；工作平面=${blockRotation[1]}）。`;
  const blockViewport=/^(Block|Insert|BlockEdit): exact point placement and definition editing require an unclipped model viewport\. No state changed\.$/.exec(text);
  if(blockViewport)return `${blockViewport[1]}：插入定位及定义编辑需要未裁剪的建模视口。未修改模型。`;
  const blockBase=/^Block: pick the insertion base point \(Name=(.*)\)\.$/s.exec(text);
  if(blockBase)return `Block：指定块插入基准点（Name=${blockBase[1]}）。`;
  const catalog=commandCatalogPromptZh.get(text);if(catalog)return catalog;
  const expanded=optionPrompt(text);if(expanded)return expanded;
  const direct=translateBody(text);if(direct)return direct;
  // Only the command prefix is structural; never translate user payloads or IDs.
  const prefix=/^(Exact )?([A-Za-z][\w]*)\s*(?:[:—]|\s-\s)\s*(.+)$/s.exec(text);
  if(prefix){const translated=translateBody(prefix[3]);if(translated)return `${prefix[1]?"精确 ":""}${prefix[2]}：${translated}`;}
  return text;
}

export function commandSummary(lang:AppLanguage,spec:Pick<RhinoCommandSpec,"name"|"summary"> & Partial<Pick<RhinoCommandSpec,"prompt">>):string {
  if(lang!=="zh-CN")return spec.summary;
  const authored=findCommandTooltipEntry(spec.name)?.zh.definition??toolIconHelp(spec.name)?.[1];
  if(authored)return authored;
  // The optional command-copy loader has not supplied real prose yet.
  if(spec.prompt===`${spec.name} — enter options.`&&!spec.summary)return "";
  const translated=spec.prompt && localizeCommandText(lang,spec.prompt);
  if(translated && translated!==spec.prompt)return translated;
  return localizeCommandText(lang,spec.summary) || t(lang,`cmd.${spec.name}`,spec.name);
}