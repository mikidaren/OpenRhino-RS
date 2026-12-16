// Private loopback proof, requires BOTH PACKED_TOP_DXF_SNAPS=1 and PACKED_MIXED_DXF_SNAPS=1 under VITE_EXPERIMENTAL_*.
// Synthetic DXF only; hold delivery of a genuine Worker reply to expose
// preparation without mocking the geometry computation.
"use strict";
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const port=Number(process.argv[2]);
assert(Number.isInteger(port)&&port>0&&port<=65535);
const url="http://127.0.0.1:"+port+"/";
const line=(layer,a,b)=>[0,"LINE",8,layer,10,a[0],20,a[1],30,a[2],11,b[0],21,b[1],31,b[2]];
// Put an actual interior segment Mid at the fitted screen center, with the
// unrelated text insertion at the arc chord's midpoint, many CSS px away.
const R=3;
const angles=[15,16].map(i=>i*Math.PI/64);
const midpoint=[0,1].map(axis=>R*(angles.map(t=>[Math.cos(t),Math.sin(t)][axis]).reduce((x,y)=>x+y,0))/2);
const arcCenter=midpoint.map(v=>-v);
const chord=arcCenter.map(v=>v+R/2);
const note="保留原标注 / no snap";
const N=513;
function dxf(){
  const rows=[0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",
    ...["BASE","ROOF","NOTES"].flatMap(layer=>[0,"LAYER",2,layer,70,0,62,3]),0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...line("BASE",[-4,-4,0],[4,4,0]),
    0,"ARC",8,"ROOF",10,arcCenter[0],20,arcCenter[1],30,2,40,R,50,0,51,90,
    0,"TEXT",8,"NOTES",10,chord[0],20,chord[1],30,2,40,.24,1,note,
  ];
  for(let i=0;i<511;i++){
    const x=2+(i%20)*.07,y=2+Math.floor(i/20)*.04;
    rows.push(...line("BASE",[x,y,0],[x+.02,y+.01,0]));
  }
  return Buffer.from([...rows,0,"ENDSEC",0,"EOF",""].join("\n"));
}
const point=(x,y,z)=>({x,y,z});
async function pageCase(browser){
  const profile=await browser.newContext({viewport:{width:1000,height:750},deviceScaleFactor:1,locale:"en-US",
    serviceWorkers:"block",acceptDownloads:true});
  await profile.route("**/*",route=>new URL(route.request().url()).origin===new URL(url).origin
    ? route.continue() : route.abort());
  await profile.addInitScript(()=>{
    const replies=[],deliveries=[],readerCalls=[];
    let holding=true;
    const RealWorker=window.Worker;
    window.Worker=class ProofWorker extends RealWorker {
      constructor(specifier,options){
        super(specifier,options);
        const path=new URL(specifier,location.href).pathname;
        this.isPacked=path.includes("packedMixedCadIndex.worker");
        this.isReader=path.includes("dxfReader.worker");
        this.messageListeners=new WeakMap();
      }
      postMessage(data,transfer){
        if(this.isReader)readerCalls.push({audited:data?.auditMixed===true,bytes:data?.buffer?.byteLength,transfer:transfer?.length});
        return super.postMessage(data,transfer);
      }
      addEventListener(type,listener,options){
        if(!this.isPacked||type!=="message"||typeof listener!=="function")
          return super.addEventListener(type,listener,options);
        const wrapped=e=>{
          replies.push({trusted:e.isTrusted,status:e.data?.status,length:e.data?.packet?.xyz?.length});
          if(!holding){listener.call(this,e);return;}
          deliveries.push(()=>listener.call(this,e));
        };
        this.messageListeners.set(listener,wrapped);
        return super.addEventListener(type,wrapped,options);
      }
      removeEventListener(type,listener,options){
        return super.removeEventListener(type,this.messageListeners.get(listener)??listener,options);
      }
    };
    window.__packedDxfProbe={replies,readerCalls,release(){
      holding=false;
      // Also exercise an already queued genuine message after the host has
      // removed its native listener. The geometry and event are never mocked.
      for(const deliver of deliveries.splice(0))deliver();
    }};
    localStorage.setItem("tomo3d.viewportInteraction.v1","rhino");
    localStorage.setItem("tomo.workbench.layout.v1","viewport");
    localStorage.setItem("tomo3d.graphics.quality.v1",JSON.stringify({cloudSpeed:0,renderScale:.75}));
  });
  const page=await profile.newPage(),errors=[];
  page.setDefaultTimeout(45000);
  page.on("pageerror",e=>{errors.push(e.message);console.error(e.message);});
  page.on("dialog",dialog=>{if(dialog.type()==="confirm")void dialog.accept();else void dialog.dismiss();});
  const canvas=page.locator("canvas[data-model-viewport]").first();
  const status=where=>page.locator('[data-packed-dxf-snap="'+where+'"][role="status"]');
  const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
  const cmd=async command=>{await input.fill(command);await input.press("Enter");};
  const filters=page.getByRole("group",{name:"Osnap filters",exact:true});
  async function setFilter(label,active){
    const button=filters.getByRole("button",{name:label,exact:true});
    if(await button.getAttribute("aria-pressed")!==(active?"true":"false"))await button.click();
    assert.equal(await button.getAttribute("aria-pressed"),active?"true":"false");
  }
  await page.goto(url,{waitUntil:"domcontentloaded",timeout:120000});
  await canvas.waitFor({timeout:120000});
  // Viewport-only mode intentionally does not load the Blueprint catalog.
  // The real command result, not that unrelated catalog log, gates readiness.
  await cmd("Top");
  await logs.filter({hasText:/Viewport: Top\./}).last().waitFor({state:"attached",timeout:30000});
  await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  console.log("OBSERVED live CAD canvas accepts Top command");
  for(const [name,on] of [["End",false],["Mid",true],["Near",false],["Point",false],["Cen",false],
    ["Int",false],["Perp",false],["Tan",false],["Quad",false],["Grid",false]])await setFilter(name,on);
  const f3=page.getByRole("button",{name:"Osnap",exact:true}).first();
  assert.equal(await f3.getAttribute("aria-pressed"),"true");
  const smart=page.getByRole("button",{name:"SmartTrack",exact:true}).first();
  if(await smart.getAttribute("aria-pressed")==="true")await smart.click();
  for(const name of [/^Grid Snap(?: |$)/,/^Ortho$/,/^Planar$/]){
    const toggle=page.getByRole("button",{name}).first();
    if(await toggle.count()&&await toggle.getAttribute("aria-pressed")==="true")await toggle.click();
  }
  const [chooser]=await Promise.all([page.waitForEvent("filechooser"),cmd("ImportCAD")]);
  await chooser.setFiles({name:"synthetic-packed-arc-text.dxf",mimeType:"application/dxf",buffer:dxf()});
  const modal=page.getByRole("dialog",{name:"Import CAD Layers"});
  await modal.getByRole("button",{name:"Import CAD",exact:true}).click();
  await modal.waitFor({state:"hidden"});
  await logs.filter({hasText:/imported 513 curves, 0 meshes, 1 annotations/}).last().waitFor({state:"attached"});
  assert.deepEqual(await page.evaluate(()=>window.__packedDxfProbe.readerCalls),[{audited:true,bytes:dxf().byteLength,transfer:1}]);
  console.log("OBSERVED one transferred DXF read, 512 LINE + ARC + TEXT published by ordinary ImportCAD");
  await status("preparing").waitFor({timeout:30000});
  await page.waitForFunction(()=>window.__packedDxfProbe.replies.length>0,{},{timeout:30000});
  const [reply]=await page.evaluate(()=>window.__packedDxfProbe.replies);
  assert.equal(reply.trusted,true);
  assert.equal(reply.status,"ready");
  assert.ok(reply.length>=N*3,"real transferred index packet is populated");
  const release=()=>page.evaluate(()=>window.__packedDxfProbe.release());
  await cmd("ZoomExtents; SelNone");
  await logs.filter({hasText:/selection cleared/i}).last().waitFor({state:"attached"});
  await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  const box=await canvas.boundingBox();assert(box);
  const center={x:box.x+box.width/2,y:box.y+box.height/2};
  // Real Top fit of a box bounded by [-4,-4,0] and [4,4,2].
  const radius=Math.sqrt(33),aspect=box.width/box.height;
  const pxPerUnit=box.height/(2*Math.max(radius,radius/aspect)*1.08);
  const chordPixel={x:center.x+chord[0]*pxPerUnit,y:center.y-chord[1]*pxPerUnit};
  assert(Math.hypot(chordPixel.x-center.x,chordPixel.y-center.y)>19,
    "synthetic chord insertion is clearly separated from the arc aperture");
  async function save(){
    const [download]=await Promise.all([page.waitForEvent("download"),cmd("Save")]);
    const chunks=[];for await(const data of await download.createReadStream())chunks.push(data);
    return JSON.parse(Buffer.concat(chunks).toString("utf8"));
  }
  const pick=async kind=>{
    await page.mouse.move(center.x-27,center.y+20);
    await page.mouse.move(center.x,center.y);
    if(kind)await page.locator(".viewport3d").getByText(kind,{exact:true}).last().waitFor();
    await page.mouse.click(center.x,center.y);
  };
  return {profile,page,cmd,status,pick,setFilter,save,logs,errors,release,chordPixel};
}
(async()=>{
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM,args:[
    "--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader",
  ]});
  try{
    const run=await pageCase(browser);
    try{
      await run.cmd("Line");await run.cmd("3,1,0");
      await run.pick();
      await run.status("preparing").waitFor();
      // If the pending click wrongly fell through to CPlane, the entered
      // first point plus z=0 could commit before the correct Arc z=2 Mid.
      await run.release();
      await run.status("ready").waitFor({timeout:90000});
      await run.page.mouse.move(run.chordPixel.x,run.chordPixel.y);
      await run.page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
      assert.equal(await run.page.locator(".viewport3d").getByText("Mid",{exact:true}).last().count(),0,
        "the arc chord and TEXT insertion are not Mid objects");
      await run.pick("Mid");
      const result=await run.save();
      assert.equal(result.curves.length,N+1);
      const [start,end]=result.curves.at(-1).points;
      assert.deepEqual(start,point(3,1,0)); // actual typed input survived waiting
      assert(Math.hypot(end.x,end.y)<1e-8&&Math.abs(end.z-2)<1e-9);
      const copy=result.curves.find(row=>row.kind==="Arc");
      assert.equal(copy.points.length,33);
      const label=result.annotations.find(row=>row.kind==="text");
      assert.equal(label.value,note);
      assert.deepEqual(label.insertion,point(chord[0],chord[1],2));
      assert.equal(label.height,.24);
      assert.deepEqual(run.errors,[]);
      console.log("PASS preparing does not commit a z=0 freepoint; real ARC Mid at z=2; chord and TEXT do not snap; Save preserves ARC and TEXT");
    }finally{await run.release().catch(()=>{});await run.profile.close();}

    const stale=await pageCase(browser);
    try{
      const name="packed-mixed-replaced-project.tomo3d.json";
      const clean={schemaVersion:2,app:"TOMO3D",name:"Replacement synthetic project",
        blueprint:{version:"1.0",name:"Replacement synthetic project",nodes:[],wires:[]},
        layers:[{name:"Default",color:[166,176,186]}],activeLayer:"Default",meshes:[],curves:[]};
      await stale.page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
        name,mimeType:"application/json",buffer:Buffer.from(JSON.stringify(clean)),
      });
      await stale.logs.filter({hasText:/Opened project.*packed-mixed-replaced-project/}).last().waitFor({state:"attached"});
      await stale.release();
      await stale.status("preparing").waitFor({state:"hidden"});
      // Deliver the already computed genuine Worker reply after the new
      // document. A stale response must not reinstall its candidate UI.
      await stale.page.waitForTimeout(400);
      assert.equal(await stale.status("ready").count(),0);
      assert.equal((await stale.save()).curves.length,0);
      assert.deepEqual(stale.errors,[]);
      console.log("PASS replacing the document before delivery of a real Worker reply prevents late activation");
    }finally{await stale.release().catch(()=>{});await stale.profile.close();}
  }finally{await browser.close();console.log("Browser closed");}
})().catch(e=>{console.error(e);process.exitCode=1;});
