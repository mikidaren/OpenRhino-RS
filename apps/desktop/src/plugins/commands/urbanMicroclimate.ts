import { radiantComfort } from "../radiantComfort";
import { solarHours } from "../solarHours";
import { viewFactors } from "../viewFactors";
import { study } from "../study";
import type { PluginCommandHandler } from "../sdk";

const run: PluginCommandHandler = async ({ name, optNum, host, report }) => {
  const { runMicroclimateCommand } = await import("../microclimateCommands");
  const result = runMicroclimateCommand(name, true, optNum, host.allMeshesNow(), report);
  if (!result) return false;
  if (!host.publish(result.meshes, result.curves, name)) {
    host.log("error", "Result geometry could not be committed.");
    return true;
  }
  host.log("result", result.message);
  return true;
};

export const commands = {
  ViewFactors: viewFactors,
  SolarHours: solarHours,
  RadiantComfort: radiantComfort,
  SolarRadiation: study({ Width: 100, Depth: 80, Cols: 20, Rows: 16, Latitude: 39.9 }, run),
  WindCanyon: study({ Width: 100, Depth: 80, Cols: 20, Rows: 16, WindSpeed: 4.5, WindDir: 315 }, run),
  SolarCourtyard: study({ Width: 100, Depth: 80, Far: 2.6, Latitude: 39.9, SouthStepRatio: 0.45 }, run),
};
