import type { LeftToolbarGroup, LeftToolbarItem, LeftToolbarTier } from "./leftToolbarCatalogTypes";

type Slot = readonly [
  row: number, col: number, label: string, labelZh: string, source: string,
  tier: LeftToolbarTier, availability: boolean | null,
];

function group(
  id: string, label: string, labelZh: string, columns: number,
  primary: readonly [row: number, col: number], slots: readonly Slot[],
): LeftToolbarGroup {
  const slotId = (row: number, col: number) => `${id}-${row}-${col}`;
  return {
    id, label, labelZh, columns, primary: slotId(...primary),
    items: slots.map(([row, col, label, labelZh, source, tier, availability]): LeftToolbarItem => ({
      id: slotId(row, col), row, col, label, labelZh, tier, availability, nested: false,
      // A single token is the catalog command identity. An option, alternate,
      // or documented variant is inert reference data, not the first token.
      ...(/^[A-Za-z][A-Za-z0-9]*$/.test(source) ? { command: source } : { macro: source }),
    })),
  };
}

/** Rhino 9 reference catalog, B.1–B.7. Availability is independent of tier.
 * Exact Line has the native picker. Polyline/Circle/Rectangle require typed
 * exact arguments; InterpCrv uses an ordinary sampled curve, not that route. */
export const leftToolbarCatalogPartA: readonly LeftToolbarGroup[] = [
  group("lines", "Lines", "直线", 5, [1, 2], [
    [1, 1, "Single line", "单一线段", "Line", "P0", true],
    [1, 2, "Polyline", "多重直线", "Polyline", "P0", false],
    [1, 3, "Line from both sides", "两侧直线", "Line _BothSides", "P1", false],
    [1, 4, "Line normal to surface", "垂直于曲面的直线", "Line _Normal", "P1", false],
    [1, 5, "Vertical line", "垂直于工作平面的直线", "Line _Vertical", "P1", false],
    [2, 1, "Four-point line", "四点直线", "Line _FourPoint", "P2", false],
    [2, 2, "Angle bisector", "角平分线", "Line _Bisector", "P1", false],
    [2, 3, "Angled line", "角度直线", "Line _Angled", "P1", false],
    [2, 4, "Fit line through points", "通过点拟合直线", "LineThroughPt", "P1", false],
    [2, 5, "Line perpendicular to curve", "垂直于曲线的直线", "Line _Perpendicular", "P1", false],
    [3, 1, "Line perpendicular to two curves", "垂直于两条曲线", "Line _Perpendicular _2Curves", "P2", false],
    [3, 2, "Tangent and perpendicular line", "切于曲线并垂直于曲线", "Line _Tangent _Perpendicular", "P2", false],
    [3, 3, "Tangent line", "曲线的切线", "Line _Tangent", "P1", false],
    [3, 4, "Line tangent to two curves", "两条曲线公切线", "Line _Tangent _2Curves", "P2", false],
    [3, 5, "Polyline through points", "通过点建立多重直线", "CurveThroughPt (_Degree=1) / Lines", "P1", false],
    [4, 1, "Convert curve to segments", "将曲线转换为线段", "Convert (_Output=_Lines)", "P1", false],
    [4, 2, "Polyline on mesh", "网格上的多重直线", "PolylineOnMesh", "P2", false],
  ]),
  group("curves", "Curves", "自由曲线", 5, [1, 1], [
    [1, 1, "Control-point curve", "控制点曲线", "Curve", "P0", false],
    [1, 2, "Interpolate points", "内插点曲线", "InterpCrv", "P0", false],
    [1, 3, "Interpolate on surface", "曲面上的内插点曲线", "InterpcrvOnSrf", "P1", false],
    [1, 4, "Control-point curve on surface", "曲面上的控制点/自由曲线", "CurveOnSrf / InterpCrvOnSrf 变体", "P1", false],
    [1, 5, "Bézier handle curve", "控制杆曲线（贝塞尔）", "HandleCurve", "P1", false],
    [2, 1, "Curve through points", "通过点建立曲线", "CurveThroughPt", "P1", false],
    [2, 2, "Interpolate or fit on mesh", "网格上的曲线/过网格点曲线", "InterpCrvOnMesh / CurveThroughPt", "P2", false],
    [2, 3, "Freehand or convert curve", "徒手画/曲线转换", "Sketch / Convert", "P1", false],
    [2, 4, "Conic", "圆锥曲线", "Conic", "P2", false],
    [2, 5, "Tangent conic", "切线圆锥曲线", "Conic (Tangent)", "P2", false],
    [3, 1, "Parabola by vertex and end", "抛物线（顶点与端点）", "Parabola", "P2", false],
    [3, 2, "Parabola by focus and direction", "抛物线（焦点与方向）", "Parabola _Focus", "P2", false],
    [3, 3, "Hyperbola", "双曲线", "Hyperbola", "P2", false],
    [3, 4, "Catenary", "悬链线", "Catenary", "P2", false],
    [3, 5, "Helix", "螺旋线", "Helix", "P1", false],
    [4, 1, "Planar spiral", "平面涡线", "Spiral", "P1", false],
    [4, 2, "Tween curves", "过渡曲线", "TweenCurves", "P1", null],
  ]),
  group("circle", "Circle", "圆", 5, [1, 1], [
    [1, 1, "Center and radius", "中心点、半径", "Circle", "P0", false],
    [1, 2, "Diameter", "直径", "Circle _Diameter", "P0", false],
    [1, 3, "Three-point circle", "三点", "Circle _3Point", "P0", false],
    [1, 4, "Circle around a curve", "环绕曲线", "Circle _AroundCurve", "P1", false],
    [1, 5, "Tangent–tangent–radius", "切、切、半径", "Circle _Tangent", "P1", false],
    [2, 1, "Tangent to three curves", "切于三条曲线", "Circle _Tangent (3 Curves)", "P1", false],
    [2, 2, "Vertical circle by center", "垂直于工作平面：中心点", "Circle _Vertical", "P1", false],
    [2, 3, "Vertical circle by diameter", "垂直于工作平面：直径", "Circle _Vertical _Diameter", "P1", false],
    [2, 4, "Deformable circle", "可变形圆", "Circle _Deformable", "P2", false],
    [2, 5, "Fit circle through points", "通过点拟合圆", "Circle _FitPoints", "P1", false],
  ]),
  group("ellipse", "Ellipse", "椭圆", 4, [1, 1], [
    [1, 1, "Center", "中心点", "Ellipse", "P1", false],
    [1, 2, "Diameter", "直径", "Ellipse _Diameter", "P1", false],
    [1, 3, "Foci", "焦点", "Ellipse _FromFoci", "P1", false],
    [1, 4, "Ellipse around a curve", "环绕曲线", "Ellipse _AroundCurve", "P1", false],
    [2, 1, "Opposite corners", "对角点（矩形内接）", "Ellipse _Corner", "P1", false],
    [2, 2, "Deformable ellipse", "可变形椭圆", "Ellipse _Deformable", "P2", false],
    [2, 3, "Fit ellipse through points", "通过点拟合椭圆", "Ellipse _FitPoints", "P1", false],
  ]),
  group("arc", "Arc", "圆弧", 4, [1, 1], [
    [1, 1, "Center, start and angle", "中心点、起点、角度", "Arc", "P0", false],
    [1, 2, "Start, end and point on arc", "起点、终点、弧上点", "Arc _StartPoint", "P0", false],
    [1, 3, "Start, end and direction", "起点、终点、起点方向", "Arc _StartPoint (Direction)", "P1", false],
    [1, 4, "Start, end and radius", "起点、终点、半径", "Arc _StartPoint (Radius)", "P1", false],
    [2, 1, "Tangent arc", "切于曲线 / 切-切-半径", "Arc _Tangent", "P1", false],
    [2, 2, "Tangent or through-point arc series", "连续相切圆弧 / 过点圆弧序列", "Arc _Extension / CurveThroughPt", "P1", false],
    [2, 3, "Convert curve to arcs", "将曲线转换为圆弧", "Convert (_Output=_Arcs)", "P1", false],
  ]),
  group("rectangle", "Rectangle", "矩形", 3, [1, 1], [
    [1, 1, "Opposite corners", "对角点矩形", "Rectangle", "P0", false],
    [1, 2, "Center and corner", "中心点、角点", "Rectangle _Center", "P0", false],
    [1, 3, "Three-point rectangle", "三点矩形", "Rectangle _3Point", "P0", false],
    [2, 1, "Vertical rectangle", "垂直于工作平面", "Rectangle _Vertical", "P1", false],
    [2, 2, "Rounded rectangle", "圆角矩形", "Rectangle _Rounded", "P1", false],
  ]),
  group("polygon", "Polygon", "多边形", 4, [1, 1], [
    [1, 1, "Center and radius (inscribed)", "中心点、半径（内接）", "Polygon", "P0", false],
    [1, 2, "Circumscribed polygon", "外切多边形", "Polygon _Circumscribed", "P1", false],
    [1, 3, "Polygon by edge", "边长多边形", "Polygon _Edge", "P1", false],
    [1, 4, "Square by center and corner", "正方形：中心点、角点", "Polygon _NumSides=4", "P1", false],
    [2, 1, "Circumscribed square by center", "正方形：中心点、外切", "Polygon _NumSides=4 _Circumscribed", "P1", false],
    [2, 2, "Square by edge", "正方形：边", "Polygon _NumSides=4 _Edge", "P1", false],
    [2, 3, "Star polygon", "星形多边形", "Polygon _Star", "P2", false],
  ]),
];
