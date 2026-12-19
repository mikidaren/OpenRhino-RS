import { describe, expect, it } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../../core/geometry/subd";
import { canMeasureVolume, hasClosedTriangleShell } from "../../core/meshVolumeGate";
import { computeMeshStats, extrudeCurveLocal } from "../../core/geometry/localOps";
import { extrudeCurveMesh } from "../../core/geometry/meshBuilders";
import { crossPt, dotPt, subPt, toVec3, type Pt } from "../../core/geometry/math";
import { projectPlanarRing, simple } from "../../core/geometry/planarRing";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import { applyInteractivePoint, startInteractiveSession } from "../../rhino/interactive";
import { cplaneFromPoints, cplanePointToWorld, cplaneZAxis, WORLD_FRONT_CPLANE } from "../../viewport/cplane";
import type { TriMeshData } from "../../types/blueprint";
import { capAxis, stageAxisCap, stageCapWithTranslatedFallback } from "./capAxis";
import { stageTranslatedCap } from "./capAxis";
import { splitPatch, splitPlane, trimMesh, trimPlane } from "./splitMesh";

// Split, Trim and Cap deliberately start from the same authored 2 m
// control box. Separate calls give each owner its own buffers and layers.
function authoredCutBox(id:string,attrs:Pick<TriMeshData,"layer"|"opacity">){
  return {...subdCageToMesh({...createSubDBoxCage(2,2,2),smooth:false},id),...attrs};
}

function expectRetainedSideGeometry(out:TriMeshData, source:TriMeshData){
  expect(out.positions.slice(0,source.positions.length)).toEqual(source.positions);
  expect(out.indices.slice(0,source.indices.length)).toEqual(source.indices);
  expect(out.normals.slice(0,source.normals.length)).toEqual(source.normals);
  expect(out.edges).toEqual(source.edges);
}
function expectRefusedUnchanged(mesh:TriMeshData, evaluate:()=>unknown, reason?:RegExp){
  const before=structuredClone(mesh);
  if(reason)expect(evaluate).toThrow(reason);
  else expect(evaluate).toThrow();
  expect(mesh).toEqual(before);
}

const source=authoredCutBox("source",{layer:"壳",opacity:.6});
const z=(value:number)=>({axis:2,value});
const apply=(mesh:TriMeshData,value:number)=>splitPatch(mesh,z(value),[mesh],{},["a","b"]);
function area(mesh:TriMeshData) {
  let sum=0;
  for(let i=0;i<mesh.indices.length;i+=3){
    const [a,b,c]=mesh.indices.slice(i,i+3).map(j=>mesh.positions[j]);
    const n=crossPt(subPt(b,a),subPt(c,a));
    expect(dotPt(n,mesh.normals[mesh.indices[i]])).toBeGreaterThan(0);
    sum+=Math.hypot(...n)/2;
  }
  return sum;
}
describe("ordinary mesh Split",()=>{
  it("clips the surfaces and display edges, not centroids; no cap or volume",()=>{
    const before=structuredClone(source);
    const patch=apply(source,0);
    expect(patch.selectedMeshIds).toEqual(["a","b"]);
    const cuts=patch.sceneMeshes.map((mesh,i)=>{
      expect(mesh.opacity).toBe(.6);
      expect(mesh.layer).toBe("壳");
      expect(mesh.positions.every(p=>i?p[2]<=0:p[2]>=0)).toBe(true);
      expect(mesh.edges.every(p=>i?p[2]<=0:p[2]>=0)).toBe(true);
      expect(mesh.edges.length).toBe(32); // 4 rim, 4 clipped vertical, 8 section segments
      expect(area(mesh)).toBeCloseTo(12,10);
      expect(canMeasureVolume(mesh,4)).toBe(false);
      return [...new Set(mesh.positions.filter(p=>p[2]===0).map(p=>p.join(",")))].sort();
    });
    expect(cuts[0]).toHaveLength(8);
    expect(cuts[0]).toEqual(cuts[1]);
    expect(source).toEqual(before);
  });
  it("requires explicit plane, supports document units, preserves total area off center",()=>{
    const plane=splitPlane("Point=450, 0, 0 Axis=X","mm");
    expect(plane).toEqual({axis:0,value:0.45});
    const parts=splitPatch(source,plane,[source],{},["a","b"]).sceneMeshes;
    expect(area(parts[0])+area(parts[1])).toBeCloseTo(area(source),10);
    for(const raw of ["","Axis=X","Axis=ZZ Point=0,0,0","Axis=X Point=1ft,0,0 Foo=Yes","Axis=Y Point=0,NaN,0"])
      expect(()=>splitPlane(raw,"m")).toThrow();
  });
  it("rejects misses, vertex hits, slivers, invalid data and ID collisions",()=>{
    for(const v of [2,1,1-1e-10,NaN]) expect(()=>apply(source,v)).toThrow();
    expect(()=>apply({...source,indices:[1,1,2]},0)).toThrow();
    expect(()=>apply({...source,indices:[0,1,999]},0)).toThrow();
    expect(()=>apply({...source,vertexColors:[]},0)).toThrow();
    expect(()=>splitPatch(source,z(0),[source],{},["source","b"])).toThrow();
  });
});

describe("ordinary mesh Trim",()=>{
  const box=authoredCutBox("source",{layer:"Envelope"});
  it("requires explicit axis, point and kept side",()=>{
    for(const args of ["","Axis=X","Axis=X Point=0,0,0","Axis=X Point=0,0,0 Keep=bad","Axis=W Point=0,0,0 Keep=Positive"])
      expect(()=>trimPlane(args,"m")).toThrow();
    expect(trimPlane("Keep = Negative Point=250, 0, 0 Axis=X","mm")).toEqual({plane:{axis:0,value:.25},side:1});
  });
  it("changes only the intended side and preserves its identity without closing the shell",()=>{
    for(const [direction,positive] of [["Positive",true],["Negative",false]] as const){
      const clipped=trimMesh(box,trimPlane("Axis=X Point=0.25,0,0 Keep="+direction,"m"));
      expect(clipped).toMatchObject({id:box.id,name:box.name,layer:"Envelope"});
      const xs=clipped.positions.map(p=>p[0]);
      expect(positive ? Math.min(...xs) : Math.max(...xs)).toBe(.25);
      expect(canMeasureVolume(clipped,4)).toBe(false);
    }
    expect(()=>trimMesh(box,trimPlane("Axis=X Point=50,0,0 Keep=Positive","m"))).toThrow();
  });

  it("uses the identical clipped buffers as Split for the retained side",()=>{
    const raw="Axis=X Point=0.25,0,0";
    const pair=splitPatch(box,splitPlane(raw,"m"),[box],{},["a","b"]).sceneMeshes;
    for(const [i,keep] of ["Positive","Negative"].entries()){
      const clipped=trimMesh(box,trimPlane(raw+" Keep="+keep,"m"));
      expect(clipped).toEqual({...pair[i],id:box.id,name:box.name});
    }
  });
});

describe('axis caps and authored ring geometry',()=>{
  const box=authoredCutBox("shell",{layer:"壳",opacity:.6});
  function halves(axis:number){
    return splitPatch(box,{axis,value:0},[box],{},["a","b"]).sceneMeshes;
  }
  it("caps both sides of each axial split, keeping authored side geometry and attributes",()=>{
    for(const axis of [0,1,2]) for(const mesh of halves(axis)){
      const original=structuredClone(mesh);
      const out=capAxis(mesh);
      expect(mesh).toEqual(original);
      expectRetainedSideGeometry(out,mesh);
      expect(out).toMatchObject({id:mesh.id,name:mesh.name,layer:"壳",opacity:.6});
      const stats=computeMeshStats(out);
      expect(stats.triangles).toBe(22);
      expect(stats.area).toBe(16);
      expect(stats.volume).toBe(4);
      expect(canMeasureVolume(out,stats.volume)).toBe(true);
    }
  });
  it("leaves closed, double, warped, nonorthogonal concave and ambiguous boundaries untouched",()=>{
    const [m]=halves(2);
    const double={...m,indices:[] as number[]};
    for(let k=0;k<m.indices.length;k+=3){
      const tri=m.indices.slice(k,k+3);
      if(!tri.every(i=>m.positions[i][2]===1)) double.indices.push(...tri);
    }
    const concave=structuredClone(m), warped=structuredClone(m);
    for(const [target,axis] of [[concave,1],[warped,2]] as const) {
      for(const p of target.positions) if(p[0]===0 && p[1]===-1 && p[2]===0) p[axis]=.25;
    }
    const reversed=structuredClone(m);
    [reversed.indices[0],reversed.indices[1]]=[reversed.indices[1],reversed.indices[0]];
    for(const bad of [box,double,concave,warped,reversed]){
      expectRefusedUnchanged(bad,()=>capAxis(bad));
    }
  });

  function lPrism(axis:number) {
    const positions=([-1,1].flatMap(h=>[[0,0],[6,0],[6,1],[1,1],[1,4],[0,4]].map(([x,y])=>{
      const p:[number,number,number]=[0,0,0];
      p[axis]=h; p[(axis+1)%3]=x; p[(axis+2)%3]=y;
      return p;
    })));
    const indices:number[]=[];
    for(let i=0;i<6;i++){
      const j=(i+1)%6;
      indices.push(i,j,j+6,i,j+6,i+6);
    }
    for(const [a,b,c] of [[0,1,2],[0,2,3],[0,3,4],[0,4,5]])
      indices.push(c,b,a,a+6,b+6,c+6);
    return {...box,positions,indices,edges:[],normals:positions.map(():[number,number,number]=>[0,0,1])};
  }
  it("caps both L-prism halves without bridging the notch or dropping split vertices",()=>{
    for(const axis of [0,1,2]){
      const prism=lPrism(axis);
      for(const m of splitPatch(prism,{axis,value:0},[prism],{},["a","b"]).sceneMeshes){
        const before=structuredClone(m);
        const out=capAxis(m);
        expect(m).toEqual(before);
        expect(out).toMatchObject({id:m.id,layer:"壳",opacity:.6,edges:m.edges});
        expect(out.indices.slice(0,m.indices.length)).toEqual(m.indices);
        expect(out.positions.slice(0,m.positions.length)).toEqual(m.positions);
        expect(out.indices.length-m.indices.length).toBe(12*3);
        const stats=computeMeshStats(out);
        expect(stats.area).toBeCloseTo(38);
        expect(stats.volume).toBeCloseTo(9);
        expect(canMeasureVolume(out,stats.volume)).toBe(true);
      }
    }
  });
  it("rejects an inward L shell and a pinched elbow",()=>{
    const prism=lPrism(2);
    const [m]=splitPatch(prism,{axis:2,value:0},[prism],{},["a","b"]).sceneMeshes;
    expect(()=>capAxis({...m,indices:m.indices.slice().reverse()})).toThrow(/outward/);
    const pinched=structuredClone(m);
    for(const p of pinched.positions) p[0]*=1e-10;
    expect(()=>capAxis(pinched)).toThrow();
  });

  function straightTube(axis: number, signedHeight: number) {
    const points=[[0,0],[2,0],[2,3],[0,3]].map(([x,y])=>{
      const p:Pt=[0,0,0];
      p[(axis+1)%3]=x;
      p[(axis+2)%3]=y;
      return toVec3(p);
    });
    const direction:Pt=[0,0,0]; direction[axis]=signedHeight;
    const mesh=extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3(direction),false);
    return {...mesh,id:"tube",name:"Original tube",layer:"shell",opacity:.6};
  }

  it("caps both opposite ends of a straight rectangular tube along every world axis and height sign",()=>{
    for(const axis of [0,1,2]) for(const height of [4,-4]){
      const shell=straightTube(axis,height), original=structuredClone(shell);
      const open=computeMeshStats(shell);
      expect(open.area).toBeCloseTo(40,10);
      expect(canMeasureVolume(shell,open.volume)).toBe(false);
      const solid=capAxis(shell), stats=computeMeshStats(solid);
      expect(shell).toEqual(original);
      expect(solid).toMatchObject({id:shell.id,name:shell.name,layer:shell.layer,opacity:.6,edges:shell.edges});
      expectRetainedSideGeometry(solid,shell);
      expect(stats.triangles).toBe(12);
      expect(stats.area).toBeCloseTo(52,10);
      expect(stats.volume).toBeCloseTo(24,10);
      expect(canMeasureVolume(solid,stats.volume)).toBe(true);
    }
  });

  it("does not partially cap an offset, tapered, holed, inverted or multi-opening non-prism shell",()=>{
    const shell=straightTube(2,4);
    const movedEnd={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x+(z===4?.25:0),y,z])};
    const taperedEnd={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x===2&&z===4?1.7:x,y,z])};
    const warpedEnd={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x,y,x===2&&y===3&&z===4?4.125:z])};
    const holed={...shell,indices:shell.indices.slice(3)};
    const reversed={...shell,indices:shell.indices.map((v,i,a)=>i%3===1?a[i+1]:i%3===2?a[i-1]:v)};
    const [half]=halves(2);
    const disjoint={...half,positions:[...half.positions,...half.positions.map(([x,y,z]):Pt=>[x+10,y,z])],
      normals:[...half.normals,...half.normals],indices:[...half.indices,...half.indices.map(i=>i+half.positions.length)]};
    for(const input of [movedEnd,taperedEnd,warpedEnd,holed,reversed,disjoint]){
      expectRefusedUnchanged(input,()=>capAxis(input));
    }
  });

  it.each([["circle", Array.from({length:64}, (_,i)=>[3*Math.cos(i*Math.PI/32),3*Math.sin(i*Math.PI/32)])],
    ["rotated rectangle", [[0,0],[2,1],[.5,4],[-1.5,3]]],
    ["concave with a collinear knot", [[0,0],[3,0],[6,0],[6,1],[1,1],[1,4],[0,4]]]
  ] as const)("caps a certified %s without moving or welding walls",(_name, xy)=>{
    const points = xy.map(([x,y])=>toVec3([x,y,0]));
    const shell = {...straightTube(2,4), ...extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3([0,0,4]),false)};
    const original = structuredClone(shell);
    const result = capAxis(shell);
    expect(shell).toEqual(original);
    expect(result.positions.slice(0,shell.positions.length)).toEqual(shell.positions);
    expect(result.indices.slice(0,shell.indices.length)).toEqual(shell.indices);
    expect(result.positions.length-shell.positions.length).toBe(2*xy.length);
    expect(result.indices.length-shell.indices.length).toBe(6*(xy.length-2));
    const twiceArea=xy.reduce((s,[x,y],i)=>s+x*xy[(i+1)%xy.length][1]-y*xy[(i+1)%xy.length][0],0);
    const stats=computeMeshStats(result);
    expect(stats.volume).toBeCloseTo(twiceArea*2,9);
    expect(canMeasureVolume(result,stats.volume)).toBe(true);
  });

  it("preserves exact coincident render tuple splits, and distinctly refuses oblique planes",()=>{
    const points=([[0,0,0],[2,1,0],[.5,4,0],[-1.5,3,0]] as Pt[]).map(toVec3);
    const shell=extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3([0,0,4]),false);
    const split={...shell,positions:shell.indices.map(i=>shell.positions[i]),normals:shell.indices.map(i=>shell.normals[i]),
      indices:shell.indices.map((_,i)=>i)};
    const out=capAxis(split);
    expect(out.positions.slice(0,24)).toEqual(split.positions);
    expect(computeMeshStats(out).volume).toBeCloseTo(30,9);
    const obliquePoints=([[0,0,0],[2,0,0],[2,2.4,1.8],[0,2.4,1.8]] as Pt[]).map(toVec3);
    const oblique=extrudeCurveMesh({kind:"Polyline",closed:true,points:obliquePoints},toVec3([0,-2.4,3.2]),false);
    expect(()=>capAxis(oblique)).toThrow(/axis-plane/);
  });

  it("refuses crossed planar profiles and four openings from nested straight shells",()=>{
    const make=(xy:Pt[])=>extrudeCurveMesh({kind:"Polyline",closed:true,points:xy.map(toVec3)},toVec3([0,0,4]),false);
    const cross=make([[0,0,0],[4,4,0],[0,4,0],[3,0,0]]);
    expect(()=>capAxis(cross)).toThrow();
    const outer=straightTube(2,4), inner=make([[.5,.5,0],[1.5,.5,0],[1.5,2.5,0],[.5,2.5,0]]);
    const nested={...outer,positions:[...outer.positions,...inner.positions],normals:[...outer.normals,...inner.normals],
      indices:[...outer.indices,...inner.indices.map(i=>i+outer.positions.length)]};
    expect(()=>capAxis(nested)).toThrow();
  });

  it("does not certify almost-matching rims by geometric tolerance",()=>{
    const points=([[0,0,0],[2,1,0],[.5,4,0],[-1.5,3,0]] as Pt[]).map(toVec3);
    const shell=extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3([0,0,4]),false);
    const almost={...shell,positions:shell.positions.map(([x,y,z]):Pt=>[x===0&&y===0&&z===4?1e-10:x,y,z])};
    expect(()=>capAxis(almost)).toThrow();
  });
});

describe('translated caps and tilted interactive CPlane shells',()=>{
  const tilt=cplaneFromPoints([1,2,4],[2,2,4],[1,3,5])!;
  function liveRectangle(frame=tilt,width=4,depth=3) {
    const start=startInteractiveSession("Rectangle",{},[],null,undefined,frame);
    const first=applyInteractivePoint(start,cplanePointToWorld(frame,0,0),"Default",[]);
    const finished=applyInteractivePoint(first.session!,cplanePointToWorld(frame,width,depth),"Default",[]);
    expect(finished.status).toBe("commit");
    return finished.newCurves![0]!;
  }
  function authoredOpenShell(height=2){return extrudeCurveLocal(liveRectangle(),height,false);}
  function assertClosed(mesh:TriMeshData, original:TriMeshData, expected:number) {
    expectRetainedSideGeometry(mesh,original);
    expect(hasClosedTriangleShell(mesh)).toBe(true);
    expect(triangleMetrics(mesh.positions,mesh.indices).signedVolume).toBeCloseTo(expected,9);
  }
  function expectUnchangedRefusal(mesh:TriMeshData) {
    expectRefusedUnchanged(mesh,()=>stageTranslatedCap(mesh),/translated planar ends|closed solid/);
  }

  it("caps a true interactive tilted CPlane rectangle after the real typed open world-Z extrusion",()=>{
    const source=authoredOpenShell(),before=structuredClone(source);
    expect(source.indices).toHaveLength(24);
    expect(hasClosedTriangleShell(source)).toBe(false);
    expect(()=>stageAxisCap(source)).toThrow(/axis-plane/); // unchanged production red
    const output=stageTranslatedCap(source);
    expect(output.openings).toBe(2);
    expect(Math.abs(output.translation[2])).toBe(2);
    expect(output.translation.slice(0,2)).toEqual([0,0]);
    expect(output.mesh.indices).toHaveLength(36);
    assertClosed(output.mesh,source,4*3*2*Math.SQRT1_2);
    expect(source).toEqual(before);
  });

  it("accepts negative and oblique exact travel independent of triangle stream start",()=>{
    const source=authoredOpenShell(-2);
    source.indices=[...source.indices.slice(15),...source.indices.slice(0,15)];
    assertClosed(stageTranslatedCap(source).mesh,source,4*3*2*Math.SQRT1_2);
    const direction:Pt=[1,-2,3];
    const oblique=extrudeCurveMesh(liveRectangle(),{x:1,y:-2,z:3},false);
    assertClosed(stageTranslatedCap(oblique).mesh,oblique,4*3*Math.abs(dotPt(cplaneZAxis(tilt),direction)));
  });

  it("rejects an almost identical single drifted upper corner without changing the source",()=>{
    const mesh=authoredOpenShell();
    const [topCorner]=mesh.positions.filter(p=>p[2]===Math.max(...mesh.positions.map(q=>q[2])));
    // All render duplicates of that ONE geometric corner move together.
    // Rings remain connected, and 1e-10 is well below the plane check scale.
    mesh.positions=mesh.positions.map(p=>p.every((n,i)=>n===topCorner![i])?[p[0],p[1],p[2]+1e-10]:p);
    expectUnchangedRefusal(mesh);
  });

  it("rejects matching translated ends when both are genuinely warped",()=>{
    const profile=liveRectangle();
    profile.points[2]!.z+=1e-10;
    // This builder still makes one connected strip with exactly replayable
    // travel; congruent ends are not enough to permit a non-planar cap.
    expectUnchangedRefusal(extrudeCurveLocal(profile,2,false));
  });

  it("rejects disconnected walls, reversed shell, missing triangles and tangent travel",()=>{
    const open=authoredOpenShell();
    const backwards=structuredClone(open);
    for(let i=0;i<backwards.indices.length;i+=3)
      [backwards.indices[i+1],backwards.indices[i+2]]=[backwards.indices[i+2]!,backwards.indices[i+1]!];
    expectUnchangedRefusal(backwards);
    expectUnchangedRefusal({...open,indices:open.indices.slice(3)});
    const moved=structuredClone(open);
    // Keep a well-formed second open shell, but offset it; never synthesize four
    // caps across unrelated objects or take the two largest rings.
    const otherPositions=moved.positions.map(p=>[p[0]+100,p[1],p[2]] as Pt);
    expectUnchangedRefusal({...open,positions:[...open.positions,...otherPositions],normals:[...open.normals,...open.normals],
      indices:[...open.indices,...open.indices.map(i=>i+open.positions.length)]});
    expectUnchangedRefusal(extrudeCurveLocal(liveRectangle(WORLD_FRONT_CPLANE),2,false));
  });


  it("preserves the original stage for valid axis caps and only falls back on the tilted case",()=>{
    const flat=liveRectangle({...tilt,name:"World Top",xAxis:[1,0,0],yAxis:[0,1,0]});
    const rectangular=extrudeCurveLocal(flat,2,false);
    const original=stageAxisCap(rectangular);
    const proposed=stageCapWithTranslatedFallback(rectangular);
    expect(proposed).toEqual({...original,family:"axis"});
    expect(stageCapWithTranslatedFallback(authoredOpenShell()).family).toBe("translated");
    const invalid=authoredOpenShell();
    invalid.indices.pop();
    const err=(f:()=>unknown)=>{try{f();}catch(error){return (error as Error).message;}};
    expect(err(()=>stageCapWithTranslatedFallback(invalid))).toBe(err(()=>stageAxisCap(invalid)));
    const previouslyUnsupported=extrudeCurveMesh(flat,{x:1,y:0,z:2},false);
    expect(stageTranslatedCap(previouslyUnsupported).tiltedEnds).toBe(false);
    expect(err(()=>stageCapWithTranslatedFallback(previouslyUnsupported))).toBe(err(()=>stageAxisCap(previouslyUnsupported)));
    expect(()=>stageCapWithTranslatedFallback(previouslyUnsupported)).toThrow();
  });

  it("closes a concave tilted profile without filling its missing corner or changing its material",()=>{
    const profile=liveRectangle();
    profile.points=[[0,0],[4,0],[4,1],[1,1],[1,4],[0,4]].map(([x,y])=>({x:x!,y:y!,z:y!+4}));
    const source=extrudeCurveLocal(profile,2,false);
    source.color=[12,81,233];
    source.opacity=.63;
    source.roughness=.27;
    source.metalness=.41;
    const result=stageCapWithTranslatedFallback(source);
    expect(result.family).toBe("translated");
    assertClosed(result.mesh,source,14); // footprint 7 × world-Z travel 2
    expect([result.mesh.color,result.mesh.opacity,result.mesh.roughness,result.mesh.metalness])
      .toEqual([[12,81,233],.63,.27,.41]);
  });

  it("does not cap a self-crossing tilted end or synthesize per-vertex paint",()=>{
    const shape=liveRectangle();
    shape.points=[[0,0],[4,4],[0,4],[3,0]].map(([x,y])=>({x:x!,y:y!,z:y!+4}));
    expectUnchangedRefusal(extrudeCurveLocal(shape,2,false));
    const decorated=authoredOpenShell();
    decorated.vertexColors=decorated.positions.map(()=>[200,50,20]);
    expectUnchangedRefusal(decorated);
  });
});

describe('crossed side rails and remote origins',()=>{
  function shell(swap:boolean):TriMeshData {
    const e=5e-10;
    const lower:Pt[]=[[-1,0,0],[0,-e,0],[0,e,0],[1,0,0],[1,2,0],[-1,2,0]];
    const upper:Pt[]=lower.map(([x,y])=>[x,y,4]);
    if(swap) [upper[1],upper[2]]=[upper[2],upper[1]];
    const positions=[...lower,...upper];
    const indices:number[]=[];
    for(const i of [4,5,0,1,2,3]){const j=(i+1)%6;indices.push(i,j,j+6,i,j+6,i+6);}
    return {id:"twist",name:"twist",layer:"Default",color:[.53,.6,.67],positions,indices,normals:positions.map(()=>[0,0,1]),edges:[]};
  }
  it("rejects a side whose rising edges meet in the interior even when both end rings remain simple",()=>{
    const input=shell(true);
    for(const ring of [[0,1,2,3,4,5],[6,7,8,9,10,11]]){
      const projected=projectPlanarRing(input.positions,ring);
      expect(projected.ok&&simple(projected.points)).toBe(true);
    }
    const midpoint=(a:number,b:number)=>input.positions[a].map((x,i)=>(x+input.positions[b][i])/2);
    expect(midpoint(1,7)).toEqual(midpoint(2,8));
    expectRefusedUnchanged(input,()=>stageAxisCap(input),/matching axis-plane/);
  });
  it("does not drift identically spelled straight authored vertices at remote origin",()=>{
    const positions:Pt[]=[[0,0,0],[2,1,0],[1.5,4,0],[-.5,3,0],[0,0,4],[2,1,4],[1.5,4,4],[-.5,3,4]]
      .map(p=>p.map((x,i)=>x+[40_000_000,50_000_000,30_000_000][i]) as Pt);
    const indices:number[]=[];
    for(let i=0;i<4;i++){const j=(i+1)%4;indices.push(i,j,j+4,i,j+4,i+4);}
    const input={...shell(false),positions,indices,normals:positions.map(():Pt=>[0,0,1])};
    const out=stageAxisCap(input);
    expect(out.mesh.positions.slice(0,8)).toEqual(positions);
    expect(computeMeshStats(out.mesh).volume).toBeCloseTo(26,8);
  });
});
