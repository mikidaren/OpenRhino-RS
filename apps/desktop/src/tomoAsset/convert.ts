// The worker owns the temporary import graph and releases it after conversion.
// Neither the active modeling session nor its undo stack is involved.
export function convertAssetFile(source: File) {
  return new Promise<File>((resolve, reject) => {
    let settled = false;
    const worker = /\.skp$/i.test(source?.name ?? "")
      ? new Worker(new URL("./skp.worker.ts", import.meta.url), { type: "module" })
      : new Worker(new URL("./step.worker.ts", import.meta.url), { type: "module" });
    const finish = (callback: () => void) => {
      if (settled) return;
      settled = true;
      try {
        worker.terminate();
      } catch {
        // ignore
      }
      callback();
    };
    worker.onerror = (e: any) => {
      finish(() => reject(new Error(e?.message || "资产转换器未能加载")));
    };
    worker.onmessage = ({ data }: { data?: any }) => {
      if (settled) return;
      if (!data || data.error) {
        finish(() => reject(new Error(data?.error || "资产转换失败")));
        return;
      }
      const bytes = data.bytes;
      if (!(bytes instanceof ArrayBuffer) && !ArrayBuffer.isView(bytes)) {
        finish(() => reject(new Error("资产转换失败")));
        return;
      }
      const copy = new Uint8Array(bytes.byteLength);
      copy.set(bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength));
      const baseName = (source?.name ?? "asset").replace(/\.(step|stp|skp)$/i, "");
      const outputName = baseName.toLowerCase().endsWith(".glb") ? baseName : `${baseName}.glb`;
      finish(() => resolve(new File([copy], outputName, { type: "model/gltf-binary" })));
    };
    try {
      worker.postMessage(source);
    } catch (error) {
      finish(() => reject(error instanceof Error ? error : new Error(String(error))));
    }
  });
}