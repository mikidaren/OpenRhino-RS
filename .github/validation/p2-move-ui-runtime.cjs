/* Validation harness only. Run against a verified, unmodified 1857ed2 stock dist. */
const assert=require("node:assert/strict");
const {mkdirSync,writeFileSync}=require("node:fs");
const {chromium}=require("playwright");
const args=Object.fromEntries(process.argv.slice(2).map(v=>v.split(/=(.*)/s).slice(0,2)));
assert.equal(args["--commit"],"1857ed2cd42695baf1f20e65a1115bf9076857ae");
assert.ok(args["--url"]&&args["--out"],"Expected --url=… --out=… --commit=<pinned product commit>");
const out=args["--out"];mkdirSync(out,{recursive:true});
const rows=[];
const waitRead=(page,revision,undoDepth)=>page.waitForFunction(({revision,undoDepth})=>
  window.__moveWireV2.find(row=>row.direction==="recv"&&row.value.ok===true&&row.value.revision===revision&&row.value.result?.op==="read"&&row.value.result.undoDepth===undoDepth),{revision,undoDepth}).then(h=>h.jsonValue());
async function main(){
  const browser=await chromium.launch({headless:true,args:["--use-gl=angle","--use-angle=swiftshader","--enable-webgl","--enable-unsafe-swiftshader"]});
  const page=await browser.newPage({viewport:{width:1440,height:960},acceptDownloads:true,locale:"en-US"});
  await page.addInitScript(()=>{
    window.__moveWireV2=[];
    const WorkerCtor=window.Worker;
    const observe=(direction,raw)=>{try{const value=JSON.parse(raw);if(value.protocolVersion===2)window.__moveWireV2.push({direction,value});}catch{}};
    window.Worker=class extends WorkerCtor{
      constructor(...args){super(...args);super.addEventListener("message",ev=>observe("recv",ev.data?.output));}
      postMessage(...args){observe("send",args[0]?.input);return super.postMessage(...args);}
    };
  });
  const countMove=()=>page.evaluate(()=>window.__moveWireV2.filter(r=>r.direction==="send"&&r.value.command?.type==="move").length);
  try{
    await page.goto(args["--url"]); 
    const input=page.getByRole("textbox",{name:"Rhino command input",exact:true});
    const actualCanvas=page.locator("canvas[data-model-viewport=true]").first();
    const cmd=async text=>{await input.fill(text);await input.press("Enter");};
    const log=text=>page.getByText(text,{exact:true}).last();
    const prompt=page.locator(".command-bar__prompt-inline .command-bar__prompt-text");
    const exactPrompt=async text=>{await prompt.filter({hasText:new RegExp("^"+text+"$")}).waitFor({state:"visible"});};
    let bounds;
    const click=async(x,y)=>{await page.mouse.click(bounds.x+bounds.width*x,bounds.y+bounds.height*y);rows.push({x,y});};
    await actualCanvas.waitFor({state:"visible"});
    const beforeBox=await actualCanvas.screenshot({animations:"disabled",path:out+"/before-box.png"});
    await cmd("Box Width=4m Depth=3m Height=2m");
    const base=await waitRead(page,1,1);
    const initial=base.value.result.views.find(v=>v.display.kind==="body");
    assert.ok(initial&&initial.entityId);
    await log("Created exact Box.").waitFor({state:"attached"});
    // Same camera; wait real rendering frames without changing any product state.
    await page.evaluate(()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(ok)))));
    const afterBox=await actualCanvas.screenshot({animations:"disabled",path:out+"/after-box.png"});
    bounds=await actualCanvas.boundingBox();assert.ok(bounds);
    const islands=await page.evaluate(async({before,after})=>{
      async function pixels(base64){
        const img=new Image();img.src="data:image/png;base64,"+base64;await img.decode();
        const canvas=document.createElement("canvas");canvas.width=img.width;canvas.height=img.height;
        const ctx=canvas.getContext("2d");ctx.drawImage(img,0,0);return ctx.getImageData(0,0,img.width,img.height);
      }
      const a=await pixels(before),b=await pixels(after),w=a.width,h=a.height;if(w!==b.width||h!==b.height)return [];
      const stride=w+1, sums=new Uint32Array(stride*(h+1));
      for(let y=1;y<=h;y++)for(let x=1,val=0;x<=w;x++){
        const i=((y-1)*w+x-1)*4;
        if(Math.abs(a.data[i]-b.data[i])+Math.abs(a.data[i+1]-b.data[i+1])+Math.abs(a.data[i+2]-b.data[i+2])>=28)val++;
        sums[y*stride+x]=val+sums[(y-1)*stride+x];
      }
      const found=[];
      for(let y=Math.floor(h*.24);y<h*.82;y+=5)for(let x=Math.floor(w*.22);x<w*.8;x+=5) {
        const lo=(y-8)*stride,hi=(y+9)*stride,score=sums[hi+x+9]-sums[hi+x-8]-sums[lo+x+9]+sums[lo+x-8];
        if(score>=235)found.push({x:x/w,y:y/h,score,distance:Math.hypot(x/w-.527,y/h-.558)});
      }
      const picks=[];
      for(const p of found.sort((a,b)=>b.score-a.score||a.distance-b.distance)){
        if(picks.every(q=>Math.hypot((p.x-q.x)*w,(p.y-q.y)*h)>=20))picks.push(p);
        if(picks.length===10)break;
      }
      return picks;
    },{before:beforeBox.toString("base64"),after:afterBox.toString("base64")});
    writeFileSync(out+"/visible-owner-pixels.json",JSON.stringify(islands,null,2));
    assert.ok(islands.length,"No stable interior pixels added by the rendered stock Box");
    const selected=log("Exact body selected.");
    for(const p of islands){
      await click(p.x,p.y);
      try{await selected.waitFor({state:"attached",timeout:750});break;}catch{}
    }
    await selected.waitFor({state:"attached",timeout:2000});
    assert.equal(await countMove(),0);
    await cmd("Move");
    await exactPrompt("Point to move from:");
    await click(.27,.66);
    await exactPrompt("Point to move to:");
    await page.keyboard.press("Escape");
    await prompt.waitFor({state:"detached"});
    assert.equal(await countMove(),0,"Escape after first pickup must not submit Move");
    await cmd("Move");
    await exactPrompt("Point to move from:");
    await click(.27,.66);
    await exactPrompt("Point to move to:");
    assert.equal(await countMove(),0,"first snapped point must not submit Move");
    await click(.48,.68);
    await log("Exact Move complete.").waitFor({state:"attached"});
    const after=await waitRead(page,2,2);
    const wire=await page.evaluate(()=>window.__moveWireV2.filter(r=>r.direction==="send"&&r.value.command?.type==="move"));
    assert.equal(wire.length,1);
    const request=wire[0].value,{x,y,z}=request.command.world_displacement;
    assert.equal(request.expectedRevision,1);assert.equal(request.command.body,initial.entityId);
    assert.ok([x,y,z].every(Number.isFinite));assert.ok(Math.hypot(x,y)>0.01);assert.ok(Math.abs(z)<1e-8,"default World Top free picks are coplanar");
    const moved=after.value.result.views.find(v=>v.entityId===initial.entityId);
    assert.ok(moved);
    for(const axis of ["x","y","z"])assert.ok(Math.abs(moved.display.placement.origin[axis]-initial.display.placement.origin[axis]-request.command.world_displacement[axis])<1e-8);
    await cmd("Undo");
    const undo=await waitRead(page,3,1);
    assert.deepEqual(undo.value.result.views.find(v=>v.entityId===initial.entityId).display.placement,initial.display.placement);
    assert.equal(await countMove(),1,"undo must not replay Move");
    writeFileSync(out+"/result.json",JSON.stringify({commit:args["--commit"],pointerFractions:rows,request,base:base.value.result,after:after.value.result,undo:undo.value.result},null,2));
  }finally{
    writeFileSync(out+"/worker.ndjson",(await page.evaluate(()=>window.__moveWireV2??[])).map(v=>JSON.stringify(v)).join("\n")+"\n");
    await page.screenshot({path:out+"/move.png"});
    await browser.close();
  }
}
main().catch(e=>{console.error(e.stack??e);process.exitCode=1;});
