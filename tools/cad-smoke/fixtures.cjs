// Independently authored v2 fixtures: no app imports or captured projects.
function project(name) {
  return {
    schemaVersion: 2, app: "OpenRhino-RS", name,
    blueprint: { version: "1.0", name, nodes: [], wires: [] },
    layers: [{ name: "Default", color: [166, 176, 186] }],
    activeLayer: "Default", meshes: [], curves: [],
  };
}

function loftFixture() {
  const scene = project("Loft probe");
  function square(id, r, z) {
    return {
      id, name: id, kind: "Polyline", closed: true, layer: "Default",
      points: [[-r,-r],[r,-r],[r,r],[-r,r],[-r,-r]].map(([x,y]) => ({x,y,z})),
    };
  }
  // Pick order must be the reverse of storage order.
  scene.curves = [square("Outside", 5, 0), square("Inside", 3, 3)];
  return scene;
}

function matchFixture() {
  const scene = project("Match probe");
  scene.subdCages = [];
  for (const [id, y0, y1] of [["Source",-7,-1], ["Target",1,7]]) {
    const vertices = [[-5,y0,0],[5,y0,0],[5,y1,0],[-5,y1,0]];
    const common = { name: id, layer: "Default", color: [50,168,148] };
    scene.meshes.push({
      ...common, id, positions: [0,1,2,0,2,3].map(i => vertices[i]),
      indices: [0,1,2,3,4,5], normals: Array(6).fill([0,0,1]),
      edges: [0,1,1,2,2,3,3,0].map(i => vertices[i]),
    });
    scene.subdCages.push({ meshId: id, cage: {
      ...common, vertices, faces: [[0,1,2,3]], smooth: false, level: 2,
    } });
  }
  return scene;
}

// Two instances of the same slab. A already carries the previous revision's
// +1 m X and +450 mm Z, so a later edit must preserve both offsets.
function floorFixture() {
  const doc = project("Standard floor revision");
  const slab = {
    id: "slab", name: "Slab", layer: "Default", color: [150,200,210],
    positions: [0,0.3].flatMap(z => [[-6,-4,z],[6,-4,z],[6,4,z],[-6,4,z]]),
    indices: [0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,1,2,6,1,6,5,2,3,7,2,7,6,3,0,4,3,4,7],
    normals: [], edges: [],
  };
  doc.blocks = [{ name: "StandardFloor", basePoint: [0,0,0], meshes: [slab], curves: [] }];
  doc.blockInstances = [];
  for (const [id, dx, dz] of [["FloorA",1,3.45], ["FloorB",0,6]]) {
    doc.meshes.push({ ...slab, id, name: id, positions: slab.positions.map(([x,y,z]) => [x+dx,y,z+dz]) });
    doc.blockInstances.push({ id: "i"+id, instanceId: "i"+id, blockName: "StandardFloor",
      insertion: [dx,0,dz], scale: 1, angleDeg: 0, objectIds: [id], memberIds: [id] });
  }
  return doc;
}

module.exports = { loftFixture, matchFixture, floorFixture };
