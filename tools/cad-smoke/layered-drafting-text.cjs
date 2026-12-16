// One small real-WebGL2 sampler proof; no Desktop App, network or user files.
"use strict";
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const origin=new URL(process.argv[2]);
assert(origin.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(origin.hostname)&&!origin.username&&!origin.password);
(async()=>{
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:690,height:460},serviceWorkers:"block"});
    const page=await context.newPage(),outside=[],errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    await context.route("**/*",route=>{
      const url=new URL(route.request().url());
      if(url.origin===origin.origin)return route.continue();
      outside.push(url.origin);return route.abort();
    });
    const multipage=process.env.CAD_TEXT_PROOF_MULTI_PAGE==="1";
    await page.goto(new URL("proofs/layered-drafting-text.html"+(multipage?"?multiPage=1":""),origin).href,{waitUntil:"domcontentloaded"});
    await page.waitForFunction(()=>{
      const message=document.getElementById("result")?.textContent;
      if(!message)return false;
      try{return typeof JSON.parse(message).ok==="boolean";}catch{return false;}
    },null,{timeout:50000,polling:50});
    const result=JSON.parse(await page.locator("#result").textContent());
    console.log(JSON.stringify({chromium:browser.version(),external:outside.length,...result}));
    assert.deepEqual(outside,[]);assert.deepEqual(errors,[]);
    assert(result.ok,result.error);
    assert.equal(result.reports.length,4);
    if(multipage)assert(result.reports.every(row=>row.orderedInstanced?.calls>0&&row.orderedInstanced.calls<row.nativeCalls),
      "Must exercise the proof-only instanced shader with linked program before comparing raster output");
    assert(result.passesPixelGate,"The sampling candidate must stay off when this machine exceeds the raster threshold");
  }finally{await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
