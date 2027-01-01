// Retain only immutable, content-named product WASM. The HTTP cache can be
// cleared or revalidated independently of storage (notably on browser reload).
// No service worker, project data or document state participates in this cache.
const cacheName = "tomo3d-exact-kernel-assets-v2";
const assetName = /\/prism_bg-[A-Za-z0-9_-]+\.wasm$/;
type Initialize = (input?: {module_or_path: Response}) => Promise<unknown>;

function completeWasm(response: Response) {
  return response.status === 200 && response.headers.get("content-type")?.split(";")[0].trim().toLowerCase() === "application/wasm";
}

async function retain(cache: Cache, url: string, response: Response) {
  await cache.put(url, response);
  // Keep the current asset and at most one older version for a concurrent tab.
  const previous = (await cache.keys()).filter(key => key.url !== url && assetName.test(new URL(key.url).pathname));
  for (const key of previous.slice(0, Math.max(0, previous.length - 1))) await cache.delete(key);
}

export async function initializeCachedKernelV2(init: Initialize, url: URL): Promise<unknown> {
  if (url.origin !== globalThis.location.origin || !assetName.test(url.pathname)) return init();
  let cache: Cache | undefined;
  let hit: Response | undefined;
  try {
    cache = await globalThis.caches.open(cacheName);
    hit = await cache.match(url.href);
  } catch {
    // Storage may be unavailable, forbidden or full; the original network path works.
    return init();
  }
  if (hit) {
    if (completeWasm(hit)) {
      try { return await init({module_or_path:hit}); }
      catch { /* A truncated or invalid cached module must be fetched again. */ }
    }
    try { await cache.delete(url.href); } catch { /* network fallback still works */ }
  }
  const response = await fetch(url);
  // The binding remains the authority for streaming compilation and failures.
  // Do not cache a partial/error response or persist bytes that fail compilation.
  const copy = completeWasm(response) ? response.clone() : undefined;
  try {
    const result = await init({module_or_path:response});
    if (copy) void retain(cache, url.href, copy).catch(() => {});
    return result;
  } catch (error) {
    if (copy) void copy.body?.cancel().catch(() => {});
    throw error;
  }
}
