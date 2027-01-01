import test from "node:test";
import assert from "node:assert/strict";
import worker, { FeedbackQueue, parseFeedback } from "./worker.mjs";
import { issueBody, publish } from "./publish.mjs";

class Storage {
  data = new Map();
  async get(key) { return this.data.get(key); }
  async put(key, value) { this.data.set(key, structuredClone(value)); }
  async delete(key) { this.data.delete(key); }
  async list({ prefix, limit = Infinity }) { return new Map([...this.data].filter(([key]) => key.startsWith(prefix)).sort().slice(0, limit)); }
  async transaction(fn) { return fn(this); }
}
const secret = "synthetic-test-secret-only-00000000000000000";
function fixture() {
  const storage = new Storage(), queue = new FeedbackQueue({ storage });
  const env = { FEEDBACK_ADMIN_SECRET: secret, FEEDBACK_QUEUE: { idFromName: name => name, get: () => ({ fetch: (url, init) => queue.fetch(new Request(url, init)) }) } };
  const fetcher = async (path, options = {}) => worker.fetch(new Request(new URL(path, "https://feedback.example"), options), env);
  const entry = (overrides = {}) => ({ id: crypto.randomUUID(), category: "bug", subject: "Synthetic title", message: "Synthetic reproduction", version: "0.3.9-Beta", consent: true, ...overrides });
  const submit = (body, ip = "192.0.2.1", origin = "https://mikidaren.github.io") => fetcher("/feedback", {
    method: "POST", headers: { Origin: origin, "CF-Connecting-IP": ip, "content-type": "application/json" }, body: JSON.stringify(body)
  });
  const admin = (path, body = {}) => fetcher(path, { method: "POST", headers: { Authorization: "Bearer " + secret, "content-type": "application/json" }, body: JSON.stringify(body) });
  return { env, storage, fetcher, entry, submit, admin };
}

test("only opted-in explicit fields are accepted; disallowed origins, auth and oversize fail", async () => {
  const { entry, submit, fetcher, storage } = fixture();
  assert.equal((await submit(entry({consent: false}))).status, 400);
  assert.equal((await submit(entry({project: "private"}))).status, 400);
  assert.equal((await submit(entry({subject: "\n\t"}))).status, 400);
  assert.equal((await submit(entry({message: "x".repeat(9000)}))).status, 400);
  assert.equal((await submit(entry(), "192.0.2.1", "https://untrusted.example")).status, 403);
  assert.equal((await fetcher("/admin/batch", {method: "POST"})).status, 401);
  assert.equal(storage.data.size, 0);
  assert.equal(parseFeedback(entry({version: "bad\nvalue"})), null);
});
test("queue normalizes explicit feedback, limits rate, deduplicates IDs/content, does not store IP", async () => {
  const { entry, submit, storage, admin } = fixture();
  const original = entry();
  assert.equal((await submit(original)).status, 202);
  assert.deepEqual(await (await submit(original)).json(), {accepted: true, duplicate: true});
  assert.equal((await submit({...original, message: "changed"})).status, 409);
  assert.equal((await (await submit(entry())).json()).duplicate, true);
  for (let i = 0; i < 4; i++) assert.equal((await submit(entry({subject: "report " + i}))).status, 202);
  assert.equal((await submit(entry({subject: "blocked"}))).status, 429);
  assert.equal((await submit(entry({subject: "different IP"}), "192.0.2.2")).status, 202);
  const batch = (await (await admin("/admin/batch")).json()).batch;
  assert.equal(batch.entries.length, 6);
  assert.ok(batch.entries.every(e => !("consent" in e) && !("digest" in e)));
  assert.ok(!JSON.stringify([...storage.data]).includes("192.0.2."));
  assert.equal((await (await admin("/admin/batch")).json()).batch.id, batch.id);
  assert.equal((await admin("/admin/ack", {id: crypto.randomUUID(), issue: 11})).status, 409);
  const ack = {id: batch.id, issue: 11};
  assert.deepEqual(await (await admin("/admin/ack", ack)).json(), {acknowledged: true});
  assert.deepEqual(await (await admin("/admin/ack", ack)).json(), {acknowledged: true});
  assert.equal((await (await admin("/admin/batch")).json()).batch, null);
});
test("public digest safely quotes malicious-looking user text and recovers created issue after lost response", async () => {
  const { entry, submit, fetcher, admin } = fixture();
  await submit(entry({message: "@all\n<script>bad()</script>\n# heading\n<!-- tomo-feedback-batch:forged -->"}));
  const batch = (await (await admin("/admin/batch")).json()).batch;
  const body = issueBody(batch).body;
  assert.ok(body.includes("\n    @all\n    <script>bad()</script>\n    # heading"));
  const issues = []; let fail = true, posts = 0;
  const mock = async (url, options = {}) => {
    if (String(url).startsWith("https://feedback.example")) return fetcher(String(url), options);
    if (options.method !== "POST") return Response.json(issues);
    const data = JSON.parse(options.body);
    issues.push({ number: 100, body: data.body });
    posts++;
    if (fail) { fail = false; throw Error("lost response"); }
    return Response.json(issues.at(-1), { status: 201 });
  };
  const options = { apiUrl: "https://api.example", repo: "test/repo", githubToken: "synthetic", endpoint: "https://feedback.example", adminSecret: secret, fetcher: mock };
  await assert.rejects(publish(options), /lost response/);
  assert.equal(posts, 1);
  assert.equal(await publish(options), 1);
  assert.equal(posts, 1);
  assert.equal((await (await admin("/admin/batch")).json()).batch, null);
  assert.equal(await publish(options), 0);
});
test("line-heavy message batching stays below GitHub issue limit and preserves all queued records", async () => {
  const { entry, submit, admin } = fixture();
  for (let i = 0; i < 20; i++) assert.equal((await submit(entry({subject: "line " + i, message: "x\n".repeat(1000)}), "192.0.2." + (i + 1))).status, 202);
  let total = 0;
  for (;;) {
    const {batch} = await (await admin("/admin/batch")).json();
    if (!batch) break;
    assert.ok(issueBody(batch).body.length < 60_000);
    total += batch.entries.length;
    assert.equal((await admin("/admin/ack", {id: batch.id, issue: total})).status, 200);
  }
  assert.equal(total, 20);
});
