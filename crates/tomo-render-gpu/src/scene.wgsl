struct Scene {
    vp: mat4x4f, inverse: mat4x4f, light: mat4x4f,
    eye: vec4f, sun: vec4f, options: vec4f, irradiance: vec4f,
}
@group(0) @binding(0) var<uniform> scene: Scene;
@group(1) @binding(0) var env: texture_2d<f32>;
@group(1) @binding(1) var linearSampler: sampler;
@group(1) @binding(2) var shadow: texture_depth_2d;
@group(1) @binding(3) var pcf: sampler_comparison;
struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) pos: vec3f,
    @location(1) normal: vec3f,
    @location(2) base: vec4f,
    @location(3) finish: vec2f,
}
@vertex fn depth(@location(0) p: vec3f) -> @builtin(position) vec4f {
    return scene.light*vec4f(p,1.0);
}
@vertex fn model(@location(0) p: vec3f,@location(1) n: vec3f,@location(2) c: vec4f,@location(3) f: vec2f)-> Vertex {
    return Vertex(scene.vp*vec4f(p,1.0),p,n,c,f);
}
@vertex fn sky(@builtin(vertex_index) i:u32)-> @builtin(position) vec4f {
    return vec4f(f32(i&1u)*4-1.0,f32(i>>1u)*4-1.0,1.0,1.0);
}
fn hdri(d: vec3f)->vec3f {
    let uv=vec2f(0.5+atan2(d.y,d.x)/6.2831853,0.5-asin(clamp(d.z,-1.0,1.0))/3.14159265);
    let e=textureSampleLevel(env,linearSampler,uv,0.0).rgb;
    return 8*e*e;
}
fn film(c:vec3f)->vec3f {
    let x=max(c*scene.eye.w,vec3f(0.0));
    let y=clamp(x*(2.51*x+vec3f(0.03))/(x*(2.43*x+vec3f(0.59))+vec3f(0.14)),vec3f(0.0),vec3f(1.0));
    return pow(y,vec3f(scene.options.z));
}
@fragment fn background(@builtin(position) p:vec4f)->@location(0) vec4f {
    let q=scene.inverse*vec4f((p.xy/scene.options.xy-0.5)*vec2f(2,-2),0.5,1.0);
    let ray=normalize(q.xyz/q.w-scene.eye.xyz);
    return vec4f(film(select(vec3f(0.68,0.74,0.82),hdri(ray),scene.sun.w>0)),1.0);
}
@fragment fn shade(v:Vertex,@builtin(front_facing) front:bool)->@location(0) vec4f {
    let n=normalize(select(-v.normal,v.normal,front));
    let l=scene.sun.xyz;
    let view=normalize(scene.eye.xyz-v.pos);
    let h=normalize(l+view);
    let nv=clamp(dot(n,view),0.001,1.0);
    let nl=max(dot(n,l),0.0);
    let uv=scene.light*vec4f(v.pos,1.0);
    let st=uv.xy*vec2f(0.5,-0.5)+0.5;
    let biasDepth=uv.z-0.00015;
    let d=0.65/2048.0;
    let visibility=0.25*(textureSampleCompare(shadow,pcf,st+vec2f(d,d),biasDepth)+textureSampleCompare(shadow,pcf,st+vec2f(-d,d),biasDepth)+textureSampleCompare(shadow,pcf,st+vec2f(d,-d),biasDepth)+textureSampleCompare(shadow,pcf,st-vec2f(d,d),biasDepth));
    let direct=vec3f(1.32,1.21,1.06)*nl*visibility;
    let metal=v.finish.x;
    let rough=clamp(v.finish.y,0.09,1.0);
    let f0=mix(vec3f(0.04),v.base.rgb,metal);
    let fresnel=f0+(1-f0)*pow(1-nv,5.0);
    let a2=pow(rough,4.0);
    let nh=max(dot(n,h),0.0);
    let den=nh*nh*(a2-1.0)+1;
    let k=(rough+1)*(rough+1)/8;
    let spec=a2/(4*den*den*mix(nv,1.0,k)*mix(nl,1.0,k));
    let ambient=mix(vec3f(0.17,0.15,0.13),mix(vec3f(0.45,0.54,0.65),scene.irradiance.rgb,0.5),n.z*0.5+0.5);
    let r=reflect(-view,n);
    let blurred=(hdri(normalize(r+vec3f(rough,0.0,0.0)))+hdri(normalize(r-vec3f(rough,0.0,0.0)))+
        hdri(normalize(r+vec3f(0.0,0.0,rough)))+hdri(normalize(r-vec3f(0.0,0.0,rough))))*0.25;
    let reflection=mix(mix(hdri(r),blurred,rough),ambient,rough*rough);
    let diffuse=v.base.rgb*(1-metal)*(ambient+direct);
    return vec4f(film(diffuse+fresnel*(reflection+spec*direct)),mix(v.base.a,1.0,pow(1-nv,5.0)));
}

// The sample and history passes use only group zero. Reuse the frame binding
// for the running mean, keeping the same layout on both backends.
@group(0) @binding(1) var source: texture_2d<f32>;
@fragment fn resolve(@builtin(position) p:vec4f)->@location(0) vec4f {
    let color=textureLoad(source,vec2i(p.xy),0);
    return vec4f(color.rgb,scene.options.w);
}
@fragment fn present(@builtin(position) p:vec4f)->@location(0) vec4f {
    let pixel=min(p.xy,scene.options.xy-vec2f(1.0));
    return vec4f(textureLoad(source,vec2i(pixel),0).rgb,1.0);
}
