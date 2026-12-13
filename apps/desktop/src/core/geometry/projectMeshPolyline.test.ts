import {Ray,Vector3} from 'three';
import {describe,expect,it} from 'vitest';
import {subdCageToMesh,type SubDCage} from './subd';
import {projectMeshPolyline as project} from './projectMeshPolyline';

const cage:SubDCage={name:'V',layer:'0',color:[1,2,3],smooth:false,level:2,
  vertices:[[-2,-2,4],[0,-2,2],[2,-2,4],[-2,2,4],[0,2,2],[2,2,4]],faces:[[0,1,4,3],[1,2,5,4]]};
type P=[number,number,number];
const line:P[]=[[-1,0,10],[1,0,10]];
const mesh=subdCageToMesh(cage,'m');

describe('Single visible target, orthographic polyline',()=>{
  for(const smooth of [false,true]){
    it('splits the valley instead of bridging, smooth='+smooth,()=>{
      const target=subdCageToMesh({...cage,smooth},'m');
      const hits=project(line,target,'Top');
      expect(hits[0]![0]).toBe(-1);
      expect(hits[hits.length - 1]![0]).toBe(1);
      const vertices=target.positions.map(p=>new Vector3(...p));
      const midpoints=hits.slice(1).map((p,i)=>new Vector3(...p).lerp(new Vector3(...hits[i]!),.5));
      for(const point of [...hits.map(p=>new Vector3(...p)),...midpoints]){
        const ray=new Ray(new Vector3(point.x,point.y,10),new Vector3(0,0,-1));
        const vertex=(i:number)=>vertices[target.indices[i]!]!;
        let best=Infinity;
        for(let j=0;j<target.indices.length;j+=3){
          const hit=ray.intersectTriangle(vertex(j),vertex(j+1),vertex(j+2),false,new Vector3());
          if(hit) best=Math.min(best,hit.distanceTo(point));
        }
        expect(best).toBeLessThan(1e-10);
      }
      expect(hits).toContainEqual([0,0,smooth?2.625:2]);
      const reversed=project([...line].reverse(),target,'Top');
      expect(reversed).toHaveLength(hits.length);
      reversed.reverse().forEach((p,i)=>expect(new Vector3(...p).distanceTo(new Vector3(...hits[i]!))).toBeLessThan(1e-10));
    });
  }
  for(const view of ['Front','Right'] as const){
    it('uses correct depth for '+view,()=>{
      const swap=([x,y,z]:P):P=>view==='Front'?[x,z,y]:[z,y,x];
      const hits=project(line.map(swap),{...mesh,positions:mesh.positions.map(swap)},view);
      expect(hits).toContainEqual(swap([0,0,2]));
    });
  }
  it('rejects an interior second sheet even when both endpoints have a single hit',()=>{
    const positions:P[]=[...mesh.positions,[-.25,-1,5],[.25,-1,5],[0,1,5]];
    const n=mesh.positions.length;
    expect(()=>project(line,{positions,indices:[...mesh.indices,n,n+1,n+2]},'Top')).toThrow(/Multiple/);
  });
  it('rejects an interior gap, off-target endpoints, collapsed segment and edge-on view',()=>{
    const positions:P[]=mesh.positions.map(([x,y,z],i)=>[x+(i<6?-.25:.25),y,z]);
    expect(()=>project(line,{...mesh,positions},'Top')).toThrow(/misses/);
    expect(()=>project([[0,0,1],[5,0,1]],mesh,'Top')).toThrow(/misses/);
    expect(()=>project([[0,0,1],[0,0,2]],mesh,'Top')).toThrow(/Collapsed/);
    expect(()=>project([[-1,0,2],[1,0,3]],mesh,'Front')).toThrow(/edge-on/);
  });
});
