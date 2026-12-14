//! v2 keeps the placement outside the exact local B-Rep. No move, scale
//! or alternative body is accepted alongside a read or signed face edit.
use super::{load, same_body, Rejection, Request, UNIT};
use crate::brep::placement::{PlacementError, RigidPlacement};
use crate::brep::{Prism, PrismTopology};
use openrhino_geom::{Plane, TriMesh, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) const VERSION: u32 = 2;

/// Columns of the local-to-world basis. Only the origin has units (metres).
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Frame {
    origin: [f64; 3],
    x_axis: [f64; 3],
    y_axis: [f64; 3],
    z_axis: [f64; 3],
}

impl Frame {
    fn checked(&self) -> Result<RigidPlacement, Rejection> {
        let v = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
        Ok(RigidPlacement::try_from(Plane {
            origin: v(self.origin),
            x_axis: v(self.x_axis),
            y_axis: v(self.y_axis),
            normal: v(self.z_axis),
        })?)
    }
}

impl From<PlacementError> for Rejection {
    fn from(error: PlacementError) -> Self {
        match error {
            PlacementError::InvalidFrame => Self::InvalidPlacement,
            PlacementError::PrecisionLoss => Self::Kernel(crate::brep::PrismError::PrecisionLoss),
            PlacementError::Prism(e) => Self::Kernel(e),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::brep) struct Body {
    local: Prism,
    placement: Frame,
}

impl Body {
    pub(in crate::brep) fn migrate(
        self,
    ) -> Result<crate::brep::body::BrepBody, crate::brep::PrismError> {
        let placement = self
            .placement
            .checked()
            .map_err(|_| crate::brep::PrismError::InvalidShell)?;
        crate::brep::body::BrepBody::from_box(&self.local, placement)
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Command {
    CreateBox {
        shell_id: String,
        dims: [f64; 3],
        placement: Value,
    },
    Read {
        body: Value,
    },
    Translate {
        body: Value,
        delta: [f64; 3],
    },
    ResizeFace {
        body: Value,
        face_id: String,
        distance: f64,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Success {
    version: u32,
    unit: &'static str,
    ok: bool,
    body: Body,
    local_topology: PrismTopology,
    local_mesh: TriMesh,
    triangle_face_ids: Vec<String>,
}

pub(super) fn execute(input: &str) -> Result<Success, Rejection> {
    use Rejection::*;
    let req: Request<Command> = serde_json::from_str(input).map_err(|_| InvalidRequest)?;
    if req.unit != UNIT {
        return Err(UnsupportedUnit);
    }
    let (mut body, edit) = match req.command {
        Command::CreateBox {
            shell_id,
            dims,
            placement: raw,
        } => {
            // Read the original stream to catch duplicate keys. A positional
            // structure is not a named frame, even when Serde can decode it.
            #[derive(Deserialize)]
            struct Envelope {
                placement: Frame,
            }
            let Envelope { placement } =
                serde_json::from_str(input).map_err(|_| InvalidPlacement)?;
            if !same_body(
                &raw,
                &serde_json::to_value(&placement).map_err(|_| InvalidPlacement)?,
            ) {
                return Err(InvalidPlacement);
            }
            (
                Body {
                    local: Prism::create_box(&shell_id, dims)?,
                    placement,
                },
                None,
            )
        }
        Command::Read { body } => (load(input, body)?, None),
        Command::Translate {
            body,
            delta: [x, y, z],
        } => {
            let mut body: Body = load(input, body)?;
            let moved = body
                .placement
                .checked()?
                .translated(&body.local, Vec3::new(x, y, z))?;
            let p = moved.frame().origin;
            body.placement.origin = [p.x, p.y, p.z];
            (body, None)
        }
        Command::ResizeFace {
            body,
            face_id,
            distance,
        } => (load(input, body)?, Some((face_id, distance))),
    };
    let frame = body.placement.checked()?;
    if let Some((face_id, distance)) = edit {
        body.local = body.local.resize_face(&face_id, distance)?;
    }
    let display = frame.display(&body.local)?;
    Ok(Success {
        version: VERSION,
        unit: UNIT,
        ok: true,
        local_topology: body.local.topology()?,
        local_mesh: display.local_mesh,
        triangle_face_ids: display.triangle_face_ids,
        body,
    })
}
