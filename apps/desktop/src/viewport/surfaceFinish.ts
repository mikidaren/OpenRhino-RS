import type * as THREE from 'three';

type Variant = 'timber' | 'mineral' | 'brushed';

const attached = new WeakSet<THREE.MeshStandardMaterial>();

const fragmentHead = `
varying vec3 vSfPos;
float sfHash(vec3 p) {
  p = fract(p * 0.3183099 + 0.1);
  p *= 17.0;
  return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}
float sfNoise(vec3 p) {
  vec3 i = floor(p);
  vec3 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(mix(sfHash(i), sfHash(i + vec3(1.0, 0.0, 0.0)), f.x),
        mix(sfHash(i + vec3(0.0, 1.0, 0.0)), sfHash(i + vec3(1.0, 1.0, 0.0)), f.x), f.y),
    mix(mix(sfHash(i + vec3(0.0, 0.0, 1.0)), sfHash(i + vec3(1.0, 0.0, 1.0)), f.x),
        mix(sfHash(i + vec3(0.0, 1.0, 1.0)), sfHash(i + vec3(1.0, 1.0, 1.0)), f.x), f.y),
    f.z);
}
`;

const bodies: Record<Variant, string> = {
  timber: `
  vec3 sfP = vSfPos;
  float sfW = max(fwidth(sfP.x), max(fwidth(sfP.y), fwidth(sfP.z)));
  float sfG = (sfNoise(vec3(sfP.x * 38.0, sfP.y * 2.5, sfP.z * 38.0)) - 0.5) * (1.0 - smoothstep(0.35, 1.15, sfW * 38.0));
  sfG += (sfNoise(vec3(sfP.x * 130.0, sfP.y * 6.0, sfP.z * 130.0)) - 0.5) * 0.35 * (1.0 - smoothstep(0.35, 1.15, sfW * 130.0));
  diffuseColor.rgb *= vec3(1.0 + sfG * 0.045, 1.0 + sfG * 0.035, 1.0 + sfG * 0.022);
  roughnessFactor = clamp(roughnessFactor + sfG * 0.05, 0.02, 1.0);
  `,
  mineral: `
  vec3 sfP = vSfPos;
  float sfW = max(fwidth(sfP.x), max(fwidth(sfP.y), fwidth(sfP.z)));
  float sfM = (sfNoise(sfP * 2.6) - 0.5) * (1.0 - smoothstep(0.35, 1.15, sfW * 2.6));
  sfM += (sfNoise(sfP * 11.0 + 17.0) - 0.5) * 0.45 * (1.0 - smoothstep(0.35, 1.15, sfW * 11.0));
  diffuseColor.rgb *= 1.0 + sfM * 0.035;
  roughnessFactor = clamp(roughnessFactor + sfM * 0.07, 0.02, 1.0);
  `,
  brushed: `
  vec3 sfP = vSfPos;
  float sfW = max(fwidth(sfP.x), max(fwidth(sfP.y), fwidth(sfP.z)));
  float sfB = (sfNoise(vec3(sfP.x * 160.0, sfP.y * 4.0, sfP.z * 160.0)) - 0.5) * (1.0 - smoothstep(0.35, 1.15, sfW * 160.0));
  diffuseColor.rgb *= 1.0 + sfB * 0.025;
  roughnessFactor = clamp(roughnessFactor + sfB * 0.10, 0.02, 1.0);
  `,
};

function inject(source: string, anchor: string, addition: string): string | null {
  return source.includes(anchor) ? source.replace(anchor, anchor + addition) : null;
}

export function attachSurfaceFinish(material: THREE.MeshStandardMaterial, id: string): void {
  const key = id.toLowerCase().replace(/[^a-z0-9]+/g, '');
  const variant: Variant | '' =
    /timber|wood/.test(key) ? 'timber' :
    /concrete|plaster|travertine|mineral/.test(key) ? 'mineral' :
    /alumin/.test(key) ? 'brushed' : '';
  if (!variant || attached.has(material)) return;
  const body = bodies[variant];
  material.customProgramCacheKey = () => `surfaceFinish:${variant}`;
  material.onBeforeCompile = (shader) => {
    const vs = inject(shader.vertexShader, '#include <common>', '\nvarying vec3 vSfPos;');
    const v = vs && inject(vs, '#include <begin_vertex>', '\n  vSfPos = transformed;');
    const fs = inject(shader.fragmentShader, '#include <common>', fragmentHead);
    const f = fs && inject(fs, '#include <roughnessmap_fragment>', body);
    if (!v || !f) return;
    shader.vertexShader = v;
    shader.fragmentShader = f;
  };
  material.needsUpdate = true;
  attached.add(material);
}
