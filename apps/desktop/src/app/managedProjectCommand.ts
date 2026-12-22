import {libraryId} from "../api/projectLibraryPort";
import type {FileNotice} from "./projectPersistence";
export async function runManagedProjectCommand(text:string,ports:{desktop:boolean;manual:boolean;log:FileNotice;
    save:()=>Promise<string>;open:(id:string)=>Promise<boolean>}) {
  const [token,id,...rest]=text.trim().split(/\s+/),save=token.toLowerCase()==="savetolibrary";
  const name=save?"SaveToLibrary":"OpenFromLibrary";
  try{
    if(!ports.manual)throw Error("Run this command directly, not from a script or macro.");
    if(!ports.desktop)throw Error("The managed project library is only available in the desktop app.");
    if(save?id!==undefined:!libraryId(id)||rest.length)throw Error(save?"No arguments are expected.":"Supply one lowercase project UUID, not a path.");
    if(save)ports.log("result",name+": "+await ports.save());
    else if(await ports.open(id))ports.log("result",name+": "+id);
    else ports.log("info",name+": not opened; the current project was kept.");
  }catch(e){ports.log("error",name+": "+(e instanceof Error?e.message:"Desktop project operation failed."));}
}
