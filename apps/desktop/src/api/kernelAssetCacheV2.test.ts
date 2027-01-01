// @vitest-environment node
import {afterEach, beforeEach, describe, expect, it, vi} from "vitest";
import {initializeCachedKernelV2} from "./kernelAssetCacheV2";

const origin = "https://example.test";
const asset = new URL(origin+"/TOMO3D/assets/prism_bg-Abc12.wasm");
const older = new URL(origin+"/TOMO3D/assets/prism_bg-Older.wasm");
const oldest = new URL(origin+"/TOMO3D/assets/prism_bg-Oldest.wasm");
const wasm = () => new Response(Uint8Array.of(0,97,115,109,1,0,0,0), {headers:{"Content-Type":"application/wasm"}});
const malformed = () => new Response("broken",{headers:{"Content-Type":"application/wasm"}});
const compile = vi.fn(async (input?: {module_or_path: Response}) => {
  return input ? WebAssembly.compileStreaming(input.module_or_path) : "default-network";
});
const data = new Map<string,Response>();
const fetcher = vi.fn(async (_url: URL) => wasm());
const put = vi.fn(async (key: string, value: Response) => { data.set(key, value.clone()); });
const del = vi.fn(async (key: string|Request) => data.delete(typeof key==="string"?key:key.url));
const cache = {
  match: vi.fn(async (key:string) => data.get(key)?.clone()),
  keys: vi.fn(async () => [...data.keys()].map(key=>new Request(key))),
  put, delete:del,
};
const cacheOpen = vi.fn(async()=>cache);
beforeEach(()=>{
  vi.resetAllMocks();
  data.clear();
  compile.mockImplementation(async input => input ? WebAssembly.compileStreaming(input.module_or_path) : "default-network");
  fetcher.mockImplementation(async () => wasm());
  put.mockImplementation(async (key,value) => {data.set(key,value.clone());});
  del.mockImplementation(async key=>data.delete(typeof key==="string"?key:key.url));
  cache.match.mockImplementation(async key=>data.get(key)?.clone());
  cache.keys.mockImplementation(async()=>[...data.keys()].map(key=>new Request(key)));
  cacheOpen.mockImplementation(async()=>cache);
  vi.stubGlobal("location",new URL(origin));
  vi.stubGlobal("caches",{open:cacheOpen});
  vi.stubGlobal("fetch",fetcher);
});
afterEach(()=>vi.unstubAllGlobals());

describe("immutable browser kernel asset cache",()=>{
  it("fetches an empty cache exactly once, compiles real WASM, retains it for a fresh worker",async()=>{
    expect(await initializeCachedKernelV2(compile,asset)).toBeInstanceOf(WebAssembly.Module);
    await vi.waitFor(()=>expect(data.has(asset.href)).toBe(true));
    expect(await initializeCachedKernelV2(compile,asset)).toBeInstanceOf(WebAssembly.Module);
    expect(fetcher).toHaveBeenCalledTimes(1);
    expect(compile).toHaveBeenCalledTimes(2);
    expect(put).toHaveBeenCalledTimes(1);
  });
  it("new content URL never serves an old version and old versions are bounded",async()=>{
    data.set(oldest.href,wasm());data.set(older.href,wasm());
    expect(await initializeCachedKernelV2(compile,asset)).toBeInstanceOf(WebAssembly.Module);
    expect(fetcher).toHaveBeenCalledWith(asset);
    await vi.waitFor(()=>expect([...data.keys()]).toEqual([older.href,asset.href]));
  });
  it("serves a cached module without a network connection",async()=>{
    data.set(asset.href,wasm());
    fetcher.mockRejectedValue(Error("offline"));
    expect(await initializeCachedKernelV2(compile,asset)).toBeInstanceOf(WebAssembly.Module);
    expect(fetcher).not.toHaveBeenCalled();
  });
  it("deletes corrupt cached bytes and compiles a fresh response",async()=>{
    data.set(asset.href,malformed());
    expect(await initializeCachedKernelV2(compile,asset)).toBeInstanceOf(WebAssembly.Module);
    expect(del).toHaveBeenCalledWith(asset.href);
    expect(fetcher).toHaveBeenCalledTimes(1);
    expect(compile).toHaveBeenCalledTimes(2);
  });
  it("does not reuse a partial cached response or retain a failed network module",async()=>{
    data.set(asset.href,new Response("partial",{status:206,headers:{"Content-Type":"application/wasm"}}));
    fetcher.mockImplementation(async()=>malformed());
    await expect(initializeCachedKernelV2(compile,asset)).rejects.toThrow();
    expect(del).toHaveBeenCalledWith(asset.href);
    expect(compile).toHaveBeenCalledTimes(1);
    expect(put).not.toHaveBeenCalled();
  });
  it("falls back to the binding when access is denied, unversioned or cross-origin",async()=>{
    cacheOpen.mockRejectedValue(Error("denied"));
    expect(await initializeCachedKernelV2(compile,asset)).toBe("default-network");
    expect(await initializeCachedKernelV2(compile,new URL(origin+"/prism_bg.wasm"))).toBe("default-network");
    expect(await initializeCachedKernelV2(compile,new URL("https://other.test/prism_bg-abc.wasm"))).toBe("default-network");
    expect(fetcher).not.toHaveBeenCalled();
  });
  it("never delays the native initialization while storage writes are pending",async()=>{
    let release!:()=>void;
    put.mockImplementation(()=>new Promise<void>(resolve=>{release=resolve;}));
    expect(await initializeCachedKernelV2(compile,asset)).toBeInstanceOf(WebAssembly.Module);
    expect(put).toHaveBeenCalledTimes(1);
    release();
  });
  it("storage quota failure cannot lose a successfully initialized kernel",async()=>{
    put.mockRejectedValue(Error("quota"));
    expect(await initializeCachedKernelV2(compile,asset)).toBeInstanceOf(WebAssembly.Module);
    expect(fetcher).toHaveBeenCalledTimes(1);
  });
});
