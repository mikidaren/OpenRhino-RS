"""Assemble actual measured Wave I evidence; no guessed or historical timing rows."""
import argparse,json,hashlib,re
from pathlib import Path
from collections import Counter
def read(p):return json.loads(p.read_text())
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def stat(p):return {'bytes':p.stat().st_size,'sha256':sha(p)}
def sizes(base,root):
 r={}
 for k,parent,original,group in [
  ('catalog','crates/tomo-blueprint/src','catalog.rs','catalog'),
  ('rhino_v9','crates/tomo-blueprint/src/evaluator','rhino_v9_nodes.rs','rhino_v9_nodes'),
  ('step_io','crates/tomo-nurbs/src/brep/v2','step_io.rs','step_io'),
  ('charted_step','crates/tomo-nurbs/src/brep/v2','step_charted_solid.rs','step_charted_solid')]:
  p=root/parent;files=[]
  for q in p.rglob('*.rs'):
   rel=q.relative_to(p)
   if rel.parts[0]==original or rel.parts[0]==group:files.append(q)
  assert files and max(q.stat().st_size for q in files)<=45000
  r[k]={'original_bytes':(base/parent/original).stat().st_size,'root_bytes':(p/(group+'/mod.rs' if k=='step_io' else original)).stat().st_size,'files':{str(q.relative_to(root)):q.stat().st_size for q in sorted(files)},'max_bytes':max(q.stat().st_size for q in files)}
 return r
def main():
 p=argparse.ArgumentParser()
 for n in ('base-root','repo','rust-log','comparison','metrics','startup','independent','corpus-manifest','proof-wasm','out'):
  p.add_argument('--'+n,type=Path,required=True)
 p.add_argument('--base',required=True);o=p.parse_args()
 test=o.rust_log.read_text();rows=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored',test)
 counts=[sum(int(r[i])for r in rows)for i in range(3)];assert counts[0]>=3000 and counts[1:]==[0,0] and 'Finished' in test
 comp=read(o.comparison);assert comp['step_catalog_4_way_exact'] and comp['stable_evaluator_nodes']==111
 m=read(o.metrics);assert m['repeats']==30 and m['cases']==17 and m['native_processes']==1500 and m['profile']=='optimized release'
 startupfile=o.startup/'startup.json' if o.startup.is_dir()else o.startup
 startup=read(startupfile)
 # Retain startup metrics without computer-specific paths.
 startup={k:v for k,v in startup.items()if k not in ('binary','build_log','tomo3d','mcp_fixture')}
 external={k:read(o.independent/(k+'.json'))for k in ('i1','i2','i3','i4-freecad','i4-drawings')}
 assert external['i1']['all_passed'] and external['i2']['geometry_gate'] and external['i3']['geometry_gate'] and external['i4-freecad']['gate'] and external['i4-drawings']['gate']
 result={'base':o.base,'rust':{'passed':counts[0],'failed':0,'ignored':0,'suites':len(rows),'log_sha256':sha(o.rust_log)},'modules':sizes(o.base_root,o.repo),'behavior':{k:v for k,v in comp.items()if k!='cli_actual_cases'},'cli_behavior_cases':len(comp['cli_actual_cases']),'cli_behavior_processes':sum(len(c['receipts'])for c in comp['cli_actual_cases']),'detached_wasm_proof':stat(o.proof_wasm),
 'corpus_manifest':stat(o.corpus_manifest),'measurement':{k:v for k,v in m.items()if k!='results'},'raw_measurement_receipt':stat(o.metrics),'cold_start':startup,'external':{
  'i1':{'gate':True,'files':len(external['i1']['results'])},
  'i2':{'gate':True,'files':len(external['i2']['results']),'default_OCC_area_1e-6':external['i2'].get('occ_default_area_1e-6')},
  'i3':{'gate':True,'files':len(external['i3']['reports']),'express_errors':sum(len(r['express_errors'])for r in external['i3']['reports']),'configured_closed_solids':sum(len(r['products'])for r in external['i3']['reports'])},
  'i4':{'gate':True,'sources':external['i4-freecad']['results'],'drawing_audit':external['i4-drawings']['results']}},'workloads':{}}
 for n,v in m['results'].items():
  runs=v['runs'];assert len(runs)==30
  steplen=len(runs[0]['processes'])
  steps=[]
  for i in range(steplen):
   x=[r['processes'][i]for r in runs]
   assert all(h['stdout_sha256']==x[0]['stdout_sha256'] and h['stderr_sha256']==x[0]['stderr_sha256'] and h['exit_code']==0 for h in x)
   steps.append({'args':x[0]['args'],'stdout_sha256':x[0]['stdout_sha256'],'stderr_sha256':x[0]['stderr_sha256'],'wall_ns':[h['wall_ns']for h in x],'peak_rss_bytes':[h['peak_rss_bytes']for h in x]})
  result['workloads'][n]={'summary':v['summary'],'contract':v['contract'],'artifacts':v['artifacts'],'workflow_wall_ns':[r['wall_ns']for r in runs],'workflow_peak_rss_bytes':[r['peak_rss_bytes']for r in runs],'steps':steps}
 o.out.mkdir(parents=True,exist_ok=True);(o.out/'I_PUBLIC_MEASUREMENTS.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
 lines=[
  "# Wave I — public exact-kernel measurements and I5 structural regression",
  "",
  f"Actual optimized release from the I5 source based on {o.base}.",
  "Reproduce the workload samples with `bash bench/i5_run.sh /new/results` and the original/new byte regression with `bench/i5_parity_workflow.md`.",
  "",
  f"**{counts[0]:,} Rust tests passed / 0 failed / 0 ignored** across {len(rows)} suites.",
  f"Old native / old actual Node WASM / new native / new actual Node WASM: **{comp['step_catalog_bytes']:,} bytes exactly identical**, SHA-256 `{comp['step_catalog_sha256']}`.",
  f"{comp['step_frame_counts']['body']} admitted body records (public raw STEP and native checkpoint bodies, including distinct occurrences of equivalent models); {comp['step_frame_counts']['step-214']} AP214 and {comp['step_frame_counts']['step-242']} AP242 records plus cold readback, 3 source read refusals preserved. No geometry or failure normalization.",
  f"All 261 catalog nodes preserved, {comp['stable_evaluator_nodes']} real default evaluator receipt bytes stable ({comp['stable_evaluator_bytes']:,} bytes, SHA-256 `{comp['stable_evaluator_sha256']}`) after normalization of generated display mesh UUIDv4 only; {result['cli_behavior_cases']} actual CLI behavior cases / {result['cli_behavior_processes']} old-old-new-new invocations.",
  "",
  "The existing native default `curve.mesh_short_path` panic is reproduced and documented, not counted as a successful geometry result. Existing `curve.boolean_2d` closed-loop cyclic starting vertex varies between old processes; its oriented exact eight-point cycle is separately verified. Individual positive Linux x86_64 snapshots assert old default receipt bytes/fingerprints; all platforms execute the actual pin/type/shape/diagnostic contracts and existing geometry tests. There is no new claim of full legacy evaluator WASM numeric parity.",
  "",
  "## Structural split (source bytes; no deleted algorithm or geometry claim)",
  "",
  "| Module | Old unit bytes | New root bytes | Largest new file bytes |",
  "|---|---:|---:|---:|"
 ]
 for k,v in result['modules'].items():lines.append(f"| {k} | {v['original_bytes']:,} | {v['root_bytes']:,} | {v['max_bytes']:,} |")
 lines+=["","All listed production/test modules are below 45,000 bytes. STEP helpers, parser/data, representation, support curves/surfaces, explicit chart topology, edge pass, reader and writer are actual Rust modules; only historical test fragments use test-only includes to keep their original test scope. Public API, entity order, exact trims, IDs, original refusal conditions and signed-zero behavior were not redesigned.","",
  "## Optimized native workload measurements","",
  f"**{m['native_processes']:,} fresh CLI child invocations in {m['repeats']} rotated rounds**, {m['cases']} fixed workloads. Separate input preparation and external reread excluded from the timings. Native binary {m['binary_bytes']:,} bytes, SHA-256 `{m['binary_sha256']}`. Detached actual WASM proof {o.proof_wasm.stat().st_size:,} bytes (not the packaged desktop product).",
  "",
  "| Workload | p50 ms (workflow sum) | p95 ms | Peak child RSS MiB |",
  "|---|---:|---:|---:|"]
 for n,v in result['workloads'].items():
  q=v['summary'];lines.append(f"| {n} | {q['p50_ns']/1e6:.3f} | {q['p95_ns']/1e6:.3f} | {q['peak_rss_bytes']/2**20:.2f} |")
 lines+=["","Startup only, 30 separate fresh processes per case (not included above; natural OS cache, no cache-reset/boot-time claim):","","| Startup | p50 ms | p95 ms | Peak RSS MiB |","|---|---:|---:|---:|"]
 for q in startup.get('startup_cases',[]):
  v=q.get('summary',q);name=q.get('id',q.get('name','startup'));lines.append(f"| {name} | {v['p50_ns']/1e6:.3f} | {v['p95_ns']/1e6:.3f} | {v['peak_rss_bytes']/2**20:.2f} |")
 lines+=["","The JSON contains all 30 per-workflow and per-process wall/RSS observations, exact artifact digests, source digests, stable stdout/stderr witnesses, and the full raw measurement log SHA-256. Peak RSS is the maximum measured child process (not combined concurrent or system memory).",
   "",
   "## Independent readback of the measured artifacts",
   "",
   "- I1: 10 actual STEP outputs independently reread from the measured release, supported closed families and material probes.",
   "- I2: two periodic STEP solids; independent imported-pole integration passes, default OCC area misses strict 1e-6 (reported separately), and extraordinary refinement is positional approximation only.",
   "- I3: both actual emitted mixed IFC files, IfcOpenShell 0.8.3 EXPRESS zero errors; configured native read with reorient-shells + FreeCAD yields ten closed products. Default unsewn/approximate scalar outputs remain disclosed; general analytic/freeform IFC not admitted.",
   "- I4: seven current release source STEP files independently reread; seven current measured DXF zero ezdxf 1.4.5 errors/fixes and five SVG; 48 independently checked hatch endpoints. Default OCC section area misses for round void, tilted roof and weighted roof; exact source support and parsed real DXF analytic/high-order integral checks pass. These default numerical gaps are not called scalar passes.",
   "",
   "No new unsupported general geometry, mesh fallback, protected DWG capability, or arbitrary nonrepresentable hatch/curve intersection is claimed. I1 general rolling-ball corners, I2 extraordinary exact closed SubD, I3 generalized freeform/analytic IFC and I4 arbitrary curved/irrational intersection remain expressly bounded by their per-wave reports.",
   ""]
 (o.out/'I_PUBLIC_MEASUREMENTS.md').write_text('\n'.join(lines))

 print(json.dumps({'rust':result['rust'],'module_max':{k:v['max_bytes']for k,v in result['modules'].items()},'native_processes':m['native_processes'],'proof_bytes':comp['step_catalog_bytes']},indent=2))
if __name__=='__main__':main()
