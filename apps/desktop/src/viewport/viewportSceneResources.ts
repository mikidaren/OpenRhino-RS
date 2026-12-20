import { useState } from "react";
import type * as THREE from "three";
import type { CameraPreset } from "../types/blueprint";
import type { KernelReadDisplay } from "./kernelReadDisplay";
import type { createCadReferenceRenderOwner } from "./cadReferenceRenderOwner";
import type { createReferencePlanes } from "./referencePlanes";
import type { MultiViewModel } from "./multiViewModel";
import type { RhinoGumball } from "./rhinoGumball";
import type { PaneState } from "./cameraController";
import type { CurveRecord, MeshRecord } from "./materials";
import type { VolumetricCloudDome } from "./graphicsQuality";

const cell = <T>(current: T) => ({ current });

/** Allocated once per viewport, including across StrictMode's setup/cleanup/setup. */
export function createViewportSceneResources() {
  return {
    canvasWrapRef: cell<HTMLDivElement | null>(null),
    rendererRef: cell<THREE.WebGLRenderer | null>(null),
    kernelDisplayRef: cell<KernelReadDisplay|null>(null),
    sceneRef: cell<THREE.Scene | null>(null),
    cadRenderOwnerRef: cell<ReturnType<typeof createCadReferenceRenderOwner> | null>(null),
    referencePlanesRef: cell<ReturnType<typeof createReferencePlanes> | null>(null),
    studioEnvTextureRef: cell<THREE.Texture | null>(null),
    modelRef: cell<MultiViewModel | null>(null),
    gridRef: cell<THREE.Group | null>(null),
    pivotRef: cell<THREE.Object3D | null>(null),
    gumballRef: cell<RhinoGumball | null>(null),
    panesRef: cell<Map<CameraPreset, PaneState>>(new Map()),
    appliedIdleCurveSelection: cell<readonly string[] | undefined>(undefined),
    idleMeshIds: cell<ReadonlySet<string> | undefined>(undefined),
    recordsRef: cell<MeshRecord[]>([]),
    curveRecordsRef: cell<CurveRecord[]>([]),
    pickCurvesRef: cell<THREE.Object3D[]>([]),
    ambientRef: cell<THREE.AmbientLight | null>(null),
    keyLightRef: cell<THREE.DirectionalLight | null>(null),
    cloudDomeRef: cell<VolumetricCloudDome | null>(null),
    syncSizesRef: cell<(() => void) | null>(null),
    previewGroupRef: cell<THREE.Group | null>(null),
    smartTrackGroupRef: cell<THREE.Group | null>(null),
    subObjectGroupRef: cell<THREE.Group | null>(null),
    pushPullPreviewRef: cell<THREE.Group | null>(null),
    shadowCatcherRef: cell<THREE.Mesh | null>(null),
    axesGroupRef: cell<THREE.Group | null>(null),
    hemiRef: cell<THREE.HemisphereLight | null>(null),
    pointsOnGroupRef: cell<THREE.Group | null>(null),
    clipGizmoGroupRef: cell<THREE.Group | null>(null),
    orbitingRef: cell(false),
    staticOrbitKey: cell<object | undefined>(undefined),
  };
}
export type ViewportSceneResources = ReturnType<typeof createViewportSceneResources>;
export function useViewportSceneResources() {
  return useState(createViewportSceneResources)[0];
}
