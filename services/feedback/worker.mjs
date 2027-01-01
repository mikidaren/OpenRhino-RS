// Only explicit, consented feedback enters the durable queue. No logs or model data.
const MAX_PENDING = 500, PER_HOUR = 5, BATCH_SIZE = 20;
const HOUR = 3600_000, DAY = 24 * HOUR;
const allowed = new Set([
  "https://mikidaren.github.io", "https://studio.miki2022.eu.org",
  "https://wang-bingqi-studio.pages.dev", "http://tauri.localhost", "https://tauri.localhost", "tauri://localhost",
]);
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;
const VERSION = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]{1,32})?$/;
const json = (payload, status = 200) => Response.json(payload, { status, headers: { "Cache-Control": "no-store" } });
const validSecret = secret => typeof secret === "string" && secret.length >= 32;
const hex = bytes => Array.from(new Uint8Array(bytes), byte => byte.toString(16).padStart(2, "0")).join("");
const encode = value => new TextEncoder().encode(value);

async function mac(secret, value) {
  const key = await crypto.subtle.importKey("raw", encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return hex(await crypto.subtle.sign("HMAC", key, encode(value)));
}
async function authenticated(request, secret) {
  if (!validSecret(secret)) return false;
  // Compare keyed digests of equal length rather than comparing tokens directly.
  const [a, b] = await Promise.all([mac(secret, request.headers.get("Authorization") || ""), mac(secret, "Bearer " + secret)]);
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

async function readBody(request) {
  if (!/^application\/json(?:\s*;|$)/i.test(request.headers.get("content-type") || "")) return null;
  if (!request.body || Number(request.headers.get("content-length") || 0) > 8192) return null;
  const reader = request.body.getReader(), chunks = [];
  let length = 0;
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    length += value.byteLength;
    if (length > 8192) { await reader.cancel(); return null; }
    chunks.push(value);
  }
  const data = new Uint8Array(length);
  let offset = 0;
  for (const chunk of chunks) { data.set(chunk, offset); offset += chunk.byteLength; }
  try { return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(data)); }
  catch { return null; }
}
function cleaned(value, limit, multiline = false) {
  if (typeof value !== "string" || value.length > limit) return null;
  const result = value.replace(/\r\n?/g, "\n").replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, "").trim();
  if ((!multiline && result.includes("\n")) || !result) return null;
  return result;
}
export function parseFeedback(body) {
  if (!body || typeof body !== "object" || Array.isArray(body) ||
      Object.keys(body).some(k => !["id", "category", "subject", "message", "version", "consent"].includes(k)) ||
      body.consent !== true || typeof body.id !== "string" || !UUID.test(body.id) ||
      !["bug", "feature"].includes(body.category) || typeof body.version !== "string" || !VERSION.test(body.version)) return null;
  const subject = cleaned(body.subject, 120), message = cleaned(body.message, 2000, true);
  if (!subject || !message) return null;
  return { id: body.id.toLowerCase(), category: body.category, subject, message, version: body.version };
}
function cors(response, origin) {
  const headers = new Headers(response.headers);
  headers.set("Access-Control-Allow-Origin", origin);
  headers.set("Vary", "Origin");
  headers.set("Access-Control-Allow-Methods", "POST, OPTIONS");
  headers.set("Access-Control-Allow-Headers", "Content-Type");
  return new Response(response.body, { status: response.status, headers });
}

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname, origin = request.headers.get("Origin") || "";
    if (path === "/feedback") {
      if (!allowed.has(origin)) return json({ error: "origin" }, 403);
      if (request.method === "OPTIONS") return cors(new Response(null, { status: 204 }), origin);
      if (request.method !== "POST") return cors(json({ error: "method" }, 405), origin);
      if (!validSecret(env.FEEDBACK_ADMIN_SECRET) || !env.FEEDBACK_QUEUE) return cors(json({ error: "unavailable" }, 503), origin);
      const body = parseFeedback(await readBody(request));
      if (!body) return cors(json({ error: "invalid feedback" }, 400), origin);
      const ip = request.headers.get("CF-Connecting-IP");
      if (!ip) return cors(json({ error: "unavailable" }, 503), origin);
      const time = Date.now(), hour = Math.floor(time / HOUR);
      // Short-lived pseudonymous operational bucket; raw IP is never persisted.
      const rate = await mac(env.FEEDBACK_ADMIN_SECRET, hour + ":" + ip);
      const queue = env.FEEDBACK_QUEUE.get(env.FEEDBACK_QUEUE.idFromName("feedback"));
      return cors(await queue.fetch("https://internal/submit", { method: "POST", headers: { "content-type": "application/json" },
        body: JSON.stringify({ entry: body, rate, time, hour }) }), origin);
    }
    if (path === "/admin/batch" || path === "/admin/ack") {
      if (request.method !== "POST" || !await authenticated(request, env.FEEDBACK_ADMIN_SECRET)) return json({ error: "unauthorized" }, 401);
      if (!env.FEEDBACK_QUEUE) return json({ error: "unavailable" }, 503);
      const queue = env.FEEDBACK_QUEUE.get(env.FEEDBACK_QUEUE.idFromName("feedback"));
      const ack = path === "/admin/ack" ? await readBody(request) : {};
      if (!ack) return json({ error: "invalid ack" }, 400);
      return queue.fetch("https://internal" + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(ack) });
    }
    return json({ error: "not found" }, 404);
  }
};

export class FeedbackQueue {
  constructor(state) { this.storage = state.storage; }
  async fetch(request) {
    const path = new URL(request.url).pathname;
    if (path === "/submit") {
      const { entry, rate, time, hour } = await request.json();
      const { id, ...content } = entry;
      const digest = hex(await crypto.subtle.digest("SHA-256", encode(JSON.stringify(content))));
      return this.storage.transaction(async tx => {
        const previous = await tx.get("id:" + id);
        const pending = await tx.get("pending:" + id);
        if (pending || (previous && previous.expires > time)) {
          return (pending?.digest ?? previous.digest) === digest ? json({ accepted: true, duplicate: true }, 202) : json({ error: "id conflict" }, 409);
        }
        const duplicate = await tx.get("seen:" + digest);
        if (duplicate && duplicate.expires > time) return json({ accepted: true, duplicate: true }, 202);
        const key = "rate:" + rate, bucket = await tx.get(key);
        if ((bucket?.count || 0) >= PER_HOUR) return json({ error: "rate" }, 429);
        const count = (await tx.get("pendingCount")) || 0;
        if (count >= MAX_PENDING) return json({ error: "queue full" }, 503);
        await tx.put("pending:" + id, { ...content, id, digest, receivedAt: time });
        await tx.put("pendingCount", count + 1);
        await tx.put("id:" + id, { digest, expires: time + DAY });
        await tx.put("seen:" + digest, { expires: time + DAY });
        await tx.put(key, { count: (bucket?.count || 0) + 1, expires: (hour + 1) * HOUR });
        return json({ accepted: true }, 202);
      });
    }
    if (path === "/admin/batch") {
      const now = Date.now();
      return this.storage.transaction(async tx => {
        // Expire operational records only, never unsent feedback.
        for (const prefix of ["rate:", "id:", "seen:"]) {
          const keys = await tx.list({ prefix });
          for (const [key, value] of keys) if (value.expires <= now) await tx.delete(key);
        }
        const active = await tx.get("batch");
        if (active) return json({ batch: active });
        const pending = await tx.list({ prefix: "pending:", limit: MAX_PENDING });
        const entries = [];
        let bodyBudget = 0;
        for (const { digest, ...entry } of [...pending.values()].sort((a, b) => a.receivedAt - b.receivedAt || a.id.localeCompare(b.id))) {
          const cost = entry.subject.length + entry.message.length + 4 * entry.message.split("\n").length + 300;
          if (entries.length >= BATCH_SIZE || bodyBudget + cost > 50_000) break;
          entries.push(entry);
          bodyBudget += cost;
        }
        if (!entries.length) return json({ batch: null });
        const batch = { id: crypto.randomUUID(), createdAt: now, entries };
        await tx.put("batch", batch);
        return json({ batch });
      });
    }
    if (path === "/admin/ack") {
      const ack = await request.json();
      if (!ack || typeof ack.id !== "string" || !UUID.test(ack.id) || !Number.isSafeInteger(ack.issue) || ack.issue <= 0)
        return json({ error: "invalid ack" }, 400);
      return this.storage.transaction(async tx => {
        const active = await tx.get("batch");
        if (active?.id !== ack.id) {
          const last = await tx.get("lastAck");
          return last?.id === ack.id && last.issue === ack.issue ? json({ acknowledged: true }) : json({ error: "batch mismatch" }, 409);
        }
        for (const entry of active.entries) await tx.delete("pending:" + entry.id);
        const count = (await tx.get("pendingCount")) || 0;
        await tx.put("pendingCount", Math.max(0, count - active.entries.length));
        await tx.put("lastAck", { id: ack.id, issue: ack.issue });
        await tx.delete("batch");
        return json({ acknowledged: true });
      });
    }
    return json({ error: "not found" }, 404);
  }
}
