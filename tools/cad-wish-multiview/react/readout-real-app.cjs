"use strict";
// Test-only App consumer. No fake analyzer answers or private fixture paths.
const assert=require("node:assert/strict"),fs=require("node:fs"),path=require("node:path");
const {execFileSync}=require("node:child_process");
const [arg,baseDir,sectionDir]=process.argv.slice(2);
assert.equal(process.argv.length,5,"URL|--preflight BASE_DXFS SECTION_DXFS");
const wish="给我按照图纸建模";
const adapter=path.resolve(__dirname,"portable-app-reader.mjs");
const namesForFixture=["section-aa-equivalent.dxf","section-aa-qualified-conflict.dxf"];
const fixtures=namesForFixture.map(name=>({name,buffer:fs.readFileSync(path.join(sectionDir,name)),
  mimeType:"application/dxf"}));
const env={...process.env,PYTHONDONTWRITEBYTECODE:"1"};
function verified(reader,dir){
  const std=execFileSync("python3",[reader,dir,"--adapter",process.execPath,adapter],
    {env,encoding:"utf8",timeout:30000,maxBuffer:32000});
  return (std.match(/^PASS /gm)||[]).length;
}
assert.equal(verified(path.resolve(__dirname,"../check.py"),baseDir),9);
assert.equal(verified(path.resolve(__dirname,"../section/check_section.py"),sectionDir),2);
const truth=fixtures.map(f=>JSON.parse(execFileSync(process.execPath,[adapter],
  {env,encoding:"utf8",input:f.buffer,timeout:10000,maxBuffer:96000})).section);
assert.deepEqual(truth[0].levels.map(x=>x.elevationM),[0,3.2]);
assert.deepEqual(truth[1].question.evidence,[{handle:"E001",ordinal:55},{handle:"E002",ordinal:56}]);
if(arg==="--preflight"){
  console.log("PASS local portable reader against 11 independently authored outcomes; did not launch Chromium");
  process.exit(0);
}

const url=new URL(arg);
assert(url.protocol==="http:" && ["localhost","127.0.0.1","[::1]"].includes(url.hostname) &&
  url.pathname==="/"&&!url.username&&!url.password&&!url.search&&!url.hash,"Use verified loopback App");
const {chromium}=require("playwright-core");
const timeout=Number(process.env.CAD_TIMEOUT_MS||90000);
const checkCondition=(note,fn)=>fn().catch(error=>{throw Error(note+": "+error.message);});

(async()=>{
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({locale:"zh-CN",viewport:{width:1440,height:900},
      acceptDownloads:true,serviceWorkers:"block"});
    const stats={provider:0,external:0,sameOriginData:0,drawingPayloadAttempts:0,sockets:0,providerDialogs:0,unexpectedDialogs:0};
    let mayConfirmColdOpen=false, confirmedColdOpen=0;
    const providerHost="wish-sentinel.invalid";
    const names=fixtures.map(f=>f.name);

    await context.addInitScript(({names,providerHost})=>{
      localStorage.setItem("tomo3d.rhinoOptions.v1",JSON.stringify({appearance:{language:"zh-CN"}}));
      // A real hosted-provider preference (Magpie does not require a key).
      localStorage.setItem("tomo3d.tomoAi.providerConfig",JSON.stringify({
        provider:"magpie",model:"synthetic-egress-sentinel",baseUrl:"https://"+providerHost+"/v1",
      }));
      const gate=window.__cadWishGate={arm:{},held:{},released:{},release:{},beacons:0,
        armReply:false,replyHeld:0,replyReleased:0,replyWasPositive:false};
      const original=File.prototype.arrayBuffer;
      File.prototype.arrayBuffer=async function(...args){
        const bytes=await original.apply(this,args); // authentic File data; gate controls timing only
        const name=this.name;
        if(names.includes(name)&&gate.arm[name]){
          gate.arm[name]=false;
          gate.held[name]=(gate.held[name]||0)+1;
          await new Promise(resolve=>{gate.release[name]=resolve;});
          gate.released[name]=(gate.released[name]||0)+1;
        }
        return bytes;
      };
      // Queue one *real computed* worker reply after its native message
      // arrived, letting the actual host abort happen during second import.
      // Replay the originally subscribed callback with the original event;
      // no positive data is manufactured here.
      const send=Worker.prototype.postMessage;
      Worker.prototype.postMessage=function(message,...args){
        if(message?.kind==="review-drawing-sheet")gate.sheetWorkerRequests=(gate.sheetWorkerRequests??0)+1;
        if(gate.armReply&&message?.kind==="review-drawing-sheet"&&this.onmessage){
          gate.armReply=false;
          const originalOnMessage=this.onmessage, worker=this;
          this.onmessage=function(event){
            if(event.data?.kind!=="review-drawing-sheet-result")return originalOnMessage.call(worker,event);
            gate.replyHeld++;
            const h=event.data.result?.height;
            gate.replyWasPositive=h?.kind==="supported"&&h.value.baseMetres===0&&h.value.topMetres===3.2;
            gate.releaseReply=()=>{
              gate.replyReleased++;
              originalOnMessage.call(worker,event);
            };
          };
        }
        return send.call(this,message,...args);
      };
      navigator.sendBeacon=()=>{gate.beacons++;return false;};
    },{names,providerHost});
    await context.route("**/*", route=>{
      const r=route.request(), d=new URL(r.url());
      const body=r.postDataBuffer();
      const signals=[...names,encodeURIComponent(wish),"L02%20DATUM","SECTION%20A-A"];
      const drawingWitness=signals.some(s=>d.href.includes(s)||body?.includes(s));
      if(drawingWitness)stats.drawingPayloadAttempts++;
      if(d.hostname===providerHost||/\/chat\/completions|\/v1\/messages|:generateContent/i.test(d.pathname)){
        stats.provider++; return route.abort();
      }
      if(d.origin!==url.origin){stats.external++;return route.abort();}
      if(!/^(GET|HEAD)$/.test(r.method())||body?.length||drawingWitness){
        stats.sameOriginData++;return route.abort();
      }
      return route.continue();
    });
    const wsOrigin=url.origin.replace(/^http:/,"ws:");
    await context.routeWebSocket("**/*",ws=>{
      const d=new URL(ws.url());
      if(d.origin!==wsOrigin){stats.sockets++;ws.close();return;}
      const server=ws.connectToServer();
      ws.onMessage(payload=>{
        const msg=String(payload);
        // The Vite liveness ping contains no drawing content. No other
        // outbound socket message belongs to this read-only path.
        if(msg==="ping"||msg==='{"type":"ping"}')server.send(payload);
        else stats.sockets++;
      });
    });
    const page=await context.newPage();
    const errors=[];
    page.setDefaultTimeout(timeout);
    page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",d=>{
      if(mayConfirmColdOpen&&d.type()==="confirm"&&/替换当前工程|Replace the current project/.test(d.message())){
        mayConfirmColdOpen=false;confirmedColdOpen++;void d.accept();
      }else{
        if(/向.*发送|Send this prompt|wish-sentinel/i.test(d.message()))stats.providerDialogs++;
        else stats.unexpectedDialogs++;
        void d.dismiss();
      }
    });

    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const cmd=page.locator(".command-bar__input");
    const log=page.locator(".command-bar__log-text");
    const cad=page.getByRole("dialog",{name:"导入 CAD 图层",exact:true});
    const cadButton=cad.getByRole("button",{name:"导入 CAD",exact:true});
    const cadFile=page.getByLabel("Import CAD .dxf or .dwg file",{exact:true});
    const ai=page.getByRole("dialog",{name:"TOMO AI · 图谋智能",exact:true});
    const prompt=ai.getByRole("textbox",{name:"自然语言规划描述",exact:true});
    const card=ai.getByRole("region",{name:"图纸识别预览",exact:true});
    const ack=card.getByRole("button",{name:"确认识图结果",exact:true});
    const dismiss=card.getByRole("button",{name:"关闭预览",exact:true});
    const expired=/图纸或工程已变化|旧识别结果已作废/;
    const unavailable=/当前没有可核实的活动图纸证据/;
    const notEditable=async()=>{
      assert.equal(await ai.getByRole("textbox",{name:"命令脚本（可编辑）",exact:true}).count(),0);
      assert.equal(await card.getByRole("textbox").count(),0);
    };
    const command=async text=>{await cmd.fill(text);await cmd.press("Enter");};
    const clickWish=async()=>{
      if(!await ai.isVisible())await command("TomoAI");
      await ai.getByText("Magpie 网关",{exact:true}).first().waitFor();
      await prompt.fill(wish);
      await ai.getByRole("button",{name:"规划生成 Plan",exact:true}).click();
      await card.waitFor();
      assert.equal(await prompt.inputValue(),wish);
    };
    async function completeImport(f){
      await cad.getByText(f.name,{exact:true}).first().waitFor();
      await cadButton.click();
      await cad.waitFor({state:"hidden"});
      await log.filter({hasText:/ImportCAD[：:].*已导入/}).last().waitFor();
    }
    async function save(){
      const awaited=page.waitForEvent("download");
      await command("Save");
      const dl=await awaited;
      assert.match(dl.suggestedFilename(),/\.json$/);
      const pieces=[];
      for await(const chunk of await dl.createReadStream())pieces.push(chunk);
      const raw=Buffer.concat(pieces);
      const {savedAt,...body}=JSON.parse(raw.toString("utf8"));
      return {raw,body};
    }
    async function sourceInCard(ref){
      return card.getByText("#"+ref.ordinal+" · "+ref.handle,{exact:true}).first().waitFor();
    }
    async function expectOldAbsent(){
      await page.waitForFunction(({source,flags})=>{
        const old=document.querySelector('[aria-label="图纸识别预览"]');
        if(!old||old.getClientRects().length===0)return true;
        const status=old.querySelector('[role="status"]');
        return !!status&&new RegExp(source,flags).test(status.textContent??"")&&
          !old.querySelector('[aria-label="图纸视图"]');
      },{source:expired.source,flags:expired.flags});
      assert.equal(await ack.count(),0,"old acknowledgement must not be offered");
      await notEditable();
    }
    const held=async name=>page.waitForFunction(name=>window.__cadWishGate?.held[name]===1,name);
    async function release(name){
      await page.evaluate(name=>{window.__cadWishGate.release[name]();},name);
      await page.waitForFunction(name=>window.__cadWishGate?.released[name]===1,name);
      // Flush observer/render work after the released real Promise; never
      // choose the race order using a sleep.
      await page.evaluate(()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok))));
    }

    const [good,bad]=fixtures;
    await checkCondition("actual CAD import must be enabled",async()=>{
      const chosen=page.waitForEvent("filechooser");
      await command("ImportCAD");
      await (await chosen).setFiles(good);
      await completeImport(good);
    });
    assert.equal(await page.evaluate(()=>window.__cadWishGate.sheetWorkerRequests??0),0,"import alone must not analyze");
    const initial=await save();
    assert(initial.body.curves.length>0,"a real imported drawing, not an empty canvas");
    await clickWish();
    await checkCondition("good frozen A-A evidence needs a real acknowledgement",async()=>{
      await ack.waitFor();
      await card.getByText(/0\s*→\s*3\.2 m/).first().waitFor();
      await sourceInCard(truth[0].titles[0].source);
      await sourceInCard(truth[0].titles[1].source);
      await notEditable();
      await ack.click();
      await card.getByRole("status").filter({hasText:/已确认识图结果；未创建或修改模型。/}).waitFor();
    });
    assert.deepEqual((await save()).body,initial.body,"read + acknowledge changed the saved drawing");
    console.log("PASS real bilingual-frozen A-A BRep-free preview, mm provenance, 3.2 m, acknowledgement/no Save diff");
    await dismiss.click();
    await card.waitFor({state:"detached"});

    // Controlled actual result race. Capture an authentic positive A
    // reply, then start B and hold B before it can parse or update the model.
    await page.evaluate(badName=>{
      window.__cadWishGate.armReply=true;
      window.__cadWishGate.arm[badName]=true;
    },bad.name);
    await clickWish();
    await page.waitForFunction(()=>window.__cadWishGate?.replyHeld===1);
    assert(await page.evaluate(()=>window.__cadWishGate.replyWasPositive),"held A result must be the real positive measurement");
    await card.getByRole("status").filter({hasText:/正在核对本地图纸依据/}).waitFor();
    await cadFile.setInputFiles(bad);
    await held(bad.name);
    assert.equal(await page.evaluate(name=>window.__cadWishGate.released[name]??0,bad.name),0);
    await expectOldAbsent(); // no second parse/adoption yet
    await page.evaluate(()=>window.__cadWishGate.releaseReply());
    await page.waitForFunction(()=>window.__cadWishGate?.replyReleased===1);
    await page.evaluate(()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok))));
    await expectOldAbsent();
    assert.equal(await page.evaluate(name=>window.__cadWishGate.released[name]??0,bad.name),0);
    console.log("PASS authenticated Worker reply held and dropped before replacement completed");
    await release(bad.name);
    await completeImport(bad);
    const beforeConflict=await save();
    await clickWish();
    await checkCondition("one title conflict, scoped to frozen section",async()=>{
      const status=card.getByRole("status");
      await status.filter({hasText:"剖面的图名指向不同建筑，应以哪一个原图标注为准？"}).waitFor();
      assert.equal(await status.count(),1);
      await card.getByRole("list",{name:"图纸视图",exact:true}).getByText(/section:A-A/).first().waitFor();
      assert.equal(await ack.count(),0);
      for(const witness of truth[1].question.evidence)await sourceInCard(witness);
      await notEditable();
    });
    const afterConflict=await save();
    assert.deepEqual(afterConflict.body,beforeConflict.body,"conflict review changed the saved drawing");

    console.log("PASS real title conflict: one question, both source witnesses, no Save diff");
    // Reopening ordinary saved bytes may show identical curves but cannot
    // recreate the imported File claim or its earlier confirmation.
    mayConfirmColdOpen=true;
    const openName="synthetic-cad-wish-qa.tomo3d.json";
    await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
      name:openName,mimeType:"application/json",buffer:afterConflict.raw,
    });
    await log.filter({hasText:/Opened project.*synthetic-cad-wish-qa/}).last().waitFor();
    assert.equal(confirmedColdOpen,1);
    await command(`TomoAI Prompt="${wish}"`);
    await card.getByRole("status").filter({hasText:unavailable}).waitFor();
    assert.equal(await card.getByRole("list",{name:"图纸视图",exact:true}).count(),0);
    assert.equal(await ack.count(),0);
    await notEditable();
    const beacons=await page.evaluate(()=>window.__cadWishGate.beacons);
    assert.equal(beacons,0);
    assert.deepEqual(stats,{provider:0,external:0,sameOriginData:0,drawingPayloadAttempts:0,sockets:0,providerDialogs:0,unexpectedDialogs:0});
    assert.deepEqual(errors,[]);
    console.log(JSON.stringify({result:"PASS",fixtureCount:2,cpuOracleCount:11,readOnlySave:true,
      targetedQuestion:true,actualStaleWorkerResultBlockedBeforeReplacement:true,coldOpenNoFileAuthority:true,beacons,...stats}));
  }finally{await browser.close();console.log("Chromium closed");}
})().catch(e=>{console.error(e.message);process.exitCode=1;});
