# TOMO3D public feedback queue

The right-hand Rhino rail and SketchUp tray expose the same bilingual feedback dialog. Submission is opt-in: title, details, bug/feature category, app version and an anonymous random retry ID only. The app does not collect project, geometry, screenshots, logs, account identifiers or contact fields. The dialog tells users to omit secrets/personal information and explicitly consent to public GitHub publication. Feedback text is rendered as plain indented code in a digest issue; no user-provided titles, HTML, links or mentions become issue instructions.

## Deployment (maintainer; not enabled by merely merging this code)

1. Deploy the independent Cloudflare Worker using an account-authorized Wrangler session with Workers and Durable Object permissions:
   ```sh
   cd services/feedback
   npx wrangler@4.158.0 deploy
   npx wrangler@4.158.0 secret put FEEDBACK_ADMIN_SECRET
   ```
   Generate a high-entropy secret at least 32 characters, and enter it only through private secret interfaces. Never commit it or expose it in a VITE variable. The SQLite Durable Object migration creates the queue. Check the hosting account's usage allowances before deploying.
2. In TOMO3D repository Settings → Actions → Variables, set `TOMO_FEEDBACK_URL` to the Worker HTTPS **origin**, not a route. In Actions Secrets, set `TOMO_FEEDBACK_ADMIN_SECRET` to the same Worker secret. The scheduled workflow uses the repository's short-lived `GITHUB_TOKEN` with `issues:write`; the Worker/client receives no GitHub token. Confirm repository Actions allows the scheduled workflow and issue writes.
3. The normal Pages/Studio/desktop build pipelines pass only the public endpoint as `VITE_TOMO_FEEDBACK_URL`. Rebuild/distribute as appropriate (no need to change version just to configure a development build). Without a configured endpoint, the dialog transparently marks automatic submission unavailable and links to the manual GitHub issue form.
4. Cron is 00:00/12:00 UTC (08:00/20:00 China time); GitHub scheduled execution may be delayed; inactive public repositories may have scheduled workflows disabled after 60 days. Empty queues create no issue. Manual workflow dispatch is available for genuinely pending, consented feedback, not for creating test spam.

The Worker admits the published Studio and GitHub Pages origins and normal Tauri local origins. Additional hosted origins must be explicitly allowed in the Worker. A CORS header is not authentication: abuse is limited via a short-lived keyed hourly IP bucket (no raw IP persisted), bounded body/queue size, duplicate-content and request-ID suppression. Pending entries survive offline publishers. Each active batch persists before posting; its marker is used to recover a successfully created issue if the response was lost. Acknowledgement removes exactly that confirmed batch. The scheduled workflow is serialized; all publication must use that workflow, not multiple concurrent publisher instances.

Operational hashes/buckets expire and are pruned during scheduled publication; unacknowledged feedback remains in the queue until a digest is confirmed. Issue bodies are public once published. Do not log request payloads or Worker/GitHub secrets. Review the queue capacity and error alerts as ordinary service operations. This feature is not analytics or crash telemetry.

## Local verification

```sh
node --test services/feedback/feedback.test.mjs
```

Tests use isolated synthetic submissions and an in-memory storage adapter/mock GitHub API. No tests post a live public issue. For local dev only, run Wrangler locally and set `VITE_TOMO_FEEDBACK_URL` to its loopback origin; use the supported public CORS origins for deployed testing, or explicitly extend the local test allowlist. Do not add permissive production CORS or real credentials to test code.

### Real local Worker/SQLite verification

Use a fresh, disposable local persistence directory and a **synthetic** test-only secret:

```sh
npx wrangler@4.158.0 dev --local --ip 127.0.0.1 --port 14819 --persist-to .local-feedback-smoke --var FEEDBACK_ADMIN_SECRET:synthetic-only-test-secret-0000000000000000
# In another terminal in services/feedback:
node local-smoke.mjs reserve
# Stop the local Worker and restart with the same command/path; then:
node local-smoke.mjs acknowledge <printed-batch-ID>
```

This smoke uses only loopback SQLite storage and a synthetic issue number. It verifies cold durability, concurrent 5/hour rate admission, stable reservation and idempotent acknowledgement, without calling GitHub. A browser proof is available at `apps/desktop/proofs/product-feedback.py` for a local Vite app with `VITE_TOMO_FEEDBACK_URL=https://feedback.example`; the browser intercepts every feedback request, including the failure/retry.

Before production enabling: verify the account's Workers plan/limits, deploy and set the private secret, validate the deployed OPTIONS origin and invalid/unauthenticated request behavior, then confirm an empty authenticated batch. Only after successful checks configure GitHub Actions secret/variable and enable builds. Do not submit synthetic reports to production. GitHub permits `issues:write` via its short-lived workflow token. No user feedback should become public except actual consented submissions.
