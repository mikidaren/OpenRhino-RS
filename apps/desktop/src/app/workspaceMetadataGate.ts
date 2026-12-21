const visibility = new Set(["Hide", "Show", "Isolate", "Lock", "Unlock", "UnlockAll", "ShowSelected",
  "Unisolate", "UnlockSelected", "HideSwap", "LockSwap"]);
const grouping = new Set(["Group", "Ungroup", "AddToGroup", "RemoveFromGroup", "SelGroup"]);

export function workspaceMetadataCommand(name: string): "visibility" | "groups" | undefined {
  if (visibility.has(name)) return "visibility";
  if (grouping.has(name)) return "groups";
  return undefined;
}
