# Pack12: Actual installed Windows TOMO3D, WebView2 CDP observational receipt.
# Windows PowerShell 5.1 -STA + Node 22+ + fixed_architecture_bench.exe.
# This runner never mutates a user project or the source fixtures.
[CmdletBinding(DefaultParameterSetName='Run')]
param(
 [Parameter(Mandatory,ParameterSetName='Run')][string]$RepoRoot,
 [Parameter(Mandatory,ParameterSetName='Run')][string]$Exe,
 [Parameter(ParameterSetName='Run')][string]$FixtureDir,
 [Parameter(Mandatory,ParameterSetName='Run')][string]$NativeHelper,
 [Parameter(Mandatory,ParameterSetName='Run')][string]$Evidence,
 [ValidateSet('DebugIsolated','InstalledRelease')][string]$Mode='DebugIsolated',
 [switch]$DedicatedWindowsTestAccount,
 [ValidateSet(200,1500,10000)][int[]]$Counts=@(200,1500,10000),
 [ValidateRange(1,10)][int]$Repeats=3,
 [ValidateRange(800,4096)][int]$WindowWidth=1600,
 [ValidateRange(600,2160)][int]$WindowHeight=950,
 [Parameter(Mandatory,ParameterSetName='SelfTest')][switch]$SelfTest
)
$ErrorActionPreference='Stop'
Set-StrictMode -Off
$js=@'
// Embedded helper; this code runs against actual WebView2, not a browser fixture.
'use strict';
const fs=require('node:fs'), path=require('node:path'), crypto=require('node:crypto');
const {spawnSync}=require('node:child_process');
const fail=s=>{throw new Error(s)};
const check=(v,s)=>{if(!v)fail(s)};
const delay=ms=>new Promise(r=>setTimeout(r,ms));
const sha=b=>crypto.createHash('sha256').update(b).digest('hex');
const read=p=>JSON.parse(fs.readFileSync(p,'utf8').replace(/^\uFEFF/,''));
const stats=a=>{
  check(a.length&&a.every(v=>Number.isFinite(v)&&v>=0),'empty/invalid measured distribution');
  const s=[...a].sort((a,b)=>a-b),q=p=>s[Math.ceil(s.length*p)-1];
  return {samples:s.length,min:s[0],p50:q(.5),p95:q(.95),p99:q(.99),max:s.at(-1)};
};
const gpuObserver=`// Append to fixed_architecture_viewport_observer.js in the same init script.
// Additional diagnostic pass; GPU timer elapsed is not display scan-out cadence.
(() => {
  const tracked = new WeakSet();
  const state = {active: false, supported: null, pending: [], samplesMs: [], dropped: 0, disjoint: 0};
  const poll = () => {
    const retained = [];
    for (const item of state.pending) {
      const {gl, ext, query} = item;
      if (gl.getParameter(ext.GPU_DISJOINT_EXT)) {
        gl.deleteQuery(query);
        state.disjoint++;
      } else if (gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE)) {
        const n = gl.getQueryParameter(query, gl.QUERY_RESULT);
        gl.deleteQuery(query);
        if (Number.isFinite(n) && n >= 0) state.samplesMs.push(n / 1e6);
      } else retained.push(item);
    }
    state.pending = retained;
  };
  window.hardwareBench = {
    start() {
      if (state.pending.length) throw new Error("previous GPU timer pass not drained");
      state.active = true;
      state.samplesMs = [];
      state.dropped = state.disjoint = 0;
    },
    async stop() {
      state.active = false;
      const deadline = performance.now() + 5000;
      while (state.pending.length && performance.now() < deadline) {
        poll();
        if (state.pending.length) await new Promise(r => setTimeout(r, 20));
      }
      const uncollected = state.pending.length;
      for (const {gl, query} of state.pending) gl.deleteQuery(query);
      state.pending = [];
      return {supported: state.supported, samplesMs: state.samplesMs,
        disjointSamples: state.disjoint, dropped: state.dropped, uncollected,
        scope: "asynchronous WebGL2 TIME_ELAPSED_EXT around perspective render; not present-to-screen"};
    }
  };
  window.__THREE_DEVTOOLS__.addEventListener("observe", e => {
    const renderer = e.detail;
    if (!renderer.isWebGLRenderer || tracked.has(renderer)) return;
    tracked.add(renderer);
    const gl = renderer.getContext();
    const ext = gl.getExtension("EXT_disjoint_timer_query_webgl2");
    if (state.supported === null) state.supported = !!ext;
    const original = renderer.render.bind(renderer);
    renderer.render = (scene, camera) => {
      if (!state.active || !ext || !scene.isScene || !camera.isPerspectiveCamera ||
          renderer.getRenderTarget() !== null || !renderer.domElement.closest(".viewport3d")) {
        return original(scene, camera);
      }
      poll();
      // Never synchronously wait on GPU or interfere with another query.
      if (state.pending.length >= 64 || gl.getQuery(ext.TIME_ELAPSED_EXT, gl.CURRENT_QUERY)) {
        state.dropped++;
        return original(scene, camera);
      }
      const query = gl.createQuery();
      if (!query) {
        state.dropped++;
        return original(scene, camera);
      }
      gl.beginQuery(ext.TIME_ELAPSED_EXT, query);
      try { return original(scene, camera); }
      finally {
        gl.endQuery(ext.TIME_ELAPSED_EXT);
        state.pending.push({gl, ext, query});
      }
    };
  });
})();
`;
const software=/swiftshader|llvmpipe|software raster|microsoft basic render|\bwarp\b|\bsoftpipe\b/i;
function classify(renderer,gpu){
  const feature=gpu.featureStatus?.webgl;
  const active=renderer?.renderer||'';
  const adapterKnown=!!renderer?.unmasked;
  const classes=[[0x10de,/NVIDIA|GeForce/i],[0x8086,/Intel|Arc Graphics/i],
    [0x1002,/AMD|Radeon/i],[0x5143,/Qualcomm|Adreno/i]];
  const matchingDevice=Array.isArray(gpu.devices)&&gpu.devices.some(d=>
    Number(d.deviceId)>0&&classes.some(([vendor,pattern])=>Number(d.vendorId)===vendor&&pattern.test(active)));
  const hardwareCandidate=adapterKnown&&!software.test(active)&&matchingDevice&&feature==='enabled';
  return {hardwareCandidate,matchingDevice,softwareDetected:software.test(active),adapterKnown,webglFeatureStatus:feature||null,
    note:'actual WebGL renderer and CDP GPU records; no screen-presentation timing'};
}
async function websocket(url,port){
  const parsed=new URL(url);
  check(parsed.protocol==='ws:'&&['127.0.0.1','localhost'].includes(parsed.hostname)&&Number(parsed.port)===port,'CDP socket not on pinned loopback port');
  const ws=new WebSocket(url), waiters=new Map();let id=0;
  await new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(new Error('CDP socket timeout')),10000);
    ws.addEventListener('open',()=>{clearTimeout(timer);resolve()},{once:true});
    ws.addEventListener('error',()=>{clearTimeout(timer);reject(new Error('CDP socket error'))},{once:true});
  });
  ws.addEventListener('message',e=>{
    const m=JSON.parse(e.data),w=waiters.get(m.id);if(!w)return;
    waiters.delete(m.id);clearTimeout(w.timer);m.error?w.reject(new Error(JSON.stringify(m.error))):w.resolve(m.result);
  });
  ws.addEventListener('close',()=>{for(const w of waiters.values()){clearTimeout(w.timer);w.reject(new Error('CDP disconnected'))}waiters.clear()});
  return {send(method,params={}){
    return new Promise((resolve,reject)=>{
      const mid=++id,timer=setTimeout(()=>{waiters.delete(mid);reject(new Error(method+' timed out'))},120000);
      waiters.set(mid,{resolve,reject,timer});ws.send(JSON.stringify({id:mid,method,params}));
    });
  },close:()=>ws.close()};
}
async function fetchJson(port,route){
  const r=await fetch('http://127.0.0.1:'+port+route,{signal:AbortSignal.timeout(5000)});check(r.ok,'CDP HTTP '+r.status);return r.json();
}
async function connect(port){
  const targets=await fetchJson(port,'/json/list');
  const pages=targets.filter(t=>t.type==='page'&&t.webSocketDebuggerUrl&&/^(?:https?:\/\/(?:tauri\.localhost|localhost)(?::\d+)?\/|tauri:)/i.test(t.url));
  check(pages.length===1,'exactly one actual Tauri main page required; got '+JSON.stringify(targets.map(t=>[t.type,t.url])));
  const page=await websocket(pages[0].webSocketDebuggerUrl,port);
  return {page,target:pages[0],async eval(expr){
    const r=await page.send('Runtime.evaluate',{expression:expr,returnByValue:true,awaitPromise:true});
    if(r.exceptionDetails)fail(JSON.stringify(r.exceptionDetails));return r.result.value;
  }};
}
async function wait(get,timeout=180000){
  const end=Date.now()+timeout;while(Date.now()<end){const v=await get();if(v)return v;await delay(100)}fail('actual workbench receipt timeout');
}
async function gpuInfo(port){
  const v=await fetchJson(port,'/json/version');check(v.webSocketDebuggerUrl,'no browser CDP endpoint');
  const s=await websocket(v.webSocketDebuggerUrl,port);
  try {return {version:v,device:(await s.send('SystemInfo.getInfo')).gpu,processes:(await s.send('SystemInfo.getProcessInfo')).processInfo}}finally{s.close()}
}
const finiteMetric=v=>typeof v==='number'&&Number.isFinite(v)&&v>=0;
const distribution=(values,runCoverage)=>{
  const usable=values.filter(finiteMetric);
  return {distribution:usable.length?stats(usable):null,observed:usable.length,expected:values.length,...runCoverage};
};
function summarize(report){
  const tiers=(report.fixtures??[]).map(t=>{
    const runs=t.runs??[];
    const valid=runs.filter(r=>typeof t.fixture==='string'&&/^[a-f0-9]{64}$/.test(t.fixture)&&r.saveProof?.actualNativeReplay===true&&
      r.coldProof?.actualNativeReplay===true&&r.saveProof.compactSha256===t.fixture&&r.coldProof.compactSha256===t.fixture&&
      r.load?.draw?.draw?.drawnCount===t.count&&r.coldLoad?.draw?.draw?.drawnCount===t.count&&
      Array.isArray(r.orbit?.actualFrameMs)&&r.orbit.actualFrameMs.length>=30&&r.orbit.actualFrameMs.every(finiteMetric));
    const metric=take=>distribution(valid.map(take));
    const pooled=(take)=>{const rows=valid.map(take);return distribution(rows.flatMap(v=>Array.isArray(v)?v:[]),{observedRuns:rows.filter(v=>Array.isArray(v)&&v.length>0&&v.every(finiteMetric)).length,expectedRuns:valid.length});};
    const observations=valid.map(r=>r.gpuOrbitDiagnostic?.gpuElapsed);
    const memory=(run,key)=>run?.observedPeakBytes?.[key];
    const tier={count:t.count,fixtureSha256:t.fixture??null,completed:valid.length,attempts:runs.length,
      completeThreeRepeats:valid.length>=3&&valid.length===runs.length,
      allMeasuredAdaptersHardware:valid.length>0&&valid.every(r=>r.launch?.adapter?.hardwareCandidate===true&&r.coldLaunch?.adapter?.hardwareCandidate===true),
      launchToObservedCanvasMs:metric(r=>r.launch?.launchToCanvasObservedMs),
      instrumentedReloadToFirstDrawMs:metric(r=>r.launch?.instrumentedReload?.firstDrawMs),
      openToFullReceiptWallMs:metric(r=>r.load?.actualOpenToReceiptWallMs),
      saveWallMs:metric(r=>r.save?.wallMs),
      coldLaunchToObservedCanvasMs:metric(r=>r.coldLaunch?.launchToCanvasObservedMs),
      coldReopenToFullReceiptWallMs:metric(r=>r.coldLoad?.actualOpenToReceiptWallMs),
      coldSaveWallMs:metric(r=>r.coldSave?.wallMs),
      pooledOrbitRendererCadence:pooled(r=>r.orbit?.actualFrameMs),
      pooledOrbitCpuSubmit:pooled(r=>r.orbit?.actualSubmitMs),
      pooledDiagnosticGpuElapsed:pooled(r=>r.gpuOrbitDiagnostic?.gpuElapsed?.samplesMs),
      gpuTimerRunsWithValidSamples:observations.filter(g=>g?.samplesMs?.some(finiteMetric)).length,
      gpuTimerRunsObserved:observations.filter(Boolean).length,
      workingSetPeakObservedBytes:metric(r=>memory(r.memory,'WorkingSet')),
      privateWorkingSetPeakObservedBytes:metric(r=>memory(r.memory,'WorkingSetPrivate')),
      privateCommitPeakObservedBytes:metric(r=>memory(r.memory,'PrivateBytes')),
      coldWorkingSetPeakObservedBytes:metric(r=>memory(r.coldMemory,'WorkingSet')),
      coldPrivateWorkingSetPeakObservedBytes:metric(r=>memory(r.coldMemory,'WorkingSetPrivate')),
      coldPrivateCommitPeakObservedBytes:metric(r=>memory(r.coldMemory,'PrivateBytes'))};
    const required=['launchToObservedCanvasMs','instrumentedReloadToFirstDrawMs','openToFullReceiptWallMs','saveWallMs','coldLaunchToObservedCanvasMs','coldReopenToFullReceiptWallMs','coldSaveWallMs','pooledOrbitRendererCadence','pooledOrbitCpuSubmit','workingSetPeakObservedBytes','privateWorkingSetPeakObservedBytes','privateCommitPeakObservedBytes','coldWorkingSetPeakObservedBytes','coldPrivateWorkingSetPeakObservedBytes','coldPrivateCommitPeakObservedBytes'];
    tier.essentialMetricsComplete=valid.length>0&&required.every(k=>{
      const m=tier[k];return !!m.distribution&&m.observed===m.expected&&(m.expectedRuns===undefined||m.observedRuns===m.expectedRuns);
    });
    return tier;
  });
  return {schema:'tomo.fixed-architecture.windows-tauri-summary/1',tiers,
    allThreeTiersComplete:[200,1500,10000].every(count=>tiers.some(t=>t.count===count&&t.completeThreeRepeats&&t.allMeasuredAdaptersHardware&&t.essentialMetricsComplete)),
    startupAndPresentationCertified:false,
    scope:'actual renderer cadence; initial startup upper bound; no automated hardware/presentation SLA pass'};
}
// All Markdown values derive exclusively from the same preserved raw JSON
// and its summary. Missing observations remain UNVERIFIED, never numeric 0.
const mdCell=v=>v===null||v===undefined||v===''?'UNVERIFIED':String(v).replace(/[|\r\n]/g,' ').replace(/</g,'&lt;').replace(/>/g,'&gt;');
const mdNum=(v,scale)=>finiteMetric(v)?(v/scale).toFixed(2):'UNVERIFIED';
function markdown(report,summary){
  const lines=['# TOMO3D Windows desktop benchmark','',
    'Raw receipt status: **'+mdCell(report.status)+'**. This report is derived from the raw JSON; it is not an independent test run.','',
    '- Raw JSON SHA-256: '+mdCell(summary.sourceSha256),
    '- Build HEAD: '+mdCell(report.buildHead),
    '- Execution mode: '+mdCell(report.mode),
    '- Installed executable SHA-256: '+mdCell(report.installedExeSha256),
    '- Fixture manifest SHA-256: '+mdCell(report.manifestSha256),
    '- Native helper SHA-256: '+mdCell(report.nativeHelperSha256),
    '- Startup scope: '+mdCell(report.startupScope),
    '- Renderer presentation scope: '+mdCell(report.presentationScope),
    '- Memory scope: '+mdCell(report.memoryScope),
    '- OS caches: '+mdCell(report.osCaches),'',
    '**SLA / Roadmap: UNVERIFIED.** Startup is the observed-canvas upper bound, not initial first-draw timing. Render-start cadence is not screen presentation. No automatic hardware or presentation SLA certification is performed.','',
    '## GPU identity and actual renderer observations','',
    '| Launch | Active renderer | Vendor | Unmasked | WebGL feature | Hardware observation |',
    '|---|---|---|---|---|---|'];
  for(const g of report.gpuObservations??[]){
    lines.push('| '+[g.tag,g.renderer?.renderer,g.renderer?.vendor,
      typeof g.renderer?.unmasked==='boolean'?g.renderer.unmasked?'yes':'no':null,
      g.feature,g.hardwareCandidate===true?'matching adapter evidence':'UNVERIFIED / software or unknown'].map(mdCell).join(' | ')+' |');
  }
  if(!(report.gpuObservations??[]).length)lines.push('| UNVERIFIED | UNVERIFIED | UNVERIFIED | UNVERIFIED | UNVERIFIED | UNVERIFIED |');
  lines.push('','### Windows video controller inventory (actual host records)','',
    '| Device | Driver version | PNP device ID |','|---|---|---|');
  for(const g of report.host?.gpu??[])lines.push('| '+[g.Name,g.DriverVersion,g.PNPDeviceID].map(mdCell).join(' | ')+' |');
  if(!(report.host?.gpu??[]).length)lines.push('| UNVERIFIED | UNVERIFIED | UNVERIFIED |');
  const metrics=[
    ['Launch → observable canvas upper bound','launchToObservedCanvasMs','ms',1],
    ['Instrumented reload → first actual draw','instrumentedReloadToFirstDrawMs','ms',1],
    ['Open → fitted full native draw receipt','openToFullReceiptWallMs','ms',1],
    ['Native Save → stable readable file','saveWallMs','ms',1],
    ['Cold launch → observable canvas upper bound','coldLaunchToObservedCanvasMs','ms',1],
    ['Cold reopen → fitted full native draw receipt','coldReopenToFullReceiptWallMs','ms',1],
    ['Cold Save → stable readable file','coldSaveWallMs','ms',1],
    ['Perspective render-start cadence (pooled frames)','pooledOrbitRendererCadence','ms',1],
    ['CPU draw submission (pooled frames)','pooledOrbitCpuSubmit','ms',1],
    ['Separate GPU timer diagnostic (pooled valid samples)','pooledDiagnosticGpuElapsed','ms',1],
    ['Working set sampled peak','workingSetPeakObservedBytes','MiB',1024**2],
    ['Private working set sampled peak','privateWorkingSetPeakObservedBytes','MiB',1024**2],
    ['Private commit sampled peak','privateCommitPeakObservedBytes','MiB',1024**2],
    ['Cold working set sampled peak','coldWorkingSetPeakObservedBytes','MiB',1024**2],
    ['Cold private working set sampled peak','coldPrivateWorkingSetPeakObservedBytes','MiB',1024**2],
    ['Cold private commit sampled peak','coldPrivateCommitPeakObservedBytes','MiB',1024**2]];
  lines.push('','## Fixed native architecture tiers','',
    'Only runs with matching strict native source hashes, a complete submitted body count after both Open and cold reopen, and at least 30 real orbit intervals enter the statistics. Partial observations cannot certify a tier.');
  for(const count of [200,1500,10000]){
    const t=summary.tiers.find(t=>t.count===count);
    lines.push('','### '+count.toLocaleString('en-US')+' bodies','',
      '- Fixture compact SHA-256: '+mdCell(t?.fixtureSha256),
      '- Valid complete native repeats: '+(t?mdCell(t.completed)+' / '+mdCell(t.attempts):'UNVERIFIED'),
      '- Three complete repeats with matching hardware and essential metric coverage: '+(t?.completeThreeRepeats&&t?.allMeasuredAdaptersHardware&&t?.essentialMetricsComplete?'YES (evidence only; no SLA)':'UNVERIFIED'),
      '- Separate GPU timer runs with valid samples: '+(t?mdCell(t.gpuTimerRunsWithValidSamples)+' / '+mdCell(t.completed):'UNVERIFIED'),'',
      '| Actual metric | Unit | Samples (observed / expected) | P50 | P95 | P99 | Measurement status |',
      '|---|---|---:|---:|---:|---:|---|');
    for(const [label,k,unit,scale] of metrics){
      const m=t?.[k],d=m?.distribution;
      const status=!d?'UNVERIFIED':(m.observed!==m.expected||(m.expectedRuns!==undefined&&m.observedRuns!==m.expectedRuns)||!t.completeThreeRepeats?'PARTIAL / UNVERIFIED':'OBSERVED (not SLA)');
      lines.push('| '+[label,unit,m?m.observed+' / '+m.expected+(m.expectedRuns===undefined?'':' ('+m.observedRuns+' / '+m.expectedRuns+' runs)'):'UNVERIFIED',
        mdNum(d?.p50,scale),mdNum(d?.p95,scale),mdNum(d?.p99,scale),status].join(' | ')+' |');
    }
  }
  lines.push('','## Missing evidence / errors','');
  const errors=report.errors??[];
  if(errors.length)for(const e of errors)lines.push('- '+mdCell(e));
  else lines.push('- No runner error recorded. An empty error list does not certify missing metrics.');
  lines.push('','Raw samples and unique file/adapter identities remain in the JSON receipt. Windows private working set and private commit are not Linux PSS; sampled memory peaks are not continuous maxima.','');
  return lines.join('\n');
}
function test(){
  check(stats([1,5,3,4,2]).p95===5,'p95');
  check(stats(Array.from({length:100},(_,i)=>i+1)).p99===99,'p99');
  for (const active of ['ANGLE (SwiftShader Device)','Microsoft Basic Render Driver','WARP']) {
    const a=classify({unmasked:true,renderer:active},{featureStatus:{webgl:'enabled'},devices:[{vendorId:1,deviceId:1}]});check(!a.hardwareCandidate&&a.softwareDetected,'software must not pass');
  }
  check(classify({unmasked:true,renderer:'ANGLE (NVIDIA GeForce RTX 5070 Ti)'},{featureStatus:{webgl:'enabled'},devices:[{vendorId:0x10de,deviceId:1}]}).hardwareCandidate,'hardware classification');
  check(!classify({unmasked:false,renderer:'NVIDIA'},{featureStatus:{webgl:'enabled'},devices:[{vendorId:1,deviceId:1}]}).hardwareCandidate,'masked cannot pass');
  check(!classify({unmasked:true,renderer:'NVIDIA'},{featureStatus:{webgl:'enabled'},devices:[{vendorId:0x8086,deviceId:1}]}).hardwareCandidate,'wrong GPU adapter vendor');
  const emptyReport={fixtures:[{count:200,runs:[{}]}],status:'incomplete'};
  const empty=summarize(emptyReport);check(!empty.allThreeTiersComplete&&!empty.startupAndPresentationCertified,'partial evidence cannot certify');
  const emptyMd=markdown(emptyReport,empty);
  check(emptyMd.includes('### 10,000 bodies')&&emptyMd.includes('UNVERIFIED')&&!emptyMd.includes('0.00'),'missing metrics cannot manufacture numeric percentages');
  const fixture='a'.repeat(64),proof={actualNativeReplay:true,compactSha256:fixture},actual={draw:{draw:{drawnCount:200}}};
  const r={saveProof:proof,coldProof:proof,load:{...actual,actualOpenToReceiptWallMs:41},coldLoad:actual,
    launch:{launchToCanvasObservedMs:27,adapter:{hardwareCandidate:true}},coldLaunch:{adapter:{hardwareCandidate:true}},
    orbit:{actualFrameMs:Array.from({length:30},(_,i)=>i+1)},save:{wallMs:0},memory:{observedPeakBytes:{WorkingSetPrivate:2*1024**2}}};
  const partial={status:'incomplete',fixtures:[{count:200,fixture,runs:[r,{...r,coldProof:{...proof,compactSha256:'wrong'}}]}],
    gpuObservations:[{tag:'true-receipt',renderer:{renderer:'GPU|Renderer',vendor:'NVIDIA',unmasked:true},hardwareCandidate:true,feature:'enabled'}]};
  const actualSummary=summarize(partial),actualMd=markdown(partial,actualSummary);
  check(actualSummary.tiers[0].completed===1&&actualSummary.tiers[0].pooledOrbitRendererCadence.distribution.p95===29,'only matching native proofs and actual frames contribute');
  check(actualSummary.tiers[0].saveWallMs.distribution.p50===0&&actualSummary.tiers[0].coldSaveWallMs.distribution===null,'measured zero differs from no measurement');
  check(actualMd.includes('27.00 | 27.00 | 27.00 | PARTIAL')&&actualMd.includes('2.00 | 2.00 | 2.00 | PARTIAL')&&actualMd.includes('GPU Renderer'),'Markdown preserves measured startup, memory, GPU identity and table boundaries');
  check(actualMd.includes('UNVERIFIED')&&actualMd.includes('SLA / Roadmap: UNVERIFIED')&&!actualSummary.allThreeTiersComplete,'partial evidence never certifies hardware SLA');
  return {pureAssertions:14};
}
async function main(){
  const [op,...a]=process.argv.slice(2);
  if(op==='self-test')return test();
  if(op==='summarize')return summarize(read(a[0]));
  if(op==='reports'){
    const [raw,summaryFile,markdownFile]=a,bytes=fs.readFileSync(raw),report=JSON.parse(bytes.toString('utf8').replace(/^\uFEFF/,'')),summary={...summarize(report),sourceSha256:sha(bytes)};
    fs.writeFileSync(summaryFile,JSON.stringify(summary,null,2)+'\n',{flag:'wx'});
    fs.writeFileSync(markdownFile,markdown(report,summary),{flag:'wx'});
    return {summaryFile,markdownFile,sourceSha256:summary.sourceSha256};
  }
  if(op==='envelope'){
    const [template,source,dest,rev,hash]=a,doc=read(template),body=fs.readFileSync(source);
    check(doc.schemaVersion==='tomo3d.project.kernel-session/2','wrong real Save type');
    check(sha(body)===hash,'source hash mismatch');doc.kernelRevision=Number(rev);doc.kernelCheckpoint=body.toString('utf8');
    fs.writeFileSync(dest,JSON.stringify(doc),{flag:'wx'});return {bytes:fs.statSync(dest).size,sourceSha256:hash};
  }
  if(op==='verify'){
    const [project,native,rev,size,hash]=a,doc=read(project),checkpoint=Buffer.from(doc.kernelCheckpoint,'utf8');
    check(doc.schemaVersion==='tomo3d.project.kernel-session/2'&&doc.kernelRevision===Number(rev),'wrong real native Save framing/revision');
    const input=project+'.checkpoint',compact=project+'.compact';
    try{
      fs.writeFileSync(input,checkpoint,{flag:'wx'});
      const run=spawnSync(native,['save',input,compact],{encoding:'utf8',timeout:300000,maxBuffer:1<<20});
      check(run.status===0&&!run.error,'strict native cold replay failed: '+run.stderr);
      const r=JSON.parse(run.stdout),output=fs.readFileSync(compact);
      check(r.revision===Number(rev)&&r.bytes===Number(size)&&r.sha256===hash&&sha(output)===hash,'native archive mismatch');
      return {projectSha256:sha(fs.readFileSync(project)),archiveSha256:sha(checkpoint),compactSha256:hash,revision:r.revision,compactBytes:r.bytes,actualNativeReplay:true};
    }finally{for(const f of [input,compact])try{fs.unlinkSync(f)}catch{}}
  }
  const port=Number(a[0]);check(Number.isInteger(port)&&port>=1024&&port<=65535,'bad port');
  const c=await connect(port);
  try{
    if(op==='initial'){
      const first=await wait(()=>c.eval(`(()=>{const c=document.querySelector('.viewport3d canvas'),i=document.querySelector('.command-bar__input');return c&&i&&c.width>0&&c.height>0&&{viewport:[c.width,c.height],timeOrigin:performance.timeOrigin,now:performance.now(),paintEntries:performance.getEntriesByType('paint').map(p=>({name:p.name,startTime:p.startTime}))}})()`));
      return first;
    }
    if(op==='instrument'){
      const observer=fs.readFileSync(a[1],'utf8')+'\n'+gpuObserver;
      await c.page.send('Page.enable');
      await c.page.send('Page.addScriptToEvaluateOnNewDocument',{source:observer});
      await c.page.send('Page.reload',{ignoreCache:false});
      return await wait(()=>c.eval(`(()=>{const b=window.b4;return b&&b.firstDraw!==null&&{firstDrawMs:b.firstDraw,navTiming:performance.timeOrigin}})()`));
    }
    if(op==='adapter'){
      const renderer=await c.eval(`(()=>{const r=b4.frame.renderer,gl=r.getContext(),x=gl.getExtension('WEBGL_debug_renderer_info');return {vendor:x?gl.getParameter(x.UNMASKED_VENDOR_WEBGL):gl.getParameter(gl.VENDOR),renderer:x?gl.getParameter(x.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER),unmasked:!!x,canvasWidth:r.domElement.width,canvasHeight:r.domElement.height,pixelRatio:r.getPixelRatio(),devicePixelRatio:window.devicePixelRatio}})()`);
      const g=await gpuInfo(port);return {renderer,...g,...classify(renderer,g.device)};
    }
    if(op==='arm')return c.eval(`b4.armDraw(${Number(a[1])});true`);
    if(op==='draw'){
      return await wait(()=>c.eval(`(()=>{const b=b4;return b.arm?.done&&{draw:b.arm.done,toFullDrawMs:b.arm.done.at-b.arm.start,workerCalls:b.calls}})()`),300000);
    }
    if(op==='orbit'||op==='orbit-gpu'){
      const box=await c.eval(`(()=>{const r=b4.frame.canvas.getBoundingClientRect();return {x:r.x+r.width*.50,y:r.y+r.height*.48,width:r.width,height:r.height,before:b4.pose()}})()`);
      check(box.width>=200&&box.height>=200&&box.before&&!box.before.orthographic,'perspective canvas unavailable');
      const send=(params)=>c.page.send('Input.dispatchMouseEvent',params);
      await send({type:'mouseMoved',x:box.x,y:box.y});
      await c.eval(op==='orbit-gpu'?'hardwareBench.start();b4.startOrbit();true':'b4.startOrbit();true');
      await send({type:'mousePressed',button:'right',buttons:2,clickCount:1,x:box.x,y:box.y});
      let last=[box.x,box.y];
      try{for(let i=1;i<=180;i++){
        const t=i/180;last=[box.x+160*t,box.y+32*Math.sin(t*Math.PI)];
        await send({type:'mouseMoved',button:'right',buttons:2,x:last[0],y:last[1]});await delay(1000/60);
      }}finally{await send({type:'mouseReleased',button:'right',buttons:0,clickCount:1,x:last[0],y:last[1]})}
      const after=await c.eval('b4.pose()'),o=await c.eval('b4.finishOrbit()');
      check(JSON.stringify(box.before)!==JSON.stringify(after),'actual RMB did not move camera');
      check(o.frames.length>=30,'fewer than 30 actual perspective frame intervals');
      const gpuElapsed=op==='orbit-gpu'?await c.eval('hardwareBench.stop()'):null;
      if(gpuElapsed?.samplesMs.length)gpuElapsed.statistics=stats(gpuElapsed.samplesMs);
      return {before:box.before,after,gpuElapsed,rendererCadence:stats(o.frames),cpuSubmit:stats(o.submit),
        drawCalls:stats(o.calls),triangles:stats(o.triangles),lines:stats(o.lines),effectiveDpr:[...new Set(o.effectiveDpr)],
        actualFrameMs:o.frames,actualSubmitMs:o.submit,elapsedMs:o.end-o.start,inputSteps:180,
        inputMethod:'trusted WebView2 CDP mouse events, no camera mutation',timingScope:'actual renderer starts; not ETW presentation'};
    }
    fail('unknown operation '+op);
  }finally{c.page.close()}
}
main().then(x=>console.log(JSON.stringify(x))).catch(e=>{console.error(e.stack||e);process.exitCode=1});
'@
# Pure helper always syntax-checks, including when executed on a Linux pwsh.
if($SelfTest){
 $tmp=Join-Path ([IO.Path]::GetTempPath()) ('tomo-pack12-'+[Guid]::NewGuid()+'.cjs')
 try{[IO.File]::WriteAllText($tmp,$js,(New-Object Text.UTF8Encoding($false)));& node --check $tmp;if($LASTEXITCODE){throw 'embedded JavaScript syntax failure'};& node $tmp self-test;if($LASTEXITCODE){throw 'pure report self-test failed'}}finally{Remove-Item -LiteralPath $tmp -ErrorAction SilentlyContinue}
 return
}
if($env:OS -ne 'Windows_NT' -or ![Environment]::UserInteractive){throw 'Actual interactive Windows is required'}
if([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA'){throw 'Run Windows PowerShell -STA'}
if($Mode -eq 'InstalledRelease' -and !$DedicatedWindowsTestAccount){throw 'Installed release uses the real app-data path: use a dedicated Windows test account, never personal profile'}
if($Counts.Count -ne (@($Counts|Select-Object -Unique)).Count){throw 'duplicate fixture counts'}
$RepoRoot=(Resolve-Path -LiteralPath $RepoRoot).Path
$Exe=(Resolve-Path -LiteralPath $Exe).Path
$NativeHelper=(Resolve-Path -LiteralPath $NativeHelper).Path
$Evidence=[IO.Path]::GetFullPath($Evidence)
if(Test-Path -LiteralPath $Evidence){throw 'Evidence destination already exists'}
$null=New-Item -ItemType Directory -Path $Evidence
# One invocation can create the actual fixed native fixtures in the fresh
# evidence folder. A supplied existing fixture directory stays read-only.
$fixtureProvisioning='provided-read-only'
if([string]::IsNullOrWhiteSpace($FixtureDir)){
 $FixtureDir=Join-Path $Evidence 'fixed-fixtures'
 $generation=& $NativeHelper 'generate' $FixtureDir @Counts
 if($LASTEXITCODE){throw "Native fixed fixture generation failed: $LASTEXITCODE"}
 $generation | Set-Content -LiteralPath (Join-Path $Evidence 'fixture-generation.json') -Encoding UTF8
 $fixtureProvisioning='generated-by-pinned-native-helper'
}
$FixtureDir=(Resolve-Path -LiteralPath $FixtureDir).Path
$nodeScript=Join-Path $Evidence 'cdp-evidence.cjs'
$enc=New-Object Text.UTF8Encoding($false)
[IO.File]::WriteAllText($nodeScript,$js,$enc)
& node --check $nodeScript
if($LASTEXITCODE){throw 'JavaScript syntax failure'}
# Only reuse declarations/helpers, not the smoke's executable main block.
$basePath=Join-Path $RepoRoot '.github/scripts/windows-tauri-smoke-ui.ps1'
$tokens=$errors=$null
$ast=[Management.Automation.Language.Parser]::ParseFile($basePath,[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'Existing Windows native smoke helper parse failed'}
$stmts=@($ast.EndBlock.Statements)
if($stmts[-1] -isnot [Management.Automation.Language.TryStatementAst]){throw 'Unexpected smoke helper layout'}
for($i=0;$i -lt $stmts.Count-1;$i++){. ([ScriptBlock]::Create($stmts[$i].Extent.Text))}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Pack12Window {
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int command);
 [DllImport("user32.dll",SetLastError=true)] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int cx,int cy,uint flags);
}
'@
# Existing smoke helpers use this private unique folder for all explicit copies;
# a genuine Save download may use Downloads, which is handled by unique filename.
$dl=(New-Object -ComObject Shell.Application).NameSpace('shell:Downloads')
if(!$dl -or !(Test-Path -LiteralPath $dl.Self.Path)){throw 'Downloads folder not available'}
$script:downloads=$dl.Self.Path
$observer=Join-Path $RepoRoot 'bench/fixed_architecture_viewport_observer.js'
$manifest=ConvertFrom-Json ([IO.File]::ReadAllText((Join-Path $FixtureDir 'manifest.json')))
if($manifest.schema -ne 'tomo.fixed-architecture-bench/1'){throw 'Wrong fixed native fixture manifest'}
$head=(& git -C $RepoRoot rev-parse HEAD).Trim()
if($LASTEXITCODE){throw 'Cannot pin source Git head'}
$report=[ordered]@{schema='tomo.fixed-architecture.windows-tauri/1';status='incomplete';mode=$Mode;
 buildHead=$head;installedExeSha256=(FileSha256 $Exe);nativeHelperSha256=(FileSha256 $NativeHelper);
 observerSha256=(FileSha256 $observer);manifestSha256=(FileSha256 (Join-Path $FixtureDir 'manifest.json'));fixtureProvisioning=$fixtureProvisioning;
 executableVersion=(Get-Item -LiteralPath $Exe).VersionInfo.ProductVersion;fixtures=@();errors=@();gpuObservations=@();requestedWindowSize=@($WindowWidth,$WindowHeight);
 startupScope='launch to first observable actual canvas (upper bound); first real renderer callback only after instrumented reload; not initial first-draw SLA';
 memoryScope='observed Windows native + WebView2 descendant process private WS/private commit/total WS; not true peak or Linux PSS';
 osCaches='not flushed; fresh private WebView2 profile and process per launch'; presentationScope='render starts, not screen scanout'}
$report.host=@{os=(Get-CimInstance Win32_OperatingSystem|Select-Object Caption,Version,BuildNumber);
 cpu=@(Get-CimInstance Win32_Processor|Select-Object Name,NumberOfCores);
 gpu=@(Get-CimInstance Win32_VideoController|Select-Object Name,DriverVersion,PNPDeviceID)}
$script:sampleJob=$null
$script:currentProfile=$null
$script:port=0
function NodeJson([string[]]$a){
 $res=& node $nodeScript @a
 if($LASTEXITCODE){throw "CDP/native evidence failed: $($a[0])"}
 ConvertFrom-Json ($res -join "`n")
}
function FreshPort {
 $s=New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback,0)
 try{$s.Start();return $s.LocalEndpoint.Port}finally{$s.Stop()}
}
function DescendantPids([int]$root){
 $all=@(Get-CimInstance Win32_Process|Select-Object ProcessId,ParentProcessId)
 $ids=New-Object 'Collections.Generic.HashSet[int]';$null=$ids.Add($root)
 do{$old=$ids.Count;foreach($p in $all){if($ids.Contains([int]$p.ParentProcessId)){$null=$ids.Add([int]$p.ProcessId)}}}while($old -ne $ids.Count)
 return @($ids|ForEach-Object {$_})
}
function AssertOwnedCdp {
 $null=Until 'loopback CDP listener owned by actual installed process tree' 40 {
  $listeners=@(Get-NetTCPConnection -LocalPort $script:port -State Listen -ErrorAction SilentlyContinue)
  if(!$listeners.Count){return}
  $ids=DescendantPids $script:proc.Id
  if(@($listeners|Where-Object {$_.LocalAddress -ne '127.0.0.1' -or $_.OwningProcess -notin $ids}).Count){throw 'CDP owner/address outside isolated actual WebView2 process'}
  return $true
 }
}
function StartSample([string]$tag){
 $sampleFile=Join-Path $Evidence ($tag+'-memory.jsonl')
 $script:sampleJob=Start-Job -ArgumentList $script:proc.Id,$sampleFile -ScriptBlock {
  param($root,$file)
  $enc=New-Object Text.UTF8Encoding($false)
  while(Get-Process -Id $root -ErrorAction SilentlyContinue){
   $all=@(Get-CimInstance Win32_Process|Select-Object ProcessId,ParentProcessId)
   $ids=New-Object 'Collections.Generic.HashSet[int]';$null=$ids.Add([int]$root)
   do{$before=$ids.Count;foreach($p in $all){if($ids.Contains([int]$p.ParentProcessId)){$null=$ids.Add([int]$p.ProcessId)}}}while($ids.Count -ne $before)
   $rows=@(Get-CimInstance Win32_PerfRawData_PerfProc_Process|Where-Object {$ids.Contains([int]$_.IDProcess)}|Select-Object IDProcess,WorkingSet,WorkingSetPrivate,PrivateBytes)
   $r=@{at=[DateTime]::UtcNow.ToString('o');expected=@($ids|ForEach-Object {$_});rows=$rows}
   [IO.File]::AppendAllText($file,(ConvertTo-Json $r -Depth 4 -Compress)+[Environment]::NewLine,$enc)
   Start-Sleep -Milliseconds 500
  }
 }
}
function EndSample {
 if(!$script:sampleJob){return}
 try{Stop-Job $script:sampleJob -ErrorAction SilentlyContinue;Receive-Job $script:sampleJob -ErrorAction Stop|Out-Null}finally{Remove-Job $script:sampleJob -Force;$script:sampleJob=$null}
}
function MemorySummary([string]$tag){
 $f=Join-Path $Evidence ($tag+'-memory.jsonl')
 if(!(Test-Path -LiteralPath $f)){throw 'Missing actual Win32 process memory samples'}
 $samples=@(Get-Content -LiteralPath $f|ForEach-Object {ConvertFrom-Json $_})
 $valid=@($samples|Where-Object {
  $got=@($_.rows|ForEach-Object {[int]$_.IDProcess});$expected=@($_.expected)
  $got.Count -eq $expected.Count -and @($expected|Where-Object {$_ -notin $got}).Count -eq 0
 })
 if(!$valid.Count){throw 'No complete actual process memory samples'}
 $peak=@{}
 foreach($k in @('WorkingSet','WorkingSetPrivate','PrivateBytes')){
  $totals=@($valid|ForEach-Object {($_.rows|Measure-Object -Property $k -Sum).Sum})
  $peak[$k]=($totals|Measure-Object -Maximum).Maximum
 }
 return @{sampleCount=$samples.Count;completeSamples=$valid.Count;observedPeakBytes=$peak;rawFile=$f;nominalSleepMs=500;notContinuousPeak=$true}
}
function BenchLaunch([string]$tag){
 $script:currentProfile=Join-Path ([IO.Path]::GetTempPath()) ('tomoai-ui-smoke-'+[Guid]::NewGuid().ToString('N'))
 $null=New-Item -ItemType Directory -Path (Join-Path $script:currentProfile 'webview')
 $script:port=FreshPort
 # Child env only; restore parent's values in finally below. Every profile unique.
 $env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $script:currentProfile 'webview'
 $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=$null
 $env:TOMOAI_DESKTOP_TEST_APPDATA=$null
 $env:TOMOAI_DESKTOP_TEST_CDP_PORT=$null
 if($Mode -eq 'DebugIsolated'){
  $env:TOMOAI_DESKTOP_TEST_APPDATA=$script:currentProfile
  $env:TOMOAI_DESKTOP_TEST_CDP_PORT=[string]$script:port
 }else{
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-address=127.0.0.1 --remote-debugging-port=$script:port"
 }
 $sw=[Diagnostics.Stopwatch]::StartNew();Launch
 # Resize only this benchmark-owned window, never change system DPI/display.
 $null=[Pack12Window]::ShowWindow($script:hwnd,9)
 if(![Pack12Window]::SetWindowPos($script:hwnd,[IntPtr]::Zero,0,0,$WindowWidth,$WindowHeight,0x0016)){throw 'Cannot set actual isolated benchmark window size'}
 AssertOwnedCdp
 $initial=NodeJson @('initial',[string]$script:port)
 $startup=$sw.Elapsed.TotalMilliseconds
 StartSample $tag
 $instrumented=NodeJson @('instrument',[string]$script:port,$observer)
 $gpu=NodeJson @('adapter',[string]$script:port)
 $report.gpuObservations+=@(@{tag=$tag;hardwareCandidate=$gpu.hardwareCandidate;renderer=$gpu.renderer;feature=$gpu.webglFeatureStatus})
 # Retain measurements on a software or unverifiable adapter, but never mark
 # them as hardware evidence. This distinguishes diagnostic runs from the SLA.
 return @{launchToCanvasObservedMs=$startup;initial=$initial;instrumentedReload=$instrumented;adapter=$gpu;windowBounds=[SmokeWindow]::Bounds($script:hwnd);pid=$script:proc.Id;isolatedProfile=$script:currentProfile}
}
function BenchClose([string]$tag){
 try{CloseReal}finally{EndSample}
 return MemorySummary $tag
}
function BenchOpen([string]$file,[int]$n){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 OpenFile $file
 $pattern='Opened project.*\('+[regex]::Escape([IO.Path]::GetFileName($file))+'\)'
 $null=Until 'actual opened project log' 300 {
  $el=[Windows.Automation.AutomationElement]::FromHandle($script:hwnd)
  $texts=$el.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
  foreach($x in $texts){if($x.Current.Name -match $pattern){EventRow 'ui-status' $x.Current.Name;return $true}}
 }
 $nativeOpenMs=$sw.Elapsed.TotalMilliseconds
 # Arm after the actual open log: must witness fitted native model in this new
 # document, never a pre-existing same-count frame before the Open command.
 $null=NodeJson @('arm',[string]$script:port,[string]$n)
 Command 'Perspective';Command 'ZoomExtents'
 $draw=NodeJson @('draw',[string]$script:port)
 if($draw.draw.drawnCount -ne $n){throw 'Native source draw count mismatch'}
 return @{actualOpenToReceiptWallMs=$sw.Elapsed.TotalMilliseconds;nativeOpenLogObservedMs=$nativeOpenMs;draw=$draw}
}
function BenchSave([string]$tag){
 # Actual Save dialog/download. Do not repeatedly parse a 100+ MiB JSON
 # archive inside the timed loop. Strict native replay is measured separately.
 $unique='tomo-pack12-'+[Guid]::NewGuid().ToString('N')+'.tomo'
 $external=Join-Path $script:downloads $unique
 $dest=Join-Path $Evidence ($tag+'.tomo')
 if((Test-Path -LiteralPath $external) -or (Test-Path -LiteralPath $dest)){throw 'Save destination exists'}
 $script:handled=$false
 $script:stablePath=$null;$script:stableLength=-1;$script:stableTime=[DateTime]::MinValue
 $sw=[Diagnostics.Stopwatch]::StartNew()
 Command ('Save File='+$unique)
 $from=Until 'native Save dialog or completed visible output file' 300 {
  foreach($candidate in @($external,$dest)){
   if(Test-Path -LiteralPath $candidate){
    try{
     $stream=[IO.File]::Open($candidate,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
     try{$len=$stream.Length}finally{$stream.Dispose()}
     if($len -gt 0){
      if($script:stablePath -eq $candidate -and $script:stableLength -eq $len){
       if(([DateTime]::UtcNow-$script:stableTime).TotalMilliseconds -ge 500){return $candidate}
      }else{$script:stablePath=$candidate;$script:stableLength=$len;$script:stableTime=[DateTime]::UtcNow}
     }
    }catch [IO.IOException] {}
   }
  }
  $h=[SmokeWindow]::GetForegroundWindow()
  if(!$script:handled -and (OurDialog $h)){
   $dlg=[Windows.Automation.AutomationElement]::FromHandle($h)
   if($dlg.Current.ClassName -eq '#32770' -and $dlg.Current.Name -match 'Save As|\u53e6\u5b58\u4e3a'){
    EnterFileDialogPath $h $dest
    $script:handled=$true;EventRow 'save-dialog' $tag
   }
  }
 }
 $wall=$sw.Elapsed.TotalMilliseconds
 # The normal download may be in Downloads; copy only our unique output.
 # This copy and checksum are outside the timed native Save path.
 if($from -ne $dest){Copy-Item -LiteralPath $from -Destination $dest}
 $digest=FileSha256 $dest
 if($from -ne $dest){
  if((FileSha256 $from) -ne $digest){throw 'Native saved/download copy mismatch'}
  Remove-Item -LiteralPath $from
 }
 EventRow 'saved-file' @{name=$tag;file=$dest;size=(Get-Item -LiteralPath $dest).Length;sha256=$digest}
 return @{wallMs=$wall;file=$dest;bytes=(Get-Item -LiteralPath $dest).Length;sha256=$digest;
  scope='normal native Save to exclusive readable stable file; includes 500ms stable observation interval; excludes evidence copy, SHA and strict replay'}
}
$envNames=@('WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS','TOMOAI_DESKTOP_TEST_APPDATA','TOMOAI_DESKTOP_TEST_CDP_PORT')
$oldEnv=@{};foreach($name in $envNames){$oldEnv[$name]=[Environment]::GetEnvironmentVariable($name,'Process')}
function WriteReport {
 $f=Join-Path $Evidence 'windows-tauri-benchmark.json';$tmp=$f+'.tmp'
 [IO.File]::WriteAllText($tmp,(ConvertTo-Json $report -Depth 50),$enc)
 Move-Item -LiteralPath $tmp -Destination $f -Force
}
try{
 # Do not attach to pre-existing user instances. Only launch our new process.
 if(@(Get-CimInstance Win32_Process|Where-Object {$_.ExecutablePath -eq $Exe}).Count){throw 'Close the existing tested executable yourself before isolated launch'}
 $templateTag='template';$report.templateLaunch=BenchLaunch $templateTag
 Command 'Box Width=1m Depth=1m Height=1m'
 WaitStatus 'actual template box committed' 'Created exact Box\.'
 $template=BenchSave $templateTag;$report.templateMemory=BenchClose $templateTag
 foreach($n in $Counts){
  $f=@($manifest.fixtures|Where-Object {$_.count -eq $n})
  if($f.Count -ne 1){throw "Missing or ambiguous fixed fixture $n"}
  $f=$f[0];$src=Join-Path $FixtureDir $f.file
  if((Get-Item -LiteralPath $src).Length -ne $f.checkpointBytes -or (FileSha256 $src) -ne $f.checkpointSha256){throw 'Native fixture bytes changed'}
  $project=Join-Path $Evidence ("building-$n.tomo")
  $envelope=NodeJson @('envelope',$template.file,$src,$project,[string]$f.revision,$f.checkpointSha256)
  $tier=[ordered]@{count=$n;fixture=$f.checkpointSha256;envelope=$envelope;runs=@()};$report.fixtures+=@($tier)
  for($i=1;$i -le $Repeats;$i++){
   $tag="b$n-r$i";$row=[ordered]@{repeat=$i};$tier.runs+=@($row)
   $row.launch=BenchLaunch $tag
   $attemptSource=Join-Path $Evidence ($tag+'-source.tomo')
   Copy-Item -LiteralPath $project -Destination $attemptSource
   $row.load=BenchOpen $attemptSource $n
   $row.orbit=NodeJson @('orbit',[string]$script:port)
   $row.gpuOrbitDiagnostic=NodeJson @('orbit-gpu',[string]$script:port)
   $row.save=BenchSave $tag
   $row.memory=BenchClose $tag
   $row.saveProof=NodeJson @('verify',$row.save.file,$NativeHelper,[string]$f.revision,[string]$f.checkpointBytes,$f.checkpointSha256)
   $coldTag=$tag+'-cold';$row.coldLaunch=BenchLaunch $coldTag
   $row.coldLoad=BenchOpen $row.save.file $n
   $row.coldSave=BenchSave $coldTag
   $row.coldMemory=BenchClose $coldTag
   $row.coldProof=NodeJson @('verify',$row.coldSave.file,$NativeHelper,[string]$f.revision,[string]$f.checkpointBytes,$f.checkpointSha256)
   Remove-Item -LiteralPath $attemptSource
   WriteReport
  }
 }
 $report.status=if(@($report.gpuObservations|Where-Object {!$_.hardwareCandidate}).Count -eq 0 -and $report.gpuObservations.Count -gt 0){'hardware-evidence-collected'}else{'non-hardware-or-unverified-evidence-collected'}
 # No automatic SLA/roadmap certification; startup is bounded, render cadence is not presentation.
}catch{
 $report.errors+=@($_.Exception.Message);throw
}finally{
 try{if($script:proc -and !$script:proc.HasExited){$null=$script:proc.CloseMainWindow();$null=$script:proc.WaitForExit(12000)}}finally{
  EndSample
  foreach($name in $envNames){[Environment]::SetEnvironmentVariable($name,$oldEnv[$name],'Process')}
  WriteReport
  $summaryPath=Join-Path $Evidence 'windows-tauri-benchmark-summary.json'
  $markdownPath=Join-Path $Evidence 'windows-tauri-benchmark.md'
  try{
   $derived=NodeJson @('reports',(Join-Path $Evidence 'windows-tauri-benchmark.json'),$summaryPath,$markdownPath)
   EventRow 'derived-reports' $derived
  }catch{Write-Warning ('Derived report unavailable, raw receipt preserved: '+$_.Exception.Message)}
 }
}
