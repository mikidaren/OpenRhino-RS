import {
  CanvasTexture, ClampToEdgeWrapping, DataArrayTexture, LinearFilter, LinearMipmapLinearFilter,
  RGBAFormat, SRGBColorSpace, UnsignedByteType, UVMapping,
} from "three";
import {
  copyCanvasRowsIntoLayer, nativeDraftingRasterSampling, planLayeredTextAtlas,
  type TextAtlasLimits, type TextAtlasPage,
} from "./layeredTextAtlasPlan";

export type ImmutableTextSource = Readonly<{ id:string;texture:CanvasTexture }>;
export type TextAtlasScope = Readonly<{
  generation:object;selectedAnnotationId:string|null;
  /** Attest only ordinary TEXT, including no per-record selected override. */
  ordinaryUnselectedTextOnly:boolean;
}>;
export type TextAtlasTexturePage = TextAtlasPage & Readonly<{texture:DataArrayTexture}>;
export type TextAtlasBinding = Readonly<{binding:string;layer:number}>;
export type ReadOnlyTextAtlas = Readonly<{
  pages:readonly TextAtlasTexturePage[];
  bindings:ReadonlyMap<string,TextAtlasBinding>;
  estimatedBytes:number;
  /** Retires this atlas if the immutable source generation or a texture revision ends. */
  use(scope:TextAtlasScope):boolean;
  dispose():void;
}>;
export type CreateTextAtlas =
  | {kind:"atlas";atlas:ReadOnlyTextAtlas}
  | {kind:"native";reason:"selected"|"source"|"budget"|"readback"};
type SourceSnapshot = {
  source:ImmutableTextSource;canvas:HTMLCanvasElement;
  width:number;height:number;textureVersion:number;canvasVersion:number;
};

// Guard the exact Texture defaults currently emitted by rasterizeText.
// A foreign sprite/texture, custom UV/swizzle, sampler or alpha contract is native.
function canvasSnapshot(source:ImmutableTextSource):SourceSnapshot|null{
  const {texture}=source;
  if (!(texture instanceof CanvasTexture)||typeof HTMLCanvasElement==="undefined"||
      !(texture.image instanceof HTMLCanvasElement)||texture.mapping!==UVMapping||texture.channel!==0||
      texture.format!==RGBAFormat||texture.type!==UnsignedByteType||texture.internalFormat!==null||
      texture.colorSpace!==SRGBColorSpace||texture.wrapS!==ClampToEdgeWrapping||texture.wrapT!==ClampToEdgeWrapping||
      texture.magFilter!==LinearFilter||texture.minFilter!==LinearMipmapLinearFilter||
      !texture.generateMipmaps||(texture.mipmaps?.length??0)!==0||texture.anisotropy!==4||texture.premultiplyAlpha||
      !texture.flipY||texture.rotation!==0||texture.offset.x!==0||texture.offset.y!==0||
      texture.repeat.x!==1||texture.repeat.y!==1||texture.center.x!==0||texture.center.y!==0||
      !texture.matrixAutoUpdate||texture.onUpdate!==null) return null;
  const canvas=texture.image;
  return {source,canvas,width:canvas.width,height:canvas.height,textureVersion:texture.version,
    canvasVersion:texture.source.version};
}

function samplingTexture(data:ArrayBuffer,page:TextAtlasPage):DataArrayTexture{
  const texture=new DataArrayTexture(new Uint8Array(data),page.width,page.height,page.ids.length);
  texture.name=page.binding;
  texture.format=RGBAFormat;
  texture.type=UnsignedByteType;
  texture.colorSpace=SRGBColorSpace;
  texture.magFilter=LinearFilter;
  texture.minFilter=LinearMipmapLinearFilter;
  texture.wrapS=texture.wrapT=ClampToEdgeWrapping; // DataArrayTexture already clamps its layer axis.
  texture.generateMipmaps=true;
  texture.anisotropy=4;
  // The GPU rejects WebGL3D byte uploads with either unpack flag true.
  // packer already flipped canvas rows, while retaining straight alpha.
  texture.flipY=false;
  texture.premultiplyAlpha=false;
  texture.unpackAlignment=1;
  texture.needsUpdate=true;
  return texture;
}

/** Standalone sampling prototype. Caller owns immutable raster canvases and
 * changes its generation token or marks the texture dirty before any update.
 * We do not monkeypatch or dispose a native texture. A selected annotation
 * always stays on the ordinary display/pick route. */
export function buildReadOnlyTextAtlas(sources:readonly ImmutableTextSource[],scope:TextAtlasScope,
  limits:TextAtlasLimits):CreateTextAtlas {
  if (scope.selectedAnnotationId!==null)return {kind:"native",reason:"selected"};
  if (!scope.ordinaryUnselectedTextOnly)return {kind:"native",reason:"source"};
  if (!sources.length||sources.length>Math.min(16384,limits.maxSourceRasters))return {kind:"native",reason:"budget"};
  const generation=scope.generation;
  const byId=new Map<string,SourceSnapshot>();
  const textures=new Set<CanvasTexture>();
  const metadata=[];
  for(const item of sources){
    const source={id:item.id,texture:item.texture};
    const snapshot=canvasSnapshot(source);
    if(!snapshot||byId.has(source.id)||textures.has(source.texture))return {kind:"native",reason:"source"};
    byId.set(source.id,snapshot);textures.add(source.texture);
    metadata.push({id:source.id,width:snapshot.width,height:snapshot.height,sampling:nativeDraftingRasterSampling});
  }
  const plan=planLayeredTextAtlas(metadata,limits);
  if (plan.kind!=="pages")return {kind:"native",reason:plan.reason==="budget"?"budget":"source"};

  const pages:TextAtlasTexturePage[]=[];
  const bindings=new Map<string,TextAtlasBinding>();
  let disposed=false;
  const release=()=>{
    if(disposed)return;
    disposed=true;
    for(const texture of textures)texture.removeEventListener("dispose",release);
    for(const {texture} of pages){
      texture.dispose();
      // Released pages must not retain CPU uploads via stale atlas handles.
      texture.image.data=new Uint8Array();
    }
    bindings.clear();
    byId.clear();
    textures.clear();
  };
  try {
    for(const page of plan.pages){
      const storage=new Uint8Array(page.baseBytes);
      for(let layer=0;layer<page.ids.length;layer++){
        const id=page.ids[layer], entry=byId.get(id)!;
        const ctx=entry.canvas.getContext("2d");
        if(!ctx||ctx.getContextAttributes?.().colorSpace!=="srgb")throw Error("Canvas color space is not certified");
        const read=ctx.getImageData(0,0,entry.width,entry.height,{colorSpace:"srgb"});
        if(read.colorSpace!=="srgb"||!(read.data instanceof Uint8ClampedArray)||
           !copyCanvasRowsIntoLayer(storage,read.data,entry.width,entry.height,layer))
          throw Error("Canvas readback cannot preserve RGBA source");
        bindings.set(id,{binding:page.binding,layer});
      }
      pages.push({...page,texture:samplingTexture(storage.buffer,page)});
    }
  } catch {
    release();
    return {kind:"native",reason:"readback"};
  }
  for(const texture of textures)texture.addEventListener("dispose",release);
  return {kind:"atlas",atlas:{
    pages,bindings,estimatedBytes:plan.bytes,
    use(next){
      if(disposed)return false;
      if(next.generation===generation&&next.selectedAnnotationId===null&&next.ordinaryUnselectedTextOnly){
        const originalsValid=[...byId.values()].every(old=>{
          const now=canvasSnapshot(old.source);
          return now&&now.canvas===old.canvas&&now.width===old.width&&now.height===old.height&&
            now.textureVersion===old.textureVersion&&now.canvasVersion===old.canvasVersion;
        });
        if(originalsValid)return true;
      }
      release();
      return false;
    },
    dispose:release,
  }};
}
