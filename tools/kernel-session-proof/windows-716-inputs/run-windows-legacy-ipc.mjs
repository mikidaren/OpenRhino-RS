import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const args = process.argv.slice(2);
const host = args[0] === '--host';
const [exe, fixtures, output] = host ? args.slice(1) : args;
if (!host && process.platform !== 'win32') {
  const result = JSON.stringify({ status: 'skip', platform: process.platform,
    reason: 'Windows WebView2/Tauri IPC was not exercised' }) + '\n';
  if (output) await writeFile(output, result, { flag: 'wx' });
  await new Promise(callback => process.stdout.write(result, callback));
  process.exit(0);
}
assert(exe && fixtures && output,
  'node run-windows-legacy-ipc.mjs [--host] <Tauri .exe | exact host shim> <fixture directory> <new report.json>');
const tree = process.env.TOMO_PROOF_TREE;
assert.match(tree || '', /^[0-9a-f]{40}$/, 'set TOMO_PROOF_TREE to the verified artifact source tree');
const sha = data => createHash('sha256').update(data).digest('hex');
const pins = {
  'archive-cases.json': '8dc72bc32578e8c2ca7ef578065a2f9f699f81a0ac674afe2cd3d58eac95a3e8',
  'legacy-prism-records.json': '97514cdfce0ca6c90a795f4d4eb2e284171070b94277b59cc1a93781d8dd69ea',
};
async function fixture(file) {
  const bytes = await readFile(resolve(fixtures, file));
  assert.equal(sha(bytes), pins[file], 'fixture hash changed: ' + file);
  return JSON.parse(bytes);
}
const canonicalCases = await fixture('archive-cases.json');
const prismCases = await fixture('legacy-prism-records.json');
const canonical = 'body_archive_read', prism = 'prism_archive_read';
const cRead = body => ({ protocolVersion: 1, unit: 'm', op: 'read', body });
const pRead = record => ({ ...record, op: 'read' });
const jobs = [];
function job(command, name, input, check) {
  assert(command === canonical || command === prism);
  jobs.push({ command, name, input: typeof input === 'string' ? input : JSON.stringify(input), check });
}
function volumeAndPicks(reply, topo, mesh, id, v) {
  assert.equal(topo.shellId, id);
  assert.equal(mesh.id, id);
  assert(Math.abs(topo.volume - v) < 1e-9);
  assert(mesh.positions.length && mesh.indices.length);
  assert.equal(reply.triangleFaceIds.length * 3, mesh.indices.length);
}
for (const { scope, body } of canonicalCases) {
  const expectedVolume = { 5: 72, 8: 48, 9: 72 }[scope];
  assert(expectedVolume, 'unexpected canonical fixture scope');
  job(canonical, `canonical-v${scope}-read`, cRead(body), reply => {
    assert.equal(reply.ok, true);
    assert.equal(reply.protocolVersion, 1);
    assert.equal(reply.unit, 'm');
    assert.deepEqual(reply.body, body);
    const allowedFaces = new Set(body.shell.faces);
    assert(reply.triangleFaceIds.every(id => allowedFaces.has(id)));
    volumeAndPicks(reply, reply.localTopology, reply.localMesh, body.shell.id, expectedVolume);
  });
}
for (const record of prismCases) {
  const placed = record.version === 2;
  assert(placed || record.version === 4, 'unexpected historical Prism fixture');
  job(prism, `historical-v4-file-prism-v${record.version}-read`, pRead(record), reply => {
    assert.equal(reply.ok, true);
    assert.equal(reply.version, record.version);
    assert.equal(reply.unit, 'm');
    assert.deepEqual(reply.body, record.body);
    const topo = placed ? reply.localTopology : reply.topology;
    const mesh = placed ? reply.localMesh : reply.mesh;
    const body = placed ? record.body.local : record.body;
    const allowedFaces = new Set(topo.faces.map(face => face.faceId));
    assert(!allowedFaces.has(undefined) && reply.triangleFaceIds.every(id => allowedFaces.has(id)));
    volumeAndPicks(reply, topo, mesh, body.shellId, placed ? 24 : 4.4);
  });
}
function deny(command, name, input, error) {
  job(command, name, input, reply => {
    assert.equal(reply.ok, false);
    assert.equal(typeof reply.error, 'string');
    if (error) assert.equal(reply.error, error);
    for (const key of ['body', 'mesh', 'localMesh', 'display', 'triangleFaceIds']) assert(!Object.hasOwn(reply, key));
  });
}
const c = cRead(canonicalCases[0].body), p = pRead(prismCases.find(record => record.version === 2));
for (const [port, prefix, valid, wrong, create] of [
  [canonical, 'canonical', c, p, { protocolVersion: 1, unit: 'm', op: 'createBox', shellId: 'edit-denied', dims: [1, 2, 3] }],
  [prism, 'prism', p, c, { version: 1, unit: 'm', op: 'createBox', shellId: 'edit-denied', dims: [1, 2, 3] }],
]) {
  deny(port, `${prefix}-malformed-json`, '{', 'invalidRequest');
  deny(port, `${prefix}-duplicate-op`, JSON.stringify(valid).replace('"op":"read"', '"op":"read","op":"read"'), 'invalidRequest');
  deny(port, `${prefix}-extra-field`, { ...valid, unexpected: true }, 'invalidRequest');
  deny(port, `${prefix}-invalid-body`, { ...valid, body: {} });
  deny(port, `${prefix}-write-create-box`, create, 'invalidRequest');
  deny(port, `${prefix}-write-translate`, { ...valid, op: 'translate', delta: [1, 0, 0] }, 'invalidRequest');
  deny(port, `${prefix}-wrong-family`, wrong, 'invalidRequest');
}
const executable = resolve(exe);
const exeSha256 = sha(await readFile(executable));
let session, webview, replies;
const origin = new URL(process.env.TAURI_DRIVER_URL || 'http://127.0.0.1:4444');
assert(origin.protocol === 'http:' && ['127.0.0.1', 'localhost', '[::1]'].includes(origin.hostname) &&
  origin.pathname === '/' && !origin.username && !origin.password && !origin.search && !origin.hash, 'local driver only');
async function wd(method, path, data) {
  const response = await fetch(new URL(path, origin), { method, headers: { 'content-type': 'application/json' },
    body: data === undefined ? undefined : JSON.stringify(data), signal: AbortSignal.timeout(40000) });
  const text = await response.text();
  const result = text ? JSON.parse(text) : { value: null };
  assert(response.ok && !result.value?.error, JSON.stringify(result));
  return result.value;
}
if (host) {
  const lines = jobs.map(({ command, input }) => JSON.stringify({ command, input })).join('\n') + '\n';
  replies = execFileSync(executable, { input: lines, encoding: 'utf8', timeout: 30000,
    maxBuffer: 8 * 1024 * 1024 }).trimEnd().split(/\r?\n/);
  assert.equal(replies.length, jobs.length);
} else {
  try {
    const opened = await wd('POST', '/session', { capabilities: { alwaysMatch:
      { 'tauri:options': { application: executable, args: [] } }, firstMatch: [{}] } });
    session = opened.sessionId;
    assert.equal(typeof session, 'string');
    await wd('POST', `/session/${session}/timeouts`, { script: 15000 });
    for (let n = 0; n < 60; n++) {
      const location = await wd('POST', `/session/${session}/execute/sync`, {
        script: 'return typeof window.__TAURI_INTERNALS__?.invoke === "function" ? location.href : null;', args: [],
      });
      if (!location) { await delay(250); continue; }
      const page = new URL(location);
      assert((page.protocol === 'tauri:' && page.hostname === 'localhost') ||
        (['https:', 'http:'].includes(page.protocol) && page.hostname === 'tauri.localhost'), 'not a bundled Tauri app');
      webview = { location, capabilities: opened.capabilities };
      break;
    }
    assert(webview, 'bundled Tauri IPC did not become available');
    replies = [];
    for (const { command, input, name } of jobs) {
      const received = await wd('POST', `/session/${session}/execute/async`, {
        script: `const [command, input, done] = arguments;
          window.__TAURI_INTERNALS__.invoke(command, {input}).then(raw => done({raw}),
            error => done({ipcError: String(error)}));`,
        args: [command, input],
      });
      assert.equal(typeof received.raw, 'string', name + ': ' + JSON.stringify(received));
      replies.push(received.raw);
    }
  } finally {
    if (session) await wd('DELETE', `/session/${session}`);
  }
}
const receipts = jobs.map(({ command, name, input, check }, i) => {
  try { check(JSON.parse(replies[i])); }
  catch (cause) { throw Error(`archive proof failed: ${name}`, { cause }); }
  return { command, name, input, replyRaw: replies[i] };
});
const evidence = { status: 'pass', boundary: host ? 'native-host-functions-only' : 'windows-webview-registered-ipc',
  tree, exeSha256, fixturesSha256: pins, requestCount: receipts.length, webview, receipts };
await writeFile(output, JSON.stringify(evidence, null, 2) + '\n', { flag: 'wx' });
console.log(JSON.stringify({ status: evidence.status, boundary: evidence.boundary, requestCount: evidence.requestCount }));
