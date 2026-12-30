// Shared by manifest metadata and synchronous command discovery. No engine imports.
export const officialCommands = {
  mitUna: ["CommercialCluster", "UnaAnalyze", "OptimizeCluster"],
  buildingCode: ["EgressAnalyze", "DaylightDepth", "TowerCorePlan", "ParkingLayout"],
  structuralKaramba: ["TrussFEA", "FunicularVault", "TimberGridshell", "TopoOptCantilever", "EmbodiedCarbon"],
  adaptiveFacadeRobotics: ["AdaptiveShading", "RoboticToolpath", "KineticOrigamiFacade", "RoboticTimberPavilion"],
  crowdPedsim: ["SocialForceCrowd", "FruinLosAudit", "TransitConcourse", "StadiumVomitory"],
  acousticsOdeon: ["SabineRT60", "AuditoriumRaytrace", "ConcertHall", "AcousticCanopy"],
  urban15MinCity: ["WalkshedIsochrone", "LandUseEntropy", "TodMasterplan", "TransitCorridor"],
  uclSpaceSyntax: ["CommercialFloorplan", "SpaceSyntaxVGA"],
  urbanMicroclimate: ["SolarRadiation", "WindCanyon", "SolarCourtyard", "ViewFactors", "SolarHours", "RadiantComfort"],
} as const;

export function commandKey(name: string): string {
  return name.trim().toLowerCase().replace(/^[!_]+/, "");
}

const manager = new Set(["pluginmanager", "plugins", "插件管理器"]);
const bundled = new Set(Object.values(officialCommands).flat().map(commandKey));
export const isPluginManager = (name: string) => manager.has(commandKey(name));
export const isBundledCommand = (name: string) => bundled.has(commandKey(name));

// The raw dispatcher must miss synchronously, even before the SDK has loaded.
let runtime: { resolveCommand(name: string): unknown } | undefined;

export function connectCommandRegistry(registry: NonNullable<typeof runtime>): void {
  runtime = registry;
}

export function matchesPluginCommand(name: string): boolean {
  return isPluginManager(name) || isBundledCommand(name) || !!runtime?.resolveCommand(name);
}
