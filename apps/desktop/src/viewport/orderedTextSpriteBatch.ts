/** Experimental display-only module. Used only by the isolated real
 * Viewport proof, not by App or the regular Viewport3D renderer. */
import * as THREE from "three";
import { isFixedCadTopCamera } from "./selectedCadCurveBatch";
import { buildReadOnlyTextAtlas, type ImmutableTextSource, type ReadOnlyTextAtlas } from "./layeredTextAtlas";
import { nativeDraftingRasterSampling, planLayeredTextAtlas } from "./layeredTextAtlasPlan";
import { admitCadTextBatch, MAX_TEXT_BINDINGS_PER_DRAW, type MultiPageTextRun, type TrialTextDistribution } from "./cadTextBatchPolicy";
import { ordinaryDraftingTextMaterial } from "./orderedTextDrawRuns";

type DrawableTexture = THREE.CanvasTexture & {image:HTMLCanvasElement};
type Source = {root:THREE.Group; sprites:THREE.Sprite[]; rasters:ImmutableTextSource[]; idByTexture:Map<THREE.Texture,string>};
type Layer = {source:Source; atlas:ReadOnlyTextAtlas; frame?:Frame; diagnostics?:TextBatchDiagnostics};
type Frame = {
  root:THREE.Group; view:THREE.Matrix4; projection:THREE.Matrix4;
  nativeDraws:number; estimatedDraws:number; owned:BatchResources;
};
type TextBatchDiagnostics=Readonly<{fragmentTextureUnits:number; combinedTextureUnits:number;
  readbackAndLiveBytes:number; distribution?:TrialTextDistribution;
  pages:readonly Readonly<{binding:string;width:number;height:number;layers:number}>[];
}>;
export type TextSpriteBatchStats = Readonly<{mode:"native"|"instanced"; reason:string; originalSprites?:number;
  runs?:number; diagnostics?:TextBatchDiagnostics}>;

export class BatchResources {
  private readonly resources=new Set<{dispose():void}>();
  private released=false;
  own<T extends {dispose():void}>(resource:T):T {
    if(this.released)throw Error("Cannot extend a released text batch");
    this.resources.add(resource);return resource;
  }
  dispose(){
    if(this.released)return;
    this.released=true;
    for(const resource of this.resources)resource.dispose();
    this.resources.clear();
  }
}

export function withTextDisplayProxy<T>(native:{visible:boolean},proxy:{visible:boolean},draw:()=>T):T {
  const before=native.visible, previous=proxy.visible;
  native.visible=false;proxy.visible=true;
  try{return draw();}
  finally {native.visible=before;proxy.visible=previous;}
}

const atIdentity=(object:THREE.Object3D)=>object.position.lengthSq()===0&&
  object.scale.x===1&&object.scale.y===1&&object.scale.z===1&&
  object.quaternion.x===0&&object.quaternion.y===0&&object.quaternion.z===0&&object.quaternion.w===1&&
  object.matrixAutoUpdate&&object.matrixWorldAutoUpdate;

function nativeSprite(sprite:THREE.Sprite):sprite is THREE.Sprite & {material:THREE.SpriteMaterial & {map:DrawableTexture}} {
  const m=sprite.material;
  return sprite.visible&&sprite.renderOrder===999&&sprite.frustumCulled&&sprite.layers.mask===1&&
    !sprite.castShadow&&!sprite.receiveShadow&&sprite.center.x===.5&&sprite.center.y===.5&&
    sprite.quaternion.x===0&&sprite.quaternion.y===0&&sprite.quaternion.z===0&&sprite.quaternion.w===1&&
    sprite.scale.x>0&&sprite.scale.y>0&&sprite.scale.z===1&&
    typeof sprite.userData.annotationId==="string"&&m instanceof THREE.SpriteMaterial&&m.visible&&m.transparent&&
    m.depthWrite&&!m.depthTest&&m.opacity===1&&m.blending===THREE.NormalBlending&&m.side===THREE.FrontSide&&
    !m.premultipliedAlpha&&m.alphaTest===0&&m.toneMapped&&m.fog&&m.colorWrite&&!m.stencilWrite&&
    !m.alphaHash&&!m.alphaToCoverage&&!m.clippingPlanes?.length&&!m.alphaMap&&m.sizeAttenuation&&m.rotation===0&&
    m.color.getHex()===0xffffff&&m.map instanceof THREE.CanvasTexture&&m.map.image instanceof HTMLCanvasElement;
}

/** Only the native generated group-and-helper shape from current TEXT.
 * Pick helpers are untouched; any other drafting primitive keeps the original pass. */
export function readNativeTextSpriteSource(root:THREE.Group):Source|null {
  if (!root.visible||root.name!=="draftingGroup"||root.renderOrder!==0||!atIdentity(root)) return null;
  const idByTexture=new Map<THREE.Texture,string>(), rasters:ImmutableTextSource[]=[], sprites:THREE.Sprite[]=[];
  const ids=new Set<string>();
  let commonQuad:THREE.BufferGeometry|undefined;
  for(const row of root.children){
    if(!(row instanceof THREE.Group)||!row.visible||row.renderOrder!==0||!atIdentity(row))return null;
    const native=row.children.filter((entry):entry is THREE.Sprite=>entry instanceof THREE.Sprite);
    if(native.length!==1||row.children.some(entry=>!(entry instanceof THREE.Sprite) &&
      (!(entry instanceof THREE.Mesh)||entry.visible||entry.userData.isHitHelper!==true)))return null;
    const sprite=native[0];
    if(!nativeSprite(sprite)||ids.has(sprite.userData.annotationId)||
       (commonQuad!==undefined&&sprite.geometry!==commonQuad))return null;
    commonQuad=sprite.geometry;ids.add(sprite.userData.annotationId);sprites.push(sprite);
    const texture=sprite.material.map;
    if(!idByTexture.has(texture)){
      const id="raster-"+rasters.length;
      idByTexture.set(texture,id);rasters.push({id,texture});
    }
  }
  return {root,sprites,rasters,idByTexture};
}

// We change numeric renderOrder only within [999,1000) under the same group
// order. Anything else in that interval could interleave with our native list.
// Opaque objects are ignored: Three submits them in a separate pass.
function hasTransparentConflict(scene:THREE.Scene,source:THREE.Group,proxy?:THREE.Group):boolean {
  const intersects=(object:THREE.Object3D,inherited:number):boolean=>{
    if(!object.visible||object===source||object===proxy)return false;
    const order=object instanceof THREE.Group?object.renderOrder:inherited;
    if(order===0&&object.renderOrder>=999&&object.renderOrder<1000&&
      (object instanceof THREE.Mesh||object instanceof THREE.Line||object instanceof THREE.Points||object instanceof THREE.Sprite)){
      if((Array.isArray(object.material)?object.material:[object.material]).some(m=>m.visible&&m.transparent))return true;
    }
    return object.children.some(child=>intersects(child,order));
  };
  return scene.children.some(child=>intersects(child,0));
}

/** The shader names each sampler statically (GLSL ES sampler-array dynamic
 * indexing is not portable). UV derivatives are evaluated outside the
 * discontinuous flat page selection; each source page retains its original
 * texel size, layer and mip chain. No heuristic UV, LOD or position offsets. */
export function buildTextRangeMapShader(pageCount:number):{declarations:string;mapChunk:string}|null{
  if(!Number.isSafeInteger(pageCount)||pageCount<1||pageCount>MAX_TEXT_BINDINGS_PER_DRAW)return null;
  const sample="texture2D( map, vMapUv )";
  const chunk=THREE.ShaderChunk.map_fragment;
  if(!chunk.includes(sample)||!chunk.includes("vec4 sampledDiffuseColor ="))return null;
  const samplers=Array.from({length:pageCount},(_,i)=>`uniform highp sampler2DArray draftArray${i};`).join("\n");
  const samples=Array.from({length:pageCount},(_,i)=>
    `textureGrad(draftArray${i},vec3(vMapUv,vDraftLayer),draftDx,draftDy)`);
  const selected=pageCount===1?samples[0]:samples.map((sample,i)=>
    i===pageCount-1?sample:`(vDraftPage <= ${i}.5 ? ${sample} : `).join("")+")".repeat(pageCount-1);
  return {
    declarations:samplers+"\nflat varying highp float vDraftLayer; flat varying highp float vDraftPage;\n",
    mapChunk:chunk.replace("vec4 sampledDiffuseColor =", "vec2 draftDx = dFdx(vMapUv); vec2 draftDy = dFdy(vMapUv); vec4 sampledDiffuseColor =")
      .replace(sample,selected),
  };
}

function batchShader(pages:readonly THREE.DataArrayTexture[]):THREE.ShaderMaterial|null{
  const source=THREE.ShaderLib.sprite;
  const center="vec4 mvPosition = modelViewMatrix[ 3 ];";
  const scale="vec2 scale = vec2( length( modelMatrix[ 0 ].xyz ), length( modelMatrix[ 1 ].xyz ) );";
  const map=buildTextRangeMapShader(pages.length);
  if(!map||!source.vertexShader.includes(center)||!source.vertexShader.includes(scale)||
     !source.fragmentShader.includes("#include <map_fragment>"))return null;
  const uniforms=THREE.UniformsUtils.clone(source.uniforms);
  uniforms.center={value:new THREE.Vector2(.5,.5)};
  uniforms.rotation={value:0};
  uniforms.diffuse={value:new THREE.Color(0xffffff)};
  uniforms.opacity={value:1};
  uniforms.mapTransform={value:new THREE.Matrix3()};
  pages.forEach((page,i)=>{uniforms["draftArray"+i]={value:page};});
  return new THREE.ShaderMaterial({
    uniforms,transparent:true,depthTest:false,depthWrite:true,fog:true,toneMapped:true,
    defines:{USE_MAP:"",MAP_UV:"uv",USE_SIZEATTENUATION:""},
    vertexShader:"attribute vec3 draftMv; attribute vec2 draftScale; attribute float draftLayer; attribute float draftPage; "+
      "flat varying highp float vDraftLayer; flat varying highp float vDraftPage;\n"+
      source.vertexShader.replace(center,"vec4 mvPosition = vec4(draftMv,1.0); vDraftLayer = draftLayer; vDraftPage = draftPage;")
        .replace(scale,"vec2 scale = vec2(length(vec3(draftScale.x,0.0,0.0)),length(vec3(0.0,draftScale.y,0.0)));"),
    fragmentShader:map.declarations+source.fragmentShader.replace("#include <map_fragment>",map.mapChunk),
  });
}

export function buildOrderedTextSpriteFrame(source:Source,atlas:ReadOnlyTextAtlas,camera:THREE.OrthographicCamera,
  runs:readonly MultiPageTextRun[],nativeDraws:number):Frame|null{
  const owned=new BatchResources(), root=new THREE.Group();
  root.name="experimentalOrderedTextDisplay";root.visible=false;
  const byId=new Map(source.sprites.map(sprite=>[sprite.id,sprite]));
  const materials=new Map<string,THREE.ShaderMaterial>();
  if(!runs.length||!source.sprites.length)return null;
  const tmp=new THREE.Matrix4(), unit=source.sprites[0].geometry;
  const positions=unit.getAttribute("position"), uv=unit.getAttribute("uv"), index=unit.getIndex();
  if(positions.count!==4||uv.count!==4||index?.count!==6)return null;
  const quad=new Float32Array(12),uvs=new Float32Array(8);
  for(let i=0;i<4;i++){
    quad.set([positions.getX(i),positions.getY(i),positions.getZ(i)],i*3);
    uvs.set([uv.getX(i),uv.getY(i)],i*2);
  }
  try{
    for(let ordinal=0;ordinal<runs.length;ordinal++){
      const run=runs[ordinal], count=run.spriteIds.length;
      const materialKey=JSON.stringify(run.bindings);
      let material=materials.get(materialKey);
      if(!material){
        const pages=run.bindings.map(binding=>atlas.pages.find(page=>page.binding===binding)?.texture);
        const next=pages.every((page):page is THREE.DataArrayTexture=>!!page)&&batchShader(pages);
        if(!next){owned.dispose();return null;}
        materials.set(materialKey,material=owned.own(next));
      }
      const center=new Float32Array(count*3), scale=new Float32Array(count*2);
      const layer=new Float32Array(count), pageSlot=new Float32Array(count);
      for(let i=0;i<count;i++){
        const sprite=byId.get(run.spriteIds[i]);
        const map=sprite?.material.map;
        const id=map&&source.idByTexture.get(map);
        const bind=id&&atlas.bindings.get(id);
        const slot=bind?run.bindings.indexOf(bind.binding):-1;
        if(!sprite||!bind||slot<0){owned.dispose();return null;}
        // Native modelView matrices are composed in JS double, then sent as
        // float uniforms. World-space float subtraction in the shader would
        // round differently, especially for surveyed model coordinates.
        const mv=tmp.multiplyMatrices(camera.matrixWorldInverse,sprite.matrixWorld).elements;
        center.set([mv[12],mv[13],mv[14]],3*i);
        scale.set([sprite.scale.x,sprite.scale.y],2*i);
        layer[i]=bind.layer;pageSlot[i]=slot;
      }
      const g=owned.own(new THREE.InstancedBufferGeometry());
      g.setAttribute("position",new THREE.BufferAttribute(quad.slice(),3));
      g.setAttribute("uv",new THREE.BufferAttribute(uvs.slice(),2));
      g.setIndex(Array.from(index.array));
      g.setAttribute("draftMv",new THREE.InstancedBufferAttribute(center,3));
      g.setAttribute("draftScale",new THREE.InstancedBufferAttribute(scale,2));
      g.setAttribute("draftLayer",new THREE.InstancedBufferAttribute(layer,1));
      g.setAttribute("draftPage",new THREE.InstancedBufferAttribute(pageSlot,1));
      g.instanceCount=count;
      const draw=new THREE.Mesh(g,material);
      draw.frustumCulled=false; // per-source Sprite frustum admission already done
      draw.renderOrder=999+ordinal/(runs.length+1);draw.name="orderedTextDisplayRun";
      root.add(draw);
    }
  }catch{
    owned.dispose();return null;
  }
  return {root,view:camera.matrixWorldInverse.clone(),projection:camera.projectionMatrix.clone(),
    nativeDraws,estimatedDraws:runs.length,owned};
}

function limitsFor(renderer:THREE.WebGLRenderer){
  const gl=renderer.getContext();
  if(typeof WebGL2RenderingContext==="undefined"||!(gl instanceof WebGL2RenderingContext))return null;
  return {maxSide:Math.min(2048,gl.getParameter(gl.MAX_TEXTURE_SIZE)),maxLayers:Math.min(128,gl.getParameter(gl.MAX_ARRAY_TEXTURE_LAYERS)),
    maxPages:16,maxSourceRasters:64,maxBytes:32*1024*1024,
    fragmentTextureUnits:Number(gl.getParameter(gl.MAX_TEXTURE_IMAGE_UNITS)),
    combinedTextureUnits:Number(gl.getParameter(gl.MAX_COMBINED_TEXTURE_IMAGE_UNITS))};
}

type PilotProgramGuard=(renderer:THREE.WebGLRenderer,root:THREE.Group,
  camera:THREE.Camera,scene:THREE.Scene)=>boolean;

/** Verify supported Three r170 program links before temporarily replacing any
 * native sprites. No draw and no old source/visibility changes occur here.
 * If internals change or a driver rejects the GLSL, retain native output. */
export const buildShaderProgramGuard:PilotProgramGuard=(renderer,root,camera,scene)=>{
  try{
    const gl=renderer.getContext();
    const materials=renderer.compile(root,camera,scene);
    if(!materials.size||gl.isContextLost())return false;
    return [...materials].every(material=>{
      const state=renderer.properties.get(material) as {currentProgram?:{program?:WebGLProgram}}|undefined;
      const program=state?.currentProgram?.program;
      return !!program&&gl.getProgramParameter(program,gl.LINK_STATUS)===true;
    });
  }catch{
    return false;
  }
};

export class OrderedTextSpriteBatch {
  private layer?:Layer;
  private stableView=new THREE.Matrix4();
  private stableProjection=new THREE.Matrix4();
  private stableRoot?:THREE.Group;
  private rejectedDriverProgram=false;
  constructor(private readonly verifyProgram?:PilotProgramGuard){}
  stats:TextSpriteBatchStats={mode:"native",reason:"not-enabled"};

  dispose(){
    const prior=this.layer;this.layer=undefined;
    if(prior){
      prior.frame?.root.removeFromParent();
      prior.frame?.owned.dispose();
      prior.atlas.dispose();
    }
    this.stableRoot=undefined;
  }

  /** Caller supplies its actual drafting-layer generation and attestations.
   * The proof mounts this only in an explicit opt-in fixed single view.
   * Do not reuse across mutable native annotation/scene edits. */
  render(renderer:THREE.WebGLRenderer,scene:THREE.Scene,camera:THREE.Camera,source:THREE.Group|undefined,
    eligible:boolean,selectedAnnotationId:string|null,ordinary:()=>void,diagnoseOnly=false) {
    const native=(reason:string,diagnostics?:TextBatchDiagnostics)=>{
      this.stats={mode:"native",reason,diagnostics};ordinary();
    };
    if(this.rejectedDriverProgram)return native("shader-not-linked");
    if(!eligible||!source||selectedAnnotationId!==null){
      this.dispose();return native(selectedAnnotationId!==null?"selection":"not-enabled");
    }
    if(!(camera instanceof THREE.OrthographicCamera)||!isFixedCadTopCamera(camera)||!renderer.sortObjects||
        scene.fog||scene.overrideMaterial||renderer.clippingPlanes.length||source.parent!==scene||
        scene.parent||!atIdentity(scene)||renderer.getContext().isContextLost()){
      this.dispose();return native("camera-or-renderer");
    }
    if(this.layer&&this.layer.source.root!==source)this.dispose();
    if(hasTransparentConflict(scene,source,this.layer?.frame?.root))return native("scene-order");
    const sameCamera=this.stableRoot===source&&this.stableView.equals(camera.matrixWorldInverse)&&
      this.stableProjection.equals(camera.projectionMatrix);
    if(!sameCamera){
      this.stableRoot=source;
      this.stableView.copy(camera.matrixWorldInverse);
      this.stableProjection.copy(camera.projectionMatrix);
      // Do not rebuild per mousemove. Wait for the same view on a repeat draw.
      return native("view-settling");
    }
    const scope={generation:source,selectedAnnotationId,ordinaryUnselectedTextOnly:true};
    if(this.layer&&!this.layer.atlas.use(scope)){this.dispose();return native("source-changed");}
    const current=this.layer?.frame;
    if(current?.view.equals(camera.matrixWorldInverse)&&current.projection.equals(camera.projectionMatrix)){
      this.stats={mode:"instanced",reason:"reused",originalSprites:current.nativeDraws,runs:current.estimatedDraws,
        diagnostics:this.layer?.diagnostics};
      return withTextDisplayProxy(source,current.root,ordinary);
    }

    const nativeSource=this.layer?.source??readNativeTextSpriteSource(source),limits=limitsFor(renderer);
    if(!nativeSource||!limits)return native("source-or-capabilities");
    source.updateWorldMatrix(true,true);
    const viewProjection=new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse);
    const frustum=new THREE.Frustum().setFromProjectionMatrix(viewProjection);
    const metadata=nativeSource.rasters.map(({id,texture})=>({id,width:texture.image.width,height:texture.image.height,
      sampling:nativeDraftingRasterSampling}));
    const allocation=planLayeredTextAtlas(metadata,limits);
    if(allocation.kind!=="pages")return native("atlas-"+allocation.reason);
    const lookup=new Map<string,string>();
    for(const page of allocation.pages)for(const id of page.ids)lookup.set(id,page.binding);
    const flattened=[];
    const center=new THREE.Vector3(),clip=new THREE.Vector4();
    for(const sprite of nativeSource.sprites){
      if(!nativeSprite(sprite))return native("sprite-changed");
      if(!sprite.layers.test(camera.layers)||!frustum.intersectsSprite(sprite))continue;
      const sourceId=nativeSource.idByTexture.get(sprite.material.map);
      const binding=sourceId&&lookup.get(sourceId);
      if(!sourceId||!binding)return native("raster-changed");
      center.setFromMatrixPosition(sprite.matrixWorld);
      clip.set(center.x,center.y,center.z,1).applyMatrix4(viewProjection);
      flattened.push({id:sprite.id,groupOrder:0,renderOrder:sprite.renderOrder,clipZ:clip.z,
        texture:sourceId,binding,material:ordinaryDraftingTextMaterial});
    }
    const admitted=admitCadTextBatch(flattened,allocation,true,Math.min(limits.fragmentTextureUnits,limits.combinedTextureUnits));
    const diagnostics={fragmentTextureUnits:limits.fragmentTextureUnits,combinedTextureUnits:limits.combinedTextureUnits,
      readbackAndLiveBytes:allocation.bytes+allocation.readbackBytes,distribution:admitted.distribution,
      pages:allocation.pages.map(page=>({binding:page.binding,width:page.width,height:page.height,layers:page.ids.length}))};
    if(admitted.kind!=="batch")return native(admitted.reason,diagnostics);
    if(diagnoseOnly)return native("diagnostics-only",diagnostics);
    if(!this.layer){
      const materialized=buildReadOnlyTextAtlas(nativeSource.rasters,scope,limits);
      if(materialized.kind!=="atlas")return native("materialization-"+materialized.reason);
      this.layer={source:nativeSource,atlas:materialized.atlas};
    }
    const frame=buildOrderedTextSpriteFrame(nativeSource,this.layer.atlas,camera,admitted.runs,admitted.nativeDraws);
    if(!frame){this.dispose();return native("shader-or-geometry");}
    if(this.verifyProgram&&!this.verifyProgram(renderer,frame.root,camera,scene)){
      frame.owned.dispose();this.dispose();this.rejectedDriverProgram=true;
      return native("shader-not-linked",diagnostics);
    }
    if(current){current.root.removeFromParent();current.owned.dispose();}
    this.layer.frame=frame;this.layer.diagnostics=diagnostics;scene.add(frame.root);
    this.stats={mode:"instanced",reason:"built",originalSprites:frame.nativeDraws,runs:frame.estimatedDraws,diagnostics};
    return withTextDisplayProxy(source,frame.root,ordinary);
  }
}
