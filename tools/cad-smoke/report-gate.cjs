#!/usr/bin/env node
"use strict";

const {readFileSync,statSync}=require("node:fs");
const cells=["synthetic/small","synthetic/large","real/small","real/large"];
const sha256=/^[a-f0-9]{64}$/;
const sha1=/^[a-f0-9]{40}$/;
function fail(path,rule) {throw Error(path+": "+rule);}
function record(path,v,keys) {
  if (!v || typeof v!=="object" || Array.isArray(v)) fail(path,"expected an object");
  for (const k of Object.keys(v)) if (!keys.includes(k)) fail(path,"unexpected field");
  for (const k of keys) if (!Object.hasOwn(v,k)) fail(path,"missing "+k);
}
function count(v) {return Number.isSafeInteger(v) && v>=0;}
function oneOf(path,v,allowed) {if (!allowed.includes(v)) fail(path,"unsupported value");}
function digest(path,v,re) {if (typeof v!=="string" || !re.test(v)) fail(path,"invalid digest");}

function frame(path,f) {
  const keys=["meshCount","curveCount","unexpectedCount","missingCount"];
  record(path,f,keys);
  if (keys.some(k=>!count(f[k])) || f.unexpectedCount || f.missingCount)
    fail(path,"visible IDs disagree with expected IDs");
  if (f.meshCount===0 && f.curveCount===0) fail(path,"empty tracked model");
}

function usage(path,u) {
  record(path,u,["kind","input","output","total"]);
  oneOf(path,u.kind,["local","provider","unreported"]);
  const v=[u.input,u.output,u.total];
  if (u.kind==="local" && !v.every(n=>n===0)) fail(path,"local must be measured zero");
  if (u.kind==="provider" && (!v.some(count) || !v.every(n=>n===null || count(n))))
    fail(path,"provider must report at least one measured count");
  if (u.kind==="unreported" && !v.every(n=>n===null)) fail(path,"unreported must be null");
}

/** Derive only relation bits in the private runner; discard all private digests. */
function mutationReceipt(frameDigests) {
  const keys=["before","preview","committed","undo","reopened"];
  record("mutation private",frameDigests,keys);
  for (const k of keys) digest("mutation private",frameDigests[k],sha256);
  const {before,preview,committed,undo,reopened}=frameDigests;
  return {previewUnchanged:before===preview,committedChange:before!==committed,
    undoRestored:before===undo,reopenPreserved:committed===reopened};
}

function mutation(path,m) {
  const keys=["previewUnchanged","committedChange","undoRestored","reopenPreserved"];
  record(path,m,keys);
  if (keys.some(k=>m[k]!==true))
    fail(path,"preview must not write, a committed edit must differ and survive reopen, and Undo must restore the original");
}

function validate(j) {
  record("report",j,["schema","claim","cases"]);
  if (j.schema!==1) fail("schema","unsupported version");
  oneOf("claim",j.claim,["supported-subset"]);
  if (!Array.isArray(j.cases) || j.cases.length>16) fail("cases","expected up to 16 cases");
  const seen=new Set();
  let realCases=0,baseline=null;
  for (const [i,c] of j.cases.entries()) {
    const path="cases["+i+"]";
    record(path,c,["status","source","size","baselineSha","scope","provenance","firstFrame","steadyFrame","savedVisible","renderTrace","outboundRequests","modelUsage","mutation"]);
    oneOf(path+".status",c.status,["observed","infrastructure-inconclusive"]);
    if (c.status==="infrastructure-inconclusive") fail(path+".status","infrastructure/inconclusive, retry in isolation");
    oneOf(path+".source",c.source,["synthetic","real"]);
    oneOf(path+".size",c.size,["small","large"]);
    oneOf(path+".scope",c.scope,[j.claim]);
    oneOf(path+".provenance",c.provenance,["source-measurement"]);
    digest(path+".baselineSha",c.baselineSha,sha1);
    baseline??=c.baselineSha;
    if (c.baselineSha!==baseline) fail(path+".baselineSha","mixed builds");
    for (const k of ["firstFrame","steadyFrame","savedVisible"]) frame(path+"."+k,c[k]);
    for (const k of ["steadyFrame","savedVisible"])
      for (const n of ["meshCount","curveCount"]) if (c[k][n]!==c.firstFrame[n]) fail(path+"."+k,"visible counts drifted");
    const t=c.renderTrace;
    record(path+".renderTrace",t,["sampledFrames","badFrames","windowMs"]);
    if (!count(t.sampledFrames) || t.sampledFrames<2 || t.badFrames!==0 || !count(t.windowMs) || t.windowMs<500)
      fail(path+".renderTrace","need continuous open-to-steady observation with zero bad frames");
    if (c.outboundRequests!==0) fail(path+".outboundRequests","offline CAD gate requires zero requests");
    usage(path+".modelUsage",c.modelUsage);
    mutation(path+".mutation",c.mutation);
    seen.add(c.source+"/"+c.size);if (c.source==="real") realCases++;
  }
  for (const cell of cells) if (!seen.has(cell)) fail("cases","missing "+cell);
  return {cases:j.cases.length,realCases};
}

if (require.main===module) {
  try {
    const file=process.argv[2];
    if (!file || process.argv.length!==3 || statSync(file).size>65536)
      throw Error("usage: node tools/cad-smoke/report-gate.cjs <private-report.json> (64 KiB limit)");
    const out=validate(JSON.parse(readFileSync(file,"utf8")));
    console.log(JSON.stringify({status:"pass",...out}));
  } catch(e) {
    // Native/JSON exceptions may contain private file paths or source text.
    const msg=/^(?:report|schema|claim|cases|usage)[.:\[]/.test(e.message)?e.message:"invalid report file";
    console.error("CAD inspection gate failed: "+msg);
    process.exitCode=1;
  }
}
module.exports={validate,mutationReceipt};
