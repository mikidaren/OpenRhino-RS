//! High-level FreeCAD bridge: live sync, CAD import, and exact booleans.
//!
//! Everything degrades gracefully when FreeCAD is not installed: geometry is
//! always written to a STEP file in [`sync_dir`] for the live-sync macro, OBJ
//! and basic STEP files import directly through `openrhino-geom`, and a
//! boolean `Union` falls back to a plain mesh merge (an exact B-Rep
//! `Difference`/`Intersection` genuinely requires FreeCAD).

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use openrhino_geom::{merge_meshes, Curve, TriMesh};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{detect_freecad, script_boolean_op, script_import_to_obj, BooleanOp, FreeCadError};

/// Outcome of a [`sync_to_freecad`] call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    /// True when the STEP file was written and, for a GUI launch, FreeCAD started.
    pub ok: bool,
    /// `"freecad_gui_launch"` when the FreeCAD GUI was spawned, else `"live_sync_step"`.
    pub method: String,
    /// Path of the written `live_sync.step` file (as a string).
    pub step_path: String,
    /// Human-readable explanation / instructions for the user.
    pub message: String,
    /// Captured stdout (empty for detached GUI launches).
    pub stdout: String,
    /// Captured stderr (export/spawn failures are reported here).
    pub stderr: String,
}

/// How long a headless FreeCADCmd script may run before it is killed.
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(120);

/// Directory used for live-sync STEP files and transient bridge files:
/// `%TEMP%\openrhino_rs`.
pub fn sync_dir() -> PathBuf {
    std::env::temp_dir().join("openrhino_rs")
}

/// File extension of `path`, lower-cased, or an empty string when there is none.
fn extension_lower(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Run a generated Python script with `FreeCADCmd.exe` and return its
/// `(stdout, stderr)`.
///
/// The script is written to a uniquely named temporary `.py` file first
/// (passing the script as a plain argument is how FreeCADCmd executes it)
/// and removed afterwards. A script still running after [`SCRIPT_TIMEOUT`]
/// is killed and reported as [`FreeCadError::ExecutionFailed`].
fn run_freecad_script(freecad_cmd: &str, script: &str) -> Result<(String, String), FreeCadError> {
    let dir = sync_dir();
    fs::create_dir_all(&dir)?;
    let script_path = dir.join(format!("openrhino_script_{}.py", Uuid::new_v4()));
    fs::write(&script_path, script)?;

    let mut child = match Command::new(freecad_cmd)
        .arg(&script_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            let _ = fs::remove_file(&script_path);
            return Err(FreeCadError::ExecutionFailed(format!(
                "failed to start FreeCADCmd ({freecad_cmd}): {e}"
            )));
        }
    };

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() > SCRIPT_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = fs::remove_file(&script_path);
                    return Err(FreeCadError::ExecutionFailed(format!(
                        "FreeCADCmd script timed out after {}s: {freecad_cmd}",
                        SCRIPT_TIMEOUT.as_secs()
                    )));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = fs::remove_file(&script_path);
                return Err(FreeCadError::ExecutionFailed(format!(
                    "failed while waiting for FreeCADCmd ({freecad_cmd}): {e}"
                )));
            }
        }
    };

    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(e) => {
            let _ = fs::remove_file(&script_path);
            return Err(FreeCadError::ExecutionFailed(format!(
                "failed to collect FreeCADCmd output ({freecad_cmd}): {e}"
            )));
        }
    };
    let _ = fs::remove_file(&script_path);

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !status.success() {
        return Err(FreeCadError::ExecutionFailed(format!(
            "FreeCADCmd exited with {status}:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        )));
    }
    Ok((stdout, stderr))
}

/// Convert `input_path` (STEP/IGES/BREP/FCStd) to a temporary OBJ with
/// FreeCADCmd and load it back as triangle meshes.
fn import_with_freecad(
    freecad_cmd: &str,
    input_path: &Path,
) -> Result<Vec<TriMesh>, FreeCadError> {
    let dir = sync_dir();
    fs::create_dir_all(&dir)?;
    let obj_path = dir.join(format!("openrhino_import_{}.obj", Uuid::new_v4()));

    let result = (|| -> Result<Vec<TriMesh>, FreeCadError> {
        let script = script_import_to_obj(input_path, &obj_path);
        let (stdout, stderr) = run_freecad_script(freecad_cmd, &script)?;
        if !obj_path.is_file() {
            return Err(FreeCadError::ExecutionFailed(format!(
                "FreeCADCmd finished but did not produce {} (importing {}).\nstdout:\n{stdout}\nstderr:\n{stderr}",
                obj_path.display(),
                input_path.display()
            )));
        }
        Ok(openrhino_geom::io::import_obj(&obj_path)?)
    })();

    let _ = fs::remove_file(&obj_path);
    result
}

/// Run an exact B-Rep boolean through FreeCADCmd: export both meshes to STEP,
/// apply `fuse`/`cut`/`common`, then tessellate the result back to meshes.
fn boolean_with_freecad(
    freecad_cmd: &str,
    op: BooleanOp,
    a: &TriMesh,
    b: &TriMesh,
) -> Result<TriMesh, FreeCadError> {
    let dir = sync_dir();
    fs::create_dir_all(&dir)?;
    let stem = format!("openrhino_boolean_{}", Uuid::new_v4());
    let step_a = dir.join(format!("{stem}_a.step"));
    let step_b = dir.join(format!("{stem}_b.step"));
    let out_obj = dir.join(format!("{stem}_out.obj"));
    let out_step = dir.join(format!("{stem}_out.step"));

    let result = (|| -> Result<TriMesh, FreeCadError> {
        openrhino_geom::io::export_step_ap214(std::slice::from_ref(a), &[], &step_a)?;
        openrhino_geom::io::export_step_ap214(std::slice::from_ref(b), &[], &step_b)?;
        let script = script_boolean_op(op, &step_a, &step_b, &out_obj, &out_step);
        let (stdout, stderr) = run_freecad_script(freecad_cmd, &script)?;
        if !out_obj.is_file() {
            return Err(FreeCadError::ExecutionFailed(format!(
                "FreeCADCmd finished but did not produce {} (boolean {op:?}).\nstdout:\n{stdout}\nstderr:\n{stderr}",
                out_obj.display()
            )));
        }
        let mut meshes = openrhino_geom::io::import_obj(&out_obj)?;
        if meshes.is_empty() {
            return Err(FreeCadError::ExecutionFailed(format!(
                "FreeCADCmd boolean {op:?} produced no mesh.\nstdout:\n{stdout}\nstderr:\n{stderr}"
            )));
        }
        if meshes.len() == 1 {
            Ok(meshes.remove(0))
        } else {
            Ok(merge_meshes(&meshes, &format!("Boolean{op:?}")))
        }
    })();

    for path in [&step_a, &step_b, &out_obj, &out_step] {
        let _ = fs::remove_file(path);
    }
    result
}

/// Write `meshes`/`curves` to `%TEMP%\openrhino_rs\live_sync.step` and either
/// launch the FreeCAD GUI on it or leave it for the live-sync macro.
///
/// When `launch_gui` is set and a FreeCAD GUI executable was detected, it is
/// spawned detached (the child handle is dropped, so FreeCAD keeps running
/// after this call returns) and the report's `method` is `"freecad_gui_launch"`.
/// Otherwise the method is `"live_sync_step"`: if the
/// `OpenRhinoLiveSync.FCMacro` watcher is running inside FreeCAD it
/// auto-reloads the STEP file within 1 second, and the file can also be
/// opened directly in FreeCAD at any time.
pub fn sync_to_freecad(
    meshes: &[TriMesh],
    curves: &[Curve],
    custom_path: Option<&str>,
    launch_gui: bool,
) -> SyncReport {
    let dir = sync_dir();
    let step_path = dir.join("live_sync.step");
    let step_path_str = step_path.to_string_lossy().into_owned();

    let make_report = |ok: bool, method: &str, message: String, stderr: String| SyncReport {
        ok,
        method: method.to_string(),
        step_path: step_path_str.clone(),
        message,
        stdout: String::new(),
        stderr,
    };

    if let Err(e) = fs::create_dir_all(&dir) {
        return make_report(
            false,
            "live_sync_step",
            format!("Could not create sync directory {}: {e}", dir.display()),
            e.to_string(),
        );
    }
    if let Err(e) = openrhino_geom::io::export_step_ap214(meshes, curves, &step_path) {
        return make_report(
            false,
            "live_sync_step",
            format!("Failed to write STEP file {}: {e}", step_path.display()),
            e.to_string(),
        );
    }

    let install = detect_freecad(custom_path);
    if launch_gui {
        if let Some(exe) = install.freecad_gui.as_deref() {
            // Detached spawn: dropping the Child handle does not terminate
            // FreeCAD; it keeps running with the STEP file open.
            return match Command::new(exe).arg(&step_path).spawn() {
                Ok(_child) => make_report(
                    true,
                    "freecad_gui_launch",
                    format!(
                        "Opened {} in FreeCAD GUI ({exe}).",
                        step_path.display()
                    ),
                    String::new(),
                ),
                Err(e) => make_report(
                    false,
                    "freecad_gui_launch",
                    format!(
                        "Wrote {} but could not launch FreeCAD GUI ({exe}): {e}. \
                         Open the STEP file directly in FreeCAD, or run the \
                         OpenRhinoLiveSync.FCMacro live-sync watcher inside FreeCAD.",
                        step_path.display()
                    ),
                    e.to_string(),
                ),
            };
        }
    }

    make_report(
        true,
        "live_sync_step",
        format!(
            "Wrote {}. The OpenRhinoLiveSync.FCMacro watcher in FreeCAD \
             auto-reloads this file within 1 second; otherwise open the STEP \
             file directly in FreeCAD.",
            step_path.display()
        ),
        String::new(),
    )
}

/// Import a CAD file as triangle meshes, using FreeCAD when available.
///
/// * `.obj` files always go straight through `openrhino_geom::io::import_obj`.
/// * When `FreeCADCmd.exe` is detected, any other format (STEP/IGES/BREP/
///   FCStd) is tessellated to a temporary OBJ by the generated headless
///   script and loaded back; a script failure is reported, not hidden.
/// * Without FreeCAD, `.step`/`.stp` fall back to
///   `openrhino_geom::io::import_step_basic` and every other format returns
///   [`FreeCadError::NotInstalled`].
pub fn import_via_freecad(
    input_path: &Path,
    custom_path: Option<&str>,
) -> Result<Vec<TriMesh>, FreeCadError> {
    let ext = extension_lower(input_path);
    if ext == "obj" {
        return Ok(openrhino_geom::io::import_obj(input_path)?);
    }

    let install = detect_freecad(custom_path);
    if let Some(cmd) = install.freecad_cmd.as_deref() {
        return import_with_freecad(cmd, input_path);
    }

    match ext.as_str() {
        "step" | "stp" => Ok(openrhino_geom::io::import_step_basic(input_path)?.0),
        _ => Err(FreeCadError::NotInstalled(format!(
            "FreeCAD is not installed and format {} cannot be imported directly; \
             install FreeCAD, or convert the file to STEP or OBJ first",
            if ext.is_empty() {
                "of this file".to_string()
            } else {
                format!("'.{ext}'")
            }
        ))),
    }
}

/// Run an exact B-Rep boolean (`Union`/`Difference`/`Intersection`) on two
/// meshes through FreeCADCmd.
///
/// Without FreeCAD, `Union` falls back to [`merge_meshes`] — a plain mesh
/// concatenation, not a geometric union — while `Difference` and
/// `Intersection` return [`FreeCadError::NotInstalled`], because no honest
/// mesh-only fallback exists for them.
pub fn boolean_via_freecad(
    op: BooleanOp,
    a: &TriMesh,
    b: &TriMesh,
    custom_path: Option<&str>,
) -> Result<TriMesh, FreeCadError> {
    let install = detect_freecad(custom_path);
    if let Some(cmd) = install.freecad_cmd.as_deref() {
        return boolean_with_freecad(cmd, op, a, b);
    }

    match op {
        BooleanOp::Union => Ok(merge_meshes(&[a.clone(), b.clone()], "BooleanUnion")),
        BooleanOp::Difference | BooleanOp::Intersection => {
            Err(FreeCadError::NotInstalled(format!(
                "FreeCAD is not installed; exact B-Rep {op:?} requires FreeCADCmd \
                 (a plain mesh merge would be geometrically wrong)"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::{make_box, Vec3};
    use std::sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    };

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    /// Serializes tests that write the shared `live_sync.step` file.
    static SYNC_LOCK: Mutex<()> = Mutex::new(());

    fn sync_lock() -> std::sync::MutexGuard<'static, ()> {
        SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn unique_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "openrhino_freecad_bridge_{}_{}_{}",
            std::process::id(),
            n,
            {
                use std::time::{SystemTime, UNIX_EPOCH};
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            }
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Create a fake install tree whose `bin/FreeCADCmd.exe` is a text file:
    /// detection finds it, executing it deterministically fails.
    fn fake_cmd_install() -> PathBuf {
        let root = unique_dir();
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("FreeCADCmd.exe"), b"not a real executable").unwrap();
        root
    }

    /// True when FreeCADCmd is detectable through an empty directory, i.e.
    /// the host really has FreeCAD installed. Fallback-route tests are only
    /// exercisable when this is false.
    fn freecad_cmd_detectable(empty_dir: &Path) -> bool {
        detect_freecad(Some(empty_dir.to_str().unwrap()))
            .freecad_cmd
            .is_some()
    }

    #[test]
    fn sync_dir_is_temp_openrhino_rs() {
        assert_eq!(sync_dir(), std::env::temp_dir().join("openrhino_rs"));
    }

    #[test]
    fn extension_lower_normalizes_case() {
        assert_eq!(extension_lower(Path::new("model.STEP")), "step");
        assert_eq!(extension_lower(Path::new("model.Obj")), "obj");
        assert_eq!(extension_lower(Path::new("model")), "");
        assert_eq!(extension_lower(Path::new("dir.with.dots/model")), "");
    }

    #[test]
    fn sync_report_serde_roundtrip() {
        let report = SyncReport {
            ok: true,
            method: "live_sync_step".to_string(),
            step_path: r"C:\TEMP\openrhino_rs\live_sync.step".to_string(),
            message: "Wrote it.".to_string(),
            stdout: String::new(),
            stderr: "some stderr".to_string(),
        };
        let json = serde_json::to_string(&report).unwrap();
        let parsed: SyncReport = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.ok, report.ok);
        assert_eq!(parsed.method, report.method);
        assert_eq!(parsed.step_path, report.step_path);
        assert_eq!(parsed.message, report.message);
        assert_eq!(parsed.stdout, report.stdout);
        assert_eq!(parsed.stderr, report.stderr);
    }

    #[test]
    fn sync_to_freecad_writes_valid_step_file() {
        let _guard = sync_lock();
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let curves = vec![Curve::line(Vec3::zero(), Vec3::new(1.0, 0.0, 0.0))];

        let report = sync_to_freecad(&meshes, &curves, None, false);

        assert!(report.ok, "sync failed: {} (stderr: {})", report.message, report.stderr);
        assert_eq!(report.method, "live_sync_step");
        assert_eq!(
            PathBuf::from(&report.step_path),
            sync_dir().join("live_sync.step")
        );
        assert!(report.message.contains("OpenRhinoLiveSync.FCMacro"));
        assert!(report.message.contains("auto-reload"));
        assert!(report.message.contains("1 second"));
        assert!(report.stderr.is_empty());

        let content = fs::read_to_string(&report.step_path).unwrap();
        assert!(!content.is_empty());
        assert!(
            content.contains("ISO-10303"),
            "live_sync.step is not a STEP file: {:?}",
            content.get(..200).unwrap_or(&content)
        );
        assert!(content.contains("CARTESIAN_POINT"));
    }

    #[test]
    fn sync_launch_gui_without_freecad_falls_back_to_live_sync() {
        let _guard = sync_lock();
        if detect_freecad(None).freecad_gui.is_some() {
            // A real GUI would be launched; do not pop windows from a test.
            return;
        }
        let meshes = vec![make_box(1.0, 1.0, 1.0, Vec3::zero())];
        let report = sync_to_freecad(&meshes, &[], None, true);
        assert!(report.ok, "sync failed: {}", report.message);
        assert_eq!(report.method, "live_sync_step");
    }

    #[test]
    fn sync_to_freecad_launch_gui_with_broken_exe_reports_failure() {
        let _guard = sync_lock();
        let root = unique_dir();
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("FreeCAD.exe"), b"not a real executable").unwrap();

        let meshes = vec![make_box(1.0, 1.0, 1.0, Vec3::zero())];
        let report = sync_to_freecad(&meshes, &[], Some(root.to_str().unwrap()), true);

        assert_eq!(report.method, "freecad_gui_launch");
        assert!(!report.ok);
        assert!(!report.stderr.is_empty());
        assert!(report.message.contains("could not launch"));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn import_obj_file_directly() {
        let root = unique_dir();
        let obj_path = root.join("triangle.obj");
        fs::write(
            &obj_path,
            "v 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 0.0\nf 1 2 3\n",
        )
        .unwrap();

        let meshes = import_via_freecad(&obj_path, None).unwrap();

        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].positions.len(), 3);
        assert_eq!(meshes[0].indices.len(), 3);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn import_step_fallback_when_freecad_not_detected() {
        let root = unique_dir();
        if freecad_cmd_detectable(&root) {
            fs::remove_dir_all(&root).unwrap();
            return;
        }

        let step_path = root.join("box.step");
        let meshes_in = vec![make_box(2.0, 2.0, 2.0, Vec3::zero())];
        openrhino_geom::io::export_step_ap214(&meshes_in, &[], &step_path).unwrap();

        let meshes = import_via_freecad(&step_path, Some(root.to_str().unwrap())).unwrap();

        assert!(!meshes.is_empty());
        assert!(meshes
            .iter()
            .any(|m| !m.positions.is_empty() && !m.indices.is_empty()));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn import_unknown_format_without_freecad_is_not_installed_error() {
        let root = unique_dir();
        if freecad_cmd_detectable(&root) {
            fs::remove_dir_all(&root).unwrap();
            return;
        }

        let weird = root.join("model.xyz");
        fs::write(&weird, b"definitely not a mesh").unwrap();

        let err = import_via_freecad(&weird, Some(root.to_str().unwrap())).unwrap_err();
        assert!(
            matches!(err, FreeCadError::NotInstalled(_)),
            "unexpected error: {err:?}"
        );
        assert!(err.to_string().contains(".xyz"));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn import_step_with_broken_freecad_cmd_fails_cleanly() {
        let root = fake_cmd_install();
        let step_path = root.join("model.step");
        fs::write(&step_path, b"not a step file").unwrap();

        let err = import_via_freecad(&step_path, Some(root.to_str().unwrap())).unwrap_err();
        assert!(
            matches!(
                err,
                FreeCadError::ExecutionFailed(_) | FreeCadError::Io(_)
            ),
            "unexpected error: {err:?}"
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn boolean_union_fallback_merges_meshes() {
        let root = unique_dir();
        if freecad_cmd_detectable(&root) {
            fs::remove_dir_all(&root).unwrap();
            return;
        }

        let a = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let b = make_box(1.0, 1.0, 1.0, Vec3::new(5.0, 0.0, 0.0));

        let merged =
            boolean_via_freecad(BooleanOp::Union, &a, &b, Some(root.to_str().unwrap())).unwrap();

        assert_eq!(
            merged.positions.len(),
            a.positions.len() + b.positions.len()
        );
        assert_eq!(merged.indices.len(), a.indices.len() + b.indices.len());
        assert_eq!(merged.name, "BooleanUnion");

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn boolean_difference_and_intersection_require_freecad() {
        let root = unique_dir();
        if freecad_cmd_detectable(&root) {
            fs::remove_dir_all(&root).unwrap();
            return;
        }

        let a = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let b = make_box(1.0, 1.0, 1.0, Vec3::zero());
        let custom = Some(root.to_str().unwrap());

        for op in [BooleanOp::Difference, BooleanOp::Intersection] {
            let err = boolean_via_freecad(op, &a, &b, custom).unwrap_err();
            assert!(
                matches!(err, FreeCadError::NotInstalled(_)),
                "unexpected error for {op:?}: {err:?}"
            );
        }

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn boolean_with_broken_freecad_cmd_fails_cleanly() {
        let root = fake_cmd_install();
        let a = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let b = make_box(1.0, 1.0, 1.0, Vec3::new(5.0, 0.0, 0.0));

        let err =
            boolean_via_freecad(BooleanOp::Union, &a, &b, Some(root.to_str().unwrap()))
                .unwrap_err();
        assert!(
            matches!(
                err,
                FreeCadError::ExecutionFailed(_) | FreeCadError::Io(_)
            ),
            "unexpected error: {err:?}"
        );

        fs::remove_dir_all(&root).unwrap();
    }
}
