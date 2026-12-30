#!/usr/bin/env python3
"""Independent Pack 9 acceptance: actual native meeting gates and immutable release history.

Use fresh production CLI and Tauri test binaries from the same checkout.
The Pack 9 native host recreates the actual Pack 8 nine-packet synthetic
four-profession fixture, publishes two genuine versions, then exports its
exact base, all proposal packets, later native edit, meeting records and
immutable store. The independent CLI replays those exact bytes and compares
typed results, complete stored objects and cold native exchange receipts.
No test substitutes
Python geometry, fake snapshots, or fabricated digest evidence.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path
from time import perf_counter

VALID = ["p-safe", "a-safe", "l-safe", "c-safe"]
ALL = VALID + ["a-conflict", "a-split", "c-clash", "c-native-clash", "c-triangle-boundary"]
PROFESSIONS = {"planning", "architecture", "landscape", "construction"}
KINDS = {"ifc4", "threeDmV8", "stepAp242"}


def require(ok, diagnostic):
    if not ok:
        raise RuntimeError(diagnostic)


def load(path):
    return json.loads(path.read_bytes())


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def tree(root):
    return {str(p.relative_to(root)): (p.stat().st_size, sha(p))
            for p in sorted(root.rglob("*")) if p.is_file()}


def write(path, value):
    with path.open("x", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, indent=2, allow_nan=False)
        f.write("\n")


def packet_sha(packet):
    index = load(packet / "index.json")
    commit = load(packet / "commit.json")
    require(index["commitSha256"] == sha(packet / "commit.json"), "packet manifest SHA mismatch")
    require(commit["resultSectionSha256"] == index["sectionSha256"] == sha(packet / "section.tomo"),
            "packet native section SHA mismatch")
    return index["commitSha256"]


def run(args):
    args.out.mkdir(mode=0o700)
    raw = args.out / "raw"
    raw.mkdir()
    store = args.out / "review-store"
    observations = {}

    def invoke(label, argv, *, expect_fail=False, env=None, limit=180, as_json=True):
        start = perf_counter()
        try:
            result = subprocess.run(argv, capture_output=True, timeout=limit, env=env, check=False)
        except subprocess.TimeoutExpired as error:
            (raw / f"{label}.stdout").write_bytes(error.stdout or b"")
            (raw / f"{label}.stderr").write_bytes(error.stderr or b"")
            raise
        (raw / f"{label}.stdout").write_bytes(result.stdout)
        (raw / f"{label}.stderr").write_bytes(result.stderr)
        observations[label] = {"returnCode": result.returncode, "wallSeconds": perf_counter()-start}
        require((result.returncode != 0) == expect_fail, f"{label}: unexpected exit code")
        if expect_fail:
            return None
        return json.loads(result.stdout) if as_json else result.stdout

    witness = args.out / "host"
    witness.mkdir(mode=0o700)
    host_run = invoke("native-host-witness", [args.host_test, args.test_filter, "--nocapture"],
                      env={**os.environ, "TOMO_PACK9_WITNESS_OUT": str(witness)},
                      limit=300, as_json=False)
    require(b"test result: ok." in host_run, "native host fixture did not execute successfully")
    host = load(witness / "host-review.json")
    before_sources = tree(witness)
    future = witness / "next-commit"
    before_future = tree(future)
    meeting_sources = witness
    packets = {name: witness / "commits" / name for name in ALL}
    digests = {name: packet_sha(path) for name, path in packets.items()}
    future_sha = packet_sha(future)

    def compare_host(key, actual):
        typed = {k: v for k, v in actual.items() if k not in ("ok", "schema")}
        require(typed == host[key], f"{key}: typed native host and independent CLI receipts differ")

    def review(label, action, *flags, expect_fail=False):
        return invoke(label, [args.cli, "review-release", action, store, *flags],
                      expect_fail=expect_fail)

    def flags(names):
        return [v for name in names for v in ("--commit", packets[name])]

    def preview(label, head, names):
        v = review(label, "preview", "--expect-head-sha256", head, *flags(names))
        return v

    original = review("initialize", "init", "--bundle", witness / "base.tomo")
    head = original["headSha256"]
    v0 = original["versionSha256"]
    compare_host("initial", original)

    def unchanged(label, expected_files, expected_head):
        actual = review(f"{label}-head", "inspect-head")
        require(actual["headSha256"] == expected_head, f"{label}: rejected proposal modified HEAD")
        require(tree(store) == expected_files, f"{label}: rejected proposal changed stored objects")
        require(tree(witness) == before_sources, f"{label}: original baseline or packet bytes changed")

    def author_minutes(path, orig, selected, chosen, label):
        authored = meeting_sources / path.name if meeting_sources else None
        if authored and authored.is_file():
            # Replaying identical host minutes pins the exact version chain;
            # retain their actual actor/time/basis instead of generating new ones.
            existing = load(authored)
            require(existing["previewSha256"] == orig["previewSha256"],
                    "native host meeting does not pin this independent preview")
            votes = existing["decisions"]
            accepted = {v["subject"]["sha256"] for v in votes
                        if v["subject"]["kind"] == "commit" and v["disposition"] == "approved"}
            require(accepted == set(chosen), f"{label}: actual host meeting accepted wrong native packets")
            require(all(v["correction"]["repreviewSha256"] == selected["previewSha256"]
                        for v in votes if v["subject"]["kind"] == "conflict"),
                    f"{label}: actual host meeting did not pin the independent revised preview")
            shutil.copyfile(authored, path)
        else:
            raise RuntimeError(f"missing actual native host meeting: {path.name}")

    def rejected(label, names, chosen, blocker):
        orig = preview(f"{label}-original", head, names)
        selected = preview(f"{label}-selected", head, chosen)
        votes = args.out / f"minutes-{label}.json"
        author_minutes(votes, orig, selected, [digests[n] for n in chosen], label)
        snapshot = tree(store)
        result = review(label, "merge", "--expect-head-sha256", head, "--minutes", votes, *flags(names))
        require(result["publication"] is None and not result["gate"]["ready"],
                f"{label}: invalid approved set accidentally published")
        require(any(row["kind"] == blocker for row in result["gate"]["blockers"]),
                f"{label}: precise blocker missing")
        unchanged(label, snapshot, head)
        return result

    invalid = {
        "dependency": rejected("missing-approved-prerequisite", ["a-safe", "c-safe"],
                               ["c-safe"], "missingApprovedPrerequisite"),
        "boxClash": rejected("approved-box-clash", ["c-clash"], ["c-clash"], "remainingSpatialPair"),
        "nativeClash": rejected("approved-native-clash", ["c-native-clash"],
                                ["c-native-clash"], "remainingSpatialPair"),
        "triangleClash": rejected("approved-triangle-boundary", ["c-triangle-boundary"],
                                      ["c-triangle-boundary"], "remainingSpatialPair"),
        "ambiguity": rejected("approved-split-ambiguity", ["a-split"],
                              ["a-split"], "remainingReference"),
    }

    require({name: {k: v for k, v in receipt.items() if k not in ("ok", "schema")}
             for name, receipt in invalid.items()} == host["invalid"],
            "typed rejected native host and CLI gate receipts differ")

    orig = preview("all-proposals", head, ALL)
    selected = preview("approved-subset", head, VALID)
    require(not orig["preview"]["ready"] and selected["preview"]["ready"],
            "fixture did not reproduce original conflicts and actual corrected subset")
    decision = args.out / "minutes-approved-r1.json"
    author_minutes(decision, orig, selected, [digests[n] for n in VALID], "meeting-r1")
    merged = review("publish-r1", "merge", "--expect-head-sha256", head, "--minutes", decision, *flags(ALL))
    require(merged["gate"]["ready"] and merged["publication"], "valid dependency-closed subset did not publish")
    first = merged["publication"]
    require(first == host["first"], "first immutable publication differs from native host")
    v1, h1 = first["versionSha256"], first["headSha256"]
    require(first["version"]["parentVersionSha256"] == v0, "first version lost its native root parent")
    approved = first["version"]["review"]
    require(set(approved["approvedCommits"]) == {digests[n] for n in VALID}
            and set(approved["candidateSections"]) == set(digests.values()),
            "meeting omitted rejected native proposals from permanent audit or accepted wrong subset")
    sections = {s["profession"]: s["sha256"] for s in first["version"]["manifest"]["sections"]}
    for name in VALID:
        commit = load(packets[name] / "commit.json")
        require(sections[commit["profession"]] == commit["resultSectionSha256"],
                "approved version did not preserve exact chosen compartment bytes")

    def verify_release(label, number, expected_version, expected):
        returned = review(f"{label}-verify", "verify-release", "--number", number)
        released = returned["release"]
        require(returned["releaseSha256"] == expected["releaseSha256"]
                and released == expected["release"]
                and released["versionSha256"] == expected_version,
                "cold immutable construction release receipt diverged")
        require(sha(store / "objects" / returned["releaseSha256"]) == returned["releaseSha256"],
                "construction manifest object SHA differs")
        require({(a["profession"], a["kind"]) for a in released["assets"]}
                == {(p, k) for p in PROFESSIONS for k in KINDS}
                and len(released["assets"]) == 12, "missing required IFC/3DM/STEP exchange asset")
        for asset in released["assets"]:
            archive = store / "objects" / asset["archiveSha256"]
            summary = store / "objects" / asset["verificationSha256"]
            require(archive.stat().st_size == asset["byteLength"] and sha(archive) == asset["archiveSha256"],
                    "frozen archive length or bytes differ")
            require(sha(summary) == asset["verificationSha256"], "cold exchange verification receipt SHA differs")
        for digest in released["versionChain"] + released["minutesChain"]:
            require(sha(store / "objects" / digest) == digest, "frozen ancestry or meeting decisions differ")
        for profession, digest in released["programReports"].items():
            if digest is not None:
                require(sha(store / "objects" / digest) == digest,
                        f"frozen {profession} native program report SHA differs")
        clearance_sha = released["spatialClearanceSha256"]
        clearance_path = store / "objects" / clearance_sha
        require(sha(clearance_path) == clearance_sha, "full native collision clearance receipt SHA differs")
        clearance = load(clearance_path)
        require(clearance["schema"] == "tomo.construction-native-spatial-clearance/1"
                and clearance["toleranceM"] == 1e-9
                and clearance["physicalOccurrencesByProfession"] == {p: 1 for p in PROFESSIONS},
                "full clearance did not count every actual four-compartment solid")
        proof = clearance["proof"]
        require(not proof["inventoryIssues"] and not proof["pairs"] and proof["checked"] == 0
                and proof["broadPhasePruned"] == 12 and proof["nonSolidCount"] == 0,
                "full release clearance did not independently separate all four actual solids")
        architecture_report = released["programReports"]["architecture"]
        require(architecture_report is not None, "authored architecture brief absent from immutable release")
        row = next(row for row in load(store / "objects" / architecture_report)["rows"]
                   if row["requirementId"] == "office-volume")
        require(row["status"] == "pass" and row["measured"] is not None
                and all(abs(row["measured"][k] - 120.0) <= 1e-9 for k in ("lower", "upper")),
                "actual native office-volume compliance snapshot changed in release")
        checkout = args.out / f"{label}.tomo"
        review(f"{label}-checkout", "checkout-release", "--number", number, "--out", checkout)
        require(sha(checkout) == released["bundleSha256"], "historical cold checkout byte mismatch")
        native = invoke(f"{label}-native-verify", [args.cli, "profession-project", "verify", checkout])
        require(native["manifestSha256"] == released["professionManifestSha256"],
                "independent native compartment cold verify differs")
        return native

    r1 = review("issue-r1", "issue-release", "--number", "R1", "--version-sha256", v1)
    compare_host("releaseR1", r1)
    first_receipt = verify_release("r1-initial", "R1", v1, r1)
    snapshot = tree(store)
    review("duplicate-r1", "issue-release", "--number", "r1", "--version-sha256", v1, expect_fail=True)
    unchanged("duplicate-r1", snapshot, h1)

    # The future packet is generated by real native host operating on the
    # first actual published version. Its base digest must match this
    # independent replay, not merely the original Pack 8 committee fixture.
    next_spec = load(future / "commit.json")
    require(next_spec["baseManifestSha256"] == first["version"]["professionManifestSha256"],
            "later native packet is not based on actual published v1")
    later = review("future-preview", "preview", "--expect-head-sha256", h1,
                   "--commit", future)
    require(later["preview"]["ready"], "later real native edit conflicts")
    path = args.out / "minutes-approved-r2.json"
    author_minutes(path, later, later, [future_sha], "meeting-r2")
    merged2 = review("publish-r2", "merge", "--expect-head-sha256", h1, "--minutes", path,
                     "--commit", future)
    require(merged2["gate"]["ready"] and merged2["publication"], "later native publication failed")
    second = merged2["publication"]
    require(second == host["second"], "later immutable publication differs from native host")
    v2, h2 = second["versionSha256"], second["headSha256"]
    require(v2 != v1 and second["version"]["parentVersionSha256"] == v1, "later ancestry did not continue")
    r2 = review("issue-r2", "issue-release", "--number", "R2", "--version-sha256", v2)
    compare_host("releaseR2", r2)
    second_receipt = verify_release("r2-initial", "R2", v2, r2)
    require(r1["release"]["bundleSha256"] != r2["release"]["bundleSha256"],
            "later edit did not actually change frozen model")
    historical = review("issue-previous-while-head-r2", "issue-release",
                        "--number", "R1-HISTORICAL", "--version-sha256", v1)
    require(historical["release"]["bundleSha256"] == r1["release"]["bundleSha256"]
            and historical["release"]["versionSha256"] == v1,
            "cannot issue an immutable construction version from an older published mainline")
    compare_host("historicalIssue", historical)
    snapshot = tree(store)
    review("stale-head-rejected", "merge", "--expect-head-sha256", h1, "--minutes", path,
           "--commit", future, expect_fail=True)
    unchanged("stale-head-rejected", snapshot, h2)
    rollback = review("rollback-to-r1", "rollback", "--expect-head-sha256", h2, "--version-sha256", v1)
    compare_host("rollback", rollback)
    require(rollback["versionSha256"] == v1 and rollback["headSha256"] not in (h1, h2),
            "rollback discarded chronology instead of publishing a new HEAD")
    after_r1 = verify_release("r1-after-rollback", "R1", v1, r1)
    after_r2 = verify_release("r2-after-rollback", "R2", v2, r2)
    require(first_receipt == after_r1 and second_receipt == after_r2,
            "historical native geometry, source hashes or history changed after rollback")
    require(len(r1["release"]["minutesChain"]) == 1 and len(r2["release"]["minutesChain"]) == 2,
            "construction release did not retain complete ordered review history")
    for digest, original_minutes in zip(r2["release"]["minutesChain"], [decision, path]):
        require(load(store / "objects" / digest) == load(original_minutes),
                "cold historical meeting actor/time/reason or decisions changed")

    # Independent public production CLI readers consume the actual frozen
    # historical IFC, V8 3DM and AP242 files after the rollback, not a cached
    # release summary or an equally formatted rendering substitute.
    exchanges = {}
    exchange_dir = args.out / "independent-exchange"
    exchange_dir.mkdir()
    for label, receipt in (("r1", r1), ("r2", r2)):
        for asset in receipt["release"]["assets"]:
            kind = asset["kind"]
            basename = f"{label}-{asset['profession']}"
            extension = {"ifc4": "ifc", "threeDmV8": "3dm", "stepAp242": "step"}[kind]
            native_file = exchange_dir / f"{basename}.{extension}"
            source = store / "objects" / asset["archiveSha256"]
            shutil.copyfile(source, native_file)
            frozen = load(store / "objects" / asset["verificationSha256"])
            if kind == "ifc4":
                cold = invoke(f"{basename}-lint-ifc",
                              [args.cli, "lint-ifc", native_file, "--json"])
                require(cold["status"] == "verified" and not cold["issues"] and
                        len(cold["products"]) == frozen["independentlyLintedIfcProducts"],
                        "standalone historical IFC4 lint differs from frozen receipt")
            elif kind == "threeDmV8":
                result = exchange_dir / f"{basename}-cold.json"
                cold = invoke(f"{basename}-3dm-import", [args.cli, "kernel", "3dm-import",
                              native_file, "--checkpoint-out", result])
                require(cold["ok"] and not cold["approximation"] and result.is_file() and
                        cold["document"]["objects"] == frozen["matchedObjects"] and
                        cold["document"]["layers"] == frozen["coldLayerCount"] and
                        cold["document"]["metres_per_unit"] == frozen["metresPerUnit"],
                        "standalone historical 3DM strict cold read differs from frozen receipt")
            else:
                cold = invoke(f"{basename}-step-lint", [args.cli, "lint", native_file,
                              "--input-format", "step-v2", "--require-closed"])
                require(cold["ok"] and cold["status"] == "verified"
                        and len(cold["bodies"]) == frozen["coldTopology"]["solids"]
                        and all(body["watertight"] and body["status"] == "verified"
                                for body in cold["bodies"]),
                        "standalone historical STEP AP242 closed native solid verification differs")
            require(sha(native_file) == asset["archiveSha256"], "standalone re-read modified source bytes")
            exchanges[f"{basename}.{extension}"] = cold
    require(tree(witness) == before_sources and tree(future) == before_future,
            "original source bundle, meeting minutes or immutable candidate packets were modified")

    require(tree(store) == tree(witness / "host-review-store"),
            "independent CLI and native host stores differ in actual immutable object, HEAD or release bytes")

    # The release gate is strictly stronger than an incremental merge preview:
    # a pre-existing real native clash must block issue even without new edits.
    # Construct only a disposable copy using the actual Pack8 clash packet.
    collision_base = args.out / "preexisting-clash.tomo"
    shutil.copyfile(witness / "base.tomo", collision_base)
    base_manifest_sha = original["version"]["professionManifestSha256"]
    replaced = invoke("preexisting-native-clash-branch", [args.cli, "profession-project", "replace",
                      collision_base, "--profession", "construction", "--source",
                      packets["c-clash"] / "section.tomo", "--expect-manifest-sha256", base_manifest_sha])
    require(replaced["ok"], "cannot prepare verified native pre-existing collision fixture")
    clash_store = args.out / "preexisting-clash-store"
    frozen_clash = invoke("freeze-preexisting-clash", [args.cli, "review-release", "init", clash_store,
                           "--bundle", collision_base])
    clash_contents = tree(clash_store)
    invoke("preexisting-clash-release-refused", [args.cli, "review-release", "issue-release",
           clash_store, "--number", "INVALID-CLASH", "--version-sha256",
           frozen_clash["versionSha256"]], expect_fail=True)
    require(b"native hard clash" in (raw / "preexisting-clash-release-refused.stderr").read_bytes(),
            "release refusal did not identify the actual pre-existing native hard clash")
    require(tree(clash_store) == clash_contents,
            "refused pre-existing native clash modified immutable release store")
    require(tree(witness) == before_sources, "disposable collision fixture altered original sources")

    # Corruption negative uses an independent copied test store, never the
    # deliverable. Keep authentic published HEAD and original release intact.
    damaged = args.out / "intentional-corruption"
    shutil.copytree(store, damaged)
    asset = r2["release"]["assets"][0]["archiveSha256"]
    target = damaged / "objects" / asset
    with target.open("r+b") as f:
        first_byte = f.read(1)
        f.seek(0)
        f.write(bytes([first_byte[0] ^ 1]))
    damaged_head = sha(damaged / "HEAD")
    invoke("corrupted-release-refusal", [args.cli, "review-release", "verify-release", damaged,
                                       "--number", "R2"], expect_fail=True)
    require(sha(damaged / "HEAD") == damaged_head and sha(target) != asset,
            "negative check changed HEAD or silently repaired corrupt bytes")
    write(args.out / "review.json", {
        "schema": "tomo.pack9.independent-release-witness/1",
        "binaries": {"tomo3d": sha(args.cli), "nativeHostTest": sha(args.host_test)},
        "observations": observations, "initial": original, "invalid": invalid,
        "identicalReviewStoreBytes": tree(store),
        "first": first, "second": second, "rollback": rollback,
        "releaseR1": r1, "releaseR2": r2, "historicalIssue": historical,
        "coldR1": after_r1, "coldR2": after_r2, "independentExchange": exchanges,
    })


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("cli", "host-test", "out"):
        p.add_argument(f"--{name}", type=lambda s: Path(s).resolve(), required=True)
    p.add_argument("--test-filter", default="pack9_native_review_release_real_dependency_gate_history_and_cold_checkout")
    run(p.parse_args())


if __name__ == "__main__":
    main()
