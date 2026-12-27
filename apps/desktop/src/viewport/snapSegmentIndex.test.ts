import { Ray,Vector3 } from "three";
import { it,expect } from "vitest";
import type { SnapSegment } from "./osnap";
import {visitSegmentAperture,hasSnapSegments,closedSegments,prepareSegmentIndex,segmentAperture,shareSegmentRun} from "./snapSegmentIndex";

it("retains every narrow-phase hit in source order across perspective and parallel views",()=>{
  const segments:SnapSegment[]=Array.from({length:10000},(_,i)=>{
    const x=i%100-50,y=Math.floor(i/100)-50;
    return {a:[x,y,Math.sin(i)*5],b:[x+1,y,Math.cos(i)*4],closedCurve:i%31===0};
  });
  prepareSegmentIndex(segments);
  expect(closedSegments(segments)).toEqual(segments.filter(s=>s.closedCurve));
  for(const slope of [0,.001]){
    const ortho=slope?0:.015;
    for(const x of [-42,0,16]){
      const ray=new Ray(new Vector3(x,-3,24),new Vector3(.14,.18,-1).normalize());
      function hit(s:SnapSegment){
        const p=new Vector3();
        const d=ray.distanceSqToSegment(new Vector3(...s.a),new Vector3(...s.b),p);
        const depth=p.sub(ray.origin).dot(ray.direction);
        return d<=Math.pow(32*Math.max(1e-6,slope*depth,ortho),2);
      }
      const subset=segmentAperture(segments,ray,32,slope,ortho);
      expect(subset.length).toBeLessThan(segments.length);
      expect(subset.filter(hit)).toEqual(segments.filter(hit));
    }
  }
});

it("keeps the prefix and suffix around a reused immutable run",()=>{
  const make=(x:number):SnapSegment=>({a:[x,0,0],b:[x,1,0],closedCurve:true});
  const run=Array.from({length:500},(_,i)=>make(i-250));
  const prefix=make(.01),suffix=make(-.01);
  const all=[prefix];
  shareSegmentRun(all,run);
  all.push(suffix);
  prepareSegmentIndex(all);
  const ray=new Ray(new Vector3(0,0,10),new Vector3(0,0,-1));
  const hits=segmentAperture(all,ray,1,0,.05);
  expect(hits.filter(s=>Math.abs(s.a[0])<.05)).toEqual([prefix,run[250],suffix]);
  expect(closedSegments(all)).toEqual([prefix,...run,suffix]);
  expect(all).toEqual([prefix,suffix]);
  const only:SnapSegment[]=[];
  shareSegmentRun(only,run);
  prepareSegmentIndex(only);
  expect(only).toHaveLength(0);
  expect(hasSnapSegments(only)).toBe(true);
  expect(segmentAperture(only,ray,1,0,.05)).toContain(run[250]);
});

it("matches a stable full scan when the 64th distance tightens, including ties",()=>{
  const segments:SnapSegment[]=Array.from({length:12000},(_,i)=>{
    const x=(i%200-100)*.01,y=Math.floor(i/200)*.01;
    return {a:[x,y,0],b:[x+.01,y,0],closedCurve:false};
  });
  prepareSegmentIndex(segments);
  for(const slope of [0,.001]){
    const ray=new Ray(new Vector3(0,.3,10),new Vector3(0,0,-1));
    const distance=(seg:SnapSegment)=>Math.sqrt(ray.distanceSqToSegment(
      new Vector3(...seg.a),new Vector3(...seg.b)))/.01;
    const rank=(a:SnapSegment,b:SnapSegment)=>distance(a)-distance(b);
    const best:SnapSegment[]=[];
    let count=0;
    visitSegmentAperture(segments,ray,()=>best.length===64?distance(best[63]):40,slope,slope?0:.01,seg=>{
      count++;
      if(distance(seg)<=40){
        best.push(seg);
        best.sort(rank);
        if(best.length>64)best.pop();
      }
    });
    expect(count).toBeLessThan(segments.length);
    expect(best).toEqual(segments.filter(s=>distance(s)<=40).sort(rank).slice(0,64));
  }
});
