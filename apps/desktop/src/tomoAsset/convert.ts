// The worker owns the temporary import graph and releases it after conversion.
// Neither the active modeling session nor its undo stack is involved.
export function convertAssetFile(source: File) {
  return new Promise<File>((resolve, reject) => {
    const worker = /\.skp$/i.test(source.name)
      ? new Worker(new URL("./skp.worker.ts", import.meta.url), { type: "module" })
      : new Worker(new URL("./step.worker.ts", import.meta.url), { type: "module" });
    worker.onerror = (e) => {
      worker.terminate();
      reject(Error(e.message || "资产转换器未能加载"));
    };
    worker.onmessage = ({ data }) => {
      worker.terminate();
      if (data.error) reject(Error(data.error));
      else
        resolve(
          new File([data.bytes], source.name.replace(/\.(step|stp|skp)$/i, ".glb"), { type: "model/gltf-binary" }),
        );
    };
    worker.postMessage(source);
  });
}
