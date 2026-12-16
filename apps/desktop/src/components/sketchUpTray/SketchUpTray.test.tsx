import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import SketchUpTray, { type SketchUpTrayProps } from "./SketchUpTray";

function tray(props: Partial<SketchUpTrayProps> = {}) {
  return <SketchUpTray
    materials={<span>materials-slot</span>}
    environment={<span>environment-slot</span>}
    shadows={<span>shadows-slot</span>}
    {...props}
  />;
}
function disclosures(html: string) {
  return [...html.matchAll(/<button[^>]+id="([^"]+)" aria-controls="([^"]+)" aria-expanded="(true|false)"[^>]*>/g)]
    .map(([,heading,panel,expanded])=>({ heading, panel, expanded: expanded==="true" }));
}

describe("SketchUp workbench tray shell", () => {
  it("renders one named tray and exactly the three requested disclosures and slots in order", () => {
    const html=renderToStaticMarkup(tray());
    expect(html).toContain('<aside class="tomo-su-tray" aria-label="默认面板" data-pinned="true"');
    expect(html.match(/<h3/g)).toHaveLength(3);
    expect(html.match(/<h3.*?<span>(.*?)<\/span><\/button><\/h3>/g)?.map(label=>label.match(/<span>(.*?)<\/span>/)?.[1]))
      .toEqual(["材质","环境","阴影"]);
    expect(html.match(/<span>\w+-slot<\/span>/g)).toEqual([
      "<span>materials-slot</span>","<span>environment-slot</span>","<span>shadows-slot</span>",
    ]);
    const rows=disclosures(html);
    expect(rows).toHaveLength(3);
    for(const {heading,panel,expanded} of rows) {
      expect(expanded).toBe(true);
      expect(html).toContain(`id="${panel}" role="region" aria-labelledby="${heading}">`);
    }
  });

  it("keeps individual disclosure and dismissal states independent and keeps slot bodies mounted", () => {
    const html=renderToStaticMarkup(tray({openSections:{environment:false},closedSections:["shadows"]}));
    const [m,e,s]=disclosures(html);
    expect([m.expanded,e.expanded,s.expanded]).toEqual([true,false,true]);
    expect(html).toContain(`id="${e.panel}" role="region" aria-labelledby="${e.heading}" hidden=""`);
    expect(html).toContain(`<section class="tomo-su-tray__section" hidden=""`);
    expect(html).toContain("environment-slot");
    expect(html).toContain("shadows-slot");
  });

  it("defaults to native named controls and allows localization and host pin state", () => {
    const html=renderToStaticMarkup(tray({
      language:"en",pinned:false,labels:{title:"Rendering",environment:"Sky"},
    }));
    expect(html).toContain('aria-label="Rendering" data-pinned="false"');
    expect(html).toContain('type="button" aria-label="Pin tray" title="Pin tray" aria-pressed="false"');
    const buttons=[...html.matchAll(/<button[^>]+>/g)].map(([markup])=>markup);
    for(const label of ["Close tray","Close Materials","Close Sky","Close Shadows"]) {
      expect(buttons.find(button=>button.includes(`aria-label="${label}"`))).toContain('type="button"');
    }
    expect((html.match(/aria-hidden="true" focusable="false"/g)??[]).length).toBe(8);
  });

  it("links each disclosure to a unique panel even when multiple trays are mounted", () => {
    const html=renderToStaticMarkup(<>{tray()}{tray()}</>);
    const rows=disclosures(html);
    expect(rows).toHaveLength(6);
    expect(new Set(rows.flatMap(({heading,panel})=>[heading,panel])).size).toBe(12);
    for(const {heading,panel} of rows) {
      expect(html).toContain(`id="${panel}" role="region" aria-labelledby="${heading}"`);
    }
  });
});
