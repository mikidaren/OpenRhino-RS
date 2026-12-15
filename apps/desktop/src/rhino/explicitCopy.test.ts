import { expect, it } from "vitest";
import { resolveCommandInput } from "./commands";
import { explicitCopyTranslation } from "./namedTranslation";

it("accepts complete Copy vectors, mixed length units and command aliases",()=>{
  for (const command of ["Copy","C","CO","Cp"]) {
    for(const options of ["1,-2,3","1m,-200 cm,3000mm","Delta=1,-2,3","Offset=1,-2,3","Vector=1,-2,3","Step=1,-2,3"])
      expect(explicitCopyTranslation(resolveCommandInput(command+" "+options)!.rawArgs)).toEqual([1,-2,3]);
    expect(explicitCopyTranslation(resolveCommandInput(command+" 1e-3,0,0")!.rawArgs)).toEqual([.001,0,0]);
  }
});
it("refuses incomplete, malformed or over-specified vectors without a fallback",()=>{
  for (const raw of ["","nonsense","2,3","1,2,3,4","1,2,no","1,2,3 trailing","Delta=1,,2","Delta=1,2","From=1,2,3","Delta=1,2,3 Offset=2,3,4","1e999,0,0"])
    expect(explicitCopyTranslation(raw)).toBeNull();
});
