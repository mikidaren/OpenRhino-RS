import type { PluginCommandHandler } from "../sdk";

const run: PluginCommandHandler = async ({ name, optNum, host }) => {
  const { runMicroclimateCommand } = await import("../microclimateCommands");
  const result = runMicroclimateCommand(name, true, optNum, host.allMeshesNow());
  if (!result) return false;
  if (host.publish(result.meshes, result.curves, name)) host.log("result", result.message);
  return true;
};

export const commands = { SolarRadiation: run, WindCanyon: run, SolarCourtyard: run };
