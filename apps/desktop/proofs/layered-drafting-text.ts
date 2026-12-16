import * as THREE from "three";
import { isSoftwareRenderer } from "../src/viewport/softwareRenderer";
import { buildDraftingGroup, type DraftingAnnotation } from "../src/viewport/drafting";
import { buildReadOnlyTextAtlas, type ImmutableTextSource, type TextAtlasScope } from "../src/viewport/layeredTextAtlas";
import { ordinaryDraftingTextMaterial, planOrderedTextDrawRuns } from "../src/viewport/orderedTextDrawRuns";
import { mergeOrderedTextPages, textPagesForFragmentUnits } from "../src/viewport/cadTextBatchPolicy";
import { buildShaderProgramGuard, buildOrderedTextSpriteFrame, readNativeTextSpriteSource, withTextDisplayProxy } from "../src/viewport/orderedTextSpriteBatch";

function requireProof(condition:unknown,message:string):asserts condition{
  if(!condition)throw Error(message);
}
const labels:Extract<DraftingAnnotation,{kind:"text"}>[]=Array.from({length:20},(_,i)=>({
  kind:"text",id:"proof-label-"+i,value:i===19?"TAG 01":i%6===1?"LONGER SIGN 03":
    i%8===2?"EXTENDED TITLE 45":`TAG ${String(i%16).padStart(2,"0")}`,
  height:i%3===0?.72:.66,
  insertion:i===19?{x:.9,y:-.67,z:0}:{x:(i%5-2)*.11,y:(i%3-1)*.095,z:(i%4)*.003},
}));

function rgbaFrom(canvas:HTMLCanvasElement){
  const copy=document.createElement("canvas");copy.width=canvas.width;copy.height=canvas.height;
  const ctx=copy.getContext("2d",{willReadFrequently:true,colorSpace:"srgb"});
  if(!ctx)throw Error("No sRGB canvas readback");
  ctx.drawImage(canvas,0,0);
  return ctx.getImageData(0,0,copy.width,copy.height,{colorSpace:"srgb"}).data;
}

function compare(a:Uint8ClampedArray,b:Uint8ClampedArray){
  requireProof(a.length===b.length,"Rasters must have the same sample dimensions");
  let badPixels=0,changed=0,maxChannel=0,total=0,alphaDiffering=0;
  for(let at=0;at<a.length;at+=4){
    const diff=[0,1,2,3].map(c=>Math.abs(a[at+c]-b[at+c]));
    const error=Math.max(...diff);
    if(error>1)badPixels++;
    if(error>0)changed++;
    if(diff[3]>0)alphaDiffering++;
    maxChannel=Math.max(maxChannel,error);total+=diff.reduce((x,y)=>x+y,0);
  }
  return {totalPixels:a.length/4,badPixels,changed,maxChannel,meanChannel:+(total/a.length).toFixed(6),alphaDiffering};
}

function proofMaterial(original:THREE.SpriteMaterial,page:THREE.DataArrayTexture,layer:number){
  const out=original.clone();
  const chunk=THREE.ShaderChunk.map_fragment.replace(
    "texture2D( map, vMapUv )","texture(draftAtlas, vec3(vMapUv, draftLayer))",
  );
  requireProof(chunk!==THREE.ShaderChunk.map_fragment,"Expected the native Three sprite map sample");
  out.customProgramCacheKey=()=>"test-only-draft-array-map";
  out.onBeforeCompile=shader=>{
    shader.uniforms.draftAtlas={value:page};shader.uniforms.draftLayer={value:layer};
    shader.fragmentShader="uniform highp sampler2DArray draftAtlas;\nuniform highp float draftLayer;\n"+
      shader.fragmentShader.replace("#include <map_fragment>",chunk);
  };
  return out;
}

function run(){
  const multipage=new URLSearchParams(location.search).get("multiPage") === "1";
  const renderer=new THREE.WebGLRenderer({alpha:true,antialias:false,preserveDrawingBuffer:true});
  document.body.appendChild(renderer.domElement);
  renderer.outputColorSpace=THREE.SRGBColorSpace;
  renderer.setClearColor(new THREE.Color("#324457"),.65);
  renderer.debug.onShaderError=(gl,program,vertex,fragment)=>{
    throw Error([gl.getProgramInfoLog(program),gl.getShaderInfoLog(vertex),gl.getShaderInfoLog(fragment)].join("\n"));
  };
  const gl=renderer.getContext();
  requireProof(gl instanceof WebGL2RenderingContext,"WebGL2 required for the texture-array sampler");
  const aniso=gl.getExtension("EXT_texture_filter_anisotropic");
  const gpu={
    version:gl.getParameter(gl.VERSION), shading:gl.getParameter(gl.SHADING_LANGUAGE_VERSION),
    softwareFallbackConfirmed:isSoftwareRenderer(gl),
    maxTextureSize:gl.getParameter(gl.MAX_TEXTURE_SIZE),
    maxArrayLayers:gl.getParameter(gl.MAX_ARRAY_TEXTURE_LAYERS),
    fragmentTextureUnits:Number(gl.getParameter(gl.MAX_TEXTURE_IMAGE_UNITS)),
    combinedTextureUnits:Number(gl.getParameter(gl.MAX_COMBINED_TEXTURE_IMAGE_UNITS)),
    maxAnisotropy:aniso?gl.getParameter(aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT):0,
    outputColorSpace:renderer.outputColorSpace, requestedSourceAnisotropy:4,
  };
  document.getElementById("result")!.textContent=JSON.stringify({stage:"capabilities",gpu});
  const limits={maxSide:Math.min(gpu.maxTextureSize,2048),maxLayers:Math.min(gpu.maxArrayLayers,64),
    maxPages:16,maxSourceRasters:32,maxBytes:24*1024*1024};
  const materials=new Set<THREE.Material|THREE.Texture|THREE.BufferGeometry>();
  const ownedAlternates:THREE.SpriteMaterial[]=[];
  const scene=new THREE.Scene();
  const group=buildDraftingGroup(labels,null,resource=>materials.add(resource));
  scene.add(group);
  const sprites:THREE.Sprite[]=[];
  group.traverse(object=>{if(object instanceof THREE.Sprite)sprites.push(object);});
  requireProof(sprites.length===labels.length,"Expected all original authored text Sprites");
  const proofSource=multipage?readNativeTextSpriteSource(group):null;
  if(multipage)requireProof(proofSource,"Expected real ordinary drafting sprite source and original helpers");
  const sourcesByTexture=new Map<THREE.CanvasTexture,string>();
  const sources:ImmutableTextSource[]=[];
  for(const sprite of sprites){
    const texture=sprite.material.map;
    requireProof(texture instanceof THREE.CanvasTexture,"Expected real TOMO3D CanvasTexture");
    if(sourcesByTexture.has(texture))continue;
    const id=proofSource?.idByTexture.get(texture)??`source-${sources.length}`;
    sourcesByTexture.set(texture,id);
    sources.push({id,texture});
  }
  const scope:TextAtlasScope={generation:{},selectedAnnotationId:null,
    ordinaryUnselectedTextOnly:labels.every(label=>label.kind==="text"&&!label.selected)};
  const built=buildReadOnlyTextAtlas(sources,scope,limits);
  requireProof(built.kind==="atlas","Exact source atlas refused: "+JSON.stringify(built));
  const atlas=built.atlas;
  requireProof(atlas.pages.length>1&&atlas.pages.some(page=>page.ids.length>1),
    "This GPU fixture must exercise >1 page and actual nonzero array layer");
  const materialPairs=sprites.map(sprite=>{
    const source=sourcesByTexture.get(sprite.material.map as THREE.CanvasTexture)!;
    const binding=atlas.bindings.get(source)!;
    const page=atlas.pages.find(p=>p.binding===binding.binding)!;
    const original=sprite.material;
    const alternate=proofMaterial(original,page.texture,binding.layer);
    ownedAlternates.push(alternate);
    return {sprite,source,original,alternate,binding:binding.binding};
  });
  const camera=new THREE.OrthographicCamera(-1,1,1,-1,.1,100);
  camera.position.set(0,0,5);camera.lookAt(0,0,0);camera.updateMatrixWorld();
  const backend=renderer as unknown as {renderBufferDirect(...args:unknown[]):void};
  const drawDirect=backend.renderBufferDirect;
  let seen:number[]|null=null;
  backend.renderBufferDirect=function(...args){
    if(seen&&args[4] instanceof THREE.Sprite)seen.push(args[4].id);
    return drawDirect.apply(renderer,args);
  };
  const frame=()=>{
    seen=[];
    renderer.render(scene,camera);
    const order=seen;
    seen=null;
    const snapshot=rgbaFrom(renderer.domElement);
    const error=gl.getError();
    requireProof(error===gl.NO_ERROR,"Unexpected GL error "+error);
    return {rgba:snapshot,order,calls:renderer.info.render.calls};
  };
  const cases=[{dpr:1,viewHeight:9},{dpr:2,viewHeight:9},{dpr:1,viewHeight:2.1},{dpr:2,viewHeight:1.7}];
  const reports=[];
  try{
    for(const {dpr,viewHeight} of cases){
      renderer.setPixelRatio(dpr);renderer.setSize(336,184,false);
      camera.top=viewHeight/2;camera.bottom=-camera.top;
      camera.right=camera.top*336/184;camera.left=-camera.right;camera.updateProjectionMatrix();
      for(const {sprite,original} of materialPairs)sprite.material=original;
      const native=frame();
      requireProof(native.order.length>4,"Expected overlapping visible Sprites");
      const viewportMatrix=new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse);
      const nativeSet=new Set(native.order);
      const inputs=materialPairs.filter(row=>nativeSet.has(row.sprite.id)).map(({sprite,source,binding})=>{
        const p=new THREE.Vector3().setFromMatrixPosition(sprite.matrixWorld);
        const clipZ=new THREE.Vector4(p.x,p.y,p.z,1).applyMatrix4(viewportMatrix).z;
        return {id:sprite.id,groupOrder:0,renderOrder:sprite.renderOrder,clipZ,texture:source,binding,
          material:ordinaryDraftingTextMaterial};
      });
      const planned=planOrderedTextDrawRuns(inputs,{isolatedTransparentRange:true});
      requireProof(planned.kind==="batch","Well-defined synthetic transparent range required");
      const ordered=planned.runs.flatMap(run=>run.spriteIds);
      requireProof(JSON.stringify(ordered)===JSON.stringify(native.order),"Planned order did not match actual native sprite calls");
      for(const {sprite,alternate} of materialPairs)sprite.material=alternate;
      const array=frame();
      requireProof(JSON.stringify(array.order)===JSON.stringify(native.order),"Array sampler changed object draw order");
      requireProof(array.calls===native.calls,"This prototype must not claim it batches draw submissions");
      let orderedInstanced: {calls:number; pagesPerDraw:number[]; error:ReturnType<typeof compare>}|undefined;
      if(proofSource){
        for(const {sprite,original} of materialPairs)sprite.material=original;
        const runs=mergeOrderedTextPages(planned.runs,textPagesForFragmentUnits(Math.min(gpu.fragmentTextureUnits,gpu.combinedTextureUnits)));
        requireProof(runs.some(run=>run.bindings.length>1),"Small test must dispatch multiple source textures from the same draw");
        const candidate=buildOrderedTextSpriteFrame(proofSource,atlas,camera,runs,native.order.length);
        requireProof(candidate,"Instanced frame was rejected");
        requireProof(buildShaderProgramGuard(renderer,candidate.root,camera,scene),"Candidate shader link was refused");
        scene.add(candidate.root);
        try{
          const sampled=withTextDisplayProxy(group,candidate.root,frame);
          requireProof(sampled.calls===runs.length&&sampled.order.length===0,"Required real instanced draws");
          orderedInstanced={calls:sampled.calls,pagesPerDraw:runs.map(run=>run.bindings.length),error:compare(native.rgba,sampled.rgba)};
        }finally{
          candidate.root.removeFromParent();candidate.owned.dispose();
        }
      }
      reports.push({dpr,viewHeight,labels:native.order.length,nativeCalls:native.calls,arrayCalls:array.calls,
        plannedRuns:planned.runs.length,error:compare(native.rgba,array.rgba),orderedInstanced});
    }

    // Real native transparency negative: reversing opaque-looking label
    // groups still moves translucent glyph shadows in front of letters.
    for(const {sprite,original} of materialPairs)sprite.material=original;
    const native=frame();
    const oldOrder=sprites.map(sprite=>sprite.renderOrder);
    const sourceRank=new Map(native.order.map((id,i)=>[id,i]));
    for(const sprite of sprites)sprite.renderOrder=1100-(sourceRank.get(sprite.id)??120);
    const reversed=frame();
    sprites.forEach((sprite,i)=>{sprite.renderOrder=oldOrder[i];});
    const orderNegative=compare(native.rgba,reversed.rgba);
    requireProof(orderNegative.badPixels>100,"Reversing native source order needs a visible negative control");

    const pickedLabel=()=>{
      const pos=labels[19].insertion;
      const ndc=new THREE.Vector3(pos.x,pos.y,pos.z).project(camera);
      const ray=new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(ndc.x,ndc.y),camera);
      return ray.intersectObject(group,true)[0]?.object.userData.annotationId;
    };
    const pickBefore=pickedLabel();
    for(const {sprite,alternate} of materialPairs)sprite.material=alternate;
    frame();
    const pickWithArray=pickedLabel();
    for(const {sprite,original} of materialPairs)sprite.material=original;
    requireProof(pickBefore===labels[19].id&&pickWithArray===pickBefore,"Atlas sampler changed real annotation hit identity");

    let pageDisposals=0, sourceDisposals=0;
    const onSourceRelease=()=>{sourceDisposals++;};
    for(const source of sources)source.texture.addEventListener("dispose",onSourceRelease);
    for(const page of atlas.pages)page.texture.addEventListener("dispose",()=>{pageDisposals++;});
    sources[0].texture.needsUpdate=true;
    requireProof(!atlas.use(scope)&&atlas.bindings.size===0,"Source update failed to retire derived pages");
    atlas.dispose();
    requireProof(pageDisposals===atlas.pages.length&&sourceDisposals===0,"Atlas must dispose each page once without disposing shared inputs");
    const afterRetire=frame();
    requireProof(compare(native.rgba,afterRetire.rgba).badPixels===0,"Retired atlas changed native canvas output");
    for(const source of sources)source.texture.removeEventListener("dispose",onSourceRelease);
    const selected=buildReadOnlyTextAtlas(sources,{...scope,selectedAnnotationId:labels[19].id},limits);
    requireProof(selected.kind==="native"&&selected.reason==="selected","Selected label must stay native");
    const selectedGroup=buildDraftingGroup(labels,labels[19].id,resource=>materials.add(resource));
    scene.remove(group);scene.add(selectedGroup);
    const selectedFrame=frame();
    requireProof(compare(native.rgba,selectedFrame.rgba).badPixels>0,"Native selected label appearance did not change");
    scene.remove(selectedGroup);scene.add(group);
    return {gpu,textureCount:sources.length,pages:atlas.pages.map(({width,height,ids})=>({width,height,layers:ids.length})),
      estimatedExtraBytes:atlas.estimatedBytes,reports,orderNegative,pickBefore,pickWithArray,pageDisposals,sourceDisposals,
      selectedNative:true,passesPixelGate:reports.every(result=>result.error.badPixels<=20&&
        (!multipage||(result.orderedInstanced&&result.orderedInstanced.error.badPixels<=20&&
          result.orderedInstanced.error.alphaDiffering===0)))};
  }finally{
    backend.renderBufferDirect=drawDirect;
    atlas.dispose();
    for(const material of ownedAlternates)material.dispose();
    for(const resource of materials)resource.dispose();
    renderer.dispose();
  }
}

try{
  const data=run();
  document.getElementById("result")!.textContent=JSON.stringify({ok:true,...data});
}catch(error){
  document.getElementById("result")!.textContent=JSON.stringify({ok:false,error:String(error)});
}
