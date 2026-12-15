// Three outputs from the same Node/Vite versions and exact #573 base.
// node cad-pilot-footprint.cjs BASE_DIST OPT_IN_0_DIST OPT_IN_1_DIST
"use strict";
const assert=require("node:assert/strict");
const fs=require("node:fs");
const {join}=require("node:path");
const {gzipSync}=require("node:zlib");
const moduleEntry="src/viewport/cadDisplayPilot.ts";

function inspect(folder){
  const m=JSON.parse(fs.readFileSync(join(folder,".vite/manifest.json"),"utf8"));
  const main=Object.keys(m).find(key=>m[key].isEntry&&key.endsWith("index.html"));
  assert(main,"The actual App index must be in the manifest");
  function walk(keys,dynamic,seen=new Set()){
    for(const key of keys){
      if(seen.has(key))continue;
      assert(m[key],"Unresolved manifest chunk "+key);seen.add(key);
      const {imports=[],dynamicImports=[]}=m[key];
      walk(imports,dynamic,seen);
      if(dynamic)walk(dynamicImports,dynamic,seen);
    }
    return seen;
  }
  const initial=walk([main],false);
  const reachable=walk([main],true);
  const files=keys=>[...new Set([...keys].flatMap(key=>[m[key].file,...(m[key].css??[])]))];
  const account=list=>{
    const js=list.filter(file=>file.endsWith(".js"));
    const css=list.filter(file=>file.endsWith(".css"));
    const read=file=>fs.readFileSync(join(folder,file));
    const sizes=items=>items.reduce((out,file)=>{
      const data=read(file);
      return {raw:out.raw+data.length,gzip:out.gzip+gzipSync(data).length};
    },{raw:0,gzip:0});
    return {jsCount:js.length,cssCount:css.length,js:sizes(js),css:sizes(css)};
  };
  const opcodeFiles=files(Object.keys(m)).filter(file=>file.endsWith(".js")&&
    /orderedTextDisplayRun|selectedCadCurveDisplayTile|draftArray0/.test(fs.readFileSync(join(folder,file),"utf8")));
  const pilot=m[moduleEntry];
  const hosts=Object.keys(m).filter(key=>m[key].dynamicImports?.includes(moduleEntry));
  const hostReady=walk([main,...hosts],false);
  const pilotClosure=pilot?files(walk([moduleEntry],false)):[];
  const freshFromMain=pilot?account(pilotClosure.filter(file=>!files(initial).includes(file))):null;
  const viewportAlreadyLoaded=pilot?account(pilotClosure.filter(file=>!files(hostReady).includes(file))):null;
  return {main:m[main].file,mainEntry:account([m[main].file]),initial:account(files(initial)),
    reachable:account(files(reachable)),initialHasPilot:initial.has(moduleEntry),reachableHasPilot:reachable.has(moduleEntry),
    pilotIsDynamicEntry:pilot?.isDynamicEntry??false,pilotFile:pilot?.file??null,hosts,
    freshFromMain,viewportAlreadyLoaded,opcodeFiles};
}

const [baseDir,offDir,onDir]=process.argv.slice(2);
assert(baseDir&&offDir&&onDir,"Supply exact baseline, opt-in disabled and opt-in enabled dist folders");
const base=inspect(baseDir),off=inspect(offDir),on=inspect(onDir);
console.log(JSON.stringify({base,off,on},null,2));
for(const ordinary of [base,off]){
  assert.equal(ordinary.pilotFile,null,"Ordinary package must not emit the pilot renderer");
  assert.deepEqual(ordinary.opcodeFiles,[],"Ordinary package must not include pilot display or shader code");
}
assert.equal(on.initialHasPilot,false,"Enabling the pilot must not add the renderer to main static imports");
assert(on.reachableHasPilot&&on.pilotIsDynamicEntry&&on.pilotFile,"Opt-in build must have a reachable lazy entry");
assert.deepEqual(on.opcodeFiles,[on.pilotFile],"Renderer and shader stay inside the isolated dynamic chunk");
assert.equal(on.viewportAlreadyLoaded.jsCount,1,"Only the pilot entry is new once its requesting Viewport is loaded");
