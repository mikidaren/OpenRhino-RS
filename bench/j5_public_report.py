#!/usr/bin/env python3
"""Build Wave J public summary only from complete native/independent receipts."""
import argparse,hashlib,json,re
from pathlib import Path
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def read(p):return json.loads(p.read_text())
def need(ok,msg):
    if not ok:raise ValueError(msg)
def main():
    p=argparse.ArgumentParser()
    for k in ('cold','cold-before','city','supplement-before','supplement','rust-log','parity','j1-independent','j2-independent','j3-independent','j4-independent','j5-independent','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();cold=read(a.cold);initial_cold=read(a.cold_before);city=read(a.city);previous=read(a.supplement_before);supp=read(a.supplement);parity=read(a.parity)
    j1,j2,j3,j4,j5=map(read,(a.j1_independent,a.j2_independent,a.j3_independent,a.j4_independent,a.j5_independent))
    need(len(j5['j2']['rhino_native_writer_readback'])==4 and len(j5['j2']['dxf_actual_source_audit'])==4 and j5['j3']['actual_native_STEP']==36 and j5['j3']['independent_material_probes']==7570 and j5['j4']['closed_solids']==8,'candidate independent gate incomplete')
    need(len(j1['checks'])>0 and j2['verified']['dxf']==4 and j3['files']==36 and j3['probes']==7570 and j4['passed'] and j4['closed_solids']==8,'independent evidence missing')
    need(cold['repeats']==30 and cold['native_processes']==510,'incomplete J1–J3 cold rounds')
    need(city['status']=='passed' and city['runs_completed']==30,'incomplete J4 optimized rounds')
    need(previous['status']=='passed' and previous['repeat_count']==30,'prior J4 supplemental evidence missing')
    need(supp['status']=='passed' and supp['repeat_count']==30,'incomplete J4 supplemental optimized rounds')
    need(parity['passed'] is True,'actual before/after Native/WASM required')
    suites=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored',a.rust_log.read_text())
    counts=[sum(int(s[i]) for s in suites) for i in range(3)]
    need(suites and counts[0]>=3074 and counts[1:]==[0,0] and 'test result: FAILED' not in a.rust_log.read_text(),'workspace Rust gate incomplete')
    cases={}
    for k,v in cold['cases'].items():
        need(len(v['runs'])==30 and v['summary']['rss_supported_samples']==30,'incomplete measured samples')
        cases[k]=v['summary']
    c=city['summary'];need(c['bvh_1000_us']['p50']>0,'invalid timing')
    result={'schema':'tomo.wave-j.public/1','j1_j3_harness_sha256':sha(Path(__file__).with_name('j5_j1j3_cold.py')),'j1_j3_controller_sha256':cold['controller_sha256'],'scope':'optimized Linux fresh processes; natural OS page cache; kernel and CLI workloads only; not packaged desktop/WASM performance','rust':{'passed':counts[0],'failed':counts[1],'ignored':counts[2],'suites':len(suites)},'j1_j3':{'initial_controller_scope':{'runs':initial_cold['native_processes'],'peak_rss_bytes':max(v['summary']['peak_rss_bytes'] for v in initial_cold['cases'].values()),'scope':'earlier parent-driven OS wait4 high-water; superseded by fresh lightweight controller, not comparable to application heap'},'runs':cold['native_processes'],'cases':cases,'binaries':[{**v,'name':Path(k).name} for k,v in cold['binaries'].items()]},'j4':{'runs':city['runs_completed'],'summary':c,'overlap_p50_speedup_ratio':c['brute_1000_us']['p50']/c['bvh_1000_us']['p50'],'binary_bytes':city['binary_bytes'],'binary_sha256':city['binary_sha256'],'supplement_initial':{'runs':previous['repeat_count'],'summary':previous['summary'],'binary_sha256':previous['binary_sha256']},'supplement':{'runs':supp['repeat_count'],'summary':supp['summary'],'stable_non_timing':supp['stable_non_timing'],'binary_sha256':supp['binary_sha256']}},'parity':parity,'independent':{'j1':{'external':j1['external'],'actual_analytic_checks':len(j1['checks'])},'j2':j2['verified'],'j3':{k:j3[k] for k in ('files','probes','max_area_error','max_volume_error')},'j4':{'representative_closed_step_files':j4['closed_solids'],'material_probes':j4['material_probes'],'max_volume_error':max(r['volume_error'] for r in j4['rows'])},'j5_candidate':{'rhino_readback':len(j5['j2']['rhino_native_writer_readback']),'dxf_source_audits':len(j5['j2']['dxf_actual_source_audit']),'j3_step_files':j5['j3']['actual_native_STEP'],'j3_material_probes':j5['j3']['independent_material_probes'],'j4_step_files':j5['j4']['closed_solids'],'j4_material_probes':j5['j4']['material_probes'],'skp_scope':j5['j2']['skp_raw_parity']}},'receipt_sha256':{k:sha(v) for k,v in [('cold',a.cold),('cold-before',a.cold_before),('city',a.city),('supplement-before',a.supplement_before),('supplement',a.supplement),('rust',a.rust_log),('parity',a.parity),('j1-independent',a.j1_independent),('j2-independent',a.j2_independent),('j3-independent',a.j3_independent),('j4-independent',a.j4_independent),('j5-independent',a.j5_independent)]}}
    a.out.mkdir(parents=True,exist_ok=True)
    (a.out/'J_PUBLIC_MEASUREMENTS.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
    lines=['# Wave J public measurements','','Actual optimized fresh Linux processes; OS cache was not cleared. This is not packaged desktop/GPU performance.',f"Rust workspace: {counts[0]:,} passed, {counts[1]} failed, {counts[2]} ignored ({len(suites)} suites).",'','## J1–J3 cold workloads','', '| Case | 30-round p50 (ms) | p95 (ms) | peak RSS (MiB) |','|---|---:|---:|---:|']
    for k,v in cases.items():lines.append(f"| {k} | {v['p50_ns']/1e6:.3f} | {v['p95_ns']/1e6:.3f} | {v['peak_rss_bytes']/2**20:.3f} |")
    lines += ['','Observed child RSS is the OS wait4 fork/exec high-water mark from a fresh lightweight controller, not isolated application heap use. The earlier parent-driven run recorded an inherited high-water floor; its receipt is retained separately, and this report uses the fresh-controller rerun.','510 actual processes. Typed dirty-import omissions/refusals are recorded, not counted as complete imports. J3 actual checkpoints and cold Undo/Redo must match the previous independent geometry receipts.','','## J4 city kernel','',f"1,000 true bodies plus one curve; 30 separate optimized preflight overlap test processes, before the unrelated cardinal ray acceleration. Peak RSS observed {c['peak_rss_kib']['max']/1024:.3f} MiB.",f"1,000 local overlap queries p50: brute {c['brute_1000_us']['p50']} µs; BVH {c['bvh_1000_us']['p50']} µs; ratio {result['j4']['overlap_p50_speedup_ratio']:.3f}×.",f"Receipt-driven one-body actual edit+cache p50 {c['receipt_edit_us']['p50']} µs; unchanged 999 body display/edges/index + 1 curve reused. Timing includes the transaction and cache update; no general HLR/narrowphase or desktop UI claim.",'','## Differential gate','',json.dumps(parity,ensure_ascii=False,indent=2),'','Reproduction: j5_j1j3_cold.py, j4_city_measure.md and the actual differential carrier. Receipt hashes and raw numeric summaries are in the companion JSON.']
    lines.extend(['','Initial optimized cardinal-ray broad phase was slower than linear (ratio %.3f×). The exact single-axis interval path addresses that observed regression; the initial receipt is retained.' % previous['summary']['ray']['ratio_of_p50'],'','## J4 supplemental cardinal candidate queries','', '| Query (1,000 each) | linear p50 (ms) | indexed p50 (ms) | ratio |','|---|---:|---:|---:|'])
    for k in ('ray','marquee','osnap'):
        v=supp['summary'][k]
        lines.append(f"| {k} | {v['linear_ns']['p50']/1e6:.3f} | {v['indexed_ns']['p50']/1e6:.3f} | {v['ratio_of_p50']:.3f}× |")
    lines.extend(['','## Independent readback scope','',json.dumps(result['independent'],ensure_ascii=False,indent=2),'J1 analytic reconstruction is not native exchange; J2 SKP evidence is native cold geometry plus independently checked ZIP integrity, not a full independent SketchUp geometry engine. J4 is four representative live city bodies, not whole-city STEP export.'])
    lines.append('Candidate sets equal the exact linear oracle; this does not certify actual ray hits, visibility or nearest snap geometry.')
    (a.out/'J_PUBLIC_MEASUREMENTS.md').write_text('\n'.join(lines)+'\n')
if __name__=='__main__':main()
