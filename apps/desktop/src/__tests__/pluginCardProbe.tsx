import { expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { PluginManagerModal } from "../components/PluginManagerModal";
import { PluginRegistry } from "../plugins/sdk";
import { ensureOfficialPlugins } from "../plugins/officialPlugins";

export async function expectPluginCard(id: string, commands: string[]) {
  const registry = new PluginRegistry(null);
  await ensureOfficialPlugins(registry);
  const render = () => renderToStaticMarkup(<PluginManagerModal open registry={registry} onClose={() => {}} />);
  const html = render();
  expect(html).toContain('data-testid="plugin-row-' + id + '"');
  for (const command of commands) expect(html).toContain('title="cmd: ' + command + '"');
  registry.disable(id);
  const disabled = render();
  for (const command of commands) expect(disabled).not.toContain('title="cmd: ' + command + '"');
}
