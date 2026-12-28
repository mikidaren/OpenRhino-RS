import type { RhinoCommandContext, RhinoCommandSpec } from "./commands";
import { findCommandSpec, resolveCommandInput, suggestCommands } from "./commands";

export const SUPER_LINE = "SuperLine";

/** A display/entry name for the SketchUp picker, not a stored curve kind. */
export function sketchCommandInput(raw:string,sketchup:boolean,inMacro:boolean) {
  return sketchup && !inMacro && raw.trim().toLowerCase()===SUPER_LINE.toLowerCase() ? "Line" : raw;
}

export function resolveSketchCommandInput(raw:string,sketchup:boolean,inMacro:boolean,aliases?:Record<string,string>,context?:RhinoCommandContext) {
  if(!sketchup && !inMacro && raw.trim().toLowerCase()===SUPER_LINE.toLowerCase()){
    const line=resolveCommandInput("Line",undefined,context);
    return line && {...line,spec:superLineSpec(line.spec)};
  }
  const mapped=sketchCommandInput(raw,sketchup,inMacro);
  // User aliases may shadow Line. The new tool name itself is unambiguous.
  return resolveCommandInput(mapped,mapped===raw ? aliases : undefined,context);
}

function superLineSpec(line:RhinoCommandSpec):RhinoCommandSpec {
  return {...line,name:SUPER_LINE,shortcut:undefined,interactive:false,aliases:[],options:[],summary:"Draw connected edges, close faces and divide surfaces"};
}

export function suggestRhinoCommands(prefix:string,limit:number,aliases?:Record<string,string>,context?:RhinoCommandContext):RhinoCommandSpec[] {
  const ordinary=suggestCommands(prefix,limit,aliases,context);
  const token=prefix.trim().toLowerCase();
  if(limit<=0||token.length<2||!SUPER_LINE.toLowerCase().startsWith(token))return ordinary;
  const line=findCommandSpec("Line",undefined,context);
  return line?[superLineSpec(line),...ordinary].slice(0,limit):ordinary;
}

export function suggestSketchupCommands(prefix:string,limit:number,aliases?:Record<string,string>,context?:RhinoCommandContext):RhinoCommandSpec[] {
  if (limit<=0) return [];
  const ordinary=suggestCommands(prefix,limit,aliases,context);
  const line=findCommandSpec("Line",undefined,context);
  if (!line) return ordinary;
  const display:RhinoCommandSpec={...line,name:SUPER_LINE,summary:"Draw consecutive SketchUp edges"};
  const p=prefix.trim().toLowerCase();
  if (p.length>=2 && SUPER_LINE.toLowerCase().startsWith(p)) {
    return [display,...ordinary.filter(s=>s.name!==line.name)].slice(0,limit);
  }
  return ordinary.map(s=>s.name===line.name ? display : s);
}
