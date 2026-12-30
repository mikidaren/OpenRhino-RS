// One actual native and one actual WASM production session per fixed fixture.
// The WASM process exits before its checkpoint receives independent native
// strict topology validation, so its linear memory is not retained then.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
import {performance} from 'node:perf_hooks';

const here=fileURLToPath(import.meta.url);
const documentId='fixed-architecture-parity';
const write=(p,value)=>fs.writeFileSync(p,JSON.stringify(value,null,2)+'\n',{flag:'wx'});
const read=p=>JSON.parse(fs.readFileSync(p,'utf8'));

function archiveText(p) {
    const raw=fs.readFileSync(p,'utf8');
    if(/^\s*\{\s*"schema"\s*:\s*"tomo\.session-history\//.test(raw)) return raw;
    const envelope=JSON.parse(raw);
    assert.equal(typeof envelope.kernelCheckpoint,'string');
    return envelope.kernelCheckpoint;
}

async function sha(p) {
    const hash=createHash('sha256');
    for await(const part of fs.createReadStream(p)) hash.update(part);
    return hash.digest('hex');
}
async function fileReceipt(p) {
    return {bytes:fs.statSync(p).size,sha256:await sha(p)};
}

function wasmWitness(glue,input,out) {
    fs.mkdirSync(out);
    const wasm=createRequire(import.meta.url)(path.resolve(glue));
    assert.equal(typeof wasm.session_command_v2,'function');
    const wireMs={};
    let revision;
    function rpc(field,op,extra={},expected=true) {
        const encoded=JSON.stringify({protocolVersion:2,documentId,op,...(expected?{expectedRevision:revision}:{}),...extra});
        const start=performance.now();
        const raw=wasm.session_command_v2(encoded);
        wireMs[field]=performance.now()-start;
        const reply=JSON.parse(raw);
        assert.equal(reply.ok,true,JSON.stringify(reply.error));
        return reply;
    }
    const opened=rpc('stageOpen','stage_open',{archive:archiveText(input)},false);
    revision=opened.revision;
    global.gc?.();
    const observed=rpc('inspectMassProperties','inspect_mass_properties');
    assert.equal(observed.revision,revision);
    assert.equal(observed.result.report.schema,'tomo.quantities/1');
    write(path.join(out,'quantities.json'),observed.result.report);
    delete observed.result.report;
    global.gc?.();
    const saved=rpc('checkpoint','checkpoint');
    assert.equal(saved.revision,revision);
    fs.writeFileSync(path.join(out,'archive.json'),saved.result.archive,{flag:'wx'});
    delete saved.result.archive;
    global.gc?.();
    rpc('close','close');
    write(path.join(out,'timings.json'),{revision,wireMs,peakProcessRssKiB:process.resourceUsage().maxRSS,
        clock:'WASM session_command_v2 wall time, excluding file I/O and envelope JSON encoding/decoding'});
}

function checkedSpawn(binary,args) {
    const t=performance.now();
    const result=spawnSync(binary,args,{stdio:'inherit'});
    if(result.error) throw result.error;
    assert.equal(result.status,0,`failed ${binary} ${args.join(' ')} signal=${result.signal}`);
    return performance.now()-t;
}

function byEntity(rows,count,label) {
    assert.equal(rows.length,count,label);
    const result=new Map(rows.map(row=>[row.entityId,row]));
    assert.equal(result.size,count,`${label} duplicate entity identity`);
    return result;
}

// Exact integer counts and IDs are always compared literally. Floating-point
// geometry metrics use the engineering floor 1 nm (or corresponding SI unit)
// plus 8 ULP-scale rounding, never a loose percentage of the building value.
// Report observed max absolute difference and exact number count explicitly.
const comparisons={nativeWasm:{numbers:0,exactNumbers:0,maxAbs:0},fixture:{numbers:0,exactNumbers:0,maxAbs:0}};
function finiteNear(a,b,key,scope) {
    assert(Number.isFinite(a)&&Number.isFinite(b),`non-finite ${key}`);
    const delta=Math.abs(a-b);
    const ledger=comparisons[scope];
    ledger.numbers++;
    if(a===b) ledger.exactNumbers++;
    ledger.maxAbs=Math.max(delta,ledger.maxAbs);
    const bound=1e-9+8*Number.EPSILON*Math.max(Math.abs(a),Math.abs(b));
    assert(delta<=bound,`${key}: ${a} != ${b} (delta ${delta}, bound ${bound})`);
}
function compare(a,b,key,scope='nativeWasm') {
    if(typeof a==='number'||typeof b==='number') {
        assert.equal(typeof a,typeof b,key);
        if(Number.isSafeInteger(a)&&Number.isSafeInteger(b)) assert.equal(a,b,key);
        finiteNear(a,b,key,scope); return;
    }
    if(a===null||b===null||typeof a!=='object'||typeof b!=='object') {
        assert.equal(a,b,key); return;
    }
    assert.equal(Array.isArray(a),Array.isArray(b),key);
    if(Array.isArray(a)) {
        assert.equal(a.length,b.length,key);
        a.forEach((v,i)=>compare(v,b[i],`${key}[${i}]`,scope));
        return;
    }
    assert.deepEqual(Object.keys(a).sort(),Object.keys(b).sort(),key);
    for(const k of Object.keys(a)) compare(a[k],b[k],`${key}.${k}`,scope);
}

async function run(native,glue,input,out,countString) {
    const n=Number(countString);
    assert([200,1500,10000].includes(n),'pass one fixed fixture count: 200, 1500, 10000');
    fs.mkdirSync(out);
    const manifestPath=path.join(path.dirname(input),'manifest.json');
    const m=read(manifestPath).fixtures.find(f=>f.count===n);
    assert(m,`no fixed fixture ${n} in ${manifestPath}`);
    assert.equal(path.basename(input),m.file);
    const inputReceipt=await fileReceipt(input);
    assert.equal(inputReceipt.sha256,m.checkpointSha256,'native source checkpoint SHA');
    assert.equal(inputReceipt.bytes,m.checkpointBytes,'native source checkpoint bytes');

    const nativeDir=path.join(out,'native');
    const wasmDir=path.join(out,'wasm');
    const nativeWitnessMs=checkedSpawn(native,['witness',input,nativeDir]);
    const nativeArchive=path.join(nativeDir,'archive.json');
    const nativeTopoFile=path.join(nativeDir,'topology.json');
    const nativeTopologyMs=checkedSpawn(native,['topology',nativeArchive,nativeTopoFile]);
    const wasmWitnessMs=checkedSpawn(process.execPath,['--max-old-space-size=4096','--expose-gc',here,'--wasm',glue,input,wasmDir]);
    const wasmArchive=path.join(wasmDir,'archive.json');
    const wasmTopoFile=path.join(wasmDir,'topology.json');
    // Both strict imports are of the actual cold output, not a reconstructed
    // model or a count of old historical snapshots.
    const wasmTopologyMs=checkedSpawn(native,['topology',wasmArchive,wasmTopoFile]);
    const [na,wa]=await Promise.all([fileReceipt(nativeArchive),fileReceipt(wasmArchive)]);
    assert.deepEqual(wa,na,'complete native vs WASM checkpoint mismatch');
    // An explicitly compact input may canonically save as a legacy archive.
    // Compare complete actual native/wasm bytes and independently recompute
    // the strict compact source representation from each returned archive.

    const nativeTopology=read(nativeTopoFile);
    const wasmTopology=read(wasmTopoFile);
    assert.deepEqual(wasmTopology,nativeTopology,'strict live native topology and coordinate probe differs');
    assert.equal(nativeTopology.bodyCount,n);
    assert.equal(nativeTopology.compactCheckpointSha256,inputReceipt.sha256,'full compact source history changed');
    assert.equal(nativeTopology.compactCheckpointBytes,inputReceipt.bytes,'full compact source bytes changed');
    assert.equal(nativeTopology.revision,m.revision);
    assert.deepEqual([nativeTopology.undoDepth,nativeTopology.redoDepth],m.historyDepths);
    const fixture=read(path.join(path.dirname(input),m.measurementsFile));
    const sourceRows=byEntity(fixture.rows,n,'fixture rows');
    const topologyRows=byEntity(nativeTopology.rows,n,'native topology rows');
    assert.deepEqual([...topologyRows.keys()].sort(),[...m.bodyIds].sort());
    for(const [key,expected] of sourceRows) {
        const observed=topologyRows.get(key); assert(observed,key);
        for(const dim of ['vertices','edges','faces','shells']) assert.equal(observed[dim],expected[dim],key);
        compare(observed.volumeM3,expected.volumeM3,key+'.volumeM3','fixture');
        compare(observed.areaM2,expected.areaM2,key+'.areaM2','fixture');
        compare(observed.boundsM,expected.boundsM,key+'.boundsM','fixture');
        compare(observed.verticesWorldM.map(v=>v.positionM),expected.keyCoordinatesM,key+'.worldVertices','fixture');
        assert.equal(new Set(observed.verticesWorldM.map(v=>v.id)).size,observed.vertices,key);
    }
    for(const dim of ['vertices','edges','faces','shells']) assert.equal(nativeTopology.totals[dim],m.topology[dim]);
    compare(nativeTopology.totals.volumeM3,m.volumeM3,'native topology total volume','fixture');
    compare(nativeTopology.totals.areaM2,m.areaM2,'native topology total area','fixture');
    compare(nativeTopology.totals.boundsM,m.boundsM,'native topology total bounds','fixture');

    const nativeReport=read(path.join(nativeDir,'quantities.json'));
    const wasmReport=read(path.join(wasmDir,'quantities.json'));
    assert.equal(nativeReport.rootCount,n);
    assert.equal(nativeReport.leafCount,n);
    assert.equal(nativeReport.revision,m.revision);
    assert.deepEqual(nativeReport.skipped,[]);
    for(const metric of ['areaM2','volumeM3'])
        assert.deepEqual(nativeReport.coverage[metric],{available:n,unavailable:0,notApplicable:0});
    const nativeQuantity=byEntity(nativeReport.rows,n,'native quantity rows');
    const wasmQuantity=byEntity(wasmReport.rows,n,'WASM quantity rows');
    assert.deepEqual([...nativeQuantity.keys()].sort(),[...topologyRows.keys()].sort());
    assert.deepEqual([...wasmQuantity.keys()].sort(),[...topologyRows.keys()].sort());

    // Every physical occurrence's actual SI area, volume, centroid and all
    // authored IDs/properties must agree. Use identity order even if the JSON
    // traversal order ever changes in the product.
    for(const [key,a] of nativeQuantity) {
        const b=wasmQuantity.get(key);
        compare(a,b,key);
        const expected=sourceRows.get(key);
        for(const metric of ['areaM2','volumeM3']) {
            assert(a.metrics[metric].value>0,key+' metric');
            compare(a.metrics[metric].value,expected[metric],key+'.'+metric,'fixture');
        }
        assert.equal(a.metrics.centroidM.length,3,key);
        assert(a.metrics.centroidM.every(Number.isFinite),key);
    }
    const otherFields=object=>Object.fromEntries(Object.entries(object).filter(([key])=>key!=='rows'));
    compare(otherFields(nativeReport),otherFields(wasmReport),'full report metadata');
    compare(nativeReport.totals.volumeM3.value,m.volumeM3,'native report total volume','fixture');
    compare(nativeReport.totals.areaM2.value,m.areaM2,'native report total area','fixture');
    const samples=[0,Math.floor(n/2),n-1].map(i=>{
        const row=nativeTopology.rows[i];
        return {entityId:row.entityId,centroidM:nativeQuantity.get(row.entityId).metrics.centroidM,
            boundsM:row.boundsM,verticesWorldM:row.verticesWorldM};
    });
    const receipt={
        schema:'tomo.fixed-architecture.native-wasm-parity/1',count:n,source:inputReceipt,
        nativeExecutable:await fileReceipt(native),wasmGlue:await fileReceipt(glue),
        wasmBinary:await fileReceipt(path.join(path.dirname(glue),path.basename(glue,'.js')+'_bg.wasm')),
        archiveNative:na,archiveWasm:wa,checkpointByteExact:true,
        compactSourceByteExact:true,canonicalArchiveEqualsSource:na.sha256===inputReceipt.sha256,
        topologyNative:await fileReceipt(nativeTopoFile),topologyWasm:await fileReceipt(wasmTopoFile),
        quantityNative:await fileReceipt(path.join(nativeDir,'quantities.json')),
        quantityWasm:await fileReceipt(path.join(wasmDir,'quantities.json')),
        topologyStrictIdentical:true,perEntityQuantitiesVerified:n,perEntityWorldVerticesVerified:nativeTopology.totals.vertices,
        sourceHistory:{revision:nativeTopology.revision,undoDepth:nativeTopology.undoDepth,redoDepth:nativeTopology.redoDepth},
        graph:nativeTopology.graph,topologyAndPhysicalTotals:nativeTopology.totals,
        quantityTotals:nativeReport.totals,coverage:nativeReport.coverage,samples,
        comparisons,tolerance:'absolute 1e-9 SI plus 8 * f64 epsilon * max magnitude; IDs/counts exact',
        native:read(path.join(nativeDir,'timings.json')),wasm:read(path.join(wasmDir,'timings.json')),
        processWallMs:{nativeWitness:nativeWitnessMs,wasmWitness:wasmWitnessMs,nativeTopology:nativeTopologyMs,wasmArchiveStrictTopology:wasmTopologyMs},
        scope:'actual product native/WASM session wire, full flat physical model, strict checkpoint re-import for topology; not a hardware viewport performance claim'
    };
    write(path.join(out,'parity.json'),receipt);
    console.log(JSON.stringify({count:n,checkpointByteExact:true,quantityRows:n,physicalVertices:nativeTopology.totals.vertices,
        volumeM3:nativeReport.totals.volumeM3.value,areaM2:nativeReport.totals.areaM2.value,comparisons,processWallMs:receipt.processWallMs}));
}

const args=process.argv.slice(2).map((value,index)=>index===0&&value==='--wasm'?value:path.resolve(value));
if(process.argv[2]==='--wasm') {
    assert.equal(args.length,4);
    wasmWitness(args[1],args[2],args[3]);
} else {
    assert.equal(args.length,5,'usage: parity.mjs NATIVE_BINARY WASM_GLUE BUILDING_JSON NEW_OUT_DIR COUNT');
    await run(...args.slice(0,4),process.argv[6]);
}
