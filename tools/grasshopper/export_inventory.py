"""Export installed Grasshopper components to JSON for GH parity tracking.

Use (Rhino 7/8 with Grasshopper loaded; IronPython 2.7 compatible):
  1. In Rhino, run `_RunPythonScript` and select this file, or
  2. Paste/run this file's contents in a Grasshopper Python script component.

Output:
  JSON list, deduplicated by GUID and sorted by category/subcategory/name/GUID.
  Written to the path in the GH_INVENTORY_OUTPUT environment variable when
  that variable is set, otherwise to `grasshopper_inventory.json` beside this
  script (or the current working directory when `__file__` is unavailable),
  and printed to stdout. Command-line arguments are never used as the
  destination.

Fields per record: guid, category, subcategory, name, nickname,
library_id, obsolete.

Only public metadata is read via
Grasshopper.Instances.ComponentServer.ObjectProxies; no components are
instantiated. Per IGH_ObjectProxy, identity/lifecycle fields are read from
the proxy itself (`Guid`, `LibraryGuid`, `Obsolete`) and labels from
`proxy.Desc` (`Name`, `NickName`, `Category`, `SubCategory`).
"""

import json
import os

import Grasshopper

try:
    _text_type = unicode  # noqa: F821 -- IronPython/Python 2 text type
except NameError:
    _text_type = str  # Python 3 text type


def _text(value):
    """Return `value` as text on both Python 2 and Python 3."""
    if value is None:
        return _text_type("")
    if isinstance(value, _text_type):
        return value
    if isinstance(value, bytes):
        return value.decode("utf-8", "replace")
    try:
        return _text_type(value)
    except Exception:
        result = str(value)
        if isinstance(result, _text_type):
            return result
        return result.decode("utf-8", "replace")


def _records():
    proxies = Grasshopper.Instances.ComponentServer.ObjectProxies
    by_guid = {}
    for proxy in proxies or []:
        desc = proxy.Desc
        if desc is None:
            category = subcategory = name = nickname = _text_type("")
        else:
            category = _text(desc.Category)
            subcategory = _text(desc.SubCategory)
            name = _text(desc.Name)
            nickname = _text(desc.NickName)
        record = {
            "guid": _text(proxy.Guid).lower(),
            "category": category,
            "subcategory": subcategory,
            "name": name,
            "nickname": nickname,
            "library_id": _text(proxy.LibraryGuid).lower(),
            "obsolete": bool(proxy.Obsolete),
        }
        key = record["guid"] or (
            record["category"], record["subcategory"], record["name"],
            record["nickname"], record["library_id"],
        )
        if key not in by_guid:
            by_guid[key] = record
    records = list(by_guid.values())
    records.sort(key=lambda r: (
        r["category"].lower(), r["subcategory"].lower(),
        r["name"].lower(), r["guid"],
    ))
    return records


def _output_path():
    env = os.environ.get("GH_INVENTORY_OUTPUT")
    if env:
        return env
    try:
        base = os.path.dirname(os.path.abspath(__file__))
    except NameError:
        base = os.getcwd()
    return os.path.join(base, "grasshopper_inventory.json")


def main():
    records = _records()
    text = _text(
        json.dumps(records, ensure_ascii=False, indent=2, sort_keys=True)
    )
    data = text.encode("utf-8")
    path = _output_path()
    with open(path, "wb") as handle:
        handle.write(data)
    try:
        print(text)
    except UnicodeEncodeError:
        print(data)
    print(u"Wrote %d components to %s" % (len(records), _text(path)))


main()
