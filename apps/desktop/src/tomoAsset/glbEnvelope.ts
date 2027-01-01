/** GLB package and model reader share the same embedded-resource envelope admission. */
export function validateAssetGlbEnvelope(bytes:ArrayBuffer){
  if (!(bytes instanceof ArrayBuffer) || bytes.byteLength<20) throw Error("GLB 2.0 required");
  const view=new DataView(bytes);
  if(view.getUint32(0,true)!==0x46546c67||view.getUint32(4,true)!==2||view.getUint32(8,true)!==bytes.byteLength)
    throw Error("GLB 2.0 required");
  const jsonLength=view.getUint32(12,true);
  if(view.getUint32(16,true)!==0x4e4f534a||jsonLength<2||20+jsonLength>bytes.byteLength)throw Error("Invalid GLB JSON chunk");
  let offset=20+jsonLength;
  while(offset<bytes.byteLength){
    if(offset+8>bytes.byteLength)throw Error("Truncated GLB chunk");
    offset+=8+view.getUint32(offset,true);
    if(offset>bytes.byteLength)throw Error("Truncated GLB chunk data");
  }
  const json=JSON.parse(new TextDecoder("utf-8",{fatal:true}).decode(new Uint8Array(bytes,20,jsonLength)));
  for(const r of [...(json.buffers??[]),...(json.images??[])])
    if(r.uri&&!/^data:/i.test(r.uri))throw Error("GLB must embed its buffers and images.");
}
