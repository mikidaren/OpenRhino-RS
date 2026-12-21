//! Pure-Rust ASCII DXF (AutoCAD R2000 / AC1015) exporter for TOMO3D scenes.

use std::collections::BTreeSet;
use std::fmt::Display;

use crate::aci::rgb_to_aci;
use crate::model::{CadExportOptions, CadSceneCurve, CadSceneLayer, CadSceneMesh, CadSceneText};

/// Minimal group-code/value writer that builds a DXF file line by line.
struct DxfWriter {
    out: String,
    // Some for scene-generation; None means preserve already encoded DXF tags.
    scene_ascii: Option<bool>,
}

impl DxfWriter {
    fn new() -> Self {
        Self {
            out: String::new(),
            scene_ascii: None,
        }
    }

    /// Emit one DXF group code followed by its value on the next line.
    fn pair<V: Display>(&mut self, code: i32, value: V) {
        self.out.push_str(&code.to_string());
        self.out.push('\n');
        let value = value.to_string();
        if let Some(ascii) = self
            .scene_ascii
            .filter(|_| matches!(code, 1 | 2 | 3 | 6 | 8))
        {
            // Legacy ANSI drawings spell non-ASCII text using DXF escapes.
            // Physical control characters can never inject a second tag.
            for c in value.chars() {
                if (ascii && !c.is_ascii()) || c.is_control() {
                    for n in c.encode_utf16(&mut [0; 2]) {
                        self.out.push_str(&format!("\\U+{n:04X}"));
                    }
                } else {
                    self.out.push(c);
                }
            }
        } else {
            self.out.push_str(&value);
        }
        self.out.push('\n');
    }

    fn finish(self) -> String {
        self.out
    }
}

/// Apply the export origin offset and unit scale to a scene point.
fn transform_point(p: [f64; 3], opts: &CadExportOptions) -> [f64; 3] {
    let scale = if opts.unit_scale.is_finite() && opts.unit_scale > 0.0 {
        opts.unit_scale
    } else {
        1.0
    };
    [
        (p[0] + opts.origin_offset[0]) * scale,
        (p[1] + opts.origin_offset[1]) * scale,
        (p[2] + opts.origin_offset[2]) * scale,
    ]
}

#[derive(Clone, Copy)]
struct LayerInfo {
    color: [u8; 3],
    visible: bool,
    locked: bool,
    frozen: bool,
}

impl Default for LayerInfo {
    fn default() -> Self {
        Self {
            color: [255, 255, 255],
            visible: true,
            locked: false,
            frozen: false,
        }
    }
}

/// Collect the ordered, deduplicated set of layer names referenced anywhere.
fn collect_layer_names(
    layers: &[CadSceneLayer],
    curves: &[CadSceneCurve],
    meshes: &[CadSceneMesh],
    texts: &[CadSceneText],
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    names.insert("0".to_string());
    for layer in layers {
        if !layer.name.is_empty() {
            names.insert(layer.name.clone());
        }
    }
    for curve in curves {
        if !curve.layer.is_empty() {
            names.insert(curve.layer.clone());
        }
    }
    for mesh in meshes {
        if !mesh.layer.is_empty() {
            names.insert(mesh.layer.clone());
        }
    }
    for text in texts {
        if !text.layer.is_empty() {
            names.insert(text.layer.clone());
        }
    }
    names
}

/// Resolve style information for a layer name, falling back to the first
/// entity that references it when no explicit layer record exists.
fn layer_info<'a>(
    name: &str,
    layers: &'a [CadSceneLayer],
    curves: &'a [CadSceneCurve],
    meshes: &'a [CadSceneMesh],
    texts: &'a [CadSceneText],
) -> LayerInfo {
    if let Some(layer) = layers.iter().find(|l| l.name == name) {
        return LayerInfo {
            color: layer.color,
            visible: layer.visible,
            locked: layer.locked,
            frozen: layer.frozen,
        };
    }
    if let Some(curve) = curves.iter().find(|c| c.layer == name) {
        return LayerInfo {
            color: curve.color,
            ..LayerInfo::default()
        };
    }
    if let Some(mesh) = meshes.iter().find(|m| m.layer == name) {
        return LayerInfo {
            color: mesh.color,
            ..LayerInfo::default()
        };
    }
    if let Some(text) = texts.iter().find(|t| t.layer == name) {
        return LayerInfo {
            color: text.color,
            ..LayerInfo::default()
        };
    }
    LayerInfo::default()
}

/// Export display-scene geometry as ASCII DXF. This compatibility API has
/// no error channel; new callers should use [`try_export_scene_to_dxf`].
/// A scene polyline is not an original analytic entity. Use
/// [`DxfExchangeDrawing`] for exact drawing edits and round trips.
pub fn export_scene_to_dxf(
    curves: &[CadSceneCurve],
    meshes: &[CadSceneMesh],
    texts: &[CadSceneText],
    layers: &[CadSceneLayer],
    opts: &CadExportOptions,
) -> String {
    let mut w = DxfWriter::new();
    let version = opts
        .acad_version
        .strip_prefix("AC")
        .and_then(|n| n.parse::<u16>().ok());
    w.scene_ascii = Some(!version.is_some_and(|v| v >= 1021));

    // --- HEADER -----------------------------------------------------------
    w.pair(0, "SECTION");
    w.pair(2, "HEADER");
    w.pair(9, "$ACADVER");
    w.pair(1, &opts.acad_version);
    w.pair(9, "$INSUNITS");
    w.pair(70, opts.units.to_insunits());
    w.pair(0, "ENDSEC");

    // --- TABLES -----------------------------------------------------------
    w.pair(0, "SECTION");
    w.pair(2, "TABLES");

    // LTYPE table: only the CONTINUOUS linetype is required.
    w.pair(0, "TABLE");
    w.pair(2, "LTYPE");
    w.pair(70, 1);
    w.pair(0, "LTYPE");
    w.pair(2, "CONTINUOUS");
    w.pair(70, 0);
    w.pair(3, "Solid line");
    w.pair(72, 65);
    w.pair(73, 0);
    w.pair(40, 0.0);
    w.pair(0, "ENDTAB");

    // LAYER table: "0" plus every declared and referenced layer, deduplicated.
    let layer_names = collect_layer_names(layers, curves, meshes, texts);
    w.pair(0, "TABLE");
    w.pair(2, "LAYER");
    w.pair(70, layer_names.len() as i32);
    for name in &layer_names {
        let info = layer_info(name, layers, curves, meshes, texts);
        let aci = rgb_to_aci(info.color);
        let color = if info.visible { aci } else { -aci };
        w.pair(0, "LAYER");
        w.pair(2, name);
        w.pair(70, i32::from(info.frozen) | (i32::from(info.locked) << 2));
        w.pair(62, color);
        w.pair(6, "CONTINUOUS");
    }
    w.pair(0, "ENDTAB");
    w.pair(0, "ENDSEC");

    // --- ENTITIES ---------------------------------------------------------
    w.pair(0, "SECTION");
    w.pair(2, "ENTITIES");

    // Curves.
    for curve in curves {
        if curve.points.len() < 2 {
            continue;
        }
        let pts: Vec<[f64; 3]> = curve
            .points
            .iter()
            .map(|&p| transform_point(p, opts))
            .collect();

        if pts.len() == 2 && !curve.closed {
            w.pair(0, "LINE");
            w.pair(8, &curve.layer);
            w.pair(10, pts[0][0]);
            w.pair(20, pts[0][1]);
            w.pair(30, pts[0][2]);
            w.pair(11, pts[1][0]);
            w.pair(21, pts[1][1]);
            w.pair(31, pts[1][2]);
        } else {
            let min_z = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
            let max_z = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);

            if max_z == min_z {
                // Planar in Z: lightweight polyline with an elevation.
                w.pair(0, "LWPOLYLINE");
                w.pair(100, "AcDbEntity");
                w.pair(8, &curve.layer);
                w.pair(100, "AcDbPolyline");
                w.pair(90, pts.len() as i32);
                w.pair(70, if curve.closed { 1 } else { 0 });
                w.pair(38, min_z);
                for p in &pts {
                    w.pair(10, p[0]);
                    w.pair(20, p[1]);
                }
            } else {
                // True 3D curve: POLYLINE with VERTEX/SEQEND sub-entities.
                w.pair(0, "POLYLINE");
                w.pair(100, "AcDbEntity");
                w.pair(8, &curve.layer);
                w.pair(100, "AcDb3dPolyline");
                w.pair(66, 1);
                w.pair(70, 8 | if curve.closed { 1 } else { 0 });
                for p in &pts {
                    w.pair(0, "VERTEX");
                    w.pair(100, "AcDbEntity");
                    w.pair(8, &curve.layer);
                    w.pair(100, "AcDbVertex");
                    w.pair(100, "AcDb3dPolylineVertex");
                    w.pair(70, 32);
                    w.pair(10, p[0]);
                    w.pair(20, p[1]);
                    w.pair(30, p[2]);
                }
                w.pair(0, "SEQEND");
                w.pair(8, &curve.layer);
            }
        }
    }

    // Meshes: one 3DFACE per triangular face.
    for mesh in meshes {
        for face in &mesh.faces {
            let [i0, i1, i2] = *face;
            if i0 >= mesh.vertices.len() || i1 >= mesh.vertices.len() || i2 >= mesh.vertices.len() {
                continue;
            }
            let a = transform_point(mesh.vertices[i0], opts);
            let b = transform_point(mesh.vertices[i1], opts);
            let c = transform_point(mesh.vertices[i2], opts);
            w.pair(0, "3DFACE");
            w.pair(8, &mesh.layer);
            w.pair(10, a[0]);
            w.pair(20, a[1]);
            w.pair(30, a[2]);
            w.pair(11, b[0]);
            w.pair(21, b[1]);
            w.pair(31, b[2]);
            w.pair(12, c[0]);
            w.pair(22, c[1]);
            w.pair(32, c[2]);
            // Fourth vertex repeats the third for a triangle.
            w.pair(13, c[0]);
            w.pair(23, c[1]);
            w.pair(33, c[2]);
        }
    }

    // Texts.
    for text in texts {
        let p = transform_point(text.position, opts);
        w.pair(0, "TEXT");
        w.pair(8, &text.layer);
        w.pair(10, p[0]);
        w.pair(20, p[1]);
        w.pair(30, p[2]);
        w.pair(
            40,
            text.height
                * if opts.unit_scale.is_finite() && opts.unit_scale > 0. {
                    opts.unit_scale
                } else {
                    1.
                },
        );
        w.pair(1, &text.text);
        w.pair(50, text.rotation_deg);
    }

    w.pair(0, "ENDSEC");
    w.pair(0, "EOF");

    w.finish()
}

/// Checked display-scene export. Reject malformed coordinates, invalid face
/// indices, invalid names/units and unrepresentable transforms *before* any
/// DXF is returned. This does not infer analytic conics from sampled points.
pub fn try_export_scene_to_dxf(
    curves: &[CadSceneCurve],
    meshes: &[CadSceneMesh],
    texts: &[CadSceneText],
    layers: &[CadSceneLayer],
    opts: &CadExportOptions,
) -> Result<String, crate::model::CadError> {
    use crate::model::CadError::InvalidDxf;
    if !matches!(
        opts.acad_version.as_str(),
        "AC1015" | "AC1018" | "AC1021" | "AC1024" | "AC1027" | "AC1032"
    ) {
        return Err(InvalidDxf("unsupported output DXF version".into()));
    }
    if !opts.unit_scale.is_finite()
        || opts.unit_scale <= 0.
        || !opts.origin_offset.iter().all(|v| v.is_finite())
    {
        return Err(InvalidDxf("invalid scene units or origin".into()));
    }
    let name_ok = |s: &str| !s.is_empty() && !s.chars().any(char::is_control);
    let point_ok = |p: [f64; 3]| {
        p.iter().all(|v| v.is_finite()) && transform_point(p, opts).iter().all(|v| v.is_finite())
    };
    if layers.iter().any(|l| !name_ok(&l.name)) {
        return Err(InvalidDxf("invalid scene layer".into()));
    }
    for c in curves {
        if !name_ok(&c.layer) || c.points.len() < 2 || !c.points.iter().all(|p| point_ok(*p)) {
            return Err(InvalidDxf(format!("invalid scene polyline: {}", c.id)));
        }
    }
    for m in meshes {
        if !name_ok(&m.layer)
            || !m.vertices.iter().all(|p| point_ok(*p))
            || m.faces
                .iter()
                .any(|f| f.iter().any(|&i| i >= m.vertices.len()))
        {
            return Err(InvalidDxf(format!("invalid scene mesh: {}", m.id)));
        }
    }
    for t in texts {
        if !name_ok(&t.layer)
            || !point_ok(t.position)
            || !t.rotation_deg.is_finite()
            || !(t.height > 0. && (t.height * opts.unit_scale).is_finite())
            || t.text.chars().any(char::is_control)
        {
            return Err(InvalidDxf(format!(
                "invalid single-line scene TEXT: {}",
                t.id
            )));
        }
    }
    Ok(export_scene_to_dxf(curves, meshes, texts, layers, opts))
}

mod exchange;
pub use exchange::{export_drawing_to_dxf, DxfAuthoredCurve, DxfExchangeDrawing};
