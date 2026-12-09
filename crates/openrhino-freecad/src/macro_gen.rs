//! Embedded live-sync macro and headless FreeCAD Python script generators.

use crate::{detect_freecad, BooleanOp, FreeCadError};
use std::path::{Path, PathBuf};

/// The exact macro shipped with this repository, embedded at compile time.
pub fn live_sync_macro_source() -> &'static str {
    include_str!("../../../freecad/OpenRhinoLiveSync.FCMacro")
}

/// Write the `OpenRhinoLiveSync.FCMacro` into the given (or detected) FreeCAD
/// macro directory and return the path of the written file.
pub fn install_live_sync_macro(custom_macro_dir: Option<&str>) -> Result<PathBuf, FreeCadError> {
    const FILE_NAME: &str = "OpenRhinoLiveSync.FCMacro";

    let dir = match custom_macro_dir.map(str::trim).filter(|s| !s.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => detect_freecad(None)
            .macro_dir
            .map(PathBuf::from)
            .ok_or_else(|| {
                FreeCadError::NotInstalled(
                    "could not determine the FreeCAD macro directory; pass an explicit path"
                        .to_string(),
                )
            })?,
    };

    std::fs::create_dir_all(&dir)?;
    let target = dir.join(FILE_NAME);
    std::fs::write(&target, live_sync_macro_source())?;
    Ok(target)
}

/// Escape a path for safe inclusion inside a Python string literal.
///
/// Windows backslashes are converted to forward slashes, which Python accepts
/// for all Windows paths, and quotes/backslashes are escaped defensively.
fn py_quote(path: &Path) -> String {
    let normalized = path.to_string_lossy().replace('\\', "/");
    let escaped = normalized
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("\"{}\"", escaped)
}

/// Generate a headless FreeCAD script that imports a CAD file and tessellates
/// it to an OBJ mesh via `MeshPart`.
pub fn script_import_to_obj(input_path: &Path, output_obj_path: &Path) -> String {
    let src = py_quote(input_path);
    let dst = py_quote(output_obj_path);
    format!(
        "import FreeCAD, Part, Mesh, MeshPart\n\
doc = FreeCAD.newDocument(\"OpenRhinoImport\")\n\
obj = doc.addObject(\"Part::Feature\", \"Imported\")\n\
shape = Part.Shape()\n\
shape.read({src})\n\
obj.Shape = shape\n\
doc.recompute()\n\
mesh = MeshPart.meshFromShape(Shape=shape, LinearDeflection=0.1, AngularDeflection=0.5, Relative=False)\n\
mesh.write({dst})\n",
        src = src,
        dst = dst,
    )
}

/// Generate a headless FreeCAD script that runs an exact B-Rep boolean between
/// two STEP files and exports the result to both OBJ (mesh) and STEP.
pub fn script_boolean_op(
    op: BooleanOp,
    step_a: &Path,
    step_b: &Path,
    out_obj: &Path,
    out_step: &Path,
) -> String {
    let a = py_quote(step_a);
    let b = py_quote(step_b);
    let obj = py_quote(out_obj);
    let step = py_quote(out_step);
    let method = match op {
        BooleanOp::Union => "fuse",
        BooleanOp::Difference => "cut",
        BooleanOp::Intersection => "common",
    };
    format!(
        "import FreeCAD, Part, Mesh, MeshPart\n\
def _load(path, name):\n\
    doc = FreeCAD.newDocument(name)\n\
    shape = Part.Shape()\n\
    shape.read(path)\n\
    return shape\n\
sa = _load({a}, \"ShapeA\")\n\
sb = _load({b}, \"ShapeB\")\n\
result = sa.{method}(sb)\n\
result = result.removeSplitter()\n\
result.exportStep({step})\n\
mesh = MeshPart.meshFromShape(Shape=result, LinearDeflection=0.1, AngularDeflection=0.5, Relative=False)\n\
mesh.write({obj})\n",
        a = a,
        b = b,
        method = method,
        step = step,
        obj = obj,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn unique_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "openrhino_freecad_macro_{}_{}_{}",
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
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn macro_source_is_embedded_complete() {
        let source = live_sync_macro_source();
        assert!(source.contains("OpenRhino_LiveSync"));
        assert!(source.contains("live_sync.step"));
        assert!(source.contains("OpenRhinoLiveWatcher"));
        assert!(source.contains("QtCore.QTimer"));
    }

    #[test]
    fn install_macro_creates_nested_directories() {
        let root = unique_dir();
        let nested = root.join("a").join("b").join("Macro");

        let written = install_live_sync_macro(Some(nested.to_str().unwrap())).unwrap();

        assert_eq!(written, nested.join("OpenRhinoLiveSync.FCMacro"));
        assert_eq!(
            std::fs::read_to_string(&written).unwrap(),
            live_sync_macro_source()
        );

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn import_script_escapes_windows_backslashes() {
        let script = script_import_to_obj(
            Path::new(r"C:\Users\miki\my model.step"),
            Path::new(r"C:\TEMP\out.obj"),
        );
        assert!(script.contains("\"C:/Users/miki/my model.step\""));
        assert!(script.contains("\"C:/TEMP/out.obj\""));
        assert!(!script.contains("\\Users"));
        assert!(script.contains("mesh.write"));
        // `Part.Shape()` / `Part::Feature` below require the Part import.
        assert!(script.contains("import FreeCAD, Part, Mesh, MeshPart"));
        assert!(script.contains("Part.Shape()"));
    }

    #[test]
    fn boolean_scripts_call_correct_freecad_methods() {
        let obj = Path::new("out.obj");
        let step = Path::new("out.step");
        let a = Path::new("a.step");
        let b = Path::new("b.step");

        let union = script_boolean_op(BooleanOp::Union, a, b, obj, step);
        let difference = script_boolean_op(BooleanOp::Difference, a, b, obj, step);
        let intersection = script_boolean_op(BooleanOp::Intersection, a, b, obj, step);

        assert!(union.contains("sa.fuse(sb)"));
        assert!(difference.contains("sa.cut(sb)"));
        assert!(intersection.contains("sa.common(sb)"));
        for script in [&union, &difference, &intersection] {
            assert!(script.contains("import FreeCAD, Part, Mesh, MeshPart"));
            assert!(script.contains("Part.Shape()"));
            assert!(script.contains("exportStep"));
            assert!(script.contains("MeshPart.meshFromShape"));
        }
    }

    #[test]
    fn py_quote_escapes_quotes() {
        assert_eq!(py_quote(Path::new(r#"a"b.step"#)), r#""a\"b.step""#);
    }
}
