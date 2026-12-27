// Independent OpenSKP JavaScript parser, not the Rust writer/importer or a
// mesh scene. Generate input using TOMO_B3_SKP_FIXTURE=/path/fixture.skp
// cargo test -p tomo-skp --test pack_b3_workbench_skp, then run this file.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {parseSkp,checkIntegrity} from '../../../apps/desktop/node_modules/openskp/dist/index.mjs';
const path=process.argv[2]??process.env.TOMO_B3_SKP_FIXTURE;
assert(path,'Pass the native test .skp file');
const input=fs.readFileSync(path);
assert(checkIntegrity(input));
const model=parseSkp(input);
assert.equal(model.units,'Inches'); // native VFF writer's current display unit
assert(model.layers.some(l=>l.name==='结构, A'));
assert(model.layers.some(l=>l.name==='References'));
assert(model.materials.some(m=>m.name==='Brick, A'));
assert(model.materials.some(m=>m.name==='Paint face'));
const near=(a,b)=>assert(Math.abs(a-b)<1e-8,`${a} != ${b}`);
const vec=(v)=>[v.x,v.y,v.z];
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const dot=(a,b)=>a.reduce((n,v,j)=>n+v*b[j],0);
const sub=(a,b)=>a.map((v,i)=>v-b[i]);
function apply(m,p) {
  if(!m.length)return p;
  return [0,1,2].map(i=>(m[i*3]*p[0]+m[i*3+1]*p[1]+m[i*3+2]*p[2]+m[i+9])*m[12]);
}
const records={};
function walk(i,parents=[]) {
  const d=model.definitions.get(i.refIdx);
  assert(d,`native instance references missing definition ${i.name}`);
  const transforms=[...parents,i.matrix];
  const world=p=>[...transforms].reverse().reduce((p,m)=>apply(m,p),p).map(x=>x*0.0254);
  if(d.vertices.length) {
    const vs=new Map(d.vertices.map(v=>[v.id,world(vec(v))]));
    const es=new Map(d.edges.map(e=>[e.id,e]));
    const coords=[...vs.values()];
    const bbox=[0,1,2].map(k=>[Math.min(...coords.map(p=>p[k])),Math.max(...coords.map(p=>p[k]))]);
    // Signed surface integral over each *authored directed* boundary. The
    // triangle fan here sums determinants for volume only; no output mesh.
    let signed=0,holes=0;
    for(const f of d.faces) {
      holes+=f.loops.length-1;
      for(const r of f.loops) {
        const p=r.map(c=>{const e=es.get(c.edgeId);return vs.get(c.orientation===1?e.v1Id:e.v2Id)});
        for(let k=1;k+1<p.length;k++)signed+=dot(p[0],cross(p[k],p[k+1]))/6;
      }
    }
    records[i.name]={layer:i.layer,vertices:vs.size,edges:es.size,faces:d.faces.length,holes,bbox,volume:signed};
    if(d.faces.length===0)records[i.name].length=Math.hypot(...sub(coords[0],coords[1]));
  }
  for(const child of d.instances)walk(child,transforms);
}
const group=model.root.instances.find(i=>i.name==='Floor frame');
assert(group&&model.definitions.get(group.refIdx).isGroup);
const beamInst=model.definitions.get(group.refIdx).instances.find(i=>i.name==='Beam A');assert(beamInst.materialId!=null);
const beamDef=model.definitions.get(beamInst.refIdx);assert(beamDef.faces.some(f=>f.materialId!=null));
assert.deepEqual(new Set(model.definitions.get(group.refIdx).instances.map(i=>i.name)),new Set(['Beam A','Wall B']));
for(const i of model.root.instances)walk(i);
assert.deepEqual(Object.keys(records).sort(),['Beam A','Survey datum','Wall B']);
const beam=records['Beam A'],wall=records['Wall B'],line=records['Survey datum'];
near(beam.volume,2.3*1.7*3.2);near(wall.volume,(8*4-1)*0.3);near(line.length,5);
assert.equal(beam.vertices,8);assert.equal(beam.faces,6);assert.equal(wall.holes,2);
near(wall.bbox[0][1],8.17);near(wall.bbox[1][1],4.23);near(wall.bbox[2][1],0.3);
const c=Math.cos(Math.PI/6),s=Math.sin(Math.PI/6);
const expected=[[.15-1.7*s,.15+2.3*c],[.23,.23+2.3*s+1.7*c],[.17,.17+3.2]];
for(let k=0;k<3;k++)for(let j=0;j<2;j++)near(beam.bbox[k][j],expected[k][j]);
assert.equal(beam.layer,'结构, A');assert.equal(wall.layer,'结构, A');assert.equal(line.layer,'References');
const meta=JSON.parse(model.attributeDictionaries.TOMO3DWorkbench.metadata);
assert.equal(meta.unit_system,2); // TOMO metric project intent retained separately
console.log(JSON.stringify({parser:'openskp 1.9.0 JavaScript raw VFF',nativeDisplayUnits:model.units,sourceUnitMetadata:meta.unit_system,physicalMetres:records,group:group.name,integrity:true},null,2));
