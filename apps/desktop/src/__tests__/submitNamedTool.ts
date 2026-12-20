import { runNamedToolCommand, type NamedToolCommandPorts } from "../app/commands/dispatch/runRawExtensionCommand";
import { dispatchRawCommand } from "../app/commands/dispatch/rawCommandRoutes";
import { NEXT_COMMAND } from "../app/commands/dispatch/routeResult";

/** Exercise the production override-and-fallthrough chain without booting WebGL. */
export async function submitNamedTool(text: string, overrides: Partial<NamedToolCommandPorts> = {}) {
  const events: string[] = [];
  const ports: NamedToolCommandPorts = {
    setLastCommand(label) { events.push("last:"+label); },
    log(kind, message) {events.push(kind+":"+message);},
    applySunStudyCommand(name) {
      if (!/^Sun(?:On|Off)$/i.test(name)) return false;
      events.push("sun:"+name); return true;
    },
    async handleLayerStateCommand(name, args) {events.push("layer:"+name+":"+args);return true;},
    async handlePluginCommand(name, args) {events.push("plugin:"+name+":"+args);return true;},
    triggerImportGh() {events.push("importGH");},
    ...overrides,
  };
  await dispatchRawCommand({
    repeat: () => events.push("repeat"), guard:()=>NEXT_COMMAND, project:()=>NEXT_COMMAND,
    extension: (raw,token) => runNamedToolCommand(ports,token,raw),
    catalog: async raw => {events.push("catalog:"+raw);},
  }, text);
  return events;
}

