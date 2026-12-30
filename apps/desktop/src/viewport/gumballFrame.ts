import * as THREE from "three";

const IDENTITY = new THREE.Quaternion();
const EPS = 1e-9;
const SNAP_STEP = Math.PI / 4;
const SNAP_TOLERANCE = (3 * Math.PI) / 180;

interface GeometrySample {
  xBasis: THREE.Vector3 | null;
  normalBasis: THREE.Vector3 | null;
}

function readVertex(position: THREE.BufferAttribute, index: THREE.BufferAttribute | null, i: number, out: THREE.Vector3): void {
  const at = index ? index.getX(i) : i;
  out.set(position.getX(at), position.getY(at), position.getZ(at));
}

function triangleCount(geometry: THREE.BufferGeometry, position: THREE.BufferAttribute, index: THREE.BufferAttribute | null): number {
  const vertices = index ? index.count : position.count;
  return Math.floor(vertices / 3);
}

function sampleGeometry(geometry: THREE.BufferGeometry, isMesh: boolean): GeometrySample {
  const position = geometry.getAttribute("position") as THREE.BufferAttribute | undefined;
  if (!position || position.count === 0) return { xBasis: null, normalBasis: null };
  const index = geometry.getIndex();

  const a = new THREE.Vector3();
  const b = new THREE.Vector3();
  const c = new THREE.Vector3();
  const edge = new THREE.Vector3();
  const normal = new THREE.Vector3();

  const triangles = isMesh ? triangleCount(geometry, position, index) : 0;
  if (triangles > 0) {
    for (let t = 0; t < triangles; t++) {
      readVertex(position, index, t * 3, a);
      readVertex(position, index, t * 3 + 1, b);
      readVertex(position, index, t * 3 + 2, c);
      edge.subVectors(b, a);
      normal.subVectors(c, a);
      normal.crossVectors(edge, normal);
      if (edge.lengthSq() > EPS && normal.lengthSq() > EPS) {
        return { xBasis: edge, normalBasis: normal };
      }
    }
  }

  // Curve / line / points: first nonzero segment becomes X.
  const vertices = index ? index.count : position.count;
  readVertex(position, index, 0, a);
  for (let i = 1; i < vertices; i++) {
    readVertex(position, index, i, b);
    edge.subVectors(b, a);
    if (edge.lengthSq() > EPS) return { xBasis: edge, normalBasis: null };
  }
  return { xBasis: null, normalBasis: null };
}

/* Stable world-space orientation from an object's geometry and matrixWorld. */
export function objectFrame(object: THREE.Object3D): THREE.Quaternion {
  const geometry = (object as THREE.Mesh).geometry as THREE.BufferGeometry | undefined;
  if (!geometry || typeof geometry.getAttribute !== "function") return IDENTITY.clone();

  const tagged = object as THREE.Object3D & { isMesh?: boolean; isLine?: boolean; isLineLoop?: boolean; isPoints?: boolean };
  const isMesh = tagged.isMesh ?? (object instanceof THREE.Mesh || (!(object instanceof THREE.Line) && !tagged.isLine && !tagged.isLineLoop && !tagged.isPoints));
  const sample = sampleGeometry(geometry, isMesh);
  if (!sample.xBasis) return IDENTITY.clone();

  const worldMatrix = object.matrixWorld;
  const normalMatrix = new THREE.Matrix3().getNormalMatrix(worldMatrix);

  const x = sample.xBasis.clone().applyMatrix4(worldMatrix).sub(new THREE.Vector3().setFromMatrixPosition(worldMatrix));
  if (!Number.isFinite(x.lengthSq()) || x.lengthSq() <= EPS) return IDENTITY.clone();
  x.normalize();

  let z: THREE.Vector3;
  if (sample.normalBasis) {
    z = sample.normalBasis.clone().applyMatrix3(normalMatrix).normalize();
    if (!Number.isFinite(z.lengthSq()) || z.lengthSq() <= EPS) return IDENTITY.clone();
    // Horizontal face (CAD Z-up): prefer positive Z.
    if (z.z < -1 + EPS) z.negate();
  } else {
    const worldUp = new THREE.Vector3(0, 0, 1);
    z = worldUp.addScaledVector(x, -x.dot(worldUp));
    if (!Number.isFinite(z.lengthSq()) || z.lengthSq() <= EPS) z.set(0, 1, 0).addScaledVector(x, -x.y);
    if (!Number.isFinite(z.lengthSq()) || z.lengthSq() <= EPS) return IDENTITY.clone();
    z.normalize();
  }

  // Orthonormalize X against Z, then derive Y.
  x.addScaledVector(z, -x.dot(z));
  if (!Number.isFinite(x.lengthSq()) || x.lengthSq() <= EPS) return IDENTITY.clone();
  x.normalize();
  const yVec = new THREE.Vector3().crossVectors(z, x);
  if (!Number.isFinite(yVec.lengthSq()) || yVec.lengthSq() <= EPS) return IDENTITY.clone();
  yVec.normalize();
  const y = yVec;

  const basis = new THREE.Matrix4().makeBasis(x, y, z);
  return new THREE.Quaternion().setFromRotationMatrix(basis);
}

/* Snap to the nearest PI/4 multiple only within 3 degrees; otherwise unchanged. */
export function snapGumballAngle(rad: number): number {
  if (!Number.isFinite(rad)) return rad;
  const nearest = Math.round(rad / SNAP_STEP) * SNAP_STEP;
  // The inclusive 3° cutoff can differ by a few ulps after radian conversion.
  const rounding = 4 * Number.EPSILON * Math.max(1, Math.abs(rad));
  return Math.abs(rad - nearest) <= SNAP_TOLERANCE + rounding ? nearest : rad;
}
