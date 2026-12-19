import type {BlueprintGraph} from "../../types/blueprint";
// The same persisted graphs are replayed by the real Rust adapter test.
// @ts-expect-error -- Vite ?raw imported fixture shared with Rust.
import raw from "../../../../../crates/tomo-kernel-wasm/tests/fixtures/curve_blueprint_contracts.json?raw";

export function persistedCurveGraph(name:string):BlueprintGraph {
  const graphs=JSON.parse(raw) as Record<string,BlueprintGraph|undefined>;
  const graph=graphs[name];
  if(!graph)throw Error("Unknown persisted Blueprint graph "+name);
  return graph;
}
