const names=new Set(["EdgeSrf","MergeAllCoplanarFaces","FilletCorners","CloseCrv","Rebuild","Divide","WireCut"]);
const booleanNames=new Set(["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"]);
export function isM2EditV2(name:string,raw:string){
  return names.has(name)||(booleanNames.has(name)&&!raw.trim())||(name==="Sphere"&&/^_?diameter$/i.test(raw.trim()));
}
