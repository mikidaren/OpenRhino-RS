import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

// Test-only extension of tools/kernel-session-proof/run.mjs.
// Windows prerequisites: a bundled local Tauri .exe, a matching WebView2
// driver already running via tauri-driver, and the same-core portable proof JSON.
// Usage: node tools/kernel-session-proof/run-windows-ipc.mjs <exe> <portable-proof.json> <new-evidence.json>
const [binary, parityPath, outputPath] = process.argv.slice(2);
if (process.platform !== 'win32') {
  const skipped = JSON.stringify({
    status: 'skip', platform: process.platform, reason: 'Windows WebView2/Tauri IPC was not exercised',
  }) + '\n';
  if (outputPath) await writeFile(outputPath, skipped, { flag: 'wx' });
  process.stdout.write(skipped);
  process.exit(0);
}
assert(binary && parityPath && outputPath,
  'node tools/kernel-session-proof/run-windows-ipc.mjs <exe> <portable-proof.json> <new-evidence.json>');
const origin = new URL(process.env.TAURI_DRIVER_URL || 'http://127.0.0.1:4444');
assert.equal(origin.protocol, 'http:');
assert(['127.0.0.1', 'localhost', '[::1]'].includes(origin.hostname), 'local driver only');
assert.equal(origin.pathname, '/');
const sha = data => createHash('sha256').update(data).digest('hex');
const exe = resolve(binary);
const exeSha256 = sha(await readFile(exe));
const replayUrl = new URL('./replay.mjs', import.meta.url);
const replaySha256 = sha(await readFile(replayUrl));
assert.equal(replaySha256, '90896817516475e0d394d5d8a86c8df223af5e0bd1f95f44ebc44caa9cda815f',
  'Windows IPC proof must use the reviewed portable replay bytes');
const { replay, compare } = await import(replayUrl.href);
const portableBytes = await readFile(resolve(parityPath));
const portable = JSON.parse(portableBytes);
assert(Array.isArray(portable.nativeRows) && Array.isArray(portable.workerRows),
  'capture the portable proof using TOMO_PROOF_OUTPUT for the same composed runtime tree');
const expected = compare(portable.nativeRows, portable.workerRows);
assert.equal(expected.requests, 20);

async function wd(method, path, data) {
  const response = await fetch(new URL(path, origin), {
    method,
    headers: { 'content-type': 'application/json' },
    body: data === undefined ? undefined : JSON.stringify(data),
    signal: AbortSignal.timeout(40000),
  });
  const text = await response.text();
  const result = text ? JSON.parse(text) : { value: null };
  assert(response.ok && !result.value?.error, JSON.stringify(result));
  return result.value;
}

let session;
const webviewReceipts = [];
async function end() {
  if (session) {
    await wd('DELETE', `/session/${session}`);
    session = undefined;
  }
}
async function start() {
  const result = await wd('POST', '/session', {
    capabilities: { alwaysMatch: { 'tauri:options': { application: exe, args: [] } }, firstMatch: [{}] },
  });
  assert.equal(typeof result.sessionId, 'string');
  session = result.sessionId;
  await wd('POST', `/session/${session}/timeouts`, { script: 15000 });
  for (let attempt = 0; attempt < 60; attempt++) {
    const location = await wd('POST', `/session/${session}/execute/sync`, {
      script: 'return typeof window.__TAURI_INTERNALS__?.invoke === "function" ? location.href : null;',
      args: [],
    });
    if (location) {
      const page = new URL(location);
      assert((page.protocol === 'tauri:' && page.hostname === 'localhost') ||
        (['https:', 'http:'].includes(page.protocol) && page.hostname === 'tauri.localhost'),
        `expected bundled local app, not ${location}`);
      webviewReceipts.push({ session, location, capabilities: result.capabilities });
      return;
    }
    await sleep(250);
  }
  throw Error('Tauri IPC never appeared in the bundled app');
}
async function send(raw) {
  const received = await wd('POST', `/session/${session}/execute/async`, {
    script: `const [request, done] = arguments;
      window.__TAURI_INTERNALS__.invoke('kernel_session_command', { request }).then(
        raw => done({ raw }), e => done({ ipcError: String(e) }));`,
    args: [raw],
  });
  assert.equal(typeof received.raw, 'string', JSON.stringify(received));
  return received.raw;
}
try {
  await start();
  const receipts = await replay(send, async () => { await end(); await start(); });
  assert.equal(webviewReceipts.length, 2);
  assert.notEqual(webviewReceipts[0].session, webviewReceipts[1].session);
  const parity = compare(portable.nativeRows, receipts);
  assert.deepEqual(parity, expected);
  await end();
  await writeFile(outputPath, JSON.stringify({
    status: 'pass', exeSha256, replaySha256, portableProofSha256: sha(portableBytes),
    webviewReceipts, parity, receipts,
  }, null, 2) + '\n', { flag: 'wx' });
  console.log(`Windows Tauri WebView IPC: ${parity.exactlyEqualReceipts} byte-identical receipts across two sessions`);
} finally {
  await end();
}
