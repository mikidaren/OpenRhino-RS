import { subdivisionEdgeKey as key, type SubDCage } from "./subdKey";

type Edge=[number,number];

/** Order already validated naked half-edges by face winding, not click order.
 * Never merge an extra closing chord, a partially picked loop or a branch. */
export function openStitchPath(cage:SubDCage, oriented:readonly Edge[]):number[] {
  const next=new Map(oriented);
  const ends=new Set(oriented.map(e=>e[1]));
  const starts=oriented.filter(([a])=>!ends.has(a));
  if (starts.length!==1 || next.size!==oriented.length || ends.size!==oriented.length)
    throw Error("Stitch requires a simple open chain, not a loop, branch or duplicate.");
  const path=[starts[0]![0]];
  while (next.has(path[path.length-1]!)) {
    const v=path[path.length-1]!;
    path.push(next.get(v)!);
    next.delete(v);
  }
  if (next.size) throw Error("Disconnected Stitch chain.");
  const pathVertices=new Set(path);
  const chosen=new Set(oriented.map(e=>key(...e)));
  for (const face of cage.faces) face.forEach((a,i)=>{
    const b=face[(i+1)%face.length]!;
    if (pathVertices.has(a) && pathVertices.has(b) && !chosen.has(key(a,b)))
      throw Error("Unselected chord between Stitch vertices.");
  });
  return path;
}
