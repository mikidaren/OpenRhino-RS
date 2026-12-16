/** Strict evidence observed by the existing ordinary DXF tokenizer. */
export type MixedDxfInventory={LINE:number;ARC:number;TEXT:number};
type RawKind=keyof MixedDxfInventory;
type ReadTags=Map<number,string[]>;
const number=(tags:ReadTags,code:number,absent=NaN)=>{
  const vs=tags.get(code);if(!vs)return absent;
  if(vs.length!==1||!/^[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[-+]?\d+)?$/i.test(vs[0]))return NaN;
  return Number(vs[0]);
};
const triplet=(tags:ReadTags,base:number)=>[number(tags,base),number(tags,base+10),number(tags,base+20,0)];
const acceptedTag=(tags:ReadTags,kind:RawKind)=>{
  if(number(tags,67,0)!==0||number(tags,60,0)!==0||
    (tags.has(410)&&((tags.get(410)?.length!==1)||tags.get(410)?.[0].toUpperCase()!=="MODEL"))||
    number(tags,210,0)!==0||number(tags,220,0)!==0||number(tags,230,1)!==1||
    number(tags,39,0)!==0||!triplet(tags,10).every(Number.isFinite))return false;
  if(kind==="LINE"){
    const a=triplet(tags,10),b=triplet(tags,11);
    return b.every(Number.isFinite)&&a.some((v,i)=>v!==b[i]);
  }
  if(kind==="ARC") {
    const a=number(tags,50),b=number(tags,51),r=number(tags,40);
    const sweep=(b-a+360)%360;
    return Number.isFinite(r)&&r>0&&a>=0&&a<=360&&b>=0&&b<=360&&sweep>1e-5&&sweep<360-180e-6/Math.PI;
  }
  return tags.get(1)?.length===1&&Number.isFinite(number(tags,40,2.5))&&number(tags,40,2.5)>0&&
    Number.isFinite(number(tags,50,0))&&number(tags,72,0)===0&&number(tags,73,0)===0;
};


export class MixedDxfTokenAudit {
  #counts:MixedDxfInventory={LINE:0,ARC:0,TEXT:0};
  #order:RawKind[]=[];
  #seen=new Set<string>();
  #section="";
  #kind="";
  #eof=false;
  #valid=true;
  #tags:ReadTags=new Map();
  invalidate(){this.#valid=false;}
  #flush(){
    const {tags,kind}= {tags:this.#tags,kind:this.#kind};
    if(kind==="SECTION"){
      const name=tags.get(2)?.[0]?.toUpperCase();
      if(this.#section||!name||tags.get(2)?.length!==1||this.#seen.has(name))return false;
      this.#section=name;this.#seen.add(name);
    }else if(kind==="ENDSEC"){
      if(!this.#section)return false;
      this.#section="";
    }else if(kind==="EOF"){
      if(this.#section||this.#eof)return false;
      this.#eof=true;
    }else if(this.#section==="ENTITIES"){
      if((kind!=="LINE"&&kind!=="ARC"&&kind!=="TEXT")||!acceptedTag(tags,kind))return false;
      this.#counts[kind]++;this.#order.push(kind);
    }else if(this.#section==="BLOCKS"&&kind)return false; // initial no-block trial
    return true;
  }
  token(code:number,value:string){
    if(!this.#valid)return;
    if(this.#kind==="EOF"){this.invalidate();return;}
    if(code===0){
      if(!this.#flush()){this.invalidate();return;}
      this.#kind=value.toUpperCase();this.#tags=new Map();
    }else if(this.#kind==="SECTION"||this.#section==="ENTITIES"){
      const list=this.#tags.get(code)??[];
      list.push(value);this.#tags.set(code,list);
    }
  }
  finish(entities:readonly {kind:string}[]):MixedDxfInventory|undefined {
    if(!this.#valid||!this.#flush()||!this.#eof||this.#section||!this.#seen.has("HEADER")||!this.#seen.has("ENTITIES")||
      !this.#counts.LINE||!this.#counts.ARC||entities.length!==this.#order.length||
      entities.some((value,i)=>value.kind!==this.#order[i]))return undefined;
    return this.#counts;
  }
}
