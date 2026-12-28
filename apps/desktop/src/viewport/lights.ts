import * as THREE from "three";
import type { Photometry } from "../render/photometry";

/**
 * Rhino 6.0 scene lights (Wave R6-6B1).
 *
 * `SceneLight` is the document model; `buildSceneLightsGroup` turns each
 * entry into a real Three.js light plus a subtle wireframe gizmo icon
 * (sphere / spot cone / directional arrow / linear bar / rectangular panel).
 * LinearLight and RectangularLight have no exact Three.js counterpart, so
 * they are realised as RectAreaLights (width/height derived from
 * `distance`), which emit from a planar area toward `target`.
 */
export type SceneLightKind =
  | "PointLight"
  | "Spotlight"
  | "DirectionalLight"
  | "LinearLight"
  | "RectangularLight";

export const SCENE_LIGHT_KINDS: SceneLightKind[] = [
  "PointLight",
  "Spotlight",
  "DirectionalLight",
  "LinearLight",
  "RectangularLight",
];

export interface SceneLight {
  id: string;
  name: string;
  kind: SceneLightKind;
  position: [number, number, number];
  target: [number, number, number];
  color: string;
  intensity: number;
  distance: number;
  angleDeg: number;
  enabled: boolean;
  castShadow: boolean;
  photometry?: Photometry;
}

const KIND_DEFAULTS: Record<SceneLightKind, Omit<SceneLight, "id" | "name">> = {
  PointLight: {
    kind: "PointLight",
    position: [0, 0, 30],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 1.2,
    distance: 0,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
  Spotlight: {
    kind: "Spotlight",
    position: [0, -20, 40],
    target: [0, 0, 0],
    color: "#fff2df",
    intensity: 2,
    distance: 0,
    angleDeg: 35,
    enabled: true,
    castShadow: true,
  },
  DirectionalLight: {
    kind: "DirectionalLight",
    position: [40, -30, 60],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2.2,
    distance: 0,
    angleDeg: 45,
    enabled: true,
    castShadow: true,
  },
  LinearLight: {
    kind: "LinearLight",
    position: [0, -15, 35],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2,
    distance: 24,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
  RectangularLight: {
    kind: "RectangularLight",
    position: [0, -15, 35],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2,
    distance: 24,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
};

let lightSeq = 0;

export function createSceneLight(
  kind: SceneLightKind,
  overrides: Partial<SceneLight> = {},
): SceneLight {
  lightSeq += 1;
  const base = KIND_DEFAULTS[kind];
  const finiteOr = (v: number | undefined, fallback: number): number =>
    typeof v === "number" && Number.isFinite(v) ? v : fallback;
  const vec3 = (
    v: [number, number, number] | undefined,
    fallback: [number, number, number],
  ): [number, number, number] =>
    v && v.every((n) => Number.isFinite(n)) ? [v[0], v[1], v[2]] : [...fallback];
  return {
    ...base,
    ...overrides,
    id: overrides.id && overrides.id.length > 0 ? overrides.id : `light_${Date.now()}_${lightSeq}`,
    name: overrides.name && overrides.name.trim().length > 0 ? overrides.name : `${kind} ${lightSeq}`,
    kind,
    position: vec3(overrides.position, base.position),
    target: vec3(overrides.target, base.target),
    color: overrides.color && overrides.color.trim().length > 0 ? overrides.color : base.color,
    intensity: Math.max(0, finiteOr(overrides.intensity, base.intensity)),
    distance: Math.max(0, finiteOr(overrides.distance, base.distance)),
    angleDeg: THREE.MathUtils.clamp(finiteOr(overrides.angleDeg, base.angleDeg), 1, 179),
    enabled: overrides.enabled ?? base.enabled,
    castShadow: overrides.castShadow ?? base.castShadow,
  };
}

function parseLightColor(value: string): THREE.Color {
  try {
    return new THREE.Color(value);
  } catch {
    return new THREE.Color(0xffffff);
  }
}

function gizmoMaterial(color: THREE.Color, selected: boolean): THREE.MeshBasicMaterial {
  return new THREE.MeshBasicMaterial({
    color: selected ? 0xffd84d : color,
    wireframe: true,
    transparent: true,
    opacity: selected ? 0.95 : 0.5,
    depthTest: true,
  });
}

function lineMaterial(color: THREE.Color, selected: boolean): THREE.LineBasicMaterial {
  return new THREE.LineBasicMaterial({
    color: selected ? 0xffd84d : color,
    transparent: true,
    opacity: selected ? 0.95 : 0.55,
  });
}

/**
 * Build real Three.js lights + wireframe gizmos for `lights`.
 * Disabled lights keep their gizmo but the Three.js light is invisible
 * (no illumination). Pass `{ selectedLightId }` to highlight one gizmo.
 */
export function buildSceneLightsGroup(
  lights: SceneLight[],
  options?: { selectedLightId?: string | null },
): THREE.Group {
  const group = new THREE.Group();
  group.name = "sceneLights";
  const selectedId = options?.selectedLightId ?? null;

  for (const light of lights) {
    const color = parseLightColor(light.color);
    const pos = new THREE.Vector3(...light.position);
    const tgt = new THREE.Vector3(...light.target);
    const selected = selectedId !== null && light.id === selectedId;
    const holder = new THREE.Group();
    holder.name = light.name || light.id;
    holder.userData.lightId = light.id;
    holder.userData.lightKind = light.kind;

    let threeLight: THREE.Light;
    switch (light.kind) {
      case "Spotlight": {
        const angleRad = THREE.MathUtils.degToRad(
          THREE.MathUtils.clamp(light.angleDeg || 35, 1, 89),
        );
        const spot = new THREE.SpotLight(
          color,
          Math.max(0, light.intensity),
          Math.max(0, light.distance),
          angleRad,
          0.45,
          1,
        );
        spot.position.copy(pos);
        spot.target.position.copy(tgt);
        spot.castShadow = light.castShadow;
        spot.shadow.bias = -0.0005;
        holder.add(spot.target);
        threeLight = spot;
        break;
      }
      case "DirectionalLight": {
        const dir = new THREE.DirectionalLight(color, Math.max(0, light.intensity));
        dir.position.copy(pos);
        dir.target.position.copy(tgt);
        dir.castShadow = light.castShadow;
        dir.shadow.bias = -0.0005;
        dir.shadow.camera.left = -60;
        dir.shadow.camera.right = 60;
        dir.shadow.camera.top = 60;
        dir.shadow.camera.bottom = -60;
        dir.shadow.camera.near = 1;
        dir.shadow.camera.far = 400;
        holder.add(dir.target);
        threeLight = dir;
        break;
      }
      case "LinearLight":
      case "RectangularLight": {
        const width = light.photometry ? light.distance : Math.max(1, light.distance || 24);
        const height = light.photometry
          ? (width * light.photometry.size[1]) / light.photometry.size[0]
          : light.kind === "LinearLight" ? 1.5 : Math.max(1, width * 0.6);
        const rect = new THREE.RectAreaLight(color, Math.max(0, light.intensity), width, height);
        rect.position.copy(pos);
        rect.lookAt(tgt);
        threeLight = rect;
        break;
      }
      case "PointLight":
      default: {
        const point = new THREE.PointLight(
          color,
          Math.max(0, light.intensity),
          Math.max(0, light.distance),
          1,
        );
        point.position.copy(pos);
        point.castShadow = light.castShadow;
        point.shadow.bias = -0.0005;
        threeLight = point;
        break;
      }
    }
    threeLight.name = `${light.name || light.id}__light`;
    threeLight.visible = light.enabled;
    threeLight.userData.lightId = light.id;
    holder.add(threeLight);

    /* ---- wireframe gizmo icon ---- */
    const gizmo = new THREE.Group();
    gizmo.name = `${light.name || light.id}__gizmo`;
    gizmo.userData.lightId = light.id;
    const mat = gizmoMaterial(color, selected);
    const dirVec = tgt.clone().sub(pos);
    const dirLen = dirVec.length();
    const dirNorm = dirLen > 1e-6 ? dirVec.clone().normalize() : new THREE.Vector3(0, 0, -1);

    switch (light.kind) {
      case "Spotlight": {
        gizmo.position.copy(pos);
        gizmo.lookAt(tgt);
        const coneLen = Math.max(4, Math.min(light.distance > 0 ? light.distance : dirLen || 20, 80));
        const coneR = Math.max(0.6, coneLen * Math.tan(THREE.MathUtils.degToRad(
          THREE.MathUtils.clamp(light.angleDeg || 35, 1, 89),
        )));
        const coneGeo = new THREE.ConeGeometry(coneR, coneLen, 20, 3, true);
        coneGeo.rotateX(Math.PI / 2); // apex (+Y) -> +Z
        coneGeo.translate(0, 0, -coneLen / 2); // apex at origin, opening toward +Z
        const cone = new THREE.Mesh(coneGeo, mat);
        cone.name = "spotlight_cone";
        gizmo.add(cone);
        break;
      }
      case "DirectionalLight": {
        const r = 2.2;
        const sphere = new THREE.Mesh(new THREE.SphereGeometry(r, 14, 10), mat);
        sphere.position.copy(pos);
        sphere.name = "directional_sphere";
        gizmo.add(sphere);
        const arrowLen = Math.max(6, Math.min(dirLen || 18, 40));
        const arrowGeo = new THREE.BufferGeometry().setFromPoints([
          pos.clone(),
          pos.clone().addScaledVector(dirNorm, arrowLen),
        ]);
        const arrow = new THREE.Line(arrowGeo, lineMaterial(color, selected));
        arrow.name = "directional_arrow";
        gizmo.add(arrow);
        const head = new THREE.Mesh(new THREE.ConeGeometry(0.8, 2.4, 10), mat);
        head.position.copy(pos.clone().addScaledVector(dirNorm, arrowLen));
        head.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dirNorm);
        head.name = "directional_arrowhead";
        gizmo.add(head);
        break;
      }
      case "LinearLight": {
        gizmo.position.copy(pos);
        gizmo.lookAt(tgt);
        const len = Math.max(2, light.distance || 24);
        const bar = new THREE.Mesh(new THREE.BoxGeometry(len, 0.9, 0.9, 6, 1, 1), mat);
        bar.name = "linear_bar";
        gizmo.add(bar);
        break;
      }
      case "RectangularLight": {
        gizmo.position.copy(pos);
        gizmo.lookAt(tgt);
        const w = light.photometry ? light.distance : Math.max(2, light.distance || 24);
        const hh = light.photometry ? (w * light.photometry.size[1]) / light.photometry.size[0] : Math.max(1.5, w * 0.6);
        const panel = new THREE.Mesh(new THREE.BoxGeometry(w, hh, 0.3, 4, 3, 1), mat);
        panel.name = "rectangular_panel";
        gizmo.add(panel);
        break;
      }
      case "PointLight":
      default: {
        const sphere = new THREE.Mesh(new THREE.SphereGeometry(1.6, 14, 10), mat);
        sphere.position.copy(pos);
        sphere.name = "point_sphere";
        gizmo.add(sphere);
        const inner = new THREE.Mesh(new THREE.SphereGeometry(0.45, 10, 8), mat);
        inner.position.copy(pos);
        inner.name = "point_core";
        gizmo.add(inner);
        break;
      }
    }
    /* Render gizmos subtly over the model without hiding geometry. */
    gizmo.traverse((obj) => {
      obj.renderOrder = 30;
    });
    holder.add(gizmo);

    /* Invisible generous hit-sphere so clicking the light in 3D is effortless. */
    const hitSphere = new THREE.Mesh(
      new THREE.SphereGeometry(1.1, 10, 8),
      new THREE.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false }),
    );
    hitSphere.position.set(light.position[0], light.position[1], light.position[2]);
    hitSphere.userData.lightId = light.id;
    hitSphere.userData.isHitHelper = true;
    holder.add(hitSphere);

    /* Every child mesh/line of the gizmo carries the light id for picking. */
    holder.traverse((obj) => {
      obj.userData.lightId = light.id;
    });
    group.add(holder);
  }
  return group;
}
