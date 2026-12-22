const names=new Set(["EdgeSrf","MergeAllCoplanarFaces","FilletCorners","CloseCrv","Divide","WireCut"]);
export function isM2EditV2(name:string,raw:string){return names.has(name)||(name==="Sphere"&&/^_?diameter$/i.test(raw.trim()));}
