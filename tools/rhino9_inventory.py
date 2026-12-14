"""Python 3.9+, Node 22.6+; run python3 tools/rhino9_inventory.py [--rows].

Read-only CSV to stdout. Resolve Web built-ins, never execute commands.
Historical status, Native/CLI coverage and interaction results are not inferred.
"""
import argparse
import csv
import json
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MATRIX = "docs/rhino9_command_matrix.csv"
KEYS = ["No", "Domain", "Toolbar_EN", "Toolbar_ZH", "Command", "Status",
        "OpenRhino_Frontend", "OpenRhino_Kernel_BP_CLI"]
LOOKUP = """
import {findCommandSpec} from "./apps/desktop/src/rhino/commands.ts";
import {readFileSync} from "node:fs";
const result = JSON.parse(readFileSync(0, 'utf8')).map(token => {
  const entry = findCommandSpec(token);
  if (!entry) return ["unmatched", "", ""];
  const {name, prompt} = entry;
  // Only explicit command-wide refusal labels, not conditional warnings.
  const label = prompt.startsWith(name + " unavailable") ||
                prompt.startsWith(name + " — unavailable");
  return [label ? "marked_unavailable" :
          name.toLowerCase() === token.toLowerCase() ? "direct" : "alias_or_normalized",
          name, label ? prompt : ""];
});
console.log(JSON.stringify(result));
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rows", action="store_true", help="include each historical source row")
    args = parser.parse_args()
    with (ROOT / MATRIX).open(encoding="utf-8-sig", newline="") as source:
        reader = csv.DictReader(source)
        missing = set(KEYS) - set(reader.fieldnames or [])
        if missing:
            raise ValueError(f"{MATRIX}: missing columns {sorted(missing)}")
        rows = list(reader)
    names = [row["Command"].strip() for row in rows]
    result = subprocess.run(
        ["node", "--experimental-strip-types", "--input-type=module", "-e", LOOKUP],
        cwd=ROOT, input=json.dumps(names), text=True, capture_output=True,
    )
    if result.returncode:
        sys.exit(result.stderr)
    matches = json.loads(result.stdout)
    if len(matches) != len(rows):
        raise ValueError("incomplete lookup")
    out = csv.writer(sys.stdout, lineterminator="\n")
    if args.rows:
        out.writerow([*KEYS, "WebLookup", "ResolvedName", "RefusalLabel", "Interaction"])
        for row, match in zip(rows, matches):
            out.writerow([*(row[k] for k in KEYS), *match, "not_assessed"])
        return
    groups = defaultdict(dict)
    for row, name, match in zip(rows, names, matches):
        for domain in (row["Domain"], "TOTAL"):
            groups[domain][name.casefold()] = match
    states = ["direct", "alias_or_normalized", "marked_unavailable", "unmatched"]
    out.writerow(["Domain", "UniqueCommand", *states, "UniqueResolvedNames", "Interaction"])
    for domain, unique in sorted(groups.items()):
        counts = Counter(m[0] for m in unique.values())
        targets = {m[1].casefold() for m in unique.values() if m[1]}
        out.writerow([domain, len(unique), *(counts[s] for s in states), len(targets), "not_assessed"])


if __name__ == "__main__":
    main()
