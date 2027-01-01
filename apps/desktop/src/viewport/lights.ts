import * as THREE from "three";
import { RectAreaLightUniformsLib } from "three/addons/lights/RectAreaLightUniformsLib.js";
import type { SceneLight } from "../core/sceneLightModel";
export { createSceneLight, SCENE_LIGHT_KINDS } from "../core/sceneLightModel";
export type { SceneLightKind, SceneLight } from "../core/sceneLightModel";

// Preserve the same document model for rendering and editing. An LTC area
// emitter uses its real authored width, height and orientation.
let areaLightsInitialized = false;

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
    if (light.hidden) continue;
    const color = parseLightColor(light.color);
    const pos = new THREE.Vector3(...light.position);
    const tgt = new THREE.Vector3(...light.target);
    const selected = selectedId !== null && light.id === selectedId;
    const holder = new THREE.Group();
    holder.name = light.name || light.id;
    holder.userData.lightId = light.id;
    holder.userData.lightKind = light.kind;
    holder.userData.lightPickable = !light.locked;

    const areaWidth=light.width ?? (light.photometry ? light.distance : Math.max(1,light.distance||24));
    const areaHeight=light.height ?? (light.photometry
      ? (areaWidth*light.photometry.size[1])/light.photometry.size[0]
      : light.kind==="LinearLight" ? 1.5 : Math.max(1,areaWidth*0.6));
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
        if (!areaLightsInitialized) {
          RectAreaLightUniformsLib.init();
          areaLightsInitialized = true;
        }
        const rect = new THREE.RectAreaLight(color, Math.max(0, light.intensity), areaWidth, areaHeight);
        rect.position.copy(pos);
        if(light.up)rect.up.set(...light.up);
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
        const coneLen = light.distance > 0 ? light.distance : dirLen || 20;
        const coneR = coneLen * Math.tan(THREE.MathUtils.degToRad(THREE.MathUtils.clamp(light.angleDeg || 35, 1, 89)));
        const coneGeo = new THREE.ConeGeometry(coneR, coneLen, 20, 3, true);
        coneGeo.rotateX(-Math.PI / 2); // apex (+Y) -> -Z
        coneGeo.translate(0, 0, coneLen / 2); // source apex at origin, target along +Z
        const cone = new THREE.LineSegments(new THREE.WireframeGeometry(coneGeo),lineMaterial(color,selected));
        coneGeo.dispose();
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
        const arrowLen = dirLen || 18;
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
      case "LinearLight": case "RectangularLight": {
        gizmo.position.copy(pos);
        // Copy the exact emitter's orientation; the local XY plane represents
        // the light area, not an independently guessed renderer orientation.
        gizmo.quaternion.copy(threeLight.quaternion);
        const plane=new THREE.PlaneGeometry(areaWidth,areaHeight);
        const panel = new THREE.LineSegments(new THREE.WireframeGeometry(plane),lineMaterial(color,selected));
        plane.dispose();
        panel.name=light.kind==="LinearLight"?"linear_bar":"rectangular_panel";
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
    if(light.kind==="Spotlight"||light.kind==="LinearLight"||light.kind==="RectangularLight")mat.dispose();
    if(light.kind==="Spotlight"||light.kind==="DirectionalLight"){
      // A real target marker at the authored aim point; no fake solid pick
      // volume and no ambiguity between the lamp icon and its target.
      const r=Math.min(.45,Math.max(.1,dirLen*.04));
      const axes=[new THREE.Vector3(r,0,0),new THREE.Vector3(0,r,0),new THREE.Vector3(0,0,r)];
      const marker=new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(axes.flatMap(a=>[tgt.clone().sub(a),tgt.clone().add(a)])),lineMaterial(color,selected));
      marker.name="light_target";marker.renderOrder=30;holder.add(marker);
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
      obj.userData.lightPickable = !light.locked;
    });
    group.add(holder);
  }
  return group;
}
