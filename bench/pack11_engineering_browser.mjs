#!/usr/bin/env node
/**
 * Pack11 real Chromium + actual native Rust host engineering acceptance.
 * Run the integrated production desktop frontend dist on a local HTTP URL.
 * ONLY the Tauri invoke transport is replaced by a stdio test relay; no domain
 * response, geometry, renderer, persistence, approvals or release is mocked.
 * This is not an installed Windows/Tauri WebView2 hardware claim.
 *
 * node bench/pack11_engineering_browser.mjs --url http://127.0.0.1:4185/ \
 *   --native-test /path/to/actual-tomo_desktop_lib-test --out /new/evidence
 */
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {createRequire} from "node:module";
import {existsSync, mkdirSync, readFileSync, writeFileSync} from "node:fs";
import {resolve,join} from "node:path";
import {performance} from "node:perf_hooks";
import {startEngineeringHost,connectEngineeringBrowser} from "./native-engineering-relay.mjs";

const require=createRequire(import.meta.url);
const TIMEOUT=120000;
const pause=ms=>new Promise(r=>setTimeout(r,ms));
const hash=value=>typeof value==="string"&&/^[a-f0-9]{64}$/.test(value);
const sameSet=(a,b)=>assert.deepEqual([...a].sort(),[...b].sort());
const identity=path=>{const bytes=readFileSync(path);return {bytes:bytes.length,sha256:createHash("sha256").update(bytes).digest("hex")};};
const nativeKernel=row=>{
  const obj=typeof row?.result==="string"?JSON.parse(row.result):row?.result;
  assert(row?.ok&&obj?.ok===true,"Actual native kernel receipt was not successful");
  return obj;
};
const request=row=>row?.command==="kernel_session_command_v2"?JSON.parse(row.args.request):null;

function parseArgs(argv) {
  if(argv.includes("--help")||argv.includes("-h")){
    console.log("Usage: node pack11_engineering_browser.mjs --url URL --native-test EXECUTABLE --out NEW_DIR [--chromium /usr/bin/chromium]");return null;
  }
  const args={chromium:process.env.CHROMIUM_PATH||"/usr/bin/chromium"};
  for(let i=0;i<argv.length;i+=2){
    assert(["--url","--native-test","--out","--chromium"].includes(argv[i]),"unknown argument "+argv[i]);
    assert(argv[i+1],"missing argument value "+argv[i]);args[argv[i].slice(2)]=argv[i+1];
  }
  assert(args.url&&args["native-test"]&&args.out,"--url, --native-test and --out required");
  const u=new URL(args.url);
  assert(["http:","https:"].includes(u.protocol)&&["127.0.0.1","localhost","[::1]"].includes(u.hostname),"Use the locally served production App, not an external deployment");
  args["native-test"]=resolve(args["native-test"]);args.out=resolve(args.out);
  assert(existsSync(args["native-test"]),"actual native harness test binary missing");
  assert(!existsSync(args.out),"output directory must be new");
  return args;
}

// Observational actual WebGL render witness, adapted from existing native
// architectural benchmark. Never creates a mesh or alters selections. It
// temporarily wraps existing after-draw callbacks to count actual drawn CAD
// residents and records material/geometry identity after the genuine render.
function installObserver() {
  const events=window.__THREE_DEVTOOLS__=new EventTarget(), installed=new WeakSet();
  const probe=window.pack11Render={frame:null,serial:0};
  const nativeResidents=scene=>{
    const rows=[];
    scene.traverseVisible(o=>{
      if(o.isMesh&&o.parent?.matrixAutoUpdate===false&&o.geometry?.index?.count>0&&
         o.parent.children.some(c=>c.isLineSegments))rows.push(o);
    });
    return rows;
  };
  events.addEventListener("observe",({detail:renderer})=>{
    if(!renderer?.isWebGLRenderer||installed.has(renderer))return;
    installed.add(renderer);const draw=renderer.render.bind(renderer);
    renderer.render=(scene,camera)=>{
      if(renderer.getRenderTarget()!==null||!scene.isScene||!renderer.domElement.closest(".viewport3d"))return draw(scene,camera);
      const surfaces=nativeResidents(scene),drawn=new Set(),wireDrawn=new Set(),callbacks=[];
      for(const o of surfaces){
        const wire=o.parent.children.find(c=>c.isLineSegments);
        for(const [mesh,set] of [[o,drawn],[wire,wireDrawn]]){
          if(!mesh)continue;
          const old=mesh.onAfterRender;callbacks.push([mesh,old]);
          mesh.onAfterRender=function(...xs){set.add(o.uuid);return old?.apply(this,xs);};
        }
      }
      let value;
      try{value=draw(scene,camera);}finally{for(const [mesh,callback] of callbacks)mesh.onAfterRender=callback;}
      const gl=renderer.getContext(),ext=gl.getExtension("WEBGL_debug_renderer_info");
      probe.frame={serial:++probe.serial,
        renderer:ext?gl.getParameter(ext.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER),
        residents:surfaces.map(o=>{
          const wire=o.parent.children.find(c=>c.isLineSegments);
          return {meshId:o.uuid,geometryId:o.geometry.uuid,origin:o.parent.matrixWorld.elements.slice(12,15),
            surfaceColor:o.material.color?.getHex(),wireColor:wire?.material.color?.getHex(),
            surfaceDrawn:drawn.has(o.uuid),wireDrawn:wireDrawn.has(o.uuid),
            triangles:o.geometry.index.count/3};
        })};
      return value;
    };
  });
}

async function main(args) {
  const {chromium}=require(process.env.PLAYWRIGHT_MODULE || "playwright");
  const out=args.out;mkdirSync(out,{recursive:true});
  const evidence={schema:"tomo.pack11.engineering-browser/1",
    scope:"Production Chromium App with test-only stdio relay to actual native Rust host methods. No Tauri WebView2, installed Windows desktop, or GPU SLA certification.",
    hostBinary:identity(args["native-test"]),startedUtc:new Date().toISOString(),status:"running",
    steps:[],dialogs:[],pageErrors:[],consoleErrors:[],nativeTransportErrors:[]};
  const write=()=>writeFileSync(join(out,"review.json"),JSON.stringify(evidence,null,2)+"\n");
  let host,browser,page,context;
  const dialogQueue=[];
  const step=async(label,work)=>{
    const start=performance.now();console.log(label+" START");
    try{const details=await work();evidence.steps.push({label,ok:true,wallSeconds:(performance.now()-start)/1000,details});write();console.log(label+" PASS");return details;}
    catch(error){evidence.steps.push({label,ok:false,wallSeconds:(performance.now()-start)/1000,error:String(error)});write();throw error;}
  };
  const waitNative=async(mark,command,predicate=()=>true)=>{
    const deadline=performance.now()+TIMEOUT;
    while(performance.now()<deadline){
      const row=host.transcript.slice(mark).find(r=>r.command===command&&predicate(r));
      if(row){assert.equal(row.ok,true,JSON.stringify(row));return row;}
      await pause(50);
    }
    throw Error("Actual native receipt missing: "+command+" after "+mark+"; last="+JSON.stringify(host.transcript.slice(-4).map(r=>({command:r.command,ok:r.ok,error:r.error}))));
  };
  const callThroughUI=async(command,action,predicate)=>{
    const mark=host.transcript.length;await action();const row=await waitNative(mark,command,predicate);console.log("actual native receipt "+command);return row;
  };
  const nativeRead=async(mark,doc,revision)=>{
    const row=await waitNative(mark,"kernel_session_command_v2",r=>{
      const q=request(r);return q?.op==="read"&&q.documentId===doc&&(revision===undefined||q.expectedRevision===revision);
    });
    const answer=nativeKernel(row);
    assert.equal(answer.documentId,doc);assert(Array.isArray(answer.result?.views),"actual native read inventory missing");
    return answer;
  };
  const snapshot=async(bundleId,reviewId)=>{
    const r=await host.invoke("__snapshot",{bundleId,...(reviewId?{reviewId}:{})});
    assert.equal(r.bundleId,bundleId);assert(hash(r.bundleSha256)&&r.bundleBytes>0);
    assert(r.commits&&Object.keys(r.commits).length>0,"immutable packet digest tree missing");
    if(reviewId)assert(r.reviewFiles&&Object.keys(r.reviewFiles).length>0,"review store digest tree missing");
    return r;
  };
  const directReadBaseline=async(bundleId)=>await host.invoke("project_library_discipline_baseline_v1",{bundleId});
  const directHead=async(reviewId)=>await host.invoke("project_library_review_inspect_head_v1",{reviewId});
  const screen=async(name)=>{const file=join(out,name+".png");await page.screenshot({path:file});return identity(file);};
  const byText=(scope,en,cn)=>scope.getByText(new RegExp("^(?:"+escapeRE(en)+"|"+escapeRE(cn)+")$"));
  const button=(scope,en,cn)=>scope.getByRole("button",{name:new RegExp("^(?:"+escapeRE(en)+"|"+escapeRE(cn)+")$")});
  const label=(scope,en,cn)=>scope.getByLabel(new RegExp("^(?:"+escapeRE(en)+"|"+escapeRE(cn)+")$"));
  const visibleText=async(scope,en,cn)=>await byText(scope,en,cn).first().waitFor({state:"visible",timeout:TIMEOUT});
  const tab=async(name)=>{await page.locator("#engineering-tab-"+name).click();await page.locator("#engineering-tab-"+name+"[aria-selected=true]").waitFor();};
  const section=()=>page.locator("#engineering-tab-content section.engineering-tab:visible").first();
  const prepareDialog=(decision)=>dialogQueue.push(decision);
  const readManifestUI=async(id)=>{
    await tab("professions");const sec=section();
    await label(sec,"App-owned bundle ID","应用托管工程 ID").fill(id);
    const row=await callThroughUI("project_library_discipline_baseline_v1",()=>button(sec,"Read pinned manifest (no geometry loading)","读取固定清单（不加载几何）").click());
    assert.equal(row.result.manifest.bundleId,id);assert(hash(row.result.manifestSha256));
    await sec.getByText(row.result.manifest.sections[0].projectId,{exact:true}).waitFor();
    return row.result;
  };
  const openProfessionUI=async(profession,expected,{decision}={})=>{
    await tab("professions");const sec=section();
    await sec.locator('input[name="engineering-profession"][value="'+profession+'"]').check();
    if(decision)prepareDialog(decision);
    const mark=host.transcript.length;
    const row=await callThroughUI("project_library_profession_open_v1",()=>button(sec,"Open selected compartment","打开所选专业").click());
    const stage=row.result;assert.equal(stage.profession,profession);assert.equal(stage.manifest.bundleId,expected.bundleId);assert.deepEqual(stage.manifest,expected);assert(!stage.branchOnly);
    const read=await nativeRead(mark,stage.documentId,stage.revision);
    if(decision==="dismiss"){
      const retired=await waitNative(mark,"kernel_session_command_v2",r=>request(r)?.op==="close"&&request(r).documentId===stage.documentId);
      nativeKernel(retired);
      await sec.getByRole("alert").waitFor({timeout:TIMEOUT});
    }else{
      await visibleText(sec,"Selected compartment opened. Other compartments remain unloaded.","已打开所选专业，其余专业保持未加载。");
      await sec.getByText(/Live native stage|实时原生会话/).first().waitFor({timeout:TIMEOUT});
    }
    return {stage,read};
  };
  const readyDraw=async(count,selected=false)=>{
    await page.waitForFunction(({count,selected})=>{
      const f=window.pack11Render?.frame,r=f?.residents||[];
      return r.length===count&&r.every(v=>v.surfaceDrawn||v.wireDrawn)&&
        (!selected||r.some(v=>(v.surfaceDrawn&&v.surfaceColor===0xffd43b)||(v.wireDrawn&&v.wireColor===0xffd43b)));
    },{count,selected},{timeout:TIMEOUT});
    return await page.evaluate(()=>window.pack11Render.frame);
  };
  const issueCommand=async(text)=>{
    const field=page.locator(".command-bar__input").first();
    if(await field.evaluate(e=>e.readOnly)){
      await field.focus();await field.evaluate((e,t)=>{e.select();const d=new DataTransfer();d.setData("text/plain",t);e.dispatchEvent(new ClipboardEvent("paste",{clipboardData:d,bubbles:true,cancelable:true}));},text);
    }else await field.fill(text);
    await field.press("Enter");
  };
  const setCandidates=async(ids)=>{const sec=section();await label(sec,"Explicit candidate commit SHAs","明确候选提交 SHA（分行）").fill(ids.join("\n")).catch(async()=>{await sec.getByRole("textbox",{name:/Explicit candidate commit SHAs|明确候选提交 SHA/}).fill(ids.join("\n"));});};
  const previewUI=async(ids)=>{
    await setCandidates(ids);
    const row=await callThroughUI("project_library_review_preview_v1",()=>button(section(),"Read pinned review preview","读取审查主线候选原生预览").click());
    sameSet(row.result.preview.dependencyDag.map(d=>d.sha256),ids);assert(hash(row.result.previewSha256));
    await section().getByRole("heading",{name:/Original meeting preview|会议原始预览/}).waitFor({timeout:TIMEOUT});
    return row.result;
  };
  const fillVote=async(key,disposition,reason)=>{
    // Card identity comes from an actual native preview subject, never an
    // inferred conflict or guessed commit index.
    const card=section().locator("article.engineering-card").filter({has:page.getByText(key,{exact:true})}).first();
    await card.waitFor({timeout:TIMEOUT});
    await label(card,"Disposition","决议").selectOption(disposition);
    await label(card,"Decision author","决议人").fill("Synthetic browser acceptance panel");
    await label(card,"Decision basis","文字依据").fill(reason);
    await label(card,"Timestamp (UTC ISO-8601)","时间（UTC ISO-8601）").fill("2026-01-01T00:00:00Z");
    return card;
  };
  const decideAndPublish=async(original,approved,meetingId)=>{
    const sec=section(),ids=original.preview.dependencyDag.map(d=>d.sha256);
    await label(sec,"Meeting ID","会议 ID").fill(meetingId);
    for(const id of ids)await fillVote("commit:"+id,approved.includes(id)?"approved":"rejected",
      approved.includes(id)?"Retain the actual native compartment.":"Exclude from the selected native re-preview.");
    for(const c of original.preview.conflicts)await fillVote("conflict:"+c.id,"approved","Only actual approved-subset re-preview establishes resolution, not a waiver.");
    const selected=(await callThroughUI("project_library_review_preview_v1",()=>button(sec,"Re-preview approved subset","实际重新预览已批准提交").click(),
      row=>new Set(row.args.candidateIds).size===approved.length&&approved.every(id=>row.args.candidateIds.includes(id)))).result;
    sameSet(selected.preview.dependencyDag.map(d=>d.sha256),approved);
    for(const c of original.preview.conflicts){
      const card=sec.locator("article.engineering-card").filter({has:page.getByText("conflict:"+c.id,{exact:true})}).first();
      await button(card,"Bind exact approved-subset re-preview","绑定实际批准子集复核证据").click();
      await card.getByText(/Evidence bound|已绑定实际证据/).first().waitFor({timeout:TIMEOUT});
    }
    await sec.getByRole("checkbox",{name:/I submit these explicit decisions|我明确提交这些逐项决议/}).check();
    const row=await callThroughUI("project_library_review_merge_v1",()=>button(sec,"Submit native gate and publish approvals","提交原生门禁并合入获批提交").click());
    sameSet(row.args.candidateIds,ids);
    assert.equal(row.args.minutes.previewSha256,original.previewSha256);
    await sec.getByRole("heading",{name:row.result.gate.ready?/Native gate ready|原生门禁通过/:/Native gate refused|原生门禁拒绝/}).waitFor({timeout:TIMEOUT});
    return {selected,merge:row.result,minutes:row.args.minutes};
  };
  const issueReleaseUI=async(number,version)=>{
    const sec=section();
    await label(sec,"Native version SHA","原生版本 SHA").fill(version);
    await label(sec,"Release number","发行编号").fill(number);
    await sec.getByRole("checkbox",{name:/Confirm issuance of this exact version and number|确认签发此明确版本与编号/}).check();
    const r=(await callThroughUI("project_library_review_issue_release_v1",()=>button(sec,"Issue construction release","签发施工版本").click())).result;
    assert.equal(r.release.number,number);assert.equal(r.release.versionSha256,version);assert.equal(r.release.assets.length,12);assert(hash(r.releaseSha256));
    await sec.getByText(r.releaseSha256,{exact:true}).waitFor();
    return r;
  };
  const verifyReleaseUI=async(number,expected)=>{
    const sec=section();await label(sec,"Release number","发行编号").fill(number);
    const r=(await callThroughUI("project_library_review_verify_release_v1",()=>button(sec,"Verify frozen release","独立冷验证发行").click())).result;
    assert.deepEqual(r,expected);
    await sec.getByText(/Native cold verification complete|已由原生冷验证/).first().waitFor({timeout:TIMEOUT});return r;
  };
  try {
    host=await startEngineeringHost(args["native-test"],{timeoutMs:TIMEOUT});
    const fixture=host.fixture;assert(fixture.manifest?.sections?.length===4&&hash(fixture.manifestSha256));
    const initialManifest=fixture.manifest, bundleId=initialManifest.bundleId,
      good=["p-safe","a-safe","l-safe","c-safe"].map(k=>fixture.commits[k]),
      all=Object.values(fixture.commits);
    assert(all.length>=9&&all.every(hash));assert(good.every(hash));
    evidence.fixture=fixture;
    browser=await chromium.launch({headless:true,executablePath:args.chromium,args:["--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
    context=await browser.newContext({viewport:{width:1600,height:1000},deviceScaleFactor:1,locale:"en-US"});
    page=await context.newPage();page.setDefaultTimeout(TIMEOUT);
    page.on("pageerror",e=>evidence.pageErrors.push(String(e)));
    page.on("console",m=>{if(m.type()==="error")evidence.consoleErrors.push(m.text());});
    page.on("dialog",async d=>{
      const expected=dialogQueue.shift();evidence.dialogs.push({type:d.type(),message:d.message(),decision:expected||"unexpected-dismiss"});
      if(expected==="accept")await d.accept();else await d.dismiss();
    });
    await connectEngineeringBrowser(page,host);await page.addInitScript(installObserver);
    await step("production-app-and-lazy-native-drawer",async()=>{
      await page.goto(args.url,{waitUntil:"domcontentloaded"});
      await page.locator(".viewport3d canvas").first().waitFor({state:"visible"});
      await page.locator(".engineering-launcher").waitFor({state:"visible"});
      await page.waitForFunction(()=>window.pack11Render?.frame?.serial>0);
      assert(!host.transcript.some(r=>r.command.startsWith("project_library_profession_")||r.command.startsWith("project_library_review_")),"drawer performed eager native engineering calls");
      await page.locator(".engineering-launcher").click();await page.locator("#engineering-tab-professions").waitFor();
      return {renderer:await page.evaluate(()=>window.pack11Render.frame.renderer)};
    });
    const initial=await step("read-only-pinned-four-profession-manifest",async()=>{
      const before=await snapshot(bundleId);
      const baseline=await readManifestUI(bundleId);
      assert.equal(baseline.manifestSha256,fixture.manifestSha256);assert.deepEqual(baseline.manifest,initialManifest);
      const sec=section();const ins=(await callThroughUI("project_library_profession_inspect_v1",()=>button(sec,"Explicit full inspection (read-only)","显式全量核验（只读）").click())).result;
      assert.equal(ins.sections.length,4);assert.deepEqual(await snapshot(bundleId),before);
      return baseline;
    });
    const working=await step("selective-architecture-native-open-and-real-render",async()=>{
      const v=await openProfessionUI("architecture",initial.manifest);
      assert.equal(v.read.result.views.length,1);assert.equal(v.read.result.views[0].entityId,"office");
      const draw=await readyDraw(1);return {...v,draw,png:await screen("01-office-native-open")};
    });
    await step("native-program-report-and-highlight-actual-renderer",async()=>{
      await tab("program");const sec=section();
      const row=await callThroughUI("project_library_program_report_v1",()=>button(sec,"Refresh native report","刷新原生报告").click());
      assert.equal(row.args.documentId,working.stage.documentId);
      const office=row.result.rows.find(r=>r.requirementId==="office-volume");
      assert.deepEqual(office.measured,{lower:120,upper:120});assert.equal(office.status,"pass");
      assert.equal(office.rootIds.length,1); // native report may refer to the model object ID
      assert(office.rootIds[0]==="office"||working.read.result.documentGraph?.objects?.some(o=>o.id===office.rootIds[0]&&o.entityId==="office"));
      const tableRow=sec.getByRole("row").filter({hasText:"Office volume"});await tableRow.waitFor();
      assert.match(await tableRow.innerText(),/120\s*m³/);
      const before=await readyDraw(1),mark=host.transcript.length;
      await button(tableRow,"Highlight","高亮").click();const after=await readyDraw(1,true);
      assert.equal(before.residents[0].meshId,after.residents[0].meshId);
      assert.equal(before.residents[0].geometryId,after.residents[0].geometryId);
      assert(!host.transcript.slice(mark).some(r=>request(r)?.op==="execute"),"highlight authored a geometry command");
      const afterReport=await host.invoke("project_library_program_report_v1",{documentId:working.stage.documentId,expectedRevision:working.stage.revision});
      assert.deepEqual(afterReport,row.result);
      return {nativeReport:row.result,rendererBefore:before,rendererAfter:after,png:await screen("02-office-highlight")};
    });
    await step("cancel-staged-compartment-leaves-current-model-and-bundle",async()=>{
      const before=await snapshot(bundleId);
      const stage=await openProfessionUI("planning",initial.manifest,{decision:"dismiss"});
      assert.notEqual(stage.stage.documentId,working.stage.documentId);
      assert.deepEqual(await snapshot(bundleId),before);
      // Actual current office native read remains valid, canceled doc must be closed.
      const old=await host.invoke("kernel_session_command_v2",{request:JSON.stringify({protocolVersion:2,documentId:working.stage.documentId,op:"read",expectedRevision:working.stage.revision,chordTolerance:0.001})});
      assert.equal(JSON.parse(old).ok,true);assert.equal(JSON.parse(old).result.views[0].entityId,"office");
      const gone=await host.invoke("kernel_session_command_v2",{request:JSON.stringify({protocolVersion:2,documentId:stage.stage.documentId,op:"read",expectedRevision:stage.stage.revision,chordTolerance:0.001})});
      assert.equal(JSON.parse(gone).ok,false,"cancelled disposable native stage remained live");
      return {canceledDocumentId:stage.stage.documentId,priorDocumentId:working.stage.documentId,canceledReadRejected:true};
    });
    const initialized=await step("initialize-review-and-zero-write-native-preview",async()=>{
      await tab("review");const sec=section();
      const p=(await callThroughUI("project_library_review_initialize_v1",()=>button(sec,"Initialize from inspected working bundle","明确冻结当前工作清单").click())).result;
      assert(hash(p.headSha256)&&hash(p.versionSha256));
      await sec.getByText(p.headSha256,{exact:true}).waitFor();
      const before=await snapshot(bundleId,bundleId);
      await setCandidates([fixture.commits["c-safe"]]);
      const r=(await callThroughUI("project_library_discipline_preview_merge_v1",()=>button(sec,"Preview working bundle","检查工作清单合并预览").click())).result;
      assert(!r.preview.ready&&r.preview.conflicts.some(c=>c.kind==="missingDependency"));
      assert.deepEqual(await snapshot(bundleId,bundleId),before);
      assert.equal((await directHead(bundleId)).headSha256,p.headSha256);
      return {publication:p,workingPreview:r};
    });
    await step("native-gate-refuses-missing-approved-prerequisite-no-write",async()=>{
      const before=await snapshot(bundleId,bundleId);
      const original=await previewUI([fixture.commits["a-safe"],fixture.commits["c-safe"]]);
      assert(original.preview.ready);
      const r=await decideAndPublish(original,[fixture.commits["c-safe"]],"browser-refuse-missing-prerequisite");
      assert(!r.merge.gate.ready&&r.merge.publication===null);
      assert(r.merge.gate.blockers.some(b=>b.kind==="missingApprovedPrerequisite"));
      assert.equal((await directHead(bundleId)).headSha256,initialized.publication.headSha256);
      assert.deepEqual(await snapshot(bundleId,bundleId),before);
      return r;
    });
    const published=await step("actual-conflicts-meeting-approved-subset-and-atomic-publish",async()=>{
      const before=await snapshot(bundleId,bundleId);
      const original=await previewUI(all);
      assert(!original.preview.ready);
      assert(original.preview.conflicts.some(c=>c.kind==="spatialCollision"));
      assert(original.preview.conflicts.some(c=>c.kind==="ambiguousReference"));
      assert.deepEqual(await snapshot(bundleId,bundleId),before);
      const r=await decideAndPublish(original,good,"browser-approved-r1");
      assert(r.selected.preview.ready&&r.merge.gate.ready&&r.merge.publication);
      assert.equal(r.merge.publication.version.parentVersionSha256,initialized.publication.versionSha256);
      const after=await directHead(bundleId);assert.deepEqual(after,r.merge.publication);
      assert.deepEqual((await directReadBaseline(bundleId)).manifest,initialManifest);
      return {...r,png:await screen("03-approved-review")};
    });
    const release1=await step("construction-release-issue-and-independent-native-verify",async()=>{
      const receipt=await issueReleaseUI("BROWSER-R1",published.merge.publication.versionSha256);
      const verified=await verifyReleaseUI("BROWSER-R1",receipt);
      assert.equal(verified.release.minutesChain.length,1);
      const assetKeys=verified.release.assets.map(a=>a.profession+":"+a.kind);
      assert.equal(new Set(assetKeys).size,12);
      for(const profession of ["planning","architecture","landscape","construction"]){
        const assets=verified.release.assets.filter(a=>a.profession===profession);
        assert.equal(assets.length,3);assert.equal(new Set(assets.map(a=>a.kind)).size,3);
        assert(assets.every(a=>hash(a.archiveSha256)&&hash(a.verificationSha256)&&a.byteLength>0));
      }
      return {receipt:verified,png:await screen("04-frozen-release")};
    });
    const second=await step("real-private-planning-stage-ui-move-issue-and-second-publication",async()=>{
      const sec=section();await label(sec,"Profession","专业").first().selectOption("planning");
      prepareDialog("accept");const mark=host.transcript.length;
      const opened=(await callThroughUI("project_library_review_open_branch_v1",()=>button(sec,"Open private branch from HEAD","打开主线私有编辑分支").click())).result;
      const stage=opened.stage;assert(stage.branchOnly&&stage.profession==="planning");
      const read=await nativeRead(mark,stage.documentId,stage.revision);
      const before=read.result.views.find(v=>v.entityId==="planning");
      assert.equal(before.display.placement.origin.x,-19);
      await readyDraw(1);
      await page.locator("#engineering-workbench").getByRole("button",{name:/Close engineering workbench|关闭工程协同/}).click();
      await issueCommand("SelAll");await readyDraw(1,true);
      const movedMark=host.transcript.length;
      await issueCommand("Move Delta=1000mm,0,0");
      const executed=await waitNative(movedMark,"kernel_session_command_v2",r=>{const q=request(r);return q?.op==="execute"&&q.documentId===stage.documentId&&
          q.command?.type==="transform_batch"&&!q.previewLease;});
      const reply=nativeKernel(executed);assert.equal(reply.revision,stage.revision+1);
      const moved=await nativeRead(movedMark,stage.documentId,reply.revision);
      assert.equal(moved.result.views.find(v=>v.entityId==="planning").display.placement.origin.x,-18);
      await page.locator(".engineering-launcher").click();await tab("review");
      await button(section(),"Issue current private branch commit","明确发行当前分支提交").waitFor();
      const issued=(await callThroughUI("project_library_discipline_commit_v1",()=>button(section(),"Issue current private branch commit","明确发行当前分支提交").click())).result;
      assert(hash(issued.commitSha256)&&issued.commit.profession==="planning");
      assert.equal((await directHead(bundleId)).headSha256,published.merge.publication.headSha256);
      const original=await previewUI([issued.commitSha256]);assert(original.preview.ready);
      const complete=await decideAndPublish(original,[issued.commitSha256],"browser-approved-r2");
      assert(complete.merge.gate.ready&&complete.merge.publication);
      assert.equal(complete.merge.publication.version.parentVersionSha256,published.merge.publication.versionSha256);
      return {nativeMove:executed,readAfterMove:moved,issued,...complete};
    });
    await step("historical-release-remains-cold-verifiable-after-next-version",async()=>{
      assert.notEqual(second.merge.publication.versionSha256,release1.receipt.release.versionSha256);
      const secondRelease=await issueReleaseUI("BROWSER-R2",second.merge.publication.versionSha256);
      assert.equal(secondRelease.release.minutesChain.length,2);
      await verifyReleaseUI("BROWSER-R2",secondRelease);
      await verifyReleaseUI("BROWSER-R1",release1.receipt);
      const sec=section();await label(sec,"Profession","专业").first().selectOption("planning");
      prepareDialog("accept");const mark=host.transcript.length;
      const row=await callThroughUI("project_library_review_checkout_release_v1",()=>button(sec,"Open verified historical profession copy","冷打开所选专业历史副本").click());
      assert.deepEqual(row.result.receipt,release1.receipt);
      const stage=row.result.stage;const read=await nativeRead(mark,stage.documentId,stage.revision);
      assert.equal(read.result.views.find(v=>v.entityId==="planning").display.placement.origin.x,-19);
      await readyDraw(1);assert.equal((await directHead(bundleId)).headSha256,second.merge.publication.headSha256);
      return {historicCheckout:row.result,nativeRead:read,currentHead:second.merge.publication.headSha256,png:await screen("05-historical-release-copy")};
    });
    await step("second-real-bundle-lineage-resolution-and-native-save-checksum",async()=>{
      // This independent fixture prevents any working save from invalidating
      // the original pre-issued review proposals.
      const primaryBefore=await snapshot(bundleId,bundleId);
      const lm=fixture.lineageManifest;assert(lm?.sections?.length===4&&hash(fixture.lineageManifestSha256),"actual separate lineage fixture missing");
      const baseline=await readManifestUI(lm.bundleId);assert.deepEqual(baseline.manifest,lm);
      assert.equal(baseline.manifestSha256,fixture.lineageManifestSha256);
      const opened=await openProfessionUI("architecture",lm,{decision:"accept"});
      await tab("lineage");const sec=section();
      const first=(await callThroughUI("project_library_lineage_v1",()=>button(sec,"Read current lineage","读取当前谱系").click())).result;
      assert(first.report.ambiguities.length>0);
      const a=first.report.ambiguities.find(x=>x.kind==="split");
      assert(a&&a.candidates.length===2&&a.affectedReferences.some(r=>r.kind==="anchor"));
      sameSet(a.candidates.map(c=>c.geometry.volumeM3),[48,72]);
      sameSet(a.candidates.map(c=>Math.round(c.volumeFraction*1e9)),[400000000,600000000]);
      const card=sec.locator("article.engineering-card").filter({hasText:"#"+a.revision+":"+a.component}).first();
      await button(card,"Decide this event","选择裁决").click();
      await label(sec,"Resolution method","裁决方法").selectOption("splitProportionally");
      await label(sec,"Allocation basis","比例依据").selectOption("volume");
      await label(sec,"Decision author","裁决人").fill("Synthetic browser acceptance panel");
      await label(sec,"Decision basis","裁决依据").fill("Allocate by certified actual native split volume.");
      const resolved=(await callThroughUI("project_library_lineage_resolve_v1",()=>button(sec,"Submit explicit decision","明确提交裁决").click())).result;
      assert.equal(resolved.revision,opened.stage.revision);
      assert.notEqual(resolved.ledgerSha256,first.ledgerSha256);
      assert(!resolved.report.ambiguities.some(x=>x.revision===a.revision&&x.component===a.component));
      assert(resolved.report.decisions.length>first.report.decisions.length);
      assert(resolved.professionManifest);
      const program=resolved.program?.rows?.find(r=>r.requirementId==="office-volume");
      assert(program&&program.status==="pass");assert.deepEqual(program.measured,{lower:120,upper:120});
      const compareOtherSections=(prior,next)=>{
        for(const old of prior.sections.filter(x=>x.profession!=="architecture"))assert.deepEqual(next.sections.find(n=>n.profession===old.profession),old);
      };
      compareOtherSections(lm,resolved.professionManifest);
      assert.notEqual(lm.sections.find(x=>x.profession==="architecture").sha256,
        resolved.professionManifest.sections.find(x=>x.profession==="architecture").sha256);
      await tab("professions");const saved=(await callThroughUI("project_library_profession_save_v1",()=>button(section(),"Save live compartment","保存当前专业舱").click())).result;
      assert.equal(saved.generation,resolved.professionManifest.generation+1);
      compareOtherSections(resolved.professionManifest,saved);
      const reread=await readManifestUI(lm.bundleId);
      assert.deepEqual(reread.manifest,saved);assert(hash(reread.manifestSha256));
      assert.deepEqual(await snapshot(bundleId,bundleId),primaryBefore);
      return {before:lm,ambiguity:a,resolved,saved,reread,primaryReviewBytesUnchanged:true,png:await screen("06-lineage-and-saved-compartment")};
    });
    assert.equal(dialogQueue.length,0,"Expected discard dialog did not occur");
    assert(!evidence.dialogs.some(d=>d.decision==="unexpected-dismiss"),"Unexpected browser dialogs");
    assert.equal(evidence.pageErrors.length,0,"Unhandled real App runtime errors: "+evidence.pageErrors.join("; "));
    assert(!host.transcript.some(r=>!r.ok&&(/^(project_library_|kernel_session_command_v2|__snapshot)/.test(r.command))),
      "Unexpected native engineering transport errors");
    evidence.status="passed";
  }catch(error){
    evidence.status="failed";evidence.failure=error?.stack||String(error);
    if(page)try{evidence.failureScreenshot=await screen("FAILED");}catch{}
    throw error;
  }finally{
    if(host){
      evidence.nativeTransportErrors=host.transcript.filter(r=>!r.ok).map(r=>({command:r.command,error:r.error}));
      writeFileSync(join(out,"native-transcript.json"),JSON.stringify(host.transcript,null,2)+"\n");
      evidence.nativeTranscript=identity(join(out,"native-transcript.json"));
      writeFileSync(join(out,"native-diagnostics.txt"),host.diagnostics.join(""));
    }
    if(browser)await browser.close().catch(()=>{});
    let finishError;
    if(host)try{await host.finish();}catch(e){evidence.status="failed";evidence.hostFinishError=String(e);finishError=e;}
    evidence.finishedUtc=new Date().toISOString();write();
    if(finishError)throw finishError;
  }
}
const escapeRE=s=>s.replace(/[.*+?^${}()|[\]\\]/g,"\\$&");
const args=parseArgs(process.argv.slice(2));
if(args)await main(args);
