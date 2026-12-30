// Playwright smoke test helper; actual Rust host test-process transport.
// No production application code, no mocked domain responses.
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import assert from 'node:assert/strict';
const HARNESS='kernel_session_v2_host::professions::release::tests::engineering_harness::pack11_native_engineering_stdio_harness';
export async function startEngineeringHost(nativeTestBinary,{timeoutMs=120000}={}){
  const child=spawn(nativeTestBinary,['--ignored','--exact',HARNESS,'--nocapture','--test-threads=1'],{stdio:['pipe','pipe','pipe']});
  const pending=new Map(), transcript=[], diagnostics=[];
  let sequence=0,closed=false,readySeen=false,resolveReady,rejectReady;
  const ready=new Promise((resolve,reject)=>{resolveReady=resolve;rejectReady=reject});
  const fail=error=>{
    rejectReady(error);
    for(const p of pending.values()){clearTimeout(p.timer);p.reject(error);}
    pending.clear();
  };
  child.stderr.on('data',b=>diagnostics.push(b.toString()));
  child.on('error',fail);
  const exit=new Promise(resolve=>child.on('exit',(code,signal)=>{
    closed=true;if(code!==0||pending.size||!readySeen)fail(Error('Native host harness exited: '+code+' '+signal+'\n'+diagnostics.join('')));
    resolve({code,signal});
  }));
  const rl=createInterface({input:child.stdout,crlfDelay:Infinity});
  rl.on('line',line=>{
    try {
      const readyAt=line.indexOf('TOMO_PACK11_READY\t');
      if(readyAt>=0){readySeen=true;resolveReady(JSON.parse(line.slice(readyAt+'TOMO_PACK11_READY\t'.length)));}
      else if(line.startsWith('TOMO_PACK11_REPLY\t')){
        const r=JSON.parse(line.slice('TOMO_PACK11_REPLY\t'.length)),p=pending.get(r.id);
        assert(p,'unmatched actual native host receipt');
        pending.delete(r.id);clearTimeout(p.timer);
        transcript.push({command:p.command,args:p.args,...r});
        if(r.ok===true)p.resolve(r.result);else p.reject(Error(String(r.error)));
      }
    }catch(error){fail(error);}
  });
  const readyTimer=setTimeout(()=>{fail(Error('Native fixture did not become ready'));child.kill();},timeoutMs);
  let fixture;
  try{fixture=await ready;}finally{clearTimeout(readyTimer);}
  async function invoke(command,args={}){
    if(closed)throw Error('Actual native host is closed');
    const id=++sequence;
    return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>{pending.delete(id);reject(Error('Actual native host command timeout: '+command));},timeoutMs);
      pending.set(id,{resolve,reject,timer,command,args});
      child.stdin.write(JSON.stringify({id,command,args})+'\n',error=>{
        if(error){pending.delete(id);clearTimeout(timer);reject(error);}
      });
    });
  }
  async function finish(){
    if(!closed){child.stdin.write(JSON.stringify({command:'__finish'})+'\n');child.stdin.end();}
    const result=await exit;assert.equal(result.code,0,diagnostics.join(''));rl.close();
  }
  return {fixture,invoke,finish,transcript,diagnostics};
}
export async function connectEngineeringBrowser(page,host){
  await page.exposeFunction('__pack11NativeInvoke',(command,args)=>host.invoke(command,args));
  await page.addInitScript(()=>{
    // Tauri invoke transport substituted only in the smoke browser; every
    // supported domain request executes the actual native Rust host process.
    // Chromium has no OS/webview lifecycle event bus. Implement only local
    // registration/unregistration in this test transport (no fabricated
    // desktop events or domain replies). All domain invocations reach Rust.
    let next=0;const callbacks=new Map(),listeners=new Map();
    const transformCallback=(fn,once=false)=>{const id=++next;callbacks.set(id,{fn,once});return id;};
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(event,id)=>{
      const row=listeners.get(id);if(row?.event===event){listeners.delete(id);callbacks.delete(row.handler);}
    }};
    window.__TAURI_INTERNALS__={
      transformCallback,unregisterCallback:id=>callbacks.delete(id),
      invoke:(command,args={})=>{
        if(command==='plugin:event|listen'){
          if(typeof args.event!=='string'||!callbacks.has(args.handler))return Promise.reject(Error('invalid shell event registration'));
          const id=++next;listeners.set(id,{event:args.event,handler:args.handler});return Promise.resolve(id);
        }
        if(command==='plugin:event|unlisten'){
          window.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener(args.event,args.eventId);return Promise.resolve();
        }
        return window.__pack11NativeInvoke(command,args);
      }
    };
  });
}
