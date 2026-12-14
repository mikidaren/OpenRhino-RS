import type { Pt as P } from "./math";

// Two opposite edges of a horizontal panel may cross even when its
// signed area is non-zero. Only reject strict intersections; a crossing
// in projection alone says nothing about skew 3D edges.
function crossesInPlan(a:P,b:P,c:P,d:P) {
  const opposite=(p:P,q:P,r:P,s:P)=>{
    const x=q[0]-p[0], y=q[1]-p[1];
    const tol=1e-9*Math.hypot(x,y);
    const u=x*(r[1]-p[1])-y*(r[0]-p[0]), v=x*(s[1]-p[1])-y*(s[0]-p[0]);
    return (u>tol && v< -tol) || (v>tol && u< -tol);
  };
  return opposite(a,b,c,d) && opposite(c,d,a,b);
}

export function loftPlanCrossing(a:P,b:P,c:P,d:P) {
  return a[2]===b[2] && a[2]===c[2] && a[2]===d[2] &&
    (crossesInPlan(a,b,c,d) || crossesInPlan(a,d,b,c));
}
