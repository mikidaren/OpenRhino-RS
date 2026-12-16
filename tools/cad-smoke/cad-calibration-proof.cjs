// npm --prefix apps/desktop run dev -- --host 127.0.0.1
// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/usr/bin/chromium \
//   node tools/cad-smoke/cad-calibration-proof.cjs http://127.0.0.1:5173/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL("calibration-proof.html",process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) &&
  !url.username && !url.password,"Use a trusted loopback preview server.");
const line=(x,y,u,v,z=0)=>[0,"LINE",8,"Plan",10,x,20,y,30,z,11,u,21,v,31,z];
const fixture=entities=>Buffer.from([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,0,0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",...entities,0,"ENDSEC",0,"EOF",""].join("\n"));

async function run(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage"]});
  try{
    const context=await browser.newContext({viewport:{width:1050,height:900},serviceWorkers:"block"});
    const external=[];
    await context.route("**/*",route=>{
      const target=new URL(route.request().url());
      if(target.origin===url.origin) return route.continue();
      external.push(target.origin);return route.abort();
    });
    const page=await context.newPage();
    const errors=[];
    page.on("pageerror",error=>errors.push(error.message));
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||40000));
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const choose=page.getByLabel("Choose unitless DXF");
    const setFile=(name,entities)=>choose.setInputFiles({name,mimeType:"application/dxf",buffer:fixture(entities)});
    const drawing=page.getByRole("img",{name:"Unscaled Top preview"});
    const adopt=page.getByRole("button",{name:"Adopt in pending draft",exact:true});
    const consent=page.getByRole("checkbox",{name:"I verified",exact:false});
    const review=page.getByRole("group",{name:"Calibration review"});
    const length=page.getByRole("textbox",{name:"Known real length (unit required)"});
    const reference=page.getByRole("textbox",{name:"Evidence reference"});
    const status=page.getByRole("status").first();
    async function keyboard(record,end="0"){
      await page.getByRole("textbox",{name:"Raw record number"}).fill(String(record));
      await page.getByRole("combobox",{name:"Endpoint",exact:true}).selectOption(end);
      await page.getByRole("button",{name:"Pick named endpoint"}).click();
    }
    async function clickRawSvg(x,y){
      const bounds=await drawing.boundingBox();
      await drawing.click({position:{x:x*bounds.width/800,y:y*bounds.height/440}});
    }
    await setFile("unitless-positive.dxf",[...line(0,0,1000,0),...line(6000,0,7000,0)]);
    await drawing.waitFor();
    assert.equal(await drawing.locator("path").count(),1);
    assert.equal(await drawing.locator("circle").count(),0);
    await clickRawSvg(40,400);
    await status.filter({hasText:"Picked A: record #1, Start."}).waitFor();
    await keyboard(1,"1");
    await status.filter({hasText:"Choose endpoints from two different LINE records."}).waitFor();
    await keyboard(2);
    await status.filter({hasText:"Picked B: record #2, Start."}).waitFor();
    await length.fill("6000");
    await reference.fill("Label on the benchmark drawing");
    assert(await consent.isDisabled());
    assert(await adopt.isDisabled());
    await length.fill("6000 mm");
    assert(await adopt.isDisabled(),"entering a number is not explicit confirmation");
    await consent.check();
    await review.waitFor();
    assert.match(await review.innerText(),/Raw span 6000.*6 m known length.*0\.001 m\/raw unit.*preserve source origin/s);
    assert.equal(await page.getByText("Draft adopted for this file only.",{exact:false}).count(),0);
    await adopt.click();
    await page.getByText("Draft adopted for this file only. No geometry imported or modified.",{exact:true}).waitFor();
    await length.fill("6100 mm");
    assert(!(await consent.isChecked()));
    assert(await adopt.isDisabled());
    assert.equal(await review.count(),0);

    await setFile("overlapping-picks.dxf",[...line(0,0,1000,0),...line(6000,0,7000,0),...line(0,0,1500,0,25)]);
    await drawing.waitFor();
    await clickRawSvg(40,400);
    await status.filter({hasText:"Ambiguous pick:"}).waitFor();
    await keyboard(1);
    await status.filter({hasText:"Ambiguous pick:"}).waitFor();
    assert(await adopt.isDisabled(),"a keyboard record cannot override an ambiguous Top hit");
    assert.equal(await drawing.locator("circle").count(),0);
    const many=Array.from({length:1201},(_,i)=>line(i*30,0,i*30+5,10)).flat();
    await setFile("paged-preview.dxf",many);
    await page.getByText("1200 displayed / 1201 eligible LINEs",{exact:false}).waitFor();
    assert.equal(await drawing.locator("path").count(),1);
    await page.getByRole("button",{name:"Next preview page"}).click();
    await page.getByText("1 displayed / 1201 eligible LINEs",{exact:false}).waitFor();
    assert.equal(await drawing.locator("circle").count(),0);
    assert.equal(await review.count(),0);
    assert.deepEqual(external,[]);assert.deepEqual(errors,[]);
    console.log("PASS unscaled Top proof: pointer and keyboard endpoints, ambiguity, explicit unit/evidence, adoption draft only, invalidation, bounded paging, zero external requests");
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
