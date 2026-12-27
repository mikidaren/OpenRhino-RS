/** Lossless native PNG storage. Rewrite IDAT compression only, preserving every
 * other chunk and the original inflated filter/pixel bytes. Source PNG pin is
 * separately retained by the floor-reference receipt. No canvas resampling. */
const IDAT=0x49444154;
const join=(parts:readonly Uint8Array[])=>{const bytes=new Uint8Array(parts.reduce((n,p)=>n+p.length,0));let offset=0;for(const p of parts){bytes.set(p,offset);offset+=p.length;}return bytes;};
function crc32(bytes:Uint8Array){let crc=0xffffffff;for(const byte of bytes){crc^=byte;for(let bit=0;bit<8;bit++)crc=(crc>>>1)^((crc&1)?0xedb88320:0);}return (crc^0xffffffff)>>>0;}
function idat(data:Uint8Array){
  const chunk=new Uint8Array(data.length+12),view=new DataView(chunk.buffer);
  view.setUint32(0,data.length);view.setUint32(4,IDAT);chunk.set(data,8);view.setUint32(8+data.length,crc32(chunk.subarray(4,8+data.length)));return chunk;
}
const zlib=async(bytes:Uint8Array,stream:CompressionStream|DecompressionStream)=>new Uint8Array(await new Response(new Blob([new Uint8Array(bytes).buffer]).stream().pipeThrough(stream)).arrayBuffer());
export async function compactReferencePng(bytes:Uint8Array):Promise<Uint8Array>{
  if(typeof CompressionStream==="undefined"||typeof DecompressionStream==="undefined")return bytes;
  const chunks:{idat:boolean;raw:Uint8Array}[]=[],payloads:Uint8Array[]=[];
  const view=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
  for(let offset=8;offset+12<=bytes.length;){
    const length=view.getUint32(offset),kind=view.getUint32(offset+4),end=offset+12+length;
    if(end>bytes.length)return bytes;
    chunks.push({idat:kind===IDAT,raw:bytes.subarray(offset,end)});
    if(kind===IDAT)payloads.push(bytes.subarray(offset+8,end-4));
    offset=end;
  }
  if(!payloads.length)return bytes;
  const raw=await zlib(join(payloads),new DecompressionStream("deflate"));
  const compressed=await zlib(raw,new CompressionStream("deflate"));
  if(compressed.length+12>=payloads.reduce((n,p)=>n+p.length+12,0))return bytes;
  const check=await zlib(compressed,new DecompressionStream("deflate"));
  if(check.length!==raw.length||!check.every((v,i)=>v===raw[i]))throw Error("Lossless native crop compression differs.");
  let written=false;const parts:Uint8Array[]=[bytes.subarray(0,8)];
  for(const chunk of chunks){if(!chunk.idat)parts.push(chunk.raw);else if(!written){parts.push(idat(compressed));written=true;}}
  return join(parts);
}
export function pngDataUrl(bytes:Uint8Array){
  const chunks:string[]=[];for(let i=0;i<bytes.length;i+=16384)chunks.push(String.fromCharCode(...bytes.subarray(i,i+16384)));
  return "data:image/png;base64,"+btoa(chunks.join(""));
}
