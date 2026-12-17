import assert from 'node:assert/strict';

const docId = 'p0-proof';
const shellId = 'p0-box';
const request = (op, fields = {}) => ({ protocolVersion: 1, documentId: docId, op, ...fields });
const verifyOk = (reply, revision, size) => {
  assert.equal(reply.protocolVersion, 1);
  assert.equal(reply.documentId, docId);
  assert.equal(reply.ok, true, JSON.stringify(reply.error));
  assert.equal(reply.revision, revision);
  assert.equal(reply.bodies.length, size);
  return reply;
};
const reject = (reply, message) => {
  assert.equal(reply.ok, false, message);
  assert.equal(reply.protocolVersion, 1);
  assert.equal(typeof reply.error.code, 'string');
  assert.ok(reply.error.code.length > 0, message);
};

function topology(body) {
  const names = ['vertices', 'edges', 'coedges', 'loops', 'faces'];
  const sizes = [8, 12, 24, 6, 6];
  assert.equal(body.shell.id,shellId);
  assert.equal(body.shell.faces.length, 6);
  const maps = names.map((name, i) => {
    const rows = body[name];
    assert.equal(rows.length, sizes[i]);
    const map = new Map(rows.map(row => [row.id,row]));
    assert.equal(map.size, sizes[i]);
    assert.ok([...map.keys()].every(id => typeof id === 'string' && id.length > 0));
    return map;
  });
  const [vertices, edges, coedges, loops, faces] = maps;
  assert.equal(new Set([...edges.values()].flatMap(e => [e.start,e.end])).size, 8);
  for (const e of edges.values()) assert.ok(vertices.has(e.start) && vertices.has(e.end) && e.start !== e.end);
  for (const fid of body.shell.faces) {
    const face = faces.get(fid);
    assert.equal(face.loops.length, 1);
    const loop = loops.get(face.loops[0]);
    let id = loop.first;
    const visited = new Set();
    for (let i=0; i<4; i++) {
      assert.ok(!visited.has(id));
      visited.add(id);
      const c = coedges.get(id);
      const e = edges.get(c.edge);
      const twin = coedges.get(c.twin);
      const next = coedges.get(c.next);
      assert.equal(twin.twin, id);
      assert.equal(twin.edge, c.edge);
      assert.notEqual(twin.reversed, c.reversed);
      assert.equal(c.reversed ? e.start : e.end,
        next.reversed ? edges.get(next.edge).end : edges.get(next.edge).start);
      id = c.next;
    }
    assert.equal(id,loop.first);
  }
  const idGraph = names.map(name => body[name].map(({ point, ...row }) => row));
  return { faces, edges, idGraph };
}

const flat = rows => rows.flat(Infinity);
function bodyAndDisplay(row, volume) {
  const {body,display} = row;
  const {faces,edges: archiveEdges,idGraph} = topology(body);
  const {positions,normals,indices,edges,edgeSegmentIds} = display;
  const p = flat(positions), n = flat(normals), e = flat(edges);
  assert.equal(p.length, 72);
  assert.equal(n.length, p.length);
  assert.equal(indices.length, 36);
  assert.equal(e.length, 72);
  assert.equal(edgeSegmentIds.length,e.length / 6);
  assert.equal(new Set(edgeSegmentIds).size,12);
  const vertex = new Map(body.vertices.map(v => [v.id,v.point]));
  for (const [i,id] of edgeSegmentIds.entries()) {
    const {start,end} = archiveEdges.get(id);
    const seg = [e.slice(i*6,i*6+3),e.slice(i*6+3,i*6+6)];
    const expected = [vertex.get(start),vertex.get(end)];
    assert.deepEqual(seg.toSorted(),expected.toSorted(),'display edge ID is not this archive edge');
  }
  for (const buf of [p,n,e]) assert.ok(buf.every(Number.isFinite));
  assert.ok(indices.every(i => Number.isInteger(i) && i >= 0 && i < p.length / 3));
  assert.equal(display.volume, volume);
  const tags = display.triangleFaceIds;
  assert.equal(tags.length, indices.length / 3);
  assert.equal(new Set(tags).size, 6);
  for (const id of tags) assert.ok(faces.has(id));
  const vertexById = id => body.vertices.find(v => v.id === id).point.join(',');
  const loopById = id => body.loops.find(l => l.id === id);
  const coedgeById = id => body.coedges.find(c => c.id === id);
  for (const [id,face] of faces) {
    assert.equal(tags.filter(x => x === id).length, 2);
    const first = loopById(face.loops[0]).first;
    const allowed = new Set();
    let at=first;
    do {
      const c = coedgeById(at); const e = archiveEdges.get(c.edge);
      allowed.add(vertexById(e.start)); allowed.add(vertexById(e.end));
      at=c.next;
    } while (at!==first);
    tags.forEach((tag,i) => {
      if (tag !== id) return;
      for (const j of indices.slice(i*3,i*3+3)) {
        assert.ok(allowed.has(p.slice(j*3,j*3+3).join(',')), 'triangle assigned to wrong face');
      }
    });
  }
  return {body,display,idGraph};
}

const contract = {
  create: shellId => ({op:'createBox', shellId, dims:[6,4,3]}),
  resize: shellId => ({op:'resizeFace', shellId, faceId:`${shellId}/face/z+`, distance:-1}),
  corrupt: checkpoint => {
    const copy = structuredClone(checkpoint);
    copy.bodies[0].coedges[0].twin = 'missing/coedge';
    return {checkpoint:copy};
  },
};
export async function replay(send, restart) {
  const rows = [];
  async function call(name, q) {
    const raw = JSON.stringify(q);
    const response = await send(raw);
    const reply = typeof response === 'string' ? JSON.parse(response) : response;
    assert.equal(typeof response,'string','P0 wire transport must preserve raw Rust bytes');
    rows.push({name,raw,replyRaw:response,reply});
    return reply;
  }
  verifyOk(await call('open', request('open')), 0, 0);
  const create = contract.create(shellId);
  const seed = bodyAndDisplay(verifyOk(await call('create', request('apply', {
    expectedRevision: 0, command: create,
  })), 1, 1).bodies[0], 72);
  const move = contract.resize(shellId);
  const edit = bodyAndDisplay(verifyOk(await call('face resize', request('apply', {
    expectedRevision: 1, command: move,
  })), 2, 1).bodies[0], 48);
  assert.deepEqual(edit.idGraph, seed.idGraph, 'topology identity changed on a face offset');
  assert.notDeepEqual(edit.display.positions, seed.display.positions);
  assert.deepEqual(edit.display.triangleFaceIds, seed.display.triangleFaceIds);
  const undo = verifyOk(await call('undo', request('undo', {expectedRevision: 2})), 3, 1);
  assert.deepEqual(undo.bodies[0], {body:seed.body,display:seed.display});
  const savedWithRedo = verifyOk(await call('checkpoint with redo frame', request('checkpoint')), 3, 1);
  assert.equal(savedWithRedo.checkpoint.undo.length,1);
  assert.equal(savedWithRedo.checkpoint.redo.length,1);
  const redo = verifyOk(await call('redo', request('redo', {expectedRevision: 3})), 4, 1);
  assert.deepEqual(redo.bodies[0], {body:edit.body,display:edit.display});
  const save = verifyOk(await call('checkpoint', request('checkpoint')), 4, 1);
  assert.ok(save.checkpoint, 'missing checkpoint bytes');
  reject(await call('stale revision', request('apply', {expectedRevision: 3, command:move})), 'accepted stale edit');
  assert.deepEqual(await call('read after stale', request('read')), redo);
  reject(await call('corrupt restore', request('restore', {
    expectedRevision: 4, ...contract.corrupt(save.checkpoint),
  })), 'accepted corrupt archive');
  assert.deepEqual(await call('read after corrupt', request('read')), redo);
  const post = verifyOk(await call('undo after failures', request('undo', {expectedRevision: 4})), 5, 1);
  assert.deepEqual(post.bodies, undo.bodies, 'rejected commands changed the history cursor');
  verifyOk(await call('redo after failures', request('redo', {expectedRevision: 5})), 6, 1);
  const closed = verifyOk(await call('close', request('close', {expectedRevision: 6})), 6, 0);
  assert.ok(closed.ok);
  reject(await call('read closed generation', request('read')), 'closed generation still readable');
  const sameHost = verifyOk(await call('reopen same host', request('open', {checkpoint:save.checkpoint})), 7, 1);
  assert.deepEqual(sameHost.bodies,redo.bodies);
  reject(await call('closed generation packet cannot revive', request('undo', {expectedRevision: 4})),
    'old packet became valid after reopening in the same host');
  await restart();
  const reopened = verifyOk(await call('cold reopen', request('open', {checkpoint:savedWithRedo.checkpoint})), 3, 1);
  assert.deepEqual(reopened.bodies,undo.bodies);
  const coldRedo = verifyOk(await call('cold archive redo', request('redo', {expectedRevision: 3})), 4, 1);
  assert.deepEqual(coldRedo.bodies,redo.bodies,'cold reopen lost persisted redo target');
  const coldUndo = verifyOk(await call('cold archive undo', request('undo', {expectedRevision: 4})), 5, 1);
  assert.deepEqual(coldUndo.bodies,undo.bodies,'cold reopen lost persisted undo target');
  return rows;
}

export function compare(nativeRows, workerRows) {
  assert.equal(nativeRows.length, workerRows.length);
  nativeRows.forEach((row, i) => {
    const worker = workerRows[i];
    assert.equal(row.name,worker.name);
    assert.equal(row.raw,worker.raw,'native and browser must use identical serialized requests');
    assert.equal(row.replyRaw,worker.replyRaw,`nonidentical native/Worker response bytes: ${row.name}`);
    assert.deepEqual(row.reply,worker.reply,`nonidentical native/Worker receipt: ${row.name}`);
  });
  return {requests:nativeRows.length, exactlyEqualReceipts:nativeRows.length};
}
