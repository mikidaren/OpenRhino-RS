// Run with CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/curve-block-move.cjs http://127.0.0.1:PORT/
// Requires playwright-core and an isolated preview. Every model object is synthetic.
const assert=require('node:assert/strict');const {chromium}=require('playwright-core');
(async()=>{const base=new URL(process.argv[2]);assert.equal(base.hostname,'127.0.0.1');
const b=await chromium.launch({executablePath:process.env.CAD_CHROMIUM || undefined,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
try {
 const p=await b.newPage({viewport:{width:1366,height:900},locale:'en-US',acceptDownloads:true});
 await p.route('**/*',q=>new URL(q.request().url()).origin===base.origin?q.continue():q.abort());
 p.on('dialog',d=>void(d.type()==='confirm'?d.accept():d.dismiss()));p.setDefaultTimeout(20000);
 await p.goto(base.href,{waitUntil:'domcontentloaded'});const cmd=p.locator('.command-bar__input');await cmd.waitFor();
 const send=async s=>{await cmd.fill(s);await cmd.press('Enter');};
 const rows=p.locator('.command-bar__log-text');const last=async t=>rows.last().filter({hasText:t}).waitFor();
 const save=async()=>{
  const [file]=await Promise.all([p.waitForEvent('download'),p.getByRole('button',{name:'Save',exact:true}).first().click()]);
  const stream=await file.createReadStream();let txt='';for await(const s of stream)txt+=s;const {savedAt,...x}=JSON.parse(txt);return x;
 };
 async function open(seed,name){await p.getByLabel('Open TOMO3D project',{exact:true}).setInputFiles({name,mimeType:'application/json',buffer:Buffer.from(JSON.stringify(seed))});await last(new RegExp('Opened project.*'+name.replaceAll('.','\\.')));}
 const seed=await save();
 const mk=(id,pts)=>({id,name:id,kind:'Line',points:pts.map(([x,y,z])=>({x,y,z})),layer:'Default',closed:false,color:[57,120,180]});
 const c1=mk('l1',[[0,0,0],[2,0,0]]),c2=mk('l2',[[2,0,0],[2,1,0]]);
 const instance=(id,x)=>({id,instanceId:id,blockName:'SyntheticRail',insertion:[x,0,0],scale:1,angleDeg:0,objectIds:[id+'a',id+'b'],memberIds:[id+'a',id+'b']});
 seed.curves=[mk('targeta',[[5,0,0],[7,0,0]]),mk('targetb',[[7,0,0],[7,1,0]]),mk('sibla',[[20,0,0],[22,0,0]]),mk('siblb',[[22,0,0],[22,1,0]])];
 seed.blocks=[{name:'SyntheticRail',basePoint:[0,0,0],meshes:[],curves:[c1,c2]}];seed.blockInstances=[instance('target',5),instance('sibl',20)];
 seed.groups=[{name:'TargetRail',ids:['targeta','targetb'],memberIds:['targeta','targetb']}];
 await open(seed,'synthetic-block.tomo3d.json');
 const before=await save();
 await send('SelGroup Name=TargetRail');await last(/SelGroup TargetRail/);
 await send('Move Delta=2,3,0');await last(/Move.*2 object.s. transformed/);
 const after=await save();
 assert.deepEqual(after.curves.find(x=>x.id==='targeta').points,[{x:7,y:3,z:0},{x:9,y:3,z:0}]);
 assert.deepEqual(after.curves.find(x=>x.id==='targetb').points,[{x:9,y:3,z:0},{x:9,y:4,z:0}]);
 assert.deepEqual(after.curves.filter(x=>x.id.startsWith('sibl')),before.curves.filter(x=>x.id.startsWith('sibl')));
 assert.deepEqual(after.blockInstances.find(x=>x.id==='sibl'),before.blockInstances.find(x=>x.id==='sibl'));
 assert.deepEqual(after.blocks,before.blocks);
 const position=after.blockInstances.find(x=>x.id==='target').insertion;
 console.log(JSON.stringify({before:before.blockInstances[0].insertion,after:position,expected:[7,3,0],memberStart:after.curves[0].points[0]}));
 assert.deepEqual(position,[7,3,0],'whole curve block member/world placement must move atomically');
 await send('Undo');await last(/Undo/);const undone=await save();
 for(const k of ['curves','blocks','blockInstances'])assert.deepEqual(undone[k],before[k]);
 await open(after,'moved-curve-block.tomo3d.json');
 const re=await save();
 for(const k of ['curves','blocks','blockInstances'])assert.deepEqual(re[k],after[k]);
 console.log('PASS: explicit whole curve-only block Move + Undo + Save/Open, sibling and local definition unchanged');
 await send('SelGroup Name=TargetRail');await last(/SelGroup TargetRail/);
 await send('Move');
 await p.getByText(/Point to move from:/).first().waitFor();
 await send('0,0,0');
 await p.getByText(/Point to move to:/).first().waitFor();
 await send('1,0,0');
 await p.waitForTimeout(300);
 const interactive=await save();
 assert.deepEqual(interactive.blockInstances.find(x=>x.id==='target').insertion,[8,3,0]);
 assert.deepEqual(interactive.curves.find(x=>x.id==='targeta').points[0],{x:8,y:3,z:0});
 assert.deepEqual(interactive.blockInstances.find(x=>x.id==='sibl'),before.blockInstances[1]);
 await send('Insert Name=SyntheticRail Point=30,1,2');
 await last(/Insert:.*SyntheticRail/);
 const inserted=await save();
 const third=inserted.blockInstances.find(x=>x.id!=='target'&&x.id!=='sibl');
 assert.deepEqual(third.insertion,[30,1,2]);
 assert.deepEqual(inserted.curves.find(x=>x.id===third.objectIds[0]).points[0],{x:30,y:1,z:2});
 assert.deepEqual(inserted.blocks,before.blocks);
 console.log('PASS: interactive two-point Move updates instance and curves; original definition reinserts at independent anchor');
} finally {await b.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});

