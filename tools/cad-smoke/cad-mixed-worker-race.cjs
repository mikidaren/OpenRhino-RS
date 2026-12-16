// Run against a local app that has the mixed calibration host and Worker:
// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/cad-mixed-worker-race.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict"), fs=require("node:fs"), path=require("node:path");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) && !url.username && !url.password);
const fixture=fs.readFileSync(path.resolve(__dirname,"../../apps/desktop/src/cad/fixtures/calibration-line-arc-text.dxf"),"utf8");
const raceFixtures={target:"race-mixed-original.dxf",replacement:"race-mixed-replacement.dxf"};
async function run(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    const context=await browser.newContext({viewport:{width:1070,height:900},deviceScaleFactor:1.5,locale:"en-US",serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const origin=new URL(route.request().url()).origin;
      if(origin===url.origin)return route.continue();
      outside.push(origin);return route.abort();
    });
    await context.addInitScript(()=>{
      const audit=window.cadRace={hold:"",queued:[],reads:{},posted:[],owners:0};
      const nativeRead=File.prototype.arrayBuffer;
      File.prototype.arrayBuffer=function(){
        if(this.name.startsWith("race-mixed-"))audit.reads[this.name]=(audit.reads[this.name]??0)+1;
        return nativeRead.call(this);
      };
      const WorkerNative=window.Worker;
      const io=Object.getOwnPropertyDescriptor(WorkerNative.prototype,"onmessage");
      window.Worker=class extends WorkerNative {
        constructor(url,options){
          super(url,options);
          if(!String(url).includes("mixedCadCalibration.worker"))return;
          audit.owners++;
          const worker=this, post=worker.postMessage.bind(worker);
          worker.postMessage=(m,ports)=>{audit.posted.push(m.op);return post(m,ports);};
          let handler;
          Object.defineProperty(worker,"onmessage",{
            get:()=>handler,
            set(next){
              handler=next;
              if(!next){io.set.call(worker,next);return;}
              io.set.call(worker,event=>{
                if(audit.hold&&event.data?.op===audit.hold&&event.data.ok===true){
                  audit.hold="";
                  audit.queued.push(()=>next.call(worker,event));
                }else next.call(worker,event);
              });
            },
          });
        }
      };
    });
    const page=await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||50000));
    page.on("pageerror",error=>errors.push(error.message));
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const input=page.locator(".command-bar__input"), logs=page.locator(".command-bar__log-text");
    const pickFile=page.getByLabel("Import CAD .dxf or .dwg file",{exact:true});
    const modal=page.getByRole("dialog",{name:"Import CAD Layers"});
    const entry=modal.getByRole("button",{name:"Calibrate mixed DXF with a known length (two points)",exact:true});
    const diagram=modal.getByRole("img",{name:"Mixed DXF Top endpoint preview"});
    const name=modal.getByRole("textbox",{name:"Known real length (unit required)"});
    const consent=modal.getByRole("checkbox",{name:"I verified",exact:false});
    const review=modal.getByRole("button",{name:"Review scale and import inventory"});
    const answer=modal.getByRole("group",{name:"Mixed calibration review",exact:true});
    const apply=modal.getByRole("button",{name:"Adopt scale in draft"});
    const finish=modal.getByRole("button",{name:"Import CAD",exact:true});
    async function command(line){await input.fill(line);await input.press("Enter");}
    async function load(fileName,text){await pickFile.setInputFiles({name:fileName,mimeType:"application/dxf",buffer:Buffer.from(text)});
      await modal.getByText(fileName,{exact:true}).first().waitFor();await entry.waitFor();}
    async function save(){
      const button=page.getByRole("button",{name:"Save",exact:true}).first();
      const [download]=await Promise.all([page.waitForEvent("download"),button.evaluate(b=>b.click())]);
      const parts=[];for await(const part of await download.createReadStream())parts.push(part);
      const {savedAt,...rest}=JSON.parse(Buffer.concat(parts).toString("utf8"));return rest;
    }
    async function hold(op){await page.evaluate(value=>{window.cadRace.hold=value;},op);}
    async function held(){await page.waitForFunction(()=>window.cadRace.queued.length===1);}
    async function release(){await page.evaluate(()=>window.cadRace.queued.shift()());}
    async function setup(){
      await entry.click();
      await diagram.locator("path").waitFor({state:"attached"});
      const here=modal.getByRole("button",{name:"Pick named endpoint"});
      await here.click();
      await modal.getByText("Picked A: original LINE 1 start.",{exact:true}).waitFor();
      await modal.getByRole("combobox",{name:"Endpoint",exact:true}).selectOption("1");
      await here.click();
      await modal.getByText("Picked B: original LINE 1 end.",{exact:true}).waitFor();
      await name.fill("6000 mm");
      await modal.getByRole("textbox",{name:"Evidence reference"}).fill("Synthetic six-metre span");
      await consent.check();
    }

    await command("Box 1 1 1");
    await logs.filter({hasText:/Created Box on layer/}).last().waitFor();
    const before=await save();
    await load(raceFixtures.target,fixture);
    await setup();
    await hold("review");
    await review.click();
    await held();
    await name.fill("6200 mm");
    await release(); // explicitly delivers the old success, after the edit
    assert.equal(await answer.count(),0);
    assert(await finish.isDisabled());
    assert.deepEqual(await save(),before);

    await name.fill("6000 mm");
    await consent.check();
    await review.click();
    await answer.waitFor();
    await apply.click();
    await hold("adopt");
    await finish.click();
    await held();
    await load(raceFixtures.replacement,fixture.replace("门 A-01","门 B-02"));
    await release(); // delivers an old success even if the terminated Worker could not deliver it
    assert(await finish.isDisabled());
    assert.deepEqual(await save(),before);
    assert.equal(await logs.filter({hasText:/imported 2 curves/}).count(),0);

    await setup();
    await review.click();
    await answer.waitFor();
    await apply.click();
    await finish.click();
    await modal.waitFor({state:"hidden"});
    const done=await save();
    assert.equal(done.curves.length,2);
    assert.equal(done.annotations.length,1);
    assert.equal(done.annotations[0].value,"门 B-02  6000 mm");
    assert.deepEqual(done.meshes,before.meshes);
    const state=await page.evaluate(()=>({reads:window.cadRace.reads,posted:window.cadRace.posted,owners:window.cadRace.owners}));
    assert.deepEqual(state.reads,{[raceFixtures.target]:1,[raceFixtures.replacement]:1});
    assert.equal(state.posted.filter(op=>op==="prepare").length,2);
    assert.equal(state.posted.filter(op=>op==="adopt").length,2);
    assert.equal(state.owners,2);
    assert.deepEqual(outside,[]);assert.deepEqual(errors,[]);
    console.log(JSON.stringify({pass:true,reads:state.reads,workerInstances:state.owners,lateReviewBlocked:true,
      lateAdoptBlocked:true,onlyReplacementCommitted:true,syntheticFixture:true}));
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
