// Read-only observation of actual native Worker receipts and Three render submissions.
// No input, frame scheduling, selection or document state is synthesized here.
const bench = window.b4 = {calls: [], firstDraw: null, frame: null, arm: null, orbit: null};
const events = window.__THREE_DEVTOOLS__ = new EventTarget();
const seen = new WeakSet();
const source = o => o.isMesh && !o.isInstancedMesh &&
  o.parent?.matrixAutoUpdate === false && o.geometry?.index?.count > 0 &&
  o.parent.children.length === 2 && o.parent.children.some(c => c.isLineSegments);
const batch = o => o.isMesh && o.name === 'exact-cad-body-display-batch' &&
  Array.isArray(o.userData.exactBodyBatchSources);
bench.armDraw = count => {
  bench.arm = {count, start: performance.now(), done: null, maxSubmitted: 0};
};
bench.pose = () => {
  const f = bench.frame;
  return f && {position: f.camera.position.toArray(), quaternion: f.camera.quaternion.toArray(),
    orthographic: !!f.camera.isOrthographicCamera};
};
bench.startOrbit = () => {
  bench.orbit = {start: performance.now(), frames: [], submit: [], calls: [], triangles: [],
    lines: [], effectiveDpr: [], previous: null};
};
bench.finishOrbit = () => {
  const orbit = bench.orbit;
  bench.orbit = null;
  return {...orbit, end: performance.now()};
};
events.addEventListener('observe', e => {
  const renderer = e.detail;
  if (!renderer.isWebGLRenderer || seen.has(renderer)) return;
  seen.add(renderer);
  const original = renderer.render.bind(renderer);
  renderer.render = (scene, camera) => {
    if (renderer.getRenderTarget() !== null || !scene.isScene ||
        !renderer.domElement.closest('.viewport3d')) return original(scene, camera);
    const arm = bench.arm, observed = [], drawn = new Set();
    let bodyDraws = 0, batchDraws = 0;
    if (arm && !arm.done && camera.isPerspectiveCamera) scene.traverseVisible(o => {
      const packed = batch(o);
      if (!packed && !source(o)) return;
      const before = o.onAfterRender;
      observed.push([o, before]);
      o.onAfterRender = function (...args) {
        bodyDraws++;
        if (packed) {
          batchDraws++;
          for (const id of o.userData.exactBodyBatchSources) drawn.add(id);
        } else drawn.add(o.uuid);
        return before?.apply(this, args);
      };
    });
    const start = performance.now();
    let result;
    try { result = original(scene, camera); }
    finally { for (const [obj, fn] of observed) obj.onAfterRender = fn; }
    const end = performance.now(), info = renderer.info.render;
    bench.frame = {scene, camera, canvas: renderer.domElement, renderer};
    if (bench.firstDraw === null) bench.firstDraw = end;
    if (arm && !arm.done) {
      arm.maxSubmitted = Math.max(arm.maxSubmitted, drawn.size);
      if (drawn.size === arm.count) arm.done = {at: end, drawnCount: drawn.size, bodyDraws,
        batchDraws, renderCalls: info.calls, triangles: info.triangles, lines: info.lines};
    }
    const orbit = bench.orbit;
    if (orbit && camera.isPerspectiveCamera) {
      if (orbit.previous !== null) orbit.frames.push(start - orbit.previous);
      orbit.previous = start;
      orbit.submit.push(end - start);
      orbit.calls.push(info.calls);
      orbit.triangles.push(info.triangles);
      orbit.lines.push(info.lines);
      orbit.effectiveDpr.push(renderer.getPixelRatio());
    }
    return result;
  };
});
const send = Worker.prototype.postMessage, workers = new WeakMap();
Worker.prototype.postMessage = function (msg, ...rest) {
  let pending = workers.get(this);
  if (!pending) {
    pending = new Map(); workers.set(this, pending);
    this.addEventListener('message', ({data}) => {
      const request = pending.get(data?.id);
      if (!request) return;
      pending.delete(data.id);
      const at = performance.now(), text = data.output;
      if (typeof text !== 'string') {
        bench.calls.push({...request, at, ok: false, error: data.transportError});
        return;
      }
      // Do not JSON.parse the full large payload again on the main thread.
      // The sorted production reply writes revision after the potentially huge result;
      // also accept explicit top-level revision before result if serializer order changes.
      const header = text.slice(0, 2048).split(/"result"\s*:/, 1)[0];
      const revision = /"revision"\s*:\s*(\d+)/.exec(header) ??
        /,"revision"\s*:\s*(\d+)\s*}\s*$/.exec(text.slice(-128));
      bench.calls.push({...request, at, rpcMs: at-request.start,
        ok: /"ok"\s*:\s*true/.test(header), revision: revision ? Number(revision[1]) : null,
        replyCodeUnits: text.length, error: /"code"\s*:\s*"([^"]+)"/.exec(header)?.[1]});
    });
  }
  if (typeof msg?.input === 'string') {
    // Only the request header is needed; stage_open may carry a 154 MB checkpoint.
    const header = msg.input.slice(0, 2048).split(/"(archive|source|payload)"\s*:/, 1)[0];
    const op = /"op"\s*:\s*"(stage_open|read|checkpoint|execute)"/.exec(header);
    if (op && /"protocolVersion"\s*:\s*2/.test(header))
      pending.set(msg.id, {op: op[1], start: performance.now()});
  }
  return send.call(this, msg, ...rest);
};
