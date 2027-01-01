// GitHub Actions supplies the repository-scoped GITHUB_TOKEN; no PAT is sent to the Worker.
import { pathToFileURL } from "node:url";

const uuid = /^[0-9a-f-]{36}$/i;
const codeBlock = text => text.split("\n").map(line => "    " + line).join("\n");
export function issueBody(batch) {
  if (!uuid.test(batch.id) || !Array.isArray(batch.entries)) throw Error("Invalid batch");
  const marker = "<!-- tomo-feedback-batch:" + batch.id + " -->";
  const body = [marker, "Opt-in public feedback from TOMO3D. Individual reports below are plain text.", ...batch.entries.map((e, i) =>
    "### Report " + (i + 1) + "\n\n" + codeBlock("Type: " + e.category + "\nVersion: " + e.version + "\nTitle: " + e.subject + "\n\n" + e.message))].join("\n\n");
  if (body.length > 60_000) throw Error("Feedback batch too large");
  return { marker, body };
}
export async function publish({ apiUrl, repo, githubToken, endpoint, adminSecret, fetcher = fetch, maxBatches = 25 }) {
  const base = new URL(endpoint);
  if (base.protocol !== "https:" || base.username || base.password || base.search || base.hash || base.pathname !== "/") throw Error("Invalid feedback endpoint");
  const api = apiUrl.replace(/\/$/, "") + "/repos/" + repo + "/issues";
  const admin = async (path, body) => {
    const response = await fetcher(new URL(path, base), { method: "POST", redirect: "error", headers: { Authorization: "Bearer " + adminSecret, "content-type": "application/json" }, body: JSON.stringify(body) });
    if (!response.ok) throw Error("Feedback queue HTTP " + response.status);
    return response.json();
  };
  const ghHeaders = { Authorization: "Bearer " + githubToken, Accept: "application/vnd.github+json", "content-type": "application/json", "User-Agent": "TOMO3D-feedback" };
  async function github(path, init = {}) {
    const response = await fetcher(api + path, { ...init, redirect: "error", headers: ghHeaders });
    if (!response.ok) throw Error("GitHub Issues HTTP " + response.status);
    return response.json();
  }
  let sent = 0;
  for (let n = 0; n < maxBatches; n++) {
    const { batch } = await admin("/admin/batch", {});
    if (!batch) return sent;
    const { marker, body } = issueBody(batch);
    // Since the worker persists the active batch before publication, recover
    // a lost HTTP response by scanning all issues updated since reservation.
    const since = encodeURIComponent(new Date(batch.createdAt - 60_000).toISOString());
    let issue = null;
    for (let page = 1; ; page++) {
      const items = await github("?state=all&sort=updated&direction=asc&per_page=100&page=" + page + "&since=" + since);
      issue = items.find(item => !item.pull_request && item.body?.startsWith(marker + "\n"));
      if (issue || items.length < 100) break;
    }
    if (!issue) issue = await github("", { method: "POST", body: JSON.stringify({ title: "TOMO3D feedback digest · " + new Date(batch.createdAt).toISOString().slice(0, 16) + " UTC", body }) });
    if (!Number.isSafeInteger(issue.number)) throw Error("GitHub did not return an issue number");
    const ack = await admin("/admin/ack", { id: batch.id, issue: issue.number });
    if (!ack.acknowledged) throw Error("Queue acknowledgement failed");
    sent++;
  }
  return sent;
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { GITHUB_API_URL = "https://api.github.com", GITHUB_REPOSITORY, GITHUB_TOKEN, TOMO_FEEDBACK_URL, TOMO_FEEDBACK_ADMIN_SECRET } = process.env;
  if (!GITHUB_REPOSITORY || !GITHUB_TOKEN || !TOMO_FEEDBACK_URL || !TOMO_FEEDBACK_ADMIN_SECRET) throw Error("Missing feedback publishing configuration");
  console.log("Acknowledged feedback digests:", await publish({ apiUrl: GITHUB_API_URL, repo: GITHUB_REPOSITORY, githubToken: GITHUB_TOKEN, endpoint: TOMO_FEEDBACK_URL, adminSecret: TOMO_FEEDBACK_ADMIN_SECRET }));
}
