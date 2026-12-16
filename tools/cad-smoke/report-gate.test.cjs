const {test}=require("node:test");
const assert=require("node:assert/strict");
const {validate,mutationReceipt}=require("./report-gate.cjs");
const snap=(meshes,curves)=>({meshCount:meshes,curveCount:curves,unexpectedCount:0,missingCount:0});
const h="a".repeat(64);
const sample=(source,size)=>({
  status:"observed",source,size,baselineSha:"a".repeat(40),scope:"supported-subset",
  provenance:"source-measurement",firstFrame:snap(2,1),steadyFrame:snap(2,1),savedVisible:snap(2,1),
  renderTrace:{sampledFrames:24,badFrames:0,windowMs:1000},outboundRequests:0,modelUsage:{kind:"local",input:0,output:0,total:0},
  mutation:mutationReceipt({before:h,preview:h,committed:"b".repeat(64),undo:h,reopened:"b".repeat(64)})
});
const fixture=()=>({schema:1,claim:"supported-subset",cases:[sample("synthetic","small"),sample("synthetic","large"),sample("real","small"),sample("real","large")]});
test("valid independent acceptance preserves four matrix cells",()=>assert.deepEqual(validate(fixture()),{cases:4,realCases:2}));
test("a verified export does not waive first-frame flash",()=>{
 const j=fixture();j.cases[0].firstFrame.unexpectedCount=1;assert.throws(()=>validate(j),/firstFrame/);
});
test("transient empty/backfilled frames are not a pass",()=>{
 const j=fixture();j.cases[0].firstFrame={...snap(0,0),missingCount:3};assert.throws(()=>validate(j),/firstFrame/);
});
test("synthetic evidence cannot drive a full or real claim",()=>{
 const j=fixture();j.cases.pop();assert.throws(()=>validate(j),/real\/large/);
 j.claim="complete-building";assert.throws(()=>validate(j),/claim/);
});
test("unknown usage is not zero and an erroneous local count is rejected",()=>{
 const j=fixture();j.cases[0].modelUsage={kind:"unreported",input:null,output:null,total:null};assert.doesNotThrow(()=>validate(j));
 j.cases[0].modelUsage={kind:"unreported",input:0,output:0,total:0};assert.throws(()=>validate(j),/modelUsage/);
});
test("no egress; no private metadata; no unsupported authority",()=>{
 const j=fixture();j.cases[0].outboundRequests=1;assert.throws(()=>validate(j),/outboundRequests/);
 j.cases[0].outboundRequests=0;j.cases[0].fileName="not publishable";assert.throws(()=>validate(j),/unexpected/);
 delete j.cases[0].fileName;j.cases[0].provenance="inferred";assert.throws(()=>validate(j),/provenance/);
});
test("corrupted/non-editing undo receipt fails",()=>{
 const j=fixture();j.cases[3].mutation.undoRestored=false;assert.throws(()=>validate(j),/mutation/);
});
test("steady correct state does not excuse an intermediate flash",()=>{
 const j=fixture();j.cases[2].renderTrace.badFrames=1;assert.throws(()=>validate(j),/renderTrace/);
});
test("mixed builds cannot pass a shared inspection gate",()=>{
 const j=fixture();j.cases[1].baselineSha="b".repeat(40);assert.throws(()=>validate(j),/mixed builds/);
});
test("an infrastructure failure cannot be accepted as a good case",()=>{
 const j=fixture();j.cases[3].status="infrastructure-inconclusive";assert.throws(()=>validate(j),/infrastructure\/inconclusive/);
});
test("the common report never accepts private mutation digests",()=>{
 const j=fixture();j.cases[0].mutation.before=h;assert.throws(()=>validate(j),/unexpected/);
 assert.equal(mutationReceipt({before:h,preview:h,committed:"b".repeat(64),undo:"b".repeat(64),reopened:"b".repeat(64)}).undoRestored,false);
});
