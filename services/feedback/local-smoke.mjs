import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
// Loopback-only proof. This deliberately cannot send to a production Worker.
const origin = "https://mikidaren.github.io";
const root = "http://127.0.0.1:14819";
const secret = "synthetic-only-test-secret-0000000000000000";
const publicHeaders = { Origin: origin, "CF-Connecting-IP": "192.0.2.50" };
const admin = { Authorization: "Bearer " + secret };
async function post(path, body = {}, headers = {}) {
  const r = await fetch(root + path, { method: "POST", headers: { "Content-Type": "application/json", ...headers }, body: JSON.stringify(body) });
  return { status: r.status, body: await r.json() };
}
const entry = i => ({ id: randomUUID(), category: "bug", subject: "Synthetic local test " + i, message: "Local only", version: "0.3.9-Beta", consent: true });
if (process.argv[2] === "reserve") {
  const sample = entry("reserve");
  assert.equal((await post("/feedback", sample, { ...publicHeaders, Origin: "https://invalid.example" })).status, 403);
  assert.equal((await post("/feedback", { ...sample, consent: false }, publicHeaders)).status, 400);
  assert.equal((await post("/feedback", sample, publicHeaders)).status, 202);
  assert.ok((await post("/feedback", sample, publicHeaders)).body.duplicate);
  assert.equal((await post("/admin/batch")).status, 401);
  const batch = (await post("/admin/batch", {}, admin)).body.batch;
  assert.equal(batch.entries.length, 1);
  assert.equal(batch.entries[0].id, sample.id);
  console.log("Reserve passed, restart Wrangler and invoke acknowledge:", batch.id);
} else if (process.argv[2] === "acknowledge") {
  const id = process.argv[3], batch = (await post("/admin/batch", {}, admin)).body.batch;
  assert.equal(batch.id, id);
  const ack = { id, issue: 100 }; // Synthetic number; no GitHub call.
  assert.equal((await post("/admin/ack", { id: randomUUID(), issue: 100 }, admin)).status, 409);
  assert.ok((await post("/admin/ack", ack, admin)).body.acknowledged);
  assert.ok((await post("/admin/ack", ack, admin)).body.acknowledged);
  assert.equal((await post("/admin/batch", {}, admin)).body.batch, null);
  const headers = { ...publicHeaders, "CF-Connecting-IP": "192.0.2.51" };
  const codes = await Promise.all(Array.from({ length: 8 }, async (_, i) => (await post("/feedback", entry(i), headers)).status));
  assert.deepEqual(codes.sort(), [202, 202, 202, 202, 202, 429, 429, 429]);
  const batches = await Promise.all(Array.from({ length: 8 }, async () => (await post("/admin/batch", {}, admin)).body.batch));
  assert.equal(batches[0].entries.length, 5);
  batches.forEach(b => assert.deepEqual(b, batches[0]));
  assert.ok((await post("/admin/ack", { id: batches[0].id, issue: 101 }, admin)).body.acknowledged);
  assert.equal((await post("/admin/batch", {}, admin)).body.batch, null);
  console.log("PASS cold persistence, idempotent ack, concurrent rate limiting and reservation");
} else { throw Error("Use reserve or acknowledge <batch ID>"); }
