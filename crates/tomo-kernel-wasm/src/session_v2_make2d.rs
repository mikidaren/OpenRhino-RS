//! Pinned and non-mutating Make2D query. Shares the exact same Rust code in
//! the native registry and the web worker, returning only drawing primitives or
//! a self-contained vector file (never a mesh or an editable scene surrogate).
#[path = "session_v2_make2d_sources.rs"]
mod sources;
use super::MAX_FILE;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use tomo_cad::{
    drafting_vector::{drawing_dxf_with_layers, drawing_svg_with_layers, drawing_pdf_with_layers},
    CadUnits,
};
use tomo_geom::{BoundingBox, Plane, Vec3};
use tomo_nurbs::brep::v2::{
    session::KernelSessionV2,
    workbench_drafting::{
        project_placed_scene_with_options, DrawingCamera, DrawingLayer, DrawingView,
    },
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Output {
    Drawing,
    Svg,
    Dxf,
    Pdf,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum View {
    Top,
    Bottom,
    Front,
    Back,
    Right,
    Left,
    Isometric,
    Perspective,
    Current,
    #[serde(rename = "4view")]
    Four,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Unit {
    Mm,
    Cm,
    M,
    Ft,
    In,
}
impl From<Unit> for CadUnits {
    fn from(u: Unit) -> Self {
        match u {
            Unit::Mm => Self::Millimeters,
            Unit::Cm => Self::Centimeters,
            Unit::M => Self::Meters,
            Unit::Ft => Self::Feet,
            Unit::In => Self::Inches,
        }
    }
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Projection {
    Parallel,
    Perspective,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Camera {
    eye: [f64; 3],
    target: [f64; 3],
    up: [f64; 3],
    projection: Projection,
    // A Make2D drawing is an uncropped drawing on a metric target plane.
    // Unlike raster capture its extent is not the device frustum.
    #[serde(default, rename = "fovYDegrees")]
    _fov_y_degrees: Option<f64>,
    #[serde(default, rename = "near")]
    _near: Option<f64>,
    #[serde(default, rename = "far")]
    _far: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    origin: [f64; 3],
    normal: [f64; 3],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    ids: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::session_v2) struct DrawingRequest {
    output: Output,
    view: View,
    camera: Option<Camera>,
    scope: Option<Scope>,
    section: Option<Section>,
    #[serde(default = "yes")]
    include_hidden: bool,
    #[serde(default)]
    include_tangents: bool,
    #[serde(default)]
    keep_source_layers: bool,
    unit: Unit,
    scale_denominator: f64,
}
fn yes() -> bool {
    true
}
fn v([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}
impl Camera {
    fn drawing(self, force_perspective: bool) -> Result<DrawingCamera, String> {
        let origin = v(self.target);
        let ray = v(self.eye) - origin;
        let toward_viewer = ray.normalize();
        let right = v(self.up).cross(toward_viewer).normalize();
        if right == Vec3::zero() {
            return Err("The camera eye, target and up do not define a view; orbit the viewport or choose Top.".into());
        }
        let up = toward_viewer.cross(right);
        Ok(DrawingCamera {
            origin,
            right,
            up,
            toward_viewer,
            focal_distance: (force_perspective
                || matches!(self.projection, Projection::Perspective))
            .then(|| ray.length()),
        })
    }
}
fn reverse(mut cam: DrawingCamera, flip_right: bool) -> DrawingCamera {
    if flip_right {
        cam.right = -cam.right;
    } else {
        cam.up = -cam.up;
    }
    cam.toward_viewer = -cam.toward_viewer;
    cam
}
fn cameras(
    view: View,
    camera: Option<Camera>,
    bounds: BoundingBox,
) -> Result<Vec<(&'static str, DrawingCamera)>, String> {
    let perspective = || -> Result<DrawingCamera, String> {
        if let Some(c) = camera {
            if matches!(c.projection, Projection::Perspective) {
                return c.drawing(true);
            }
        }
        let mut c = DrawingCamera::isometric();
        c.origin = bounds.center();
        c.focal_distance = Some((bounds.size().length() * 2.5).max(1.0));
        Ok(c)
    };
    Ok(match view {
        View::Top => vec![("top", DrawingCamera::top())],
        View::Front => vec![("front", DrawingCamera::front())],
        View::Right => vec![("right", DrawingCamera::right())],
        View::Isometric => vec![("isometric", DrawingCamera::isometric())],
        View::Bottom => vec![("bottom", reverse(DrawingCamera::top(), false))],
        View::Left => vec![("left", reverse(DrawingCamera::right(), true))],
        View::Back => vec![("back", reverse(DrawingCamera::front(), true))],
        View::Perspective => vec![("perspective", perspective()?)],
        View::Current => vec![(
            "current",
            camera
                .ok_or("The active viewport has no camera yet; activate a viewport or choose Top.")?
                .drawing(false)?,
        )],
        View::Four => vec![
            ("top", DrawingCamera::top()),
            ("front", DrawingCamera::front()),
            ("right", DrawingCamera::right()),
            ("perspective", perspective()?),
        ],
    })
}
pub(super) fn render(session: &KernelSessionV2, req: DrawingRequest) -> Result<Value, String> {
    if !(req.scale_denominator.is_finite() && req.scale_denominator > 0.) {
        return Err("Drawing scale must be positive; enter a scale such as 1:50.".into());
    }
    let scene = sources::resolve(session, req.scope.as_ref().map(|q| q.ids.as_slice()))?;
    let bodies: Vec<_> = scene
        .bodies
        .iter()
        .map(|(id, b, m)| (id.as_str(), *b, *m))
        .collect();
    let curves: Vec<_> = scene
        .curves
        .iter()
        .map(|(id, c, m)| (id.as_str(), *c, *m))
        .collect();
    let section = req
        .section
        .map(|p| {
            let normal = v(p.normal);
            if normal.normalize() == Vec3::zero() {
                Err(
                    "The section plane has no direction; select a valid clipping plane."
                        .to_string(),
                )
            } else {
                Ok(Plane::from_origin_normal(v(p.origin), normal))
            }
        })
        .transpose()?;
    let mut projection = vec![];
    let mut views = vec![];
    for (name, camera) in cameras(req.view, req.camera, scene.bounds)? {
        projection.push(json!({"view":name,"measurementPlane":if camera.focal_distance.is_some() {"cameraTargetPlane"} else {"orthographicProjection"},
            "originM":[camera.origin.x,camera.origin.y,camera.origin.z],"eyeDistanceM":camera.focal_distance}));
        let mut view = if bodies.is_empty() && curves.is_empty() {
            DrawingView {
                name: name.into(),
                strokes: vec![],
            }
        } else {
            project_placed_scene_with_options(
                name,
                camera,
                &bodies,
                &curves,
                section,
                req.include_tangents,
            )
            .map_err(|e| e.to_string())?
        };
        if !req.include_hidden {
            view.strokes.retain(|s| s.layer != DrawingLayer::Hidden);
        }
        views.push(view);
    }
    let summary = json!({"bodies":bodies.len(),"curves":curves.len(),"skipped":scene.skipped});
    let layers = if req.keep_source_layers {
        scene.source_layers
    } else {
        Default::default()
    };
    let (format, bytes) = match req.output {
        Output::Drawing => {
            let mut v = serde_json::to_value(&views).map_err(|e| e.to_string())?;
            if !layers.is_empty() {
                for view in v.as_array_mut().into_iter().flatten() {
                    for stroke in view["strokes"].as_array_mut().into_iter().flatten() {
                        if let Some(layer) = stroke["source"].as_str().and_then(|id| layers.get(id))
                        {
                            stroke["sourceLayer"] = json!(layer);
                        }
                    }
                }
            }
            return Ok(
                json!({"op":"export_exact","format":"make2d","views":v,"summary":summary,"projection":projection}),
            );
        }
        Output::Svg => (
            "svg",
            drawing_svg_with_layers(&views, req.scale_denominator, &layers),
        ),
        Output::Pdf => ("pdf", drawing_pdf_with_layers(&views,req.scale_denominator,&layers)),
        Output::Dxf => (
            "dxf",
            drawing_dxf_with_layers(&views, req.unit.into(), req.scale_denominator, &layers),
        ),
    };
    let bytes = bytes.map_err(|e| e.to_string())?.into_bytes();
    if bytes.len() > MAX_FILE {
        return Err("This drawing exceeds the 32 MiB download limit; export fewer views or a smaller selection.".into());
    }
    Ok(
        json!({"op":"export_exact","format":format,"byteLength":bytes.len(),"bytesBase64":STANDARD.encode(bytes),"summary":summary,"projection":projection}),
    )
}
