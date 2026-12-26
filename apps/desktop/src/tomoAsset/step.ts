// The worker owns the temporary STEP graph and releases it after conversion.
// Neither the active modeling session nor its undo stack is involved.
export function stepFile(source: File) {
  return new Promise<File>((resolve, reject) => {
    const worker = new Worker(new URL("./step.worker.ts", import.meta.url), { type: "module" });
    worker.onerror = (e) => {
      worker.terminate();
      reject(Error(e.message || "STEP 转换器未能加载"));
    };
    worker.onmessage = ({ data }) => {
      worker.terminate();
      if (data.error) reject(Error(data.error));
      else
        resolve(
          new File([data.bytes], source.name.replace(/\.(step|stp)$/i, ".glb"), { type: "model/gltf-binary" }),
        );
    };
    worker.postMessage(source);
  });
}
