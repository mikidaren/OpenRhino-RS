import type { LeftToolbarItem } from "./leftToolbarCatalogTypes";
import { glyphs,type GlyphPiece,type GlyphStroke } from "./leftToolbarGlyphGeometry";

type Recipe = readonly [GlyphPiece,...GlyphPiece[]];
type GroupRecipes = readonly (readonly Recipe[])[];

/** Rows follow the reviewed palette slots exactly; no command-name fallback,
 * generated hashes or execution of option-bearing catalog macros. Significant
 * differences are shown by actual geometry: picks, guides and changed edges. */
const groups: Readonly<Record<string,GroupRecipes>> = {
  lines:[
    [["line"],["polyline"],["lineBoth"],["normalLine"],["verticalLine"]],
    [["fourPointLine"],["bisector"],["angleLine"],["fitLine"],["normalCurve"]],
    [["twoNormals"],["tangNormal"],["tangentLine"],["twoTangents"],["fitPolyline"]],
    [["segments"],["onMesh"]],
  ],
  curves:[
    [["controlCurve"],["throughCurve"],["surfaceThrough"],["surfaceControl"],["bezier"]],
    [["curveFit"],["meshThrough"],["sketch"],["conic"],["tangentConic"]],
    [["parabola"],["focusParabola"],["hyperbola"],["catenary"],["helix"]],
    [["spiral"],["tween"]],
  ],
  circle:[
    [["circleRadius"],["circleDiameter"],["circleThree"],["circleAround"],["circleTtr"]],
    [["circleTtt"],["verticalCircle"],["verticalDiameter"],["circleDeform"],["circleFit"]],
  ],
  ellipse:[
    [["ellipseCenter"],["ellipseDiameter"],["ellipseFoci"],["ellipseAround"]],
    [["ellipseCorner"],["ellipseDeform"],["ellipseFit"]],
  ],
  arc:[
    [["arcCenter"],["arcThree"],["arcDirection"],["arcRadius"]],
    [["arcTangent"],["arcSeries"],["convertArcs"]],
  ],
  rectangle:[
    [["rectCorner"],["rectCenter"],["rectThree"]],
    [["rectVertical"],["rectRound"]],
  ],
  polygon:[
    [["polyIn"],["polyOut"],["polyEdge"],["squareCenter"]],
    [["squareOut"],["squareEdge"],["star"]],
  ],
  "curve-tools":[
    [["joinedCurves","fillet"],["joinedCurves","bevel"],["curve","extend","boundary"],["joinedCurves","match"],["joinedCurves","blend"],["arcSeries","blend"],["joinedCurves","bridge"],["curve","mirror"]],
    [["control"],["curve","offset"],["surfaceThrough","normal"],["surfaceThrough","inverseTrim"],["surfaceThrough","surfaceOffset"],["curve","extendCurve"],["loop","seam"],["curve","frontTop"]],
    [["curve","parallels","normal"],["curve","section"],["curve","cage"],["control","nonUniform"],["curveFit"],["control","degree"],["curve","soft"],["loop","periodic"]],
    [["curve","simplify"],["curve","project"],["segments","convertArcs"],["interpolate","knots"],["openLoop","close"],["curve","extend"],["curve","split","remove"],["arcSeries","extendCurve"]],
    [["curve","subset"],["bend","cornersRound"],["tween"],["curve","parallels"],["loop","union"],["curve","project","pull"],["sketch","reverseNormal"],["curve","ends"]],
    [["sheet","normal","surfaceOffset"],["curve","ribbon"],["curve","knots"]],
  ],
  "points-edit":[
    [["control"],["interpolate"],["control","pointOff"],["control","insert"],["control","remove"]],
    [["curve","knots","insert"],["curve","knots","remove"],["curve","kink"],["curve","handle"],["curve","bulge"]],
    [["control","weight"],["control","soft"],["control","axes"],["control","cage"]],
  ],
  "surface-creation":[
    [["plane","corners"],["plane","loop"],["sheet","edgeOnly"],["sectionProfiles"],["sheet","dataCloud"],["gridSheet","continuity"]],
    [["plane"],["plane","threePlane"],["planeVertical"],["plane","dataCloud"],["planes","section"],["plane","image"]],
    [["profilePrism","lift"],["profilePrism","rail"],["profilePrism","taper"],["profilePrism","apex"],["curve","ribbon"],["sheet","rib","normal"]],
    [["turned"],["sweep","rail"],["sweep","twinRail"],["turned","rail"],["sheet","sag"],["gridSheet","verticals"]],
    [["plane","gridPts"],["ruled"]],
  ],
  "surface-tools":[
    [["twinSheet","fillet"],["twinSheet","bevel"],["twinSheet","fillet","taper"],["twinSheet","bevel","taper"],["twinSheet","blend"],["sheet","control"],["sheet","surfaceOffset"],["twinSheet","surfaceOffset","trim"]],
    [["sheet","extend"],["twinSheet","bridge"],["sheet","inverseTrim"],["sheet","keepTrim"],["twinSheet","match"],["twinSheet","union"],["twinSheet","tangent"],["sheet","mirror"]],
    [["twinSheet","soft"],["sheet","cage"],["sheet","uv"],["sheet","dataCloud"],["sheet","degree"],["sheet","subset","trim"],["sheet","edgeOnly"],["sheet","shrink"]],
    [["sheet","edgeOnly","shrink"],["sheet","split"],["ruled","unfold"],["sheet","periodic"],["sheet","flatten"],["gridSheet","knots"],["sheet","seam"],["plane","uv","curve"]],
    [["twinSheet","unfold"],["sheet","flatten","trim"],["sheet","flatten","shrink"],["sheet","curve","pull"],["ruled","uv","unfold"],["sheet","holes","inverseTrim"],["sheet","zebra"],["sheet","edgeOnly","comb"]],
    [["sheet","comb"],["sheet","normal"],["sheet","reverseNormal"],["twinSheet","continuity"]],
  ],
  "solid-creation":[
    [["box"],["cylinder"],["sphere"],["sphere","diameter"],["ellipsoid"]],
    [["paraboloid"],["cone"],["frustum"],["pyramid"],["cutPyramid"]],
    [["tube"],["torus"],["pipeFlat"],["pipeRound"],["profilePrism","closed"]],
    [["thinSolid"],["box","rib"]],
  ],
  "solid-tools":[
    [["solids","union"],["solids","difference"],["solids","intersection"],["solids","split"],["box","closed"],["box","shell"],["box","extract"]],
    [["box","cap"],["box","continuity"],["solids","mirror"],["box","edge","fillet"],["box","edge","blend"],["box","edge","bevel"],["box","section"]],
    [["profilePrism","face","lift"],["profilePrism","face","taper"],["box","face","lift"],["box","face","boundary"],["box","corners"],["box","edge","extend"],["box","face","split"]],
    [["box","face","rotate"],["box","face","inset"],["box","holes"],["box","pathHole"],["box","pathHole","project"],["box","pathHole","moveHole"],["box","pathHole","rotateHole"]],
    [["box","ringHoles"],["box","gridHoles"],["box","holes","trim"],["box","face","trim"],["box","face","pushPull"]],
  ],
  "subd-creation":[
    [["node"],["mesh"],["box","web"],["sphere","latitude","meridian"],["ellipsoid","latitude","meridian"],["cone","cageCone"]],
    [["frustum","cageFrustum"],["cylinder","cageCylinder"],["torus","cageTorus"],["sweep","rail","knots"],["sweep","twinRail","knots"],["turned","latitude","meridian"]],
    [["sectionProfiles","knots"],["joints","pipeRound"],["mesh","surfaceOffset"],["mesh","extract"],["mesh","mirror"],["mesh","edgeOnly"]],
    [["mesh","lift"],["mesh","project","curve"],["mesh","pull","curve"]],
  ],
};

export function leftToolbarGlyphRecipe(group:string,item:Pick<LeftToolbarItem,"row"|"col">):Recipe|undefined {
  return groups[group]?.[item.row-1]?.[item.col-1];
}

export function leftToolbarGlyphGeometry(group:string,item?:Pick<LeftToolbarItem,"row"|"col">):readonly GlyphStroke[] {
  const recipe=item&&leftToolbarGlyphRecipe(group,item);
  // Non-catalog plugins are not official Rhino positions. Use a neutral
  // sheet/outline, not an unrelated Circle.
  return (recipe??["plane"]).flatMap(piece=>glyphs[piece]);
}
