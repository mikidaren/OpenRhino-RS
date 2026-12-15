/** Layered atlas for the current immutable drafting CanvasTextures.
 * A page contains equal-size full raster layers, including transparent pad.
 * No scaled, adjacent or cropped rectangles ever share a mip chain. */
export const nativeDraftingRasterSampling = Object.freeze({
  format:"rgba8",colorSpace:"srgb",origin:"top-left",alpha:"straight",
  mag:"linear",min:"linear-mipmap-linear",wrap:"clamp-to-edge",mipmaps:true,anisotropy:4,
});

export type RasterSampling = Readonly<{
  format:string;colorSpace:string;origin:string;alpha:string;mag:string;min:string;wrap:string;mipmaps:boolean;anisotropy:number;
}>;
export type TextAtlasRaster = Readonly<{
  id:string;width:number;height:number;sampling:RasterSampling;
}>;
export type TextAtlasLimits = Readonly<{
  maxSide:number; maxLayers:number; maxPages:number; maxSourceRasters:number;
  /** Estimated extra live CPU upload/readback bytes plus logical GPU mip storage. */
  maxBytes:number;
}>;
export type TextAtlasPage = Readonly<{
  binding:string; width:number; height:number; ids:readonly string[];
  baseBytes:number; mipBytes:number;
}>;
export type LayeredTextAtlasPlan =
  | {kind:"pages"; pages:readonly TextAtlasPage[]; bytes:number; readbackBytes:number}
  | {kind:"native"; reason:"invalid"|"sampling"|"budget"};

const samplingKeys=Object.keys(nativeDraftingRasterSampling) as (keyof RasterSampling)[];
const bounded=(n:number,max:number)=>Number.isSafeInteger(n)&&n>0&&n<=max;

export function fullMipRgbaBytes(width:number,height:number):number {
  if (!bounded(width,16384)||!bounded(height,16384)) throw RangeError("Invalid raster extent");
  let bytes=0;
  for (;;) {
    bytes += width*height*4;
    if (width===1 && height===1) return bytes;
    width=Math.max(1,Math.floor(width/2)); height=Math.max(1,Math.floor(height/2));
  }
}

/** Inspect dimensions and the requested sampler before reading any canvas. */
export function planLayeredTextAtlas(rasters:readonly TextAtlasRaster[],limits:TextAtlasLimits):LayeredTextAtlasPlan {
  if (!bounded(limits.maxSide,16384)||!bounded(limits.maxLayers,2048)||!bounded(limits.maxPages,256)||
      !bounded(limits.maxSourceRasters,16384)||!bounded(limits.maxBytes,256*1024*1024))
    return {kind:"native",reason:"invalid"};
  if (!rasters.length||rasters.length>limits.maxSourceRasters)return {kind:"native",reason:"budget"};

  const seen=new Set<string>();
  const buckets=new Map<string,{width:number;height:number;ids:string[];layerBase:number;layerMips:number}>();
  let bytes=0, readbackBytes=0;
  for (const raster of rasters) {
    const {id,width,height,sampling}=raster;
    if (!id||seen.has(id)||!bounded(width,16384)||!bounded(height,16384)) return {kind:"native",reason:"invalid"};
    if (!sampling||samplingKeys.some(key=>sampling[key]!==nativeDraftingRasterSampling[key]))
      return {kind:"native",reason:"sampling"};
    if (width>limits.maxSide || height>limits.maxSide) return {kind:"native",reason:"budget"};
    seen.add(id);
    const key=`${width}x${height}`;
    const entry=buckets.get(key)??{width,height,ids:[],layerBase:width*height*4,layerMips:fullMipRgbaBytes(width,height)};
    bytes+=entry.layerBase+entry.layerMips;
    readbackBytes=Math.max(readbackBytes,entry.layerBase);
    if(bytes+readbackBytes>limits.maxBytes)return {kind:"native",reason:"budget"};
    entry.ids.push(id);buckets.set(key,entry);
  }
  const pages:TextAtlasPage[]=[];
  for(const {width,height,ids,layerBase,layerMips} of buckets.values()){
    for(let from=0;from<ids.length;from+=limits.maxLayers){
      if(pages.length===limits.maxPages)return {kind:"native",reason:"budget"};
      const assigned=ids.slice(from,from+limits.maxLayers);
      pages.push({binding:`drafting-layer-page-${pages.length}`,width,height,ids:assigned,
        baseBytes:layerBase*assigned.length,mipBytes:layerMips*assigned.length});
    }
  }
  return {kind:"pages",pages,bytes:bytes+readbackBytes,readbackBytes};
}

/** Canvas ImageData rows start at the top; WebGL3D typed-array uploads may
 * not set UNPACK_FLIP_Y_WEBGL. Copy every texel in reversed row order.
 * Bounds are whole raster layers, so all original margins remain intact. */
export function copyCanvasRowsIntoLayer(destination:Uint8Array,source:Uint8ClampedArray|Uint8Array,
  width:number,height:number,layer:number):boolean {
  if (!bounded(width,16384)||!bounded(height,16384)||!Number.isSafeInteger(layer)||layer<0)return false;
  const bytesPerRow=width*4, bytesPerLayer=bytesPerRow*height;
  if (source.byteLength!==bytesPerLayer||layer>=Math.floor(destination.byteLength/bytesPerLayer))return false;
  const offset=layer*bytesPerLayer;
  for(let y=0;y<height;y++)destination.set(source.subarray(y*bytesPerRow,(y+1)*bytesPerRow),
    offset+(height-1-y)*bytesPerRow);
  return true;
}
