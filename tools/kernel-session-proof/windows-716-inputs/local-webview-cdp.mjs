import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { mkdtemp, appendFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { dirname, join } from 'node:path';
import { randomUUID } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';

const isApp = (uri) => {
  try {
    const u = new URL(uri);
    return (u.protocol === 'tauri:' && u.hostname === 'localhost') ||
      (['http:', 'https:'].includes(u.protocol) && u.hostname === 'tauri.localhost');
  } catch { return false; }
};
export function makeLocalCdp(name) {
  assert(process.platform === 'win32' && process.env.GITHUB_ACTIONS === 'true' &&
    process.env.RUNNER_ENVIRONMENT === 'github-hosted' &&
    process.env.GITHUB_REF === 'refs/heads/validation/716-windows-ipc-453544b19fa9',
    'absolute restriction to the dedicated hosted Windows validation ref');
  const diagnostic = join('evidence', 'cdp-' + name + '.ndjson');
  let current;
  async function note(obj) {
    await appendFile(diagnostic, JSON.stringify({ time: new Date().toISOString(), ...obj }) + '\n');
  }
  async function finish() {
    const s = current;
    current = undefined;
    if (!s) return;
    s.ws?.close();
    if (s.child?.pid && s.child.exitCode === null && s.child.signalCode === null) {
      const killed = spawnSync('taskkill.exe', ['/PID', String(s.child.pid), '/T', '/F'], { timeout: 5000, windowsHide: true });
      if (s.child.exitCode === null && !killed.status) await Promise.race([s.exited, sleep(3000)]);
      await note({ event: 'process-close', pid: s.child.pid, killStatus: killed.status, exit: s.child.exitCode });
    }
  }
  async function availablePort() {
    const fixed = Number(process.env.TOMO_PROOF_CDP_PORT);
    assert.equal(fixed,49231,'must use the port declared in the validation-only Tauri config');
    const server = createServer();
    await new Promise((res, rej) => server.once('error',rej).listen(fixed,'127.0.0.1',res));
    const {port} = server.address();
    await new Promise((res,rej) => server.close(e => e ? rej(e) : res()));
    return port;
  }
  async function json(base, path) {
    const r = await fetch(new URL(path, base), { signal: AbortSignal.timeout(2000), redirect: 'error' });
    assert(r.ok, 'CDP discovery status ' + r.status);
    return r.json();
  }
  async function start(exe) {
    assert(!current);
    const port = await availablePort();
    const folder = await mkdtemp(join(process.env.RUNNER_TEMP, 'tomo-cdp-'));
    const launchEnv = { ...process.env, WEBVIEW2_USER_DATA_FOLDER: folder };
    delete launchEnv.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS;
    const child = spawn(exe, [], { cwd: dirname(exe), env: launchEnv, stdio: ['ignore','pipe','pipe'], windowsHide: false });
    const s = current = { child, session: randomUUID(), exited: new Promise(res=>child.once('exit',res)) };
    const tails={stdout:'',stderr:''};
    child.stdout.on('data', b=>{ tails.stdout=(tails.stdout+b).slice(-12000); });
    child.stderr.on('data', b=>{ tails.stderr=(tails.stderr+b).slice(-12000); });
    child.on('error', error => { s.spawnError=String(error); });
    await note({ event: 'process-start', pid: child.pid, port, exe, session: s.session });
    try {
      const base = 'http://127.0.0.1:' + port;
      let target, browser, lastDiscovery;
      const deadline = Date.now()+45000;
      while (Date.now()<deadline) {
        if (s.spawnError || child.exitCode !== null) throw Error('App exited before CDP: '+(s.spawnError??child.exitCode));
        try {
          browser = await json(base, '/json/version');
          const targets = await json(base,'/json/list');
          lastDiscovery = targets.map(t=>({type:t.type,url:t.url}));
          const pages=targets.filter(t=>t.type==='page'&&isApp(t.url));
          assert(pages.length<=1,'ambiguous Tauri app page');
          if(pages.length===1){target=pages[0];break;}
        } catch(error) { lastDiscovery = { error:String(error), cause:String(error.cause??'') }; }
        await sleep(250);
      }
      await note({event:'discovery',pid:child.pid,port,lastDiscovery,browser});
      assert(target,'No packaged Tauri page found at the isolated CDP endpoint');
      const url=new URL(target.webSocketDebuggerUrl);
      assert(url.protocol==='ws:'&&['127.0.0.1','localhost'].includes(url.hostname)&&Number(url.port)===port&&
        !url.username&&!url.password&&url.pathname.startsWith('/devtools/page/'),'CDP target is not loopback');
      url.hostname='127.0.0.1';
      const ws=s.ws=new WebSocket(url.href);
      await new Promise((res,rej)=>{
        const t=setTimeout(()=>rej(Error('CDP WebSocket open timeout')),5000);
        ws.addEventListener('open',()=>{clearTimeout(t);res();},{once:true});
        ws.addEventListener('error',()=>{clearTimeout(t);rej(Error('CDP WebSocket open failed'));},{once:true});
      });
      let id=0;
      const pending=new Map();
      ws.addEventListener('message',e=>{
        const msg=JSON.parse(e.data), entry=pending.get(msg.id);
        if(!entry)return;
        pending.delete(msg.id);
        if(msg.error)entry.reject(Error(JSON.stringify(msg.error)));else entry.resolve(msg.result);
      });
      s.eval=async(expression)=>{
        const i=++id;
        let timeout;
        try {
          const reply=await new Promise((resolve,reject)=>{
            timeout=setTimeout(()=>reject(Error('CDP Runtime.evaluate timeout')),20000);
            pending.set(i,{resolve,reject});
            ws.send(JSON.stringify({id:i,method:'Runtime.evaluate',params:{expression,awaitPromise:true,returnByValue:true}}));
          });
          assert(!reply.exceptionDetails,JSON.stringify(reply.exceptionDetails));
          return reply.result.value;
        } finally {clearTimeout(timeout);pending.delete(i);}
      };
      await note({event:'app-page',pid:child.pid,session:s.session,targetId:target.id,location:target.url});
      return {sessionId:s.session,capabilities:{boundary:'windows-webview-registered-ipc-via-cdp',
        pid:child.pid,targetId:target.id,browser:browser.Browser,location:target.url,configMode:'validation-only-window-browser-args'}};
    } catch(error) {
      await note({event:'launch-failed',pid:child.pid,port,diagnostic:String(error),exit:child.exitCode,...tails});
      await finish();
      throw error;
    }
  }
  return async function request(method,path,data) {
    if(method==='POST'&&path==='/session') return start(data.capabilities.alwaysMatch['tauri:options'].application);
    const s=current;
    assert(s,'No direct WebView session');
    const base='/session/'+s.session;
    if(method==='DELETE'&&path===base){await finish();return null;}
    if(method==='POST'&&path===base+'/timeouts')return null;
    assert(method==='POST'&&[base+'/execute/sync',base+'/execute/async'].includes(path));
    const args=JSON.stringify(data.args);
    const expr=path.endsWith('/async')
      ? 'new Promise((done,reject)=>{try{ (function(){'+data.script+'}).apply(null,[...'+args+',done]); }catch(e){reject(e)}})'
      : '(function(){'+data.script+'}).apply(null,'+args+')';
    return s.eval(expr);
  };
}
