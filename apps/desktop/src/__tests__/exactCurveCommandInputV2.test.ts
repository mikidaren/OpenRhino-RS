import {expect, test} from "vitest";
import {sanitizeCommandLine, normalizePastedCommandText} from "../rhino/commandInputSanitize";
import {commandPhysicalText} from "../rhino/commandPhysicalKeys";

test("exact curve point and control lists survive input, paste, and physical Windows keys",()=>{
  const polyline="Polyline Points=-5,0,0|-4,0,0|-4,1,0";
  const nurbs="NurbsCurve Degree=2 Knots=0,0,0,1,1,1 Controls=0,0,0,1|1,1,0,.5|2,0,0,1";
  expect(sanitizeCommandLine(polyline)).toBe(polyline);
  expect(normalizePastedCommandText(polyline+"\n"+nurbs)).toBe(polyline+"; "+nurbs);
  expect(sanitizeCommandLine("SelName Name=窗|框")).toBe("SelName Name=窗|框");
  expect(commandPhysicalText({key:"|",code:"Backslash",shiftKey:true},"Polyline Points=0,0,0")).toBe("|");
  expect(commandPhysicalText({key:"Process",code:"Backslash",shiftKey:true},"NurbsCurve Controls=0,0,0,1")).toBe("|");
});
