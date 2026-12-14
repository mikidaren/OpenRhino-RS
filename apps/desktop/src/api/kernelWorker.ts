// Each endpoint owns its own lazy worker, request IDs and restart boundary.
export function kernelWorker(create: () => Worker) {
  let worker: Worker | undefined;
  let sequence = 0;
  const pending = new Map<number, (raw?: string) => void>();

  function stop(port: Worker) {
    if (worker !== port) return;
    worker = undefined;
    port.terminate();
    pending.forEach(done => done());
  }

  function start() {
    const port = create();
    port.onerror = port.onmessageerror = () => stop(port);
    port.onmessage = ({ data }) => {
      if (port !== worker) return;
      const done = pending.get(data?.id);
      if (!done || typeof data.output !== "string") return stop(port);
      done(data.output);
    };
    return port;
  }

  return function callWorker(input: string) {
    const port = worker ??= start();
    const id = ++sequence;
    return new Promise<string | undefined>(resolve => {
      const timer = setTimeout(() => stop(port), 30_000);
      pending.set(id, raw => {
        clearTimeout(timer);
        pending.delete(id);
        resolve(raw);
      });
      try { port.postMessage({ id, input }); } catch { stop(port); }
    });
  };
}
