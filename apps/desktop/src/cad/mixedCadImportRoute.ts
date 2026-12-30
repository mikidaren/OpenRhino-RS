export const MAX_MIXED_CAD_IMPORT_BYTES=4*1024*1024;

/** Routing hint only. This never proves a format, parser result, source unit
 * or calibration. Keep ordinary and pure-LINE routes unchanged; only files
 * that could contain LINE alongside ARC/TEXT try the full worker. Scan ASCII
 * DXF tags on the already read buffer without decoding/copying the drawing. */
export function mayRouteMixedCadImport(bytes:Uint8Array):boolean{
  if(!bytes || !bytes.length || bytes.length>MAX_MIXED_CAD_IMPORT_BYTES) return false;
  let at=bytes[0]===0xef && bytes[1]===0xbb && bytes[2]===0xbf ? 3 : 0;
  let a=0,b=0;
  function next():boolean{
    if(at>=bytes.length) return false;
    a=at;
    while(at<bytes.length && bytes[at]!==10 && bytes[at]!==13) at++;
    b=at;
    if(bytes[at]===13) at++;
    if(bytes[at]===10) at++;
    while(a<b && (bytes[a]===32 || bytes[a]===9)) a++;
    while(b>a && (bytes[b-1]===32 || bytes[b-1]===9)) b--;
    return true;
  }
  const is=(tag:string)=>{
    if(b-a!==tag.length) return false;
    for(let i=a;i<b;i++){
      const u=bytes[i]!;
      if((u>=97&&u<=122 ? u-32:u)!==tag.charCodeAt(i-a)) return false;
    }
    return true;
  };
  const int=()=>{
    if(b-a<1 || b-a>4) return NaN;
    let n=0;
    for(let i=a;i<b;i++){
      const digit=bytes[i]!-48;
      if(digit<0 || digit>9) return NaN;
      n=n*10+digit;
    }
    return n;
  };
  let section=0,sectionName=false,unitNext=false,line=false,companion=false;
  while(next()){
    const code=int();
    if(!next()) break;
    if(code===0 && is("SECTION")){sectionName=true;continue;}
    if(code===0 && is("ENDSEC")){section=0;unitNext=false;continue;}
    if(code===0 && is("EOF")) break;
    if(sectionName){
      sectionName=false;
      section=code===2 && is("ENTITIES") ? 2 : code===2 && is("HEADER") ? 1 : 0;
      continue;
    }
    if(section===1){
      if(unitNext && code===70 && int()>0) return false;
      unitNext=code===9 && is("$INSUNITS");
    }
    if(section===2 && code===0){
      if(is("LINE")) line=true;
      if(is("ARC") || is("TEXT")) companion=true;
    }
  }
  return line && companion;
}
