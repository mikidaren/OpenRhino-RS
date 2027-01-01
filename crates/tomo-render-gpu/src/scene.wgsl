struct Scene {
    vp: mat4x4f, inverse: mat4x4f, light: mat4x4f,
    eye: vec4f, sun: vec4f, options: vec4f, irradiance: vec4f, field: vec4f, presentation: vec4f,
}
@group(0) @binding(0) var<uniform> scene: Scene;
@group(1) @binding(0) var env: texture_2d<f32>;
@group(1) @binding(1) var linearSampler: sampler;
@group(1) @binding(2) var shadow: texture_depth_2d;
@group(1) @binding(3) var pcf: sampler_comparison;
@group(1) @binding(4) var surfaces: texture_3d<f32>;
@group(1) @binding(5) var finishes: texture_2d_array<f32>;
struct Atmosphere { balanceSun: vec4f, gradeFog: vec4f, shoulder: vec4f }
@group(1) @binding(6) var<uniform> air: Atmosphere;
@group(1) @binding(7) var finishSampler: sampler;
struct EmissivePatch { centerArea: vec4f, normal: vec4f, power: vec4f }
struct EmissiveSurfaces { info: vec4f, patches: array<EmissivePatch,24> }
@group(1) @binding(8) var<uniform> emitters: EmissiveSurfaces;
@group(2) @binding(0) var detailMaps: texture_2d_array<f32>;
@group(2) @binding(1) var detailSampler: sampler;
@group(2) @binding(2) var detailGains: texture_2d<u32>;
struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) pos: vec3f,
    @location(1) normal: vec3f,
    @location(2) base: vec4f,
    @location(3) finish: vec2f,
    @location(4) @interpolate(flat) layer: f32,
    @location(5) uv: vec2f,
    @location(6) @interpolate(flat) emission: vec3f,
    @location(7) @interpolate(flat) uvWrap: vec3f,
    @location(8) factor: f32,
    @location(9) bary: vec3f,
}
struct ShadowVertex {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) layer: f32,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) mask: vec3f,
    @location(3) factor: f32,
}
struct Placement {
    @location(7) x: vec4f,
    @location(8) y: vec4f,
    @location(9) z: vec4f,
    @location(10) origin: vec4f,
}
@vertex fn depth(instance:Placement, @location(0) p: vec3f, @location(4) tile:vec3f, @location(6) mask:vec4f) -> ShadowVertex {
    return ShadowVertex(scene.light*mat4x4f(instance.x,instance.y,instance.z,instance.origin)*vec4f(p,1.0),tile.x,tile.yz,mask.xyz,mask.w);
}
fn assetTexel(layer:f32, coord:vec2f, wrap:vec2f)->vec4f {
    if layer>0.0 {return textureSampleLevel(finishes,finishSampler,coord*vec2f(1,-1),i32(layer)-1,0.0);}
    if layer==0.0 {return vec4f(1.0);}
    let uv=vec2f(assetUV(coord.x,wrap.x),assetUV(coord.y,wrap.y));
    return textureSampleLevel(finishes,finishSampler,uv,i32(scene.presentation.y-layer)-1,0.0);
}
@fragment fn depthMask(v:ShadowVertex) {
    if v.mask.z>0.0 && assetTexel(v.layer,v.uv,v.mask.xy).a*v.factor<v.mask.z {discard;}
}
@vertex fn model(@builtin(vertex_index) index:u32, instance:Placement, @location(0) p: vec3f,@location(1) n: vec3f,@location(2) c: vec4f,@location(3) f: vec2f,@location(4) tile:vec3f,@location(5) emission:vec3f,@location(6) uvWrap:vec4f)-> Vertex {
    let world = mat4x4f(instance.x,instance.y,instance.z,instance.origin)*vec4f(p,1.0);
    let x=instance.x.xyz; let y=instance.y.xyz; let z=instance.z.xyz;
    let normal=mat3x3f(cross(y,z),cross(z,x),cross(x,y))*n;
    var bary=vec3f(0.0);
    bary[index%3u]=1.0;
    return Vertex(scene.vp*world,world.xyz,normal,c,f,tile.x,tile.yz,emission,uvWrap.xyz,uvWrap.w,bary);
}
@vertex fn sky(@builtin(vertex_index) i:u32)-> @builtin(position) vec4f {
    return vec4f(f32(i&1u)*4-1.0,f32(i>>1u)*4-1.0,1.0,1.0);
}
fn hdri(d: vec3f)->vec3f {
    let uv=vec2f(0.5+atan2(d.y,d.x)/6.2831853,0.5-asin(clamp(d.z,-1.0,1.0))/3.14159265);
    let e=textureSampleLevel(env,linearSampler,uv,0.0).rgb;
    return 8*e*e;
}
fn assetUV(u: f32, mode: f32)->f32 {
    let halfTexel=0.5/f32(textureDimensions(finishes).x);
    if mode==1.0 {return clamp(u,halfTexel,1.0-halfTexel);}
    if mode==2.0 {return clamp(1.0-abs(fract(u*0.5)*2.0-1.0),halfTexel,1.0-halfTexel);}
    return u;
}
fn film(c:vec3f)->vec3f {
    let raw=max(c*scene.eye.w*air.balanceSun.rgb,vec3f(0.0));
    let excess=max(raw-0.5,vec3f(0.0));
    let x=min(raw,vec3f(0.5))+excess/(1.0+air.shoulder.x*excess);
    let y=clamp(x*(2.51*x+vec3f(0.03))/(x*(2.43*x+vec3f(0.59))+vec3f(0.14)),vec3f(0.0),vec3f(1.0));
    let luma=dot(y,vec3f(0.2126,0.7152,0.0722));
    let graded=(mix(vec3f(luma),y,air.gradeFog.y)-0.18)*air.gradeFog.x+0.18;
    return pow(clamp(graded,vec3f(0),vec3f(1)),vec3f(scene.options.z));
}
@fragment fn background(@builtin(position) p:vec4f)->@location(0) vec4f {
    let q=scene.inverse*vec4f((p.xy/scene.options.xy-0.5)*vec2f(2,-2),0.5,1.0);
    let ray=normalize(q.xyz/q.w-scene.eye.xyz);
    return vec4f(film(select(vec3f(0.68,0.74,0.82),hdri(ray),scene.sun.w>0)),1.0);
}
// Filtered occupancy is premultiplied by the diffuse colour of the blocker.
fn cell(p:vec3f)->vec4f {
    let side=f32(textureDimensions(surfaces,0).x);
    return textureSampleLevel(surfaces,linearSampler,clamp(p/side,vec3f(0.005),vec3f(0.995)),0.0);
}
// Query the existing opaque surface cache between the receiver and emitter.
fn localVisibility(p:vec3f,n:vec3f,delta:vec3f)->f32 {
    let span=length(delta);
    if span<4.0 {return 1.0;}
    let steps=clamp(ceil(span),1.0,48.0);
    let direction=delta/span;
    for(var i=1.0;i<steps;i+=1.0) {
        let t=i*span/steps;
        if t>1.5 && t<span-1.8 && cell(p+n*0.65+direction*t).a>0.46 {
            return 0.0;
        }
    }
    return 1.0;
}
fn emissiveLight(position:vec3f,p:vec3f,n:vec3f)->vec3f {
    var incident=vec3f(0);
    for(var i=0u;i<u32(emitters.info.x);i+=1u) {
        let emitter=emitters.patches[i];
        let delta=emitter.centerArea.xyz-position;
        let distance2=dot(delta,delta);
        if distance2<=0.0 {continue;}
        let direction=delta*inverseSqrt(distance2);
        let receiverCos=max(dot(n,direction),0.0);
        let sourceCos=abs(dot(emitter.normal.xyz,direction));
        let response=receiverCos*sourceCos/(3.14159265*distance2+emitter.centerArea.w);
        let contribution=emitter.power.xyz*response;
        if max(max(contribution.r,contribution.g),contribution.b)>0.0005 {
            incident+=contribution*localVisibility(p,n,delta*scene.field.w);
        }
    }
    return incident;
}
// Short cross at the foot of a blocker. Probe along the geometric
// normal so a detail normal map cannot shadow the receiver itself.
fn footing(p:vec3f,n:vec3f)->f32 {
    let axis=select(vec3f(0,0,1),vec3f(1,0,0),abs(n.z)>0.9);
    let x=normalize(cross(n,axis))*0.62;
    let y=cross(n,x);
    let q=p+n*1.52;
    let peak=max(max(cell(q+x).a,cell(q-x).a),max(cell(q+y).a,cell(q-y).a));
    let cellsPerMetre=scene.field.w / scene.presentation.z;
    return smoothstep(0.12,0.94,peak)*smoothstep(0.5,5.0,cellsPerMetre);
}
fn surroundings(p:vec3f,n:vec3f)->vec4f {
    let axis=select(vec3f(0,0,1),vec3f(1,0,0),abs(n.z)>0.9);
    let t=normalize(cross(n,axis));
    let b=cross(n,t);
    // Rotate the gathering pattern across still samples. A single ring is
    // enough during navigation. Keep the probe above its own surface.
    let angle=0.393*(1.0/scene.options.w-1.0);
    let x=t*cos(angle)+b*sin(angle);
    let y=cross(n,x);
    let center=p+1.42*n;
    let near=cell(center+1.25*x)+cell(center-1.25*x)+cell(center+1.25*y)+cell(center-1.25*y);
    if scene.irradiance.w>0.5 {return near*0.25;}
    let outer=p+2.1*n;
    let far=cell(outer+2.65*x)+cell(outer-2.65*x)+cell(outer+2.65*y)+cell(outer-2.65*y);
    return near*0.16+far*0.09;
}
@group(3) @binding(0) var fixtureData: texture_2d<f32>;

struct FixtureContribution { diffuse: vec3f, specular: vec3f }
fn fixtureLight(pos:vec3f, p:vec3f, n:vec3f, view:vec3f, rough:f32)->FixtureContribution {
    var diffuse=vec3f(0);
    var specular=vec3f(0);
    let lobe=clamp(2.0/max(rough,0.08)/max(rough,0.08)-2.0,1.0,256.0);
    for(var i=0;i<i32(textureDimensions(fixtureData).y);i+=1) {
        let row=textureLoad(fixtureData,vec2i(0,i),0);
        if row.w==0.0 {continue;}
        let axis=textureLoad(fixtureData,vec2i(1,i),0);
        let power=textureLoad(fixtureData,vec2i(2,i),0);
        let params=textureLoad(fixtureData,vec2i(3,i),0);
        let area=row.w==3.0;
        let samples=select(1,4,area && scene.irradiance.w<0.5);
        for(var sample=0;sample<samples;sample+=1) {
            var emitter=row.xyz;
            if samples>1 {
                let right=normalize(cross(axis.xyz,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>0.9)));
                let up=cross(axis.xyz,right);
                let x=(f32(sample%2)-0.5)*0.5;
                let y=(f32(sample/2)-0.5)*0.5;
                emitter+=x*params.x*right+y*params.y*up;
            }
            let delta=emitter-pos;
            let d2=dot(delta,delta);
            if d2<=0.0 {continue;}
            let ray=delta*inverseSqrt(d2);
            let nl=max(dot(n,ray),0.0);
            if nl==0.0 {continue;}
            let cosine=-dot(ray,axis.xyz);
            var shape=1.0;
            if row.w==2.0 {shape=smoothstep(axis.w,power.w,cosine);}
            if area {shape=max(cosine,0.0);}
            if params.z>0.0 {
                let t=max(1.0-pow(sqrt(d2)/params.z,4.0),0.0);
                shape*=t*t;
            }
            var incident=power.rgb*(shape*nl/(f32(samples)*d2));
            if max(max(incident.r,incident.g),incident.b)<0.0005 {continue;}
            if params.w>0.0 {incident*=localVisibility(p,n,delta*scene.field.w);}
            let h=normalize(view+ray);
            diffuse+=incident;
            specular+=incident*((lobe+2.0)*0.125*pow(max(dot(n,h),0.0),lobe));
        }
    }
    return FixtureContribution(diffuse,specular);
}

fn localReflection(p:vec3f,n:vec3f,r:vec3f,sky:vec3f)->vec3f {
    var hit=vec4f(0);
    let start=p+n*1.35;
    for(var j=1;j<=20;j++){
        let v=cell(start+r*f32(j)*0.96);
        hit+=v*(1.0-hit.a);
        if hit.a>0.97 {break;}
    }
    return sky*(1.0-hit.a)+hit.rgb*scene.irradiance.rgb;
}
@fragment fn shade(v:Vertex,@builtin(front_facing) front:bool)->@location(0) vec4f {
    let surface=illuminate(v,front);
    let haze=air.gradeFog.w*(1.0-exp(-distance(scene.eye.xyz,v.pos)*air.gradeFog.z));
    return vec4f(mix(surface.rgb,film(vec3f(0.68,0.74,0.82)),haze),surface.a);
}
fn modelTint(p:vec3f)->vec3f {
    if scene.presentation.x>2.5 {
        let grain=sin(42.0*p.x+17.0*p.y)*sin(31.0*p.z-28.0*p.y);
        return vec3f(0.59,0.57,0.53)*(1.0+0.035*grain);
    }
    if scene.presentation.x>1.5 {
        let phase=33.0*p.z+9.0*p.y+1.7*sin(2.0*p.x+p.y);
        return vec3f(0.78,0.53,0.29)*(0.94+0.06*sin(phase));
    }
    return vec3f(0.76);
}
fn illuminate(v:Vertex,front:bool)->vec4f {
    var n=normalize(select(-v.normal,v.normal,front));
    let clay=scene.presentation.x>0.5 && v.base.a>=0.999;
    var surfaceRoughness=v.finish.y;
    var surfaceMetal=v.finish.x;
    let dx=dpdx(v.pos);
    let dy=dpdy(v.pos);
    let bx=dpdx(v.bary);
    let by=dpdy(v.bary);
    let du=dpdx(v.uv);
    let dv=dpdy(v.uv);
    let texel=assetTexel(v.layer,v.uv,v.uvWrap.xy);
    if texel.a*v.factor<v.uvWrap.z {discard;}
    if !clay && v.base.a>=0.999 && v.layer>0.0 && v.layer<=f32(textureDimensions(detailGains).x) {
        let slot=i32(v.layer)-1;
        let response=textureLoad(detailGains,vec2i(slot,0),0);
        let gain=vec3f(response.xyz)*0.01;
        if gain.x>0.0 || gain.y>0.0 {
            let data=textureSampleLevel(detailMaps,detailSampler,v.uv*vec2f(1,-1),slot,0.0);
            if response.w>0u {surfaceMetal=clamp((data.a*255.0-128.0)/127.0,0.0,1.0);}
            surfaceRoughness+=gain.y*(data.z-gain.z);
            let orientation=sign(du.x*dv.y-du.y*dv.x);
            if gain.x>0.0 && orientation!=0.0 {
                let tangent=orientation*normalize(dx*dv.y-dy*du.y);
                let bitangent=orientation*normalize(dy*du.x-dx*dv.x);
                let slope=data.xy*2.0-1.0;
                let rise=sqrt(max(0.0,1.0-dot(slope,slope)));
                n=normalize(n*rise+gain.x*(tangent*slope.x+bitangent*slope.y));
            }
        }
    }
    let l=scene.sun.xyz;
    if scene.presentation.x==0.0 && v.uvWrap.x<0.0 {
        let mask=u32(-v.uvWrap.x);
        let area=cross(dx,dy);
        let dual=area/dot(area,area);
        let gx=cross(dy,dual);
        let gy=cross(dual,dx);
        var delta=vec3f(0.0);
        for(var i=0u;i<3u;i++) {
            let bits=mask>>i;
            if (bits&9u)==0u {continue;}
            let g=gx*bx[i]+gy*by[i];
            let inv=inverseSqrt(dot(g,g));
            let t=v.bary[i]*inv/v.uvWrap.y;
            let side=select(1.0,-1.0,(bits&1u)!=0u);
            delta+=g*(side*inv*max(0.0,1.0-t)/(1.0+t));
        }
        n=normalize(n+select(-delta,delta,front));
    }
    let view=normalize(scene.eye.xyz-v.pos);
    let h=normalize(l+view);
    let nv=clamp(dot(n,view),0.001,1.0);
    let nl=max(dot(n,l),0.0);
    var visibility=1.0;
    if scene.presentation.w<0.5 {
        let uv=scene.light*vec4f(v.pos,1.0);
        let st=uv.xy*vec2f(0.5,-0.5)+0.5;
        let biasDepth=uv.z-0.00015;
        let d=0.65/f32(textureDimensions(shadow).x);
        visibility=0.25*(textureSampleCompareLevel(shadow,pcf,st+vec2f(d,d),biasDepth)+textureSampleCompareLevel(shadow,pcf,st+vec2f(-d,d),biasDepth)+textureSampleCompareLevel(shadow,pcf,st+vec2f(d,-d),biasDepth)+textureSampleCompareLevel(shadow,pcf,st-vec2f(d,d),biasDepth));
    }
    let daylight=smoothstep(0.06,0.67,l.z);
    let sunlight=air.balanceSun.w*mix(vec3f(1.48,0.73,0.34),vec3f(1.32,1.25,1.16),daylight);
    let direct=sunlight*nl*visibility;
    var base=v.base.rgb;
    if clay {base=modelTint(v.pos*scene.presentation.z);} else {base*=texel.rgb;}
    let metal=select(surfaceMetal,0.0,clay);
    let rough=select(clamp(surfaceRoughness,0.09,1.0),0.84,clay);
    let f0=mix(vec3f(0.04),base,metal);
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
    var reflection=mix(mix(hdri(r),blurred,rough),ambient,rough*rough);
    let p=(v.pos-scene.field.xyz)*scene.field.w;
    let lamps=fixtureLight(v.pos,p,n,view,rough);
    let lampSurface=base*(1-metal)*lamps.diffuse+fresnel*lamps.specular;
    if (metal>0.3 || v.base.a<0.999) && scene.irradiance.w<0.5 {
        reflection=mix(reflection,localReflection(p,n,r,reflection),1.0-rough);
    }
    if v.base.a<0.999 {
        // Straight-alpha composition: the reflection replaces its own share
        // of transmitted light, leaving only absorbed light for the tint.
        let reflectance=0.04+0.96*pow(1.0-nv,5.0);
        let absorbed=1.0-sqrt(1.0-v.base.a*v.base.a);
        let opacity=reflectance+(1.0-reflectance)*absorbed;
        let pane=mix(base*ambient,reflection,reflectance/opacity);
        return vec4f(film(pane+fresnel*(spec*direct+lamps.specular)+select(v.emission,vec3f(0),scene.presentation.x>0.5)),opacity);
    }
    let nearby=surroundings(p,n);
    let foot=footing(p,normalize(select(-v.normal,v.normal,front)));
    if clay {
        let contact=1.0-clamp(nearby.a*2.25+foot*0.32,0.0,0.76);
        let soft=vec3f(dot(ambient,vec3f(0.2126,0.7152,0.0722)));
        return vec4f(film(base*(soft*contact+direct*mix(0.58,1.0,contact)+lamps.diffuse)),1.0);
    }
    let occlusion=clamp(nearby.a*1.45+foot*0.38,0.0,0.68);
    let bounce=nearby.rgb*(0.28*scene.irradiance.rgb+0.12*sunlight);
    let diffuse=base*(1-metal)*(ambient*(1.0-occlusion)+bounce+direct*(1.0-0.18*foot)+emissiveLight(v.pos,p,n));
    // A broad rough dielectric lobe integrates a distribution of incident
    // angles, not the smooth mirror's grazing Fresnel. Use the standard
    // roughness-aware Schlick environment approximation for opaque
    // dielectrics; direct response, metallic weighting and glass stay intact.
    let roughIBL=f0+(max(vec3f(1.0-rough),f0)-f0)*pow(1.0-nv,5.0);
    let indirectFresnel=mix(roughIBL,fresnel,metal);
    return vec4f(film(v.emission+lampSurface+diffuse+indirectFresnel*reflection*(1.0-occlusion)+fresnel*spec*direct),1.0);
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
