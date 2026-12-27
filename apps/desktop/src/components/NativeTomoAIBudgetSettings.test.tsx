import {describe,it,expect} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {NativeTomoAIBudgetSettings,type AgentBudget,type NativeTomoAIBudgetPolicy} from "./NativeTomoAIBudgetSettings";

const settings:AgentBudget={totalTokens:2000000,timeSeconds:10800,iterations:8};
const policy:NativeTomoAIBudgetPolicy={maxOutputTokens:500000,defaultOutputTokens:500000,builderOutputLimit:384000,supervisorOutputLimit:32768,maxTimeSeconds:10800,defaultTaskSeconds:10800,builderContextCompactionTokens:150000,builderOutputLimitBasis:"advertised_catalog_not_live_probe",maxReviewRounds:64,defaultReviewRounds:16};
const markup=(overrides:Partial<AgentBudget>={},professional=false,budgetPolicy:NativeTomoAIBudgetPolicy|undefined=policy)=>renderToStaticMarkup(<NativeTomoAIBudgetSettings settings={{...settings,...overrides}} policy={budgetPolicy} professional={professional} blocked={false} language="en" edit={()=>{}}/>);

describe("native TOMOAI budget controls",()=>{
  it("shows the configured logical ceiling and a distinct request upper bound",()=>{
    const html=markup();
    expect(html).toContain('aria-label="maxOutputTokens" type="number" min="1" max="500000"');
    expect(html).toContain('value="500000"');
    expect(html).toContain('384,000');
    expect(html).toContain("Published catalog, not a live capacity test");
    expect(html).toContain('further limited by remaining task tokens and context');
    expect(html).toContain('150,000');
    expect(html).toContain('aria-label="timeSeconds" type="number" min="1" max="10800"');
    expect(html).not.toContain('aria-label="iterations"');
    expect(markup({timeSeconds:undefined})).toContain('value="10800"');
  });
  it("honors smaller logical and total budgets and only shows review rounds in professional mode",()=>{
    expect(markup({maxOutputTokens:100000,totalTokens:80000},true)).toContain('80,000');
    expect(markup({},true)).toContain("Supervisor request upper bound");
    expect(markup({},true)).toContain("32,768");
    expect(markup({},true)).toContain('aria-label="iterations" type="number" min="1" max="64"');
    expect(markup({iterations:undefined},true)).toContain('value="16"');
  });
  it("does not advertise an unsupported old-host per-request setting or invented provider cap",()=>{
    const html=markup({},false,{maxTimeSeconds:7200});
    expect(html).not.toContain('aria-label="maxOutputTokens"');
    expect(html).not.toContain('Builder request upper bound');
    expect(html).toContain('max="7200"');
  });
});
