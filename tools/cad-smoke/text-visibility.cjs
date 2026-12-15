// Synthetic project only. Usage: CAD_CHROMIUM=… NODE_PATH=… node tools/cad-smoke/text-visibility.cjs PORT [TEXT_COUNT]
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { chromium } = require("playwright-core");
const { loftFixture } = require("./fixtures.cjs");

const port = Number(process.argv[2]), count = Number(process.argv[3] ?? 2808);
assert(Number.isInteger(port) && port > 0 && port < 65536 && Number.isInteger(count) && count > 0, "Loopback port and positive text count required");
const url = "http://127.0.0.1:" + port + "/";
const annotationKinds = { text: "plain text", dim: "dimension", leader: "leader" };

function scene(n, small = false) {
  const scene = loftFixture();
  scene.name = "Synthetic viewport text visibility";
  scene.curves = [];
  const p = (x, y, z=0) => ({x,y,z});
  const line=(id,a,b)=>({id,name:id,kind:"Line",layer:"Default",closed:false,points:[a,b]});
  if(small) scene.curves.push(line("West",p(-2,-2),p(-2,2)),line("East",p(2,-2),p(2,2)));
  else for(let i=0;i<600;i++){
    const x=(i%30)*.5-7.5,y=Math.floor(i/30)*.5-5;
    scene.curves.push(line("L"+i,p(x,y),p(x+.2,y+.1)));
  }
  scene.annotations = [
    {id:"dimension",kind:"dim_aligned",p1:p(-1,-1),p2:p(1,-1),gap:.2},
    {id:"leader",kind:"leader",points:[p(1,1),p(1.2,1.3)],text:"Leader remains visible"},
  ];
  for(let i=0;i<n;i++) {
    const insertion=small?p(0,0):p((i%70)*.215-7.5,Math.floor(i/70)*.25-5);
    scene.annotations.push({id:"T"+i,kind:"text",height:small?.25:.09, value:"TAG-"+(i%16),insertion,layer:"Default",visible:true});
  }
  return scene;
}

function observe() {
  window.textVisibilityProbe={frames:[],tags:0,otherText:0};
  const p=window.textVisibilityProbe;
  p.reset=()=>{p.frames=[];p.tags=0;p.otherText=0;};
  const text=CanvasRenderingContext2D.prototype.fillText;
  CanvasRenderingContext2D.prototype.fillText=function(value,...rest) {
    if(String(value).startsWith("TAG-"))p.tags++;
    else p.otherText++;
    return text.call(this,value,...rest);
  };
  let frames=0;
  const raw=window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame=fn=>raw(t=>{
    frames=0;
    try{return fn(t)} finally{if(frames)p.frames.push(frames);}
  });
  for(const proto of [window.WebGLRenderingContext?.prototype,window.WebGL2RenderingContext?.prototype].filter(Boolean)){
    for(const name of ["drawElements","drawArrays","drawElementsInstanced","drawArraysInstanced"]){
      if(!Object.hasOwn(proto,name))continue;
      const method=proto[name];
      proto[name]=function(...args){frames++;return method.apply(this,args);};
    }
  }
  localStorage.setItem("tomo3d.graphics.quality.v1",JSON.stringify({volumetricClouds:false}));
}

async function command(page, value){
  const input=page.locator(".command-bar__input");
  await input.fill(value);await input.press("Enter");
}
async function openProject(page, project) {
  await page.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
    name:"synthetic-text-visibility.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(project)),
  });
  await page.locator(".command-bar__log-text").filter({hasText:"Opened project"}).first().waitFor();
}
async function save(page){
  const [dl]=await Promise.all([page.waitForEvent("download"),page.getByRole("button",{name:"Save",exact:true}).first().click()]);
  return JSON.parse(fs.readFileSync(await dl.path(),"utf8"));
}
const showText=page=>page.getByRole("button",{name:"Show text",exact:true});
const paint=page=>page.evaluate(()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(()=>ok()))));
async function newPage(browser){
  const page=await browser.newPage({viewport:{width:1150,height:720},locale:"en-US",deviceScaleFactor:.5});
  page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS??120000));
  await page.route("**/*",route=>route.request().url().startsWith(url)?route.continue():route.abort());
  await page.addInitScript(observe);
  await page.goto(url);
  await page.locator(".viewport3d canvas").first().waitFor();
  return page;
}
async function smallReplay(browser){
  const page=await newPage(browser);
  const expected=scene(1,true);
  await openProject(page,expected);
  await command(page,"Top; ZoomExtents; SelNone");
  await paint(page);
  const canvas=await page.locator(".viewport3d canvas").first().boundingBox();
  const textSpot=[canvas.x+canvas.width/2,canvas.y+canvas.height/2];
  assert.equal(await showText(page).getAttribute("aria-pressed"),"true");
  // Establish that the projected text is actually selectable before testing its exclusion.
  await page.mouse.click(...textSpot);
  await command(page,"Delete");
  const log=page.locator(".command-bar__log-text");
  await log.filter({hasText:"Delete: removed annotation"}).first().waitFor();
  await command(page,"Undo");
  await paint(page);
  assert((await save(page)).annotations.some(a=>a.id==="T0"),"Undo should restore the clicked text");

  // Selecting the text, then hiding it, must clear only that selection.
  await page.mouse.click(...textSpot);
  await showText(page).click();
  await paint(page);
  await command(page,"Delete");
  await log.filter({hasText:"Delete: nothing selected."}).first().waitFor();
  // Farther interaction with the now-hidden text position may not select a text either.
  await page.mouse.click(...textSpot);
  await command(page,"Delete");
  await paint(page);

  const saved=await save(page);
  assert.deepEqual(saved.annotations.map(a=>[a.id,a.kind]),expected.annotations.map(a=>[a.id,a.kind]));
  assert.equal(saved.curves.length,expected.curves.length);
  assert(!Object.hasOwn(saved,"showText"),"Toggle must not become project state");
  await showText(page).click();
  await paint(page);
  await page.mouse.click(...textSpot);
  await command(page,"Delete");
  await paint(page);
  const removed = await save(page);
  assert(!removed.annotations.some(a => a.id === "T0"), "Showing text restores its hit target");
  assert.equal(removed.annotations.length, expected.annotations.length - 1);
  await page.close();
  return Object.values(annotationKinds);
}
async function measure(page){
  await page.evaluate(()=>window.textVisibilityProbe.reset());
  const box=await page.locator(".viewport3d canvas").first().boundingBox();
  const x=box.x+box.width*.7,y=box.y+box.height*.5;
  await page.mouse.move(x,y);
  await page.mouse.down({button:"right"});
  for(let i=1;i<=4;i++){await page.mouse.move(x+11*i,y-i*4);await paint(page);}
  await page.mouse.up({button:"right"});
  return page.evaluate(()=>{
    const {frames}=window.textVisibilityProbe;
    const sorted=[...frames].sort((a,b)=>a-b);
    return sorted[Math.floor(sorted.length/2)]??0;
  });
}
async function largeReplay(browser){
  const page=await newPage(browser);
  const expected=scene(count);
  assert.equal(await showText(page).getAttribute("aria-pressed"),"true","Default is visible");
  await showText(page).press("Space"); // verifies a keyboard-accessible action before a project exists
  assert.equal(await showText(page).getAttribute("aria-pressed"),"false");
  await page.evaluate(()=>window.textVisibilityProbe.reset());
  await openProject(page,expected);
  await paint(page);
  const buildHidden=await page.evaluate(()=>({tags:window.textVisibilityProbe.tags,other:window.textVisibilityProbe.otherText}));
  assert.equal(buildHidden.tags,0,"Before import the hidden setting must skip constructing text, not just hide drawn sprites");
  assert(buildHidden.other>0,"Dimension and leader labels still render");
  await command(page,"Perspective; ZoomExtents; SelNone");
  await paint(page);
  const orbitHidden=await measure(page);
  const savedWhileHidden=await save(page);
  assert.deepEqual(savedWhileHidden.annotations.map(a=>[a.id,a.kind,a.value??null]),expected.annotations.map(a=>[a.id,a.kind,a.value??null]));
  assert.equal(savedWhileHidden.curves.length,expected.curves.length);

  await command(page,"Perspective; ZoomExtents; SelNone");
  await paint(page);
  await page.evaluate(()=>window.textVisibilityProbe.reset());
  await showText(page).click();
  await paint(page);
  assert.equal(await showText(page).getAttribute("aria-pressed"),"true");
  const visibleRasters=await page.evaluate(()=>window.textVisibilityProbe.tags);
  assert(visibleRasters>0,"Restoring text must construct visible tags");
  const orbitVisible=await measure(page);
  assert(orbitHidden>0 && orbitVisible>orbitHidden,"Showing text adds draw submissions in the same scene");
  const lineCount=expected.curves.length;
  await page.close();
  return {lineCount,textCount:count,hiddenTextRasters:buildHidden.tags,restoredTextRasters:visibleRasters,
    medianOrbitDrawSubmissions:{hidden:orbitHidden,visible:orbitVisible}};
}
(async()=>{
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM,
    args:["--no-sandbox","--no-zygote","--use-angle=swiftshader","--enable-unsafe-swiftshader","--disable-dev-shm-usage"]});
  try {
    const checkedKinds=await smallReplay(browser);
    console.log(JSON.stringify({checkedKinds,...await largeReplay(browser)}));
  } finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)});
