import { it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { SchedulePanel } from "./SchedulePanel";
import { aggregate } from "./exactSchedule";
import { details, exportRows } from "./details";
import { readLabels } from "./ifc";
import type { Item, Level } from "./index";
import type { QuantityRow } from "../app/exactQuantitiesV2";
const measure = (id: string) =>
  ({
    kind: "body",
    entityId: id,
    instancePath: [],
    metrics: {
      areaM2: { method: "analytic_numeric", value: 6.48 },
      volumeM3: { method: "analytic_numeric", value: 0.72 },
    },
  }) as unknown as QuantityRow;
it("groups exact native columns without a display mesh and keeps all selection ids", () => {
  const map = aggregate(["a", "b", "c"].map(measure));
  for (const q of map.values()) {
    q.box = { lo: [0, 0, 0], hi: [0.4, 0.6, 3] };
    q.boxExact = true;
  }
  const items = ["a", "b", "c"].map(
    (id) => ({ id, category: "Column", floor: { name: "L1" } }) as Item,
  );
  const rows = details(
    [{ name: "L1", items, groups: new Map([["Column", items]]) } as Level],
    "structure",
    map,
  );
  expect(rows).toHaveLength(1);
  expect(rows[0].items).toEqual(items);
  expect(rows[0].values).toMatchObject({
    count: 3,
    areaM2: 19.44,
    volumeM3: 2.16,
    areaSource: "Exact",
  });
  expect(rows[0].spec?.dimensionSource).toBe("Exact");
  expect(rows[0].spec).toMatchObject({ widthMm: 400, heightMm: 600 });
  expect(exportRows(rows)).toContain('"TOTAL"');
  expect(exportRows(rows).charCodeAt(0)).toBe(65279);
});
it("aggregates instance leaves without promoting numerical integrals", () => {
  const a = measure("leaf");
  a.instancePath = ["root"];
  a.metrics.areaM2.method = "numeric_integral";
  expect(aggregate([a, a]).get("root")).toMatchObject({
    area: 12.96,
    volume: 1.44,
    areaExact: false,
    volumeExact: true,
  });
});
it("uses the opening rather than frame depth and composes storey placement", () => {
  const points = Array.from(
    { length: 8 },
    (_, i) =>
      "#" +
      (20 + i) +
      "=IFCCARTESIANPOINT((" +
      (i % 2) * 1.5 +
      "," +
      ((i >> 1) % 2) * 2 +
      "," +
      (i >> 2) * 2 +
      "));",
  ).join("");
  const source =
    points +
    `#1=IFCCARTESIANPOINT((0,0,4));#2=IFCAXIS2PLACEMENT3D(#1,$,$);#3=IFCLOCALPLACEMENT($,#2);
 #4=IFCCARTESIANPOINT((1,-1,0.85));#5=IFCAXIS2PLACEMENT3D(#4,$,$);#6=IFCLOCALPLACEMENT(#3,#5);
 #7=IFCPOLYLOOP((#20,#21,#22,#23,#24,#25,#26,#27));#8=IFCPRODUCTDEFINITIONSHAPE($,$,(#7));
 #9=IFCOPENINGELEMENT('0000000000000000000001',$,$,$,$,#6,#8,$,$);
 #10=IFCWINDOW('0000000000000000000002',$,$,$,$,#3,$,$,$);
 #11=IFCRELFILLSELEMENT('0000000000000000000003',$,$,$,#9,#10);`;
  expect(readLabels(source).get("0000000000000000000002")?.aperture).toEqual({
    width: 1.5,
    height: 2,
    base: 4.85,
  });
});
it("keeps downloads disabled while waiting for native quantities", () => {
  const html = renderToStaticMarkup(
    <SchedulePanel zh levels={[]} tool={{ select: () => {} }} />,
  );
  expect(html).toContain("门窗表");
  expect(html).toContain("结构表");
  expect(html).toContain("disabled");
});
