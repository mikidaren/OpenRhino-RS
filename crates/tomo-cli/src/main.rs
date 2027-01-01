//! `tomo3d` — AI-agent-friendly CLI and MCP server for TOMO3D.
//!
//! Subcommands return structured JSON on stdout (except top-level help and
//! the optional human-readable lint-ifc summary), so the same binary is
//! pleasant to drive from a shell, a Python script, or an MCP client.

mod blueprint_parameters_cli;
mod animate;
mod arch_paths;
mod boq;
mod workbench_quantity_cli;
mod component_session_cli;
mod convert_arch;
mod durable_request;
mod exact_cli;
mod exact_io;
mod checkpoint_carrier;
mod ifc_import_cli;
mod ifc_lint_cli;
mod native_building_cli;
mod level_bake;
mod lint_v2;
mod make2d;
mod make2d_exact;
mod mcp;
mod named_json;
mod program_brief_cli;
mod profession_project_cli;
mod discipline_merge_cli;
mod reference_lineage_cli;
mod review_release_cli;
mod render;
mod scene;
mod sheet_batch;
mod takeoff;
mod takeoff_cli;

use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::scene::{
    apply_param_overrides, convert_file, doc_from_json_value_with_params, eval_blueprint_graph,
    inspect_with_preview, load_blueprint, parse_section_heights, CliResult, SceneDoc,
};
use serde_json::{json, Value};
use tomo_blueprint::{node_catalog, NodeSpec};

fn main() -> ExitCode {
    // args() panics on a non-Unicode argument. Our JSON/command grammar is
    // Unicode; reject rather than lossy-convert a path to a different file.
    let args = match std::env::args_os()
        .skip(1)
        .enumerate()
        .map(|(index, raw)| raw.into_string().map_err(|_| index + 1))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(args) => args,
        Err(index) => {
            return report_failure(
                json!({
                    "ok": false, "errorCode": "INVALID_ARGUMENT_ENCODING",
                    "error": format!("argument {index} is not valid Unicode")
                }),
                1,
            )
        }
    };
    if args.is_empty() || is_help(&args) {
        return if writeln!(io::stdout().lock(), "{}", help_text()).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let command = args[0].as_str();
    let reported_convert = command == "convert" && args[1..].iter().any(|v| v == "--report-json");
    match run(&args) {
        Ok(value) => {
            if command != "mcp" {
                if wrote_exact_step(&value) {
                    let _ = writeln!(io::stderr(), "STEP (nurbs_brep): wrote only stored NURBS solids and curves; mesh-only edits and sliced display meshes are not included.");
                }
                // A closed output pipe is an I/O failure, never a panic.
                let written = if command == "lint-ifc" && !args[1..].iter().any(|arg| arg == "--json") {
                    ifc_lint_cli::write_text(io::stdout().lock(), &value)
                } else {
                    write_json_line(io::stdout().lock(), &value)
                };
                if written.is_err() {
                    return ExitCode::FAILURE;
                }
            }
            match command {
                "convert" if reported_convert && value["ok"] != true => {
                    ExitCode::from(if value["errorCode"] == "OUTPUT_NOT_WRITABLE" {
                        3
                    } else {
                        1
                    })
                }
                "convert" if reported_convert && value["complete"] == false => ExitCode::from(2),
                "boq" | "takeoff" | "mass-props" if value["complete"] == false => ExitCode::from(2),
                "lint" | "lint-ifc" | "clearance" | "shadow-exact" => match value["status"].as_str() {
                    Some("verified") => ExitCode::SUCCESS,
                    Some("unverified") => ExitCode::from(2),
                    _ => ExitCode::FAILURE,
                },
                _ => ExitCode::SUCCESS,
            }
        }
        Err(err) => {
            let code = if matches!(command, "boq" | "make2d-batch") {
                exact_io::output_error_code(&err)
            } else {
                1
            };
            let mut payload = json!({ "ok": false, "error": err });
            if code == 3 {
                payload["errorCode"] = json!("OUTPUT_NOT_WRITABLE");
            }
            report_failure(payload, code)
        }
    }
}

fn write_json_line(mut stream: impl Write, payload: &Value) -> io::Result<()> {
    serde_json::to_writer_pretty(&mut stream, payload)?;
    stream.write_all(b"\n")?;
    stream.flush()
}

fn report_failure(payload: Value, code: u8) -> ExitCode {
    let _ = write_json_line(io::stderr().lock(), &payload);
    ExitCode::from(code)
}

// Report only completed CLI exports. Keep JSON errors and MCP output intact.
// As in export_to, the file extension determines the actual writer.
fn wrote_exact_step(summary: &Value) -> bool {
    summary["step_mode"] == "nurbs_brep"
        && summary["exports"].as_array().is_some_and(|exports| {
            exports.iter().any(|item| {
                item["path"].as_str().is_some_and(|path| {
                    matches!(scene::extension(Path::new(path)).as_str(), "step" | "stp")
                })
            })
        })
}

fn is_help(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some("help" | "--help" | "-h")
    )
}

fn help_text() -> &'static str {
    "tomo3d — TOMO3D command-line interface\n\
     \n\
     Usage:\n\
       tomo3d help | --help | -h\n\
       tomo3d catalog [--category <cat>] [--search <query>] [--compact] [--json]\n\
       tomo3d blueprint describe <graph.json> [--json]\n\
       tomo3d blueprint validate-parameters <graph.json> [--json]\n\
       tomo3d eval <blueprint.json> [--param key=value ...] [--out-step <p>] [--out-iges <p>] [--out-obj <p>] [--out-stl <p>] [--out-dxf <p>] [--out-gltf <p>] [--out-glb <p>] [--out-ply <p>] [--out-svg <p>] [--out-pdf <p>] [--out-3dm <p>] [--json]\n\
       tomo3d cmd <command-string> | --script <file> [--doc <scene.json>] [--out-doc <scene.json>] [--out-step <p>] [--out-obj <p>] [--out-stl <p>] [--out-dxf <p>] [--out-gltf <p>] [--out-glb <p>] [--out-ply <p>] [--out-svg <p>] [--out-pdf <p>] [--out-3dm <p>] [--json]\n\
       tomo3d inspect <path> [--sections z1,z2,...] [--extrude-height h] [--json]\n\
       tomo3d render <input> --out <preview.png> [-o <preview.png>] [--param key=value ...] [--width 1200] [--height 600] [--views 4view|perspective|front|top] [--view quad|persp] [--azimuth <deg>] [--elevation <deg>] [--bg dark|light] [--mode shaded|arctic|technical] [--json]\n\
       tomo3d animate <input> --out <demo.gif> [--param key=start..end ...] [--orbit a0..a1] [--elevation 26] [--frames 24] [--fps 12] [--ping-pong] [--width 640] [--height 480] [--views perspective|4view] [--bg dark|light] [--save-keyframes <dir>] [--json]\n\
       tomo3d make2d <input> --out <out.svg|out.dxf> [--views 4view|top|front|right|perspective] [--hidden] [--width-mm 297] [--height-mm 210] [--param key=value ...] [--json]\n\
       tomo3d convert <input> <new-output> --report-json\n\
       tomo3d make2d-batch <checkpoint> --levels-m Z[,Z...] --section-y-m Y --out-dir NEW_DIR [--expect-revision N]\n\
       tomo3d boq <checkpoint> [--workbench --unit mm|cm|m|ft|in] [--entity-id ID ...] [--require-complete] [--format json|csv] [--out NEW.json|NEW.csv]\n\
       tomo3d convert <input> <output> [--json]\n\
       tomo3d render-exact <input> --out <new.png> [--input-format checkpoint|brep-v2|step-v2] [--views 4view|front|top|right|iso|low-iso|ground|camera] [--scene scene.json] [--chord-m metres] [--assembly-view] [--assembly-batch-bodies 1024]\n\
       tomo3d make2d-exact <checkpoint> [--view top|front|right|isometric] [--body-id ID] [--select semantic] [--out NEW.svg|NEW.dxf]\n\
       tomo3d section <checkpoint> --body-id ID --expect-revision N --local-axis x|y|z --offset-m M [--hatch-spacing-m M --hatch-phase-m M] [--background] [--out NEW.json|NEW.svg|NEW.dxf]\n\
       tomo3d kernel room-areas <checkpoint> --rings ID,ID --expect-revision N\n\
       tomo3d kernel context <checkpoint> --expect-revision N [--entity-id ID ...]\n\
       tomo3d kernel checkpoint-context <checkpoint> --expect-revision N --expect-sha256 HEX [--prior-checkpoint OLD --expect-prior-sha256 HEX --expect-added-edits N] [--out NEW.json]\n\
       tomo3d kernel request-store init <new-store> <checkpoint>\n\
       tomo3d kernel request-store apply|status <store> <request.json>\n\
       tomo3d kernel component-session init <checkpoint> <bindings.json> <new-archive>\n\
       tomo3d kernel component-session apply <archive> <request.json> <new-archive>\n\
       tomo3d kernel component-session status <archive> | extract <archive> <new-checkpoint>\n\
       tomo3d kernel apply --commands <file> [--checkpoint-in <file>] --checkpoint-out <new-file> [--checkpoint-schema legacy|compact]\n\
       tomo3d kernel bake-blueprint <graph.json> --checkpoint-out <new-file> [--output <node-id>[:<pin-id>] ...] [--set <public-key-or-ID>=<JSON-scalar> ...] [--project-out <new.tomo3d|new.tomo3d.json>]\n\
       tomo3d kernel wall-thickness <plan.json> --checkpoint-in <old.json> --checkpoint-out <new.json>\n\
       tomo3d kernel append-document <target> --source <draft> --expect-revision N --expect-target-sha256 HEX --expect-source-sha256 HEX --checkpoint-out NEW.json [--reuse-definitions UUID[,UUID]] [--checkpoint-schema legacy|compact]\n\
       tomo3d kernel place-asset <manifest.json> --checkpoint-in TARGET.json --expect-revision N --checkpoint-out NEW.json\n\
       tomo3d kernel append-document-batch <target> --manifest <batch.json> --expect-revision N --expect-target-sha256 HEX --checkpoint-out NEW.json\n\
       tomo3d kernel bake-levels <plan.json> --checkpoint-out <new.json> [--checkpoint-in <old.json>] [--checkpoint-schema legacy|compact]\n\
       tomo3d kernel step <input> --out <new.step> [--schema ap214|ap242] [--body-id ID]\n\
       tomo3d kernel tonurbs <cage.json> --face-index N|--face-indices N,N|--closed-regular --body-id ID --checkpoint-out NEW.json\n\
       tomo3d lint-ifc <path.ifc> [--json]\n\
       tomo3d ifc import <source.ifc> --out <new-bundle.json>\n\
       tomo3d ifc import-factorized <source.ifc> --out <new-bundle.json>\n\
       tomo3d ifc factorized-checkpoint <bundle.json> --out <new-checkpoint.json>\n\
       tomo3d ifc factorized-reexport <bundle.json> --checkpoint <current-checkpoint.json> --out <new.ifc>\n\
       tomo3d ifc checkpoint <bundle.json> --out <new-checkpoint.json>\n\
       tomo3d ifc verify-checkpoint <bundle.json> --checkpoint <checkpoint.json>\n\
       tomo3d ifc re-export <bundle.json> --out <new.ifc>\n\
       tomo3d kernel ifc-export <checkpoint> --body-id ID --mapping META.json --out NEW.ifc [--cardinal-facets|--advanced-brep]\n\
       tomo3d kernel dxf-source-audit <drawing.dxf> [--paper-space] [--units declared|mm|cm|m|in|ft] [--offset N --limit N --expect-source-sha256 HEX]\n\
       tomo3d kernel dwg-project-references <drawing.dwg> [--region xmin,ymin,xmax,ymax] [--png-out NEW.png] [--presentation] [--offset N --limit N]\n\
       tomo3d kernel dwg-inspect-references <drawing.dwg> [--units declared|mm|cm|m|in|ft] [--offset N --limit N]\n\
       tomo3d kernel dwg-import-references <drawing.dwg> (--handles HEX[,HEX...] | --handles-file PATH) --checkpoint-out NEW.json [--units declared|mm|cm|m|in|ft] [--offset N --limit N]\n\
       tomo3d kernel dxf-architectural-evidence <drawing.dxf> [--out NEW.json] [--min-x X --min-y Y --max-x X --max-y Y]\n\
       tomo3d kernel dxf-building-evidence <drawing.dxf> [--out NEW.json] [--units declared|mm|cm|m|in|ft] [--tolerance-mm 5] [--page-size 256] [--include-ordinary-attributed] [--expect-source-sha256 HEX]\n\
       tomo3d kernel dxf-line-loops <drawing.dxf> [--tolerance-mm 1..5] [--layers A,B] [--region N --height-m H --checkpoint-out NEW.json]\n\
       tomo3d kernel architectural-components <plan.json> --out NEW_DIRECTORY\n\
       tomo3d kernel dxf-inspect-exact <drawing.dxf> [--units declared|mm|cm|m|in|ft] [--record-offset N --curve-offset N --limit N]\n\
       tomo3d kernel dxf-label-locators <drawing.dxf> [--units declared|mm|cm|m|in|ft] [--offset N --limit N]\n\
       tomo3d kernel dxf-prepare-source-pages <drawing.dxf> --out NEW_DIRECTORY [--units declared|mm|cm|m|in|ft] [--limit N] [--expect-source-sha256 HEX] [--include-ordinary-attributed]\n\
       tomo3d kernel dxf-prepare-attributed-review <drawing.dxf> --out NEW.json [--units declared|mm|cm|m|in|ft]\n\
       tomo3d kernel dxf-inspect-attributed-review <drawing.dxf> [--units declared|mm|cm|m|in|ft]\n\
       tomo3d kernel dxf-import-exact <drawing.dxf> (--checkpoint-out NEW.json | --reviewed-partial-out NEW.json [--with-source-evidence]) [--units declared|mm|cm|m|in|ft]\n\
       tomo3d kernel 3dm-metadata <input.3dm>\n\
       tomo3d kernel 3dm-standard-userstrings <input.3dm>\n\
       tomo3d kernel 3dm-table-coverage <input.3dm>\n\
       tomo3d kernel 3dm-reference-view-summary <input.3dm>\n\
       tomo3d kernel 3dm-occurrences <checkpoint|archive.3dm> --root UUID --expect-revision N [--limit N] [--factorized]\n\
       tomo3d kernel 3dm-import <input.3dm> --checkpoint-out NEW.json | --reviewed-reference-out NEW_DIRECTORY\n\
       tomo3d kernel 3dm-export <checkpoint> --version 7|8 --expect-revision N --out NEW.3dm | --exchange-copy-out NEW_DIRECTORY\n\
       tomo3d kernel skp-export <input> --out <new.skp> [--body-id ID] [--input-format checkpoint|brep-v2|step-v2]\n\
       tomo3d kernel skp-inspect-exact <native.skp> [--include-hidden]\n\
       tomo3d kernel skp-import <native.skp> --checkpoint-out <new.json> [--namespace ID] [--allow-cardinal-reflection]\n\
       tomo3d lint <input> [--input-format checkpoint|brep-v2|step-v2] [--tol-m metres] [--min-wall-m metres] [--require-closed] [--check-intersections [--pair-budget 1..128]]\n\
       tomo3d clearance <checkpoint> --a ID --b ID --min-m metres [--expect-revision N] [--tol-m metres]\n\
       tomo3d shadow-exact <checkpoint> --body-id ID --receiver-z-m Z --ray DX,DY,DZ [--point-xy-m X,Y] [--expect-revision N] [--tol-m metres]\n\
       tomo3d program-brief <managed.tomo|native-checkpoint.json> [--brief BRIEF.json] [--ifc-source SOURCE.ifc ...] [--out NEW_DIRECTORY]\n\
       tomo3d reference-lineage inspect INPUT.tomo [--bundle BUNDLE.tomo]\n\
       tomo3d reference-lineage resolve INPUT.tomo --decision DECISION.json --expect-source-sha256 HEX --out NEW.tomo [--bundle BUNDLE.tomo]\n\
       tomo3d discipline-merge commit BASE.tomo --profession NAME --source EDITED.tomo [--dependencies DEPS.json] [--references REFS.json] --out NEW_COMMIT_DIR\n\
       tomo3d discipline-merge preview-merge BASE.tomo --commit COMMIT_DIR [--commit COMMIT_DIR ...]\n\
       tomo3d review-release init STORE --bundle BASE.tomo\n\
       tomo3d review-release inspect-head STORE\n\
       tomo3d review-release preview STORE --expect-head-sha256 HEAD [--commit DIR ...]\n\
       tomo3d review-release merge STORE --expect-head-sha256 HEAD --minutes MINUTES.json [--commit DIR ...]\n\
       tomo3d review-release issue-release STORE --number NUMBER --version-sha256 VERSION\n\
       tomo3d review-release verify-release STORE --number NUMBER\n\
       tomo3d review-release checkout-release STORE --number NUMBER --out NEW.tomo\n\
       tomo3d review-release checkout-version STORE --version-sha256 VERSION --out NEW.tomo\n\
       tomo3d review-release rollback STORE --expect-head-sha256 HEAD --version-sha256 VERSION\n\
       tomo3d profession-project create --planning P.tomo --architecture A.tomo --landscape L.tomo --construction C.tomo --out NEW.profession [--anchors ANCHORS.json] [--bundle-id UUID]\n\
       tomo3d profession-project manifest|verify FILE\n\
       tomo3d profession-project open|extract FILE --profession NAME [--out NEW.tomo]\n\
       tomo3d profession-project replace FILE --profession NAME --source EDITED.tomo --expect-manifest-sha256 HEX\n\
       tomo3d takeoff|mass-props <checkpoint> [--workbench --unit mm|cm|m|ft|in] [--entity-id ID ...] [--curtain-entity-id ID ...] [--require-complete] [--area-error-m2 M2] [--bounds-error-m M] [--format json|csv] [--out NEW.json|NEW.csv]\n\
       tomo3d mcp [--profile exact-cad|exact-ifc|exact-section|exact-subd|exact-architecture]\n\
     \n\
     New architecture commands: exit 0 = complete; 1 = refused or failed; 2 = reported incomplete; 3 = output not writable.\n\
     Drawing packets: only a published index.json marks completion; an interrupted run may leave a partial directory.\n\
     \n\
     Geometry commands for `cmd` (chain with `;`):\n\
       Box w d h, Cylinder r h, Sphere r, Cone r h, Torus R r, Plane w d,\n\
       Rectangle w d, Circle r, Line x1,y1,z1 x2,y2,z2, ExtrudeCrv h, Pipe r,\n\
       Beam x1,y1,z1 x2,y2,z2 w d [ew ed], ArcPlane o n r start end [segments],\n\
       SweepRect w d [ux,uy,uz], ArrayPolar count [total_deg],\n\
       ArrayLinear count dx,dy,dz, Copy (Duplicate),\n\
       Move dx,dy,dz, Rotate deg, Scale factor, Mirror, PushPull tri dist,\n\
       Inset tri ratio, What, Clear\n\
     \n\
     STEP mode is automatic. With stored NURBS solids or curves, nurbs_brep writes\n\
     only those records, not mesh-only edits or sliced display meshes. Otherwise\n\
     faceted_mesh writes meshes and curves. Summary counts describe the document.\n\
     \n\
     `eval` also accepts inline blueprint JSON in place of a file path.\n\
     `eval --param` overrides slider values by node id/label, or any node\n\
     parameter with `--param <node>.<param>=<value>` (repeatable).\n\
     `render --param key=value` (repeatable, blueprint .json only) and\n\
     `--view quad|persp` (aliases `4`/`3d` for `--views 4view|perspective`)\n\
     render one parametric blueprint state in a single command; `-o` aliases `--out`.\n\
     `blueprint describe` lists only authored public parameters with typed storage-unit current values.\n\
     `blueprint validate-parameters` checks the optional authoring surface, not native geometry.\n\
     Bake --set overrides are atomic typed JSON scalars in storage units; the source graph is never changed.\n\
     `catalog --compact` returns concise pin listings without defaults;\n\
     `catalog --category Curve` / `--search diagrid` filter case-insensitively\n\
     (category exact, search substring over kind/title/description).\n\
     `inspect --sections 0,5.75,11.5` reports cross-section silhouettes.\n\
     `cmd --script <file>` runs a script file; `#` and `//` comment lines\n\
     and empty lines are ignored.\n\
     Command strings may be chained with `;` (e.g. `Box 4 5 6; Move 1,2,3; What`).\n\
     `mcp` speaks line-delimited JSON-RPC 2.0 on stdin/stdout."
}

/// Dispatch a command line. Kept free of process I/O so it can be unit tested.
pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let (command, rest) = args
        .split_first()
        .ok_or_else(|| "missing command (try 'help')".to_string())?;
    match command.as_str() {
        "help" | "--help" | "-h" => Ok(json!({
            "ok": true,
            "command": "help",
            "text": help_text(),
        })),
        "catalog" => run_catalog(rest),
        "blueprint" => blueprint_parameters_cli::run(rest),
        "eval" => run_eval(rest),
        "ifc" if matches!(rest.first().map(String::as_str),Some("export-model"))=>exact_cli::run_ifc_export_model(&rest[1..]),
        "ifc" => ifc_import_cli::run(rest),
        "lint-ifc" => ifc_lint_cli::run(rest),
        "program-brief" => program_brief_cli::run(rest),
        "profession-project" => profession_project_cli::run(rest),
        "reference-lineage" => reference_lineage_cli::run(rest),
        "discipline-merge" => discipline_merge_cli::run(rest),
        "review-release" => review_release_cli::run(rest),
        "kernel" if matches!(rest.first().map(String::as_str), Some("step")) => {
            exact_cli::run_exact_step(&rest[1..])
        }
        "kernel" if matches!(rest.first().map(String::as_str), Some("ifc-export")) => {
            exact_cli::run_ifc_export(&rest[1..])
        }
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-architectural-evidence")) => exact_cli::run_dxf_architectural_evidence(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-building-evidence")) => exact_cli::run_dxf_building_evidence(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-line-loops")) => exact_cli::run_dxf_line_loops(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("architectural-components")) => native_building_cli::run(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-source-audit")) => exact_cli::run_dxf_source_audit(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-inspect-exact")) => exact_cli::run_dxf_inspect(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-label-locators")) => exact_cli::run_dxf_label_locators(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-prepare-source-pages")) => exact_cli::run_dxf_prepare_source_pages(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dwg-project-references")) => exact_cli::run_dwg_reference_project(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dwg-inspect-references")) => exact_cli::run_dwg_reference_inspect(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dwg-import-references")) => exact_cli::run_dwg_reference_import(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-import-exact")) => exact_cli::run_dxf_import(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-prepare-attributed-review")) => exact_cli::run_dxf_attributed_review(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("dxf-inspect-attributed-review")) => exact_cli::run_dxf_attributed_inspect(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("3dm-metadata")) => exact_cli::run_3dm_metadata(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("3dm-standard-userstrings")) => exact_cli::run_3dm_standard_userstrings(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("3dm-table-coverage")) => exact_cli::run_3dm_table_coverage(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("3dm-reference-view-summary")) => exact_cli::run_3dm_reference_view_summary(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("3dm-occurrences")) => exact_cli::run_3dm_occurrences(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("3dm-import")) => exact_cli::run_3dm_import(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("3dm-export")) => exact_cli::run_3dm_export(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("skp-export")) => {
            exact_cli::run_skp_export(&rest[1..])
        }
        "kernel" if matches!(rest.first().map(String::as_str), Some("skp-inspect-exact")) => exact_cli::run_skp_inspect(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("skp-import")) => {
            exact_cli::run_skp_import(&rest[1..])
        }
        "kernel" if matches!(rest.first().map(String::as_str), Some("subd-refinement-bound")) => exact_cli::run_subd_refinement(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("tonurbs")) => exact_cli::run_tonurbs(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("append-document")) => exact_cli::run_append_document(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("place-asset")) => exact_cli::run_place_asset(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("append-document-batch")) => exact_cli::run_append_document_batch(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("bake-levels")) => {
            level_bake::run(&rest[1..])
        }
        "kernel" if matches!(rest.first().map(String::as_str), Some("room-areas")) => exact_cli::run_room_areas(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("request-store")) => durable_request::run(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("component-session")) => component_session_cli::run(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("wall-thickness")) => exact_cli::run_wall_thickness(&rest[1..]),
        "kernel" if matches!(rest.first().map(String::as_str), Some("checkpoint-context")) => exact_cli::run_checkpoint_context(&rest[1..]),
        "kernel" => scene::run_kernel(rest),
        "lint" => exact_cli::run_lint(rest),
        "clearance" => exact_cli::run_clearance(rest),
        "section" => exact_cli::run_section(rest),
        "shadow-exact" => exact_cli::run_shadow(rest),
        "takeoff" | "mass-props" => takeoff_cli::run(rest),
        "boq" => boq::run(rest),
        "make2d-batch" => sheet_batch::run(rest),
        "cmd" => run_cmd(rest),
        "inspect" => run_inspect(rest),
        // Native assembly is an explicit rendering profile; legacy mesh
        // render remains unchanged when this option is absent.
        "render" if rest.iter().any(|arg| arg == "--assembly-view") => exact_cli::run_render(rest),
        "render" => run_render(rest),
        "render-exact" => exact_cli::run_render(rest),
        "animate" => run_animate(rest),
        "make2d" => make2d::run_make2d(rest),
        "make2d-exact" => make2d_exact::run_make2d_exact(rest, exact_io::load_checkpoint),
        "convert" if rest.iter().any(|arg| arg == "--report-json") => Ok(convert_arch::run(rest)),
        "convert" => run_convert(rest),
        "mcp" => {
            let requests = match rest {
                [] => mcp::serve_stdio()?,
                [flag, profile] if flag == "--profile" && profile == "exact-cad" => mcp::cad_batch::serve_stdio()?,
                [flag, profile] if flag == "--profile" && profile == "exact-ifc" => mcp::cad_batch::serve_ifc_stdio()?,
                [flag, profile] if flag == "--profile" && profile == "exact-section" => mcp::cad_batch::serve_section_stdio()?,
                [flag, profile] if flag == "--profile" && profile == "exact-subd" => mcp::cad_batch::serve_subd_stdio()?,
                [flag, profile] if flag == "--profile" && profile == "exact-architecture" => mcp::architecture::serve_stdio()?,
                _ => return Err("usage: tomo3d mcp [--profile exact-cad|exact-ifc|exact-section|exact-subd|exact-architecture]".into()),
            };
            Ok(json!({
                "ok": true,
                "command": "mcp",
                "requests": requests,
            }))
        }
        other => Err(format!(
            "unknown command '{other}'; expected help, catalog, eval, cmd, inspect, render, render-exact, animate, make2d, make2d-exact, kernel, ifc, lint, clearance, shadow-exact, takeoff, mass-props, program-brief, profession-project, reference-lineage, discipline-merge, review-release, boq, make2d-batch, convert or mcp"
        )),
    }
}

// ---------------------------------------------------------------------------
// Hand-written argument parser
// ---------------------------------------------------------------------------

const VALUE_FLAGS: &[&str] = &[
    "category",
    "search",
    "out-step",
    "out-iges",
    "out-obj",
    "out-stl",
    "out-dxf",
    "out-gltf",
    "out-glb",
    "out-ply",
    "out-svg",
    "out-pdf",
    "out-3dm",
    "doc",
    "out-doc",
    "script",
    "sections",
    "out",
    "width",
    "height",
    "views",
    "view",
    "bg",
    "mode",
    "orbit",
    "azimuth",
    "elevation",
    "frames",
    "fps",
    "save-keyframes",
];
const BOOL_FLAGS: &[&str] = &["json", "compact", "ping-pong"];
/// Repeatable value flags collected into `Args::multi` instead of `kv`.
const REPEATABLE_FLAGS: &[&str] = &["param"];

#[derive(Debug, Default)]
struct Args {
    pos: Vec<String>,
    kv: HashMap<String, String>,
    multi: HashMap<String, Vec<String>>,
    flags: HashSet<String>,
}

impl Args {
    fn positional(&self, index: usize, name: &str) -> CliResult<&str> {
        self.pos
            .get(index)
            .map(String::as_str)
            .ok_or_else(|| format!("missing {name}"))
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.kv.get(key).map(String::as_str)
    }

    fn multi_values(&self, key: &str) -> &[String] {
        self.multi.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    fn flag(&self, key: &str) -> bool {
        self.flags.contains(key)
    }
}

fn parse_args(tokens: &[String]) -> CliResult<Args> {
    parse_options(tokens, &[])
}

fn parse_options(tokens: &[String], extra_values: &[&str]) -> CliResult<Args> {
    let mut parsed = Args::default();
    let mut index = 0usize;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "-o" {
            index += 1;
            let value = tokens
                .get(index)
                .cloned()
                .ok_or_else(|| "--out needs a value".to_string())?;
            parsed.kv.insert("out".to_string(), value);
            index += 1;
            continue;
        }
        if let Some(value) = token.strip_prefix("-o=") {
            if value.is_empty() {
                return Err("--out needs a value".to_string());
            }
            parsed.kv.insert("out".to_string(), value.to_string());
            index += 1;
            continue;
        }
        if let Some(rest) = token.strip_prefix("--") {
            let (key, inline) = match rest.split_once('=') {
                Some((key, value)) => (key, Some(value.to_string())),
                None => (rest, None),
            };
            if VALUE_FLAGS.contains(&key)
                || REPEATABLE_FLAGS.contains(&key)
                || extra_values.contains(&key)
            {
                let value = match inline {
                    Some(value) => value,
                    None => {
                        index += 1;
                        tokens
                            .get(index)
                            .cloned()
                            .ok_or_else(|| format!("--{key} needs a value"))?
                    }
                };
                if REPEATABLE_FLAGS.contains(&key) {
                    parsed.multi.entry(key.to_string()).or_default().push(value);
                } else {
                    parsed.kv.insert(key.to_string(), value);
                }
            } else if BOOL_FLAGS.contains(&key) {
                if inline.is_some() {
                    return Err(format!("--{key} does not take a value"));
                }
                parsed.flags.insert(key.to_string());
            } else {
                return Err(format!("unknown option '--{key}'"));
            }
        } else if token.starts_with('-')
            && token.len() > 1
            && !token[1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == '.')
        {
            return Err(format!("unknown option '{token}'"));
        } else {
            parsed.pos.push(token.clone());
        }
        index += 1;
    }
    Ok(parsed)
}

// ---------------------------------------------------------------------------
// Subcommands
// ---------------------------------------------------------------------------

fn compact_catalog_entry(spec: &NodeSpec) -> Value {
    let format_pins = |pins: &[tomo_blueprint::PinDef]| {
        pins.iter()
            .map(|pin| format!("{}:{:?}", pin.id, pin.pin_type))
            .collect::<Vec<_>>()
    };
    json!({
        "kind": spec.kind,
        "title": spec.title,
        "category": serde_json::to_value(spec.category)
            .unwrap_or_else(|_| json!(format!("{:?}", spec.category))),
        "inputs": format_pins(&spec.inputs),
        "outputs": format_pins(&spec.outputs),
    })
}

fn run_catalog(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let all = node_catalog();
    let total = all.len();
    let category = args
        .value("category")
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let search = args
        .value("search")
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_ascii_lowercase);
    let nodes: Vec<NodeSpec> = all
        .into_iter()
        .filter(|spec| {
            if let Some(category) = category {
                if !format!("{:?}", spec.category).eq_ignore_ascii_case(category) {
                    return false;
                }
            }
            if let Some(needle) = &search {
                let matches = spec.kind.to_ascii_lowercase().contains(needle.as_str())
                    || spec.title.to_ascii_lowercase().contains(needle.as_str())
                    || spec
                        .description
                        .to_ascii_lowercase()
                        .contains(needle.as_str());
                if !matches {
                    return false;
                }
            }
            true
        })
        .collect();
    let compact = args.flag("compact");
    let nodes_value = if compact {
        json!(nodes.iter().map(compact_catalog_entry).collect::<Vec<_>>())
    } else {
        serde_json::to_value(&nodes).map_err(|e| e.to_string())?
    };
    Ok(json!({
        "ok": true,
        "command": "catalog",
        "total": total,
        "count": nodes.len(),
        "nodes": nodes_value,
        "compact": compact,
        "json": args.flag("json"),
    }))
}

pub(crate) fn eval_source(
    source: &str,
    params: &[(String, String)],
) -> CliResult<(SceneDoc, Vec<Value>)> {
    let trimmed = source.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("failed to parse inline blueprint JSON: {e}"))?;
        doc_from_json_value_with_params(&value, params)
    } else {
        let mut graph = load_blueprint(Path::new(source))?;
        let applied = apply_param_overrides(&mut graph, params)?;
        Ok((eval_blueprint_graph(&graph)?, applied))
    }
}

fn parse_param_overrides(args: &Args) -> CliResult<Vec<(String, String)>> {
    args.multi_values("param")
        .iter()
        .map(|raw| {
            let (key, value) = raw
                .split_once('=')
                .ok_or_else(|| format!("--param '{raw}': expected key=value"))?;
            let key = key.trim();
            if key.is_empty() {
                return Err(format!("--param '{raw}': expected key=value"));
            }
            Ok((key.to_string(), value.to_string()))
        })
        .collect()
}

// Compare explicit destinations before executing a command or creating files.
// Resolve an existing parent, never create it or inspect file contents.
// Missing parents use lexical comparison. This is not file identity checking:
// links, filesystem case aliases and implicit writer sidecars are out of scope.
fn output_key(path: &str) -> std::io::Result<std::path::PathBuf> {
    let absolute = std::path::absolute(path)?;
    if let (Some(parent), Some(name)) = (absolute.parent(), absolute.file_name()) {
        if let Ok(dir) = parent.canonicalize() {
            return Ok(dir.join(name));
        }
    }
    let mut key = std::path::PathBuf::new();
    for part in absolute.components() {
        if part == std::path::Component::ParentDir {
            key.pop();
        } else {
            key.push(part);
        }
    }
    Ok(key)
}

fn check_output_paths<'a>(args: &Args, flags: impl IntoIterator<Item = &'a str>) -> CliResult<()> {
    let mut seen = HashMap::new();
    for flag in flags {
        if let Some(path) = args.value(flag) {
            let key =
                output_key(path).map_err(|err| format!("invalid --{flag} path '{path}': {err}"))?;
            if let Some(previous) = seen.insert(key, flag) {
                return Err(format!(
                    "--{previous} and --{flag} target the same output path: {path}"
                ));
            }
        }
    }
    Ok(())
}

fn export_all(doc: &SceneDoc, args: &Args, flags: &[&str]) -> CliResult<Value> {
    let mut exports = Vec::new();
    for flag in flags {
        if let Some(path) = args.value(flag) {
            doc.export_to(Path::new(path))?;
            exports.push(json!({
                "format": flag.strip_prefix("out-").unwrap_or(flag),
                "path": path,
            }));
        }
    }
    Ok(json!(exports))
}

fn with_field(mut value: Value, key: &str, field: Value) -> Value {
    if let Some(map) = value.as_object_mut() {
        map.insert(key.to_string(), field);
    }
    value
}

fn run_eval(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    // Eval takes exactly one positional argument. Inline blueprint JSON may
    // contain whitespace, so join every positional token back together.
    let source = args.pos.join(" ");
    if source.trim().is_empty() {
        return Err("missing blueprint path or inline JSON".to_string());
    }
    let outputs = [
        "out-step", "out-iges", "out-obj", "out-stl", "out-dxf", "out-gltf", "out-glb", "out-ply",
        "out-svg", "out-pdf", "out-3dm",
    ];
    check_output_paths(&args, outputs)?;
    let params = parse_param_overrides(&args)?;
    let (doc, applied_params) = eval_source(&source, &params)?;
    let exports = export_all(&doc, &args, &outputs)?;
    let value = with_field(doc.summary(), "exports", exports);
    let value = with_field(value, "applied_params", json!(applied_params));
    Ok(with_field(value, "blueprint", json!(source)))
}

fn run_cmd(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let command = args.pos.join(" ");
    let script_path = args.value("script").map(str::to_string);
    if command.trim().is_empty() && script_path.is_none() {
        return Err("missing command string (or --script <file>)".to_string());
    }
    let outputs = [
        "out-step", "out-obj", "out-stl", "out-dxf", "out-gltf", "out-glb", "out-ply", "out-svg",
        "out-pdf", "out-3dm",
    ];
    check_output_paths(&args, outputs.into_iter().chain(["out-doc"]))?;
    let mut doc = match args.value("doc") {
        Some(path) => SceneDoc::load(Path::new(path))?,
        None => SceneDoc::new(),
    };
    let mut value = match &script_path {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read script {path}: {e}"))?;
            if command.trim().is_empty() {
                doc.apply_script(&text)?
            } else {
                doc.apply_script(&format!("{text}\n{command}"))?
            }
        }
        None => doc.apply_command(&command)?,
    };
    if let Some(path) = &script_path {
        value = with_field(value, "script", json!(path));
    }
    let exports = export_all(&doc, &args, &outputs)?;
    let value = with_field(value, "exports", exports);
    let value = match args.value("out-doc") {
        Some(path) => {
            doc.save(Path::new(path))?;
            with_field(value, "out_doc", json!(path))
        }
        None => value,
    };
    Ok(value)
}

fn run_inspect(rest: &[String]) -> CliResult<Value> {
    let args = parse_options(rest, &["extrude-height"])?;
    let height = args
        .value("extrude-height")
        .map(|s| {
            s.parse::<f64>()
                .map_err(|_| "invalid --extrude-height".to_string())
        })
        .transpose()?;
    let path = args.positional(0, "input path")?.to_string();
    let sections = args
        .value("sections")
        .map(parse_section_heights)
        .transpose()?;
    let value = inspect_with_preview(Path::new(&path), height, sections.as_deref())?;
    Ok(with_field(value, "command", json!("inspect")))
}

fn run_convert(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let input = args.positional(0, "input path")?.to_string();
    let output = args.positional(1, "output path")?.to_string();
    let value = convert_file(Path::new(&input), Path::new(&output), None)?;
    Ok(with_field(value, "command", json!("convert")))
}

/// Normalize friendly view aliases (`quad`/`4` -> `4view`,
/// `persp`/`3d` -> `perspective`) before the canonical validation in
/// `render::normalize_views`. Other names pass through trimmed, so the
/// canonical parser still rejects unknown views.
pub(crate) fn normalize_view_alias(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "quad" | "4" => "4view".to_string(),
        "persp" | "3d" => "perspective".to_string(),
        _ => raw.trim().to_string(),
    }
}

fn parse_render_dim(raw: Option<&str>, fallback: u32, name: &str) -> CliResult<u32> {
    match raw {
        None => Ok(fallback),
        Some(text) => {
            let value: u32 = text
                .parse()
                .map_err(|_| format!("--{name} '{text}': expected an integer"))?;
            if !(8..=8192).contains(&value) {
                return Err(format!("--{name} {value}: expected 8..=8192"));
            }
            Ok(value)
        }
    }
}

fn run_render(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let input = args.positional(0, "input path")?.to_string();
    let out = args
        .value("out")
        .ok_or_else(|| "render needs --out <preview.png>".to_string())?
        .to_string();
    let width = parse_render_dim(args.value("width"), 1200, "width")?;
    let height = parse_render_dim(args.value("height"), 600, "height")?;
    let display_mode = render::parse_mode(args.value("mode").unwrap_or("shaded"))?;
    // Optional perspective-camera orbit in degrees; absent flags keep the
    // historical default camera, non-numeric / non-finite values are errors.
    let azimuth = render::parse_camera_angle(args.value("azimuth"), "azimuth")?;
    let elevation = render::parse_camera_angle(args.value("elevation"), "elevation")?;
    let params = parse_param_overrides(&args)?;
    let views_raw = args
        .value("views")
        .or_else(|| args.value("view"))
        .unwrap_or("4view");
    let views = render::normalize_views(&normalize_view_alias(views_raw))?;
    if params.is_empty() {
        return render::render_file_with_mode_and_camera(
            Path::new(&input),
            Path::new(&out),
            width,
            height,
            &views,
            args.value("bg").unwrap_or("dark"),
            display_mode,
            None,
            azimuth,
            elevation,
        );
    }
    // `--param` renders one parametric state of a blueprint in a single
    // command: evaluate the graph with the overrides (like `eval` and
    // `animate`) before rasterizing, instead of reloading the file.
    let input_path = Path::new(&input);
    let is_json = input_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    if !is_json {
        return Err("--param overrides only apply to blueprint .json inputs".to_string());
    }
    let text = std::fs::read_to_string(input_path)
        .map_err(|e| format!("failed to read {}: {e}", input_path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse JSON {}: {e}", input_path.display()))?;
    let (doc, applied_params) = doc_from_json_value_with_params(&value, &params)?;
    let bg = render::parse_bg(args.value("bg").unwrap_or("dark"))?;
    let frame = render::render_image_with_camera(
        &doc.meshes,
        width,
        height,
        &views,
        bg,
        display_mode,
        azimuth,
        elevation,
    );
    let png = render::encode_png(width, height, &frame);
    let out_path = Path::new(&out);
    std::fs::write(out_path, &png)
        .map_err(|e| format!("failed to write {}: {e}", out_path.display()))?;
    Ok(json!({
        "ok": true,
        "command": "render",
        "input": input,
        "output": out,
        "width": width,
        "height": height,
        "views": views,
        "bg": bg.name(),
        "mode": display_mode.name(),
        "azimuth": azimuth,
        "elevation": elevation,
        "mesh_count": doc.meshes.len(),
        "triangle_count": doc.triangle_count(),
        "applied_params": applied_params,
    }))
}

fn parse_animate_count(raw: Option<&str>, fallback: u64, name: &str) -> CliResult<u64> {
    match raw {
        None => Ok(fallback),
        Some(text) => text
            .parse::<u64>()
            .map_err(|_| format!("--{name} '{text}': expected an unsigned integer")),
    }
}

#[allow(clippy::too_many_lines)]
fn run_animate(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let input = args.positional(0, "input path")?.to_string();
    let out = args
        .value("out")
        .ok_or_else(|| "animate needs --out <demo.gif>".to_string())?
        .to_string();
    let width = parse_render_dim(args.value("width"), 640, "width")?;
    let height = parse_render_dim(args.value("height"), 480, "height")?;
    let bg = render::parse_bg(args.value("bg").unwrap_or("dark"))?;
    let param_ramps: Vec<(String, f64, f64)> = args
        .multi_values("param")
        .iter()
        .map(|raw| animate::parse_param_ramp(raw))
        .collect::<CliResult<Vec<_>>>()?;
    let orbit = args.value("orbit").map(animate::parse_range).transpose()?;
    let elevation_deg: f64 = match args.value("elevation") {
        None => 26.0,
        Some(text) => text
            .parse::<f64>()
            .map_err(|_| format!("--elevation '{text}': expected a number"))?,
    };
    if !elevation_deg.is_finite() {
        return Err(format!("--elevation must be finite, got {elevation_deg}"));
    }
    let frames = parse_animate_count(args.value("frames"), 24, "frames")?;
    let fps = parse_animate_count(args.value("fps"), 12, "fps")?;
    let save_keyframes = args.value("save-keyframes").map(Path::new);
    let animate_views = normalize_view_alias(
        args.value("views")
            .or_else(|| args.value("view"))
            .unwrap_or("perspective"),
    );
    animate::animate_blueprint(
        Path::new(&input),
        &param_ramps,
        orbit,
        elevation_deg,
        // animate_blueprint clamps to 2..=180 / 1..=50; saturate absurd
        // inputs instead of truncating them through `as`.
        usize::try_from(frames).unwrap_or(usize::MAX),
        u32::try_from(fps).unwrap_or(u32::MAX),
        args.flag("ping-pong"),
        width,
        height,
        &animate_views,
        bg,
        Path::new(&out),
        save_keyframes,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_string()).collect()
    }

    fn temp_path(name: &str, extension: &str) -> std::path::PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "tomo_cli_main_{}_{}_{}.{}",
            std::process::id(),
            name,
            n,
            extension
        ))
    }

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {actual} ~= {expected}"
        );
    }

    fn inline_blueprint() -> String {
        r#"{
          "version": "1.0", "name": "cli-test", "description": "",
          "nodes": [
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"width":{"kind":"Float","value":2.0},
                       "depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#
        .to_string()
    }

    #[test]
    fn cli_booleansplit_error_does_not_replace_a_scene_or_output_file() {
        let input = temp_path("split_exact_input", "json");
        let output = temp_path("split_exact_output", "json");
        let step = temp_path("split_exact_step", "step");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 4 4 4; Box 4 4 4 2,0,0").unwrap();
        doc.save(&input).unwrap();
        let original = std::fs::read(&input).unwrap();
        std::fs::write(&output, b"existing scene").unwrap();
        std::fs::write(&step, b"existing STEP").unwrap();
        let error = run(&args(&[
            "cmd",
            "BooleanSplit 0 1",
            "--doc",
            input.to_str().unwrap(),
            "--out-doc",
            output.to_str().unwrap(),
            "--out-step",
            step.to_str().unwrap(),
            "--json",
        ]))
        .unwrap_err();
        assert!(error.contains("exact or SubD authority"), "{error}");
        assert_eq!(std::fs::read(&input).unwrap(), original);
        assert_eq!(std::fs::read(&output).unwrap(), b"existing scene");
        assert_eq!(std::fs::read(&step).unwrap(), b"existing STEP");
        for path in [input, output, step] {
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn cmd_box_move_pushpull_what() {
        let value = run(&args(&[
            "cmd",
            "Box 10 10 10; Move 1,2,3; PushPull 2 5 extrude; What",
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 1500.0);
        assert_eq!(value["mesh_count"], json!(1));
        assert!(value["message"].as_str().unwrap().contains("What"));
        assert_eq!(
            value["command"].as_str().unwrap(),
            "Box 10 10 10; Move 1,2,3; PushPull 2 5 extrude; What"
        );
    }

    #[test]
    fn eval_rejects_overlapping_outputs_before_creating_directories() {
        let dir = temp_path("collision", "dir");
        let out = dir.join("scene.step");
        let alias = dir.join("new").join("..").join("scene.step");
        let error = run(&args(&[
            "eval",
            &inline_blueprint(),
            "--out-step",
            out.to_str().unwrap(),
            "--out-iges",
            alias.to_str().unwrap(),
        ]))
        .unwrap_err();
        assert!(error.contains("--out-step") && error.contains("--out-iges"));
        assert!(!dir.exists());
    }

    #[test]
    fn eval_inline_blueprint_and_exports() {
        let step = temp_path("eval", "step");
        let stl = temp_path("eval", "stl");
        let value = run(&args(&[
            "eval",
            &inline_blueprint(),
            "--out-step",
            step.to_str().unwrap(),
            "--out-stl",
            stl.to_str().unwrap(),
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 24.0);
        assert_eq!(value["exports"].as_array().unwrap().len(), 2);
        assert!(std::fs::read_to_string(&step)
            .unwrap()
            .contains("ISO-10303"));
        let stl_bytes = std::fs::read(&stl).unwrap();
        assert_eq!(stl_bytes.len(), 84 + 12 * 50);
        assert_eq!(
            u32::from_le_bytes([stl_bytes[80], stl_bytes[81], stl_bytes[82], stl_bytes[83]]),
            12
        );
        let _ = std::fs::remove_file(&step);
        let _ = std::fs::remove_file(&stl);
    }

    /// Blueprint exercising the exact NURBS pipeline: a `nurbs.sweep2`
    /// surface plus a `nurbs.planar_trimmed` face with a hole, both routed
    /// through `output.nurbs_brep`, then exported to STEP.
    fn nurbs_brep_blueprint() -> String {
        r#"{
          "version": "1.0", "name": "cli-nurbs-brep", "description": "",
          "nodes": [
            {"id":"rail1","kind":"curve.line","position":[0,0],"label":null,
             "params":{"start":{"kind":"Vec3","value":{"x":0.0,"y":0.0,"z":0.0}},
                       "end":{"kind":"Vec3","value":{"x":10.0,"y":0.0,"z":0.0}}}},
            {"id":"rail2","kind":"curve.line","position":[0,0],"label":null,
             "params":{"start":{"kind":"Vec3","value":{"x":0.0,"y":6.0,"z":0.0}},
                       "end":{"kind":"Vec3","value":{"x":10.0,"y":6.0,"z":2.0}}}},
            {"id":"profile","kind":"curve.line","position":[0,0],"label":null,
             "params":{"start":{"kind":"Vec3","value":{"x":0.0,"y":0.0,"z":0.0}},
                       "end":{"kind":"Vec3","value":{"x":0.0,"y":6.0,"z":0.0}}}},
            {"id":"sweep","kind":"nurbs.sweep2","position":[0,0],"label":null,
             "params":{"u_samples":{"kind":"Int","value":10},
                       "v_samples":{"kind":"Int","value":10}}},
            {"id":"outer","kind":"curve.rectangle","position":[0,0],"label":null,
             "params":{"center":{"kind":"Vec3","value":{"x":0.0,"y":0.0,"z":0.0}},
                       "width":{"kind":"Float","value":8.0},
                       "depth":{"kind":"Float","value":6.0}}},
            {"id":"hole","kind":"curve.rectangle","position":[0,0],"label":null,
             "params":{"center":{"kind":"Vec3","value":{"x":0.0,"y":0.0,"z":0.0}},
                       "width":{"kind":"Float","value":2.0},
                       "depth":{"kind":"Float","value":2.0}}},
            {"id":"trim","kind":"nurbs.planar_trimmed","position":[0,0],"label":null,
             "params":{"u_samples":{"kind":"Int","value":16},
                       "v_samples":{"kind":"Int","value":16}}},
            {"id":"out_sweep","kind":"output.nurbs_brep","position":[0,0],"label":null,
             "params":{"name":{"kind":"String","value":"Sweep"}}},
            {"id":"out_trim","kind":"output.nurbs_brep","position":[0,0],"label":null,
             "params":{"name":{"kind":"String","value":"Trimmed"}}}
          ],
          "wires": [
            {"id":"w1","from_node":"rail1","from_pin":"curve","to_node":"sweep","to_pin":"rail1"},
            {"id":"w2","from_node":"rail2","from_pin":"curve","to_node":"sweep","to_pin":"rail2"},
            {"id":"w3","from_node":"profile","from_pin":"curve","to_node":"sweep","to_pin":"profiles"},
            {"id":"w4","from_node":"sweep","from_pin":"brep","to_node":"out_sweep","to_pin":"brep"},
            {"id":"w5","from_node":"outer","from_pin":"curve","to_node":"trim","to_pin":"outer_curve"},
            {"id":"w6","from_node":"hole","from_pin":"curve","to_node":"trim","to_pin":"holes"},
            {"id":"w7","from_node":"trim","from_pin":"brep","to_node":"out_trim","to_pin":"brep"}
          ]
        }"#
        .to_string()
    }

    #[test]
    fn nurbs_blueprint_to_step_keeps_true_b_rep_with_hole() {
        let step = temp_path("nurbs_brep", "step");
        let value = run(&args(&[
            "eval",
            &nurbs_brep_blueprint(),
            "--out-step",
            step.to_str().unwrap(),
            "--json",
        ]))
        .unwrap();

        // Both exact solids reached the document; STEP is the NURBS B-Rep
        // flavour, never a faceted mesh.
        assert_eq!(value["step_mode"], json!("nurbs_brep"));
        assert!(value["nurbs_solid_count"].as_u64().unwrap() >= 2);
        assert_eq!(value["exports"].as_array().unwrap().len(), 1);

        let text = std::fs::read_to_string(&step).unwrap();
        assert!(
            text.contains("B_SPLINE_SURFACE_WITH_KNOTS"),
            "missing B-spline surfaces in STEP"
        );
        assert!(
            text.contains("FACE_OUTER_BOUND"),
            "missing outer face bound"
        );
        assert!(
            text.contains("FACE_BOUND"),
            "missing inner face bound (the hole)"
        );
        assert_eq!(
            text.matches("FACETED_BREP").count(),
            0,
            "STEP must not contain faceted B-reps"
        );
        let _ = std::fs::remove_file(&step);
    }

    #[test]
    fn inspect_and_convert_round_trip() {
        let scene_path = temp_path("scene", "json");
        let obj_path = temp_path("convert", "obj");
        let step_path = temp_path("convert", "step");

        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.save(&scene_path).unwrap();

        let inspected = run(&args(&["inspect", scene_path.to_str().unwrap(), "--json"])).unwrap();
        assert_eq!(inspected["command"], json!("inspect"));
        assert_eq!(inspected["mesh_count"], json!(1));
        approx(inspected["volume"].as_f64().unwrap(), 8.0);

        let converted = run(&args(&[
            "convert",
            scene_path.to_str().unwrap(),
            obj_path.to_str().unwrap(),
        ]))
        .unwrap();
        assert_eq!(converted["command"], json!("convert"));
        assert!(obj_path.exists());

        let converted = run(&args(&[
            "convert",
            obj_path.to_str().unwrap(),
            step_path.to_str().unwrap(),
        ]))
        .unwrap();
        approx(converted["volume"].as_f64().unwrap(), 8.0);
        assert!(std::fs::read_to_string(&step_path)
            .unwrap()
            .contains("ISO-10303"));

        for path in [&scene_path, &obj_path, &step_path] {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn catalog_help_and_unknown_command() {
        let catalog = run(&args(&["catalog", "--json"])).unwrap();
        assert!(catalog["count"].as_u64().unwrap() >= 58);
        assert_eq!(
            catalog["nodes"].as_array().unwrap().len(),
            catalog["count"].as_u64().unwrap() as usize
        );

        let help = run(&args(&["help"])).unwrap();
        assert!(help["text"]
            .as_str()
            .unwrap()
            .starts_with("tomo3d — TOMO3D "));

        assert!(run(&args(&["frobnicate"])).is_err());
    }

    fn slider_blueprint() -> String {
        r#"{
          "version": "1.0", "name": "slider-test", "description": "",
          "nodes": [
            {"id":"width_slider","kind":"input.float_slider","position":[0,0],
             "label":"Width",
             "params":{"value":{"kind":"Float","value":2.0},
                       "min":{"kind":"Float","value":0.0},
                       "max":{"kind":"Float","value":10.0}}},
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w1","from_node":"width_slider","from_pin":"value",
             "to_node":"box","to_pin":"width"},
            {"id":"w2","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#
        .to_string()
    }

    #[test]
    fn eval_param_overrides_slider_by_label_and_dotted() {
        // Base volume: 2 * 3 * 4 = 24.
        let base = run(&args(&["eval", &slider_blueprint(), "--json"])).unwrap();
        approx(base["volume"].as_f64().unwrap(), 24.0);
        assert_eq!(base["applied_params"].as_array().unwrap().len(), 0);

        // By label (case-insensitive), space form: width 5 -> 60.
        let value = run(&args(&[
            "eval",
            &slider_blueprint(),
            "--param",
            "width=5",
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 60.0);
        let applied = value["applied_params"].as_array().unwrap();
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0]["node_id"], json!("width_slider"));
        assert_eq!(applied[0]["param"], json!("value"));
        approx(applied[0]["value"].as_f64().unwrap(), 5.0);

        // By node id, `--param=key=value` form: width 6 -> 72.
        let value = run(&args(&[
            "eval",
            &slider_blueprint(),
            "--param=WIDTH_SLIDER=6",
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 72.0);

        // Dotted form on the slider itself: width 7 -> 84.
        let value = run(&args(&[
            "eval",
            &slider_blueprint(),
            "--param",
            "width_slider.value=7",
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 84.0);

        // Dotted form on an unwired box parameter: 5 * 3 * 4 = 60.
        let value = run(&args(&[
            "eval",
            &inline_blueprint(),
            "--param",
            "box.width=5",
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 60.0);
        assert_eq!(value["applied_params"][0]["param"], json!("width"));

        // Unknown param keys are an error, not silently dropped.
        assert!(run(&args(&[
            "eval",
            &slider_blueprint(),
            "--param",
            "nope=1",
            "--json",
        ]))
        .is_err());
    }

    #[test]
    fn catalog_compact_mode() {
        let value = run(&args(&["catalog", "--compact"])).unwrap();
        assert_eq!(value["compact"], json!(true));
        let nodes = value["nodes"].as_array().unwrap();
        assert_eq!(value["count"].as_u64().unwrap() as usize, nodes.len());
        let entry = nodes
            .iter()
            .find(|node| node["kind"] == json!("solid.box"))
            .expect("solid.box entry");
        assert_eq!(entry["category"], json!("Solid"));
        assert!(entry["title"].as_str().is_some_and(|t| !t.is_empty()));
        assert!(entry.get("description").is_none());
        let inputs = entry["inputs"].as_array().unwrap();
        assert!(inputs
            .iter()
            .all(|pin| pin.as_str().is_some_and(|s| s.contains(':'))));
        assert!(inputs.iter().any(|pin| pin == &json!("width:Float")));
        assert!(entry["outputs"]
            .as_array()
            .is_some_and(|pins| !pins.is_empty()));

        // Default catalog stays bulky/backwards compatible.
        let full = run(&args(&["catalog", "--json"])).unwrap();
        assert_eq!(full["compact"], json!(false));
        let full_entry = full["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["kind"] == json!("solid.box"))
            .expect("solid.box entry");
        assert!(full_entry["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty()));
        assert!(!full_entry["inputs"][0]["default_value"].is_null());
    }

    #[test]
    fn cli_catalog_lists_all_nodes_and_filters_by_search() {
        let all = run(&args(&["catalog", "--json"])).unwrap();
        let total = all["total"].as_u64().unwrap();
        assert!(total > 0);
        assert_eq!(all["count"].as_u64().unwrap(), total);
        assert_eq!(all["nodes"].as_array().unwrap().len() as u64, total);

        let searched = run(&args(&["catalog", "--search", "diagrid", "--json"])).unwrap();
        assert_eq!(searched["total"].as_u64().unwrap(), total);
        assert!(searched["count"].as_u64().unwrap() < total);
        let diagrid = searched["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["kind"] == json!("panel.diagrid"))
            .expect("panel.diagrid entry");
        let output_ids: Vec<&str> = diagrid["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|pin| pin["id"].as_str())
            .collect();
        assert_eq!(output_ids, vec!["frames", "glass"]);
        let input_ids: Vec<&str> = diagrid["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|pin| pin["id"].as_str())
            .collect();
        assert!(input_ids.contains(&"curves"));

        // Search is case-insensitive and matches title/description too.
        let upper = run(&args(&["catalog", "--search", "DIAGRID"])).unwrap();
        assert_eq!(upper["count"], searched["count"]);
    }

    #[test]
    fn cli_catalog_filters_by_category() {
        let all = run(&args(&["catalog"])).unwrap();
        let total = all["total"].as_u64().unwrap();
        let curves = run(&args(&["catalog", "--category", "Curve"])).unwrap();
        assert_eq!(curves["total"].as_u64().unwrap(), total);
        let nodes = curves["nodes"].as_array().unwrap();
        assert_eq!(curves["count"].as_u64().unwrap() as usize, nodes.len());
        assert!(!nodes.is_empty());
        assert!(nodes.iter().all(|node| node["category"] == json!("Curve")));
        assert!(nodes
            .iter()
            .any(|node| node["kind"] == json!("nurbs.fillet_corner")));

        // Category filter is case-insensitive; combined with --search it ANDs.
        let lower = run(&args(&["catalog", "--category", "curve"])).unwrap();
        assert_eq!(lower["count"], curves["count"]);
        let combined = run(&args(&[
            "catalog",
            "--category",
            "Curve",
            "--search",
            "fillet",
        ]))
        .unwrap();
        assert_eq!(combined["total"].as_u64().unwrap(), total);
        assert!(combined["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["kind"] == json!("nurbs.fillet_corner")));
        assert!(combined["count"].as_u64().unwrap() <= curves["count"].as_u64().unwrap());

        // Unknown category yields an empty, well-formed result (not an error).
        let none = run(&args(&["catalog", "--category", "NoSuchCategory"])).unwrap();
        assert_eq!(none["total"].as_u64().unwrap(), total);
        assert_eq!(none["count"], json!(0));
        assert!(none["nodes"].as_array().unwrap().is_empty());
    }

    #[test]
    fn inspect_sections_silhouettes() {
        let scene_path = temp_path("sections", "json");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.save(&scene_path).unwrap();

        let value = run(&args(&[
            "inspect",
            scene_path.to_str().unwrap(),
            "--sections",
            "0,1,5",
            "--json",
        ]))
        .unwrap();
        let sections = value["sections"].as_array().unwrap();
        assert_eq!(sections.len(), 3);

        let mid = &sections[0];
        assert_eq!(mid["z"], json!(0.0));
        assert!(mid["hit_points"].as_u64().unwrap() > 0);
        approx(mid["min_x"].as_f64().unwrap(), -1.0);
        approx(mid["max_x"].as_f64().unwrap(), 1.0);
        approx(mid["width_x"].as_f64().unwrap(), 2.0);
        approx(mid["width_y"].as_f64().unwrap(), 2.0);

        // Top face plane z=1 still reports the full 2 x 2 silhouette.
        approx(sections[1]["width_x"].as_f64().unwrap(), 2.0);
        assert!(sections[1]["hit_points"].as_u64().unwrap() > 0);

        // Above the box: no hits.
        assert_eq!(sections[2]["hit_points"], json!(0));
        assert!(sections[2]["min_x"].is_null());

        let _ = std::fs::remove_file(&scene_path);
    }

    #[test]
    fn cmd_script_with_beam_arcplane_sweeprect_arraypolar() {
        let script_path = temp_path("script", "rhino");
        std::fs::write(
            &script_path,
            "# leading comment\n\
             // another comment\n\
             \n\
             Beam 0,0,0 10,0,0 2 3\n\
             ArcPlane 0,0,0 0,1,0 5 0 180 16\n\
             SweepRect 1 1\n\
             ArrayPolar 4 360\n\
             What\n",
        )
        .unwrap();

        let value = run(&args(&[
            "cmd",
            "--script",
            script_path.to_str().unwrap(),
            "--json",
        ]))
        .unwrap();
        assert_eq!(value["script"], json!(script_path.to_str().unwrap()));
        assert_eq!(value["curve_count"], json!(1));
        // Beam (60) + swept arc merged into 4 polar copies (~4 * 15.7).
        assert_eq!(value["mesh_count"], json!(2));
        let volume = value["volume"].as_f64().unwrap();
        assert!(volume > 115.0 && volume < 130.0, "volume {volume}");

        let inline = run(&args(&[
            "cmd",
            "Box 2 2 2; Copy; ArrayLinear 3 10,0,0; What",
            "--json",
        ]))
        .unwrap();
        assert_eq!(inline["mesh_count"], json!(2));
        approx(inline["volume"].as_f64().unwrap(), 32.0);

        let _ = std::fs::remove_file(&script_path);
    }

    #[test]
    fn render_box_and_cylinder_writes_png() {
        let scene_path = temp_path("render_scene", "json");
        let png_path = temp_path("render_preview", "png");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 4 3 2; Cylinder 1 3").unwrap();
        doc.save(&scene_path).unwrap();

        let value = run(&args(&[
            "render",
            scene_path.to_str().unwrap(),
            "--out",
            png_path.to_str().unwrap(),
            "--width",
            "400",
            "--height",
            "300",
            "--json",
        ]))
        .unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["command"], json!("render"));
        assert_eq!(value["width"], json!(400));
        assert_eq!(value["height"], json!(300));
        assert_eq!(value["views"], json!("4view"));
        assert_eq!(value["mesh_count"], json!(2));
        assert!(value["triangle_count"].as_u64().unwrap() > 12);

        let png = std::fs::read(&png_path).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 10_000, "png too small: {} bytes", png.len());

        // Single-view + light background mode also works.
        let front = run(&args(&[
            "render",
            scene_path.to_str().unwrap(),
            "--out",
            png_path.to_str().unwrap(),
            "--views",
            "front",
            "--bg",
            "light",
            "--width",
            "320",
            "--height",
            "240",
        ]))
        .unwrap();
        assert_eq!(front["views"], json!("front"));
        assert_eq!(front["bg"], json!("light"));

        // Missing --out and bogus --views are errors.
        assert!(run(&args(&["render", scene_path.to_str().unwrap()])).is_err());
        assert!(run(&args(&[
            "render",
            scene_path.to_str().unwrap(),
            "--out",
            png_path.to_str().unwrap(),
            "--views",
            "bogus",
        ]))
        .is_err());

        let _ = std::fs::remove_file(&scene_path);
        let _ = std::fs::remove_file(&png_path);
    }

    #[test]
    fn render_blueprint_with_param_override_and_view_aliases() {
        let blueprint_path = temp_path("render_blueprint", "json");
        std::fs::write(&blueprint_path, slider_blueprint()).unwrap();
        let png_small = temp_path("render_param_small", "png");
        let png_large = temp_path("render_param_large", "png");
        let png_4 = temp_path("render_param_4", "png");
        let png_3d = temp_path("render_param_3d", "png");

        let small = run(&args(&[
            "render",
            blueprint_path.to_str().unwrap(),
            "--out",
            png_small.to_str().unwrap(),
            "--param",
            "Width=2",
            "--view",
            "persp",
            "--mode",
            "shaded",
            "--width",
            "320",
            "--height",
            "240",
        ]))
        .unwrap();
        assert_eq!(small["ok"], json!(true));
        assert_eq!(small["command"], json!("render"));
        assert_eq!(small["views"], json!("perspective"));
        assert_eq!(small["mode"], json!("shaded"));
        assert_eq!(small["applied_params"].as_array().unwrap().len(), 1);
        assert_eq!(small["applied_params"][0]["node_id"], json!("width_slider"));

        let large = run(&args(&[
            "render",
            blueprint_path.to_str().unwrap(),
            "-o",
            png_large.to_str().unwrap(),
            "--param=Width=8",
            "--view",
            "quad",
            "--width",
            "320",
            "--height",
            "240",
        ]))
        .unwrap();
        assert_eq!(large["views"], json!("4view"));
        assert_eq!(large["mode"], json!("shaded"));

        let alias_4 = run(&args(&[
            "render",
            blueprint_path.to_str().unwrap(),
            "--out",
            png_4.to_str().unwrap(),
            "--param",
            "Width=3",
            "--view",
            "4",
            "--width",
            "320",
            "--height",
            "240",
        ]))
        .unwrap();
        assert_eq!(alias_4["views"], json!("4view"));

        let alias_3d = run(&args(&[
            "render",
            blueprint_path.to_str().unwrap(),
            "--out",
            png_3d.to_str().unwrap(),
            "--param",
            "Width=3",
            "--view",
            "3d",
            "--width",
            "320",
            "--height",
            "240",
        ]))
        .unwrap();
        assert_eq!(alias_3d["views"], json!("perspective"));

        let small_png = std::fs::read(&png_small).unwrap();
        let large_png = std::fs::read(&png_large).unwrap();
        assert_eq!(&small_png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&large_png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(
            small_png.len() > 1_000 && large_png.len() > 1_000,
            "rendered PNGs too small: {} / {} bytes",
            small_png.len(),
            large_png.len()
        );
        assert_ne!(
            small_png, large_png,
            "different --param values must produce visibly different PNGs"
        );

        for path in [&blueprint_path, &png_small, &png_large, &png_4, &png_3d] {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn normalize_view_aliases_and_render_param_errors() {
        assert_eq!(normalize_view_alias(" quad "), "4view");
        assert_eq!(normalize_view_alias("QUAD"), "4view");
        assert_eq!(normalize_view_alias("4"), "4view");
        assert_eq!(normalize_view_alias("persp"), "perspective");
        assert_eq!(normalize_view_alias("PERSP"), "perspective");
        assert_eq!(normalize_view_alias("3d"), "perspective");
        assert_eq!(normalize_view_alias("front"), "front");

        let scene_path = temp_path("render_param_scene", "json");
        let png_path = temp_path("render_param_err", "png");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.save(&scene_path).unwrap();

        // --param only applies to blueprint graphs, not SceneDoc JSON.
        assert!(run(&args(&[
            "render",
            scene_path.to_str().unwrap(),
            "--out",
            png_path.to_str().unwrap(),
            "--param",
            "Width=2",
        ]))
        .is_err());
        // Bogus --view and malformed --param are errors, not silently dropped.
        assert!(run(&args(&[
            "render",
            scene_path.to_str().unwrap(),
            "--out",
            png_path.to_str().unwrap(),
            "--view",
            "bogus",
        ]))
        .is_err());
        assert!(run(&args(&[
            "render",
            scene_path.to_str().unwrap(),
            "--out",
            png_path.to_str().unwrap(),
            "--param",
            "Width",
        ]))
        .is_err());

        let _ = std::fs::remove_file(&scene_path);
        let _ = std::fs::remove_file(&png_path);
    }

    #[test]
    fn animate_param_ramp_writes_gif_and_keyframes() {
        let blueprint_path = temp_path("animate_blueprint", "json");
        std::fs::write(&blueprint_path, slider_blueprint()).unwrap();
        let gif_path = temp_path("animate_demo", "gif");
        let keyframes = std::env::temp_dir().join(format!(
            "tomo_cli_main_animate_kf_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));

        let value = run(&args(&[
            "animate",
            blueprint_path.to_str().unwrap(),
            "--out",
            gif_path.to_str().unwrap(),
            "--param",
            "Width=2..5",
            "--orbit",
            "-30..330",
            "--elevation",
            "26",
            "--frames",
            "4",
            "--fps",
            "12",
            "--ping-pong",
            "--width",
            "240",
            "--height",
            "180",
            "--views",
            "perspective",
            "--bg",
            "dark",
            "--save-keyframes",
            keyframes.to_str().unwrap(),
            "--json",
        ]))
        .unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["command"], json!("animate"));
        assert_eq!(value["frames"], json!(4));
        assert_eq!(value["ping_pong"], json!(true));
        assert_eq!(value["param_ramps"].as_array().unwrap().len(), 1);

        let gif = std::fs::read(&gif_path).unwrap();
        assert_eq!(&gif[..6], b"GIF89a");
        assert_eq!(*gif.last().unwrap(), 0x3B);
        for name in ["frame_start.png", "frame_mid.png", "frame_end.png"] {
            let png = std::fs::read(keyframes.join(name)).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "{name}");
        }

        // Static orbit turntable on a SceneDoc also works (no --param).
        let scene_path = temp_path("animate_scene", "json");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 4 3 2").unwrap();
        doc.save(&scene_path).unwrap();
        let orbit_gif = temp_path("animate_orbit", "gif");
        let value = run(&args(&[
            "animate",
            scene_path.to_str().unwrap(),
            "--out",
            orbit_gif.to_str().unwrap(),
            "--frames",
            "4",
            "--width",
            "200",
            "--height",
            "150",
        ]))
        .unwrap();
        assert_eq!(value["orbit"], json!([0.0, 360.0]));
        assert_eq!(&std::fs::read(&orbit_gif).unwrap()[..6], b"GIF89a");

        // Missing --out, malformed ramps and bogus views are errors.
        assert!(run(&args(&["animate", blueprint_path.to_str().unwrap()])).is_err());
        assert!(run(&args(&[
            "animate",
            blueprint_path.to_str().unwrap(),
            "--out",
            gif_path.to_str().unwrap(),
            "--param",
            "Width=2",
        ]))
        .is_err());
        assert!(run(&args(&[
            "animate",
            blueprint_path.to_str().unwrap(),
            "--out",
            gif_path.to_str().unwrap(),
            "--views",
            "bogus",
        ]))
        .is_err());

        let _ = std::fs::remove_file(&blueprint_path);
        let _ = std::fs::remove_file(&gif_path);
        let _ = std::fs::remove_file(&scene_path);
        let _ = std::fs::remove_file(&orbit_gif);
        let _ = std::fs::remove_dir_all(&keyframes);
    }
}
