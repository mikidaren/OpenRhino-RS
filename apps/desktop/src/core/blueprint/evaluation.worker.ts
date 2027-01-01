import init,{evaluate_exact_blueprint_v2,exact_blueprint_body_ports_v2} from "tomo-body-wasm";
import type { EvaluationReply,EvaluationRequest } from "./workerBackend";
import {PreviewPublicationSender} from "./previewPublicationDelta";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";

let ready:Promise<unknown>|undefined;
const start=()=>ready??=init().catch(error=>{
  ready=undefined;
  throw error;
});
const evaluate=createExactBlueprintEvaluatorV2({
  async catalog(){await start();return exact_blueprint_body_ports_v2();},
  async evaluate(input){await start();return evaluate_exact_blueprint_v2(input);},
},{reuseWorkerBatches:true});

const publication=new PreviewPublicationSender();

// Read-only Rust evaluation in an isolated Worker: no renderer or project state.
self.onmessage = async ({ data }: MessageEvent<EvaluationRequest|null>) => {
  if(data===null){evaluate.resetPreviewReuse();publication.reset();return;}
  const focused="graph" in data;
  let reply: EvaluationReply;
  try {
    reply = focused ? {result:await evaluate(data.graph,data.output)} : publication.encode(await evaluate(data));
  } catch (error) {
    if(!focused)publication.reset();
    reply = { error: error instanceof Error ? error.message : String(error) };
  }
  self.postMessage(reply);
};
