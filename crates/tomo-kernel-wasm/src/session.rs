//! One isolated document generation. Only canonical BrepBody values persist.
//! Worker dispatch is FIFO; all methods are synchronous. There is at most one
//! active candidate. Its lease and each object's handle expire on restart.
use tomo_nurbs::brep::{body::BrepBody, PrismError};
use serde_json::json;
use std::collections::BTreeSet;
use uuid::Uuid;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

// Preserve the kernel's own rejection vocabulary without decoding geometry here.
fn code(error: PrismError) -> String {
    json!(error).as_str().unwrap_or("invalidBody").to_owned()
}

struct Slot {
    body: BrepBody,
    revision: u32,
}
struct Pending {
    slot: usize,
    lease: String,
    body: BrepBody,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct KernelSession {
    epoch: Uuid,
    slots: Vec<Slot>,
    pending: Option<Pending>,
}

impl KernelSession {
    fn handle(&self, i: usize) -> String {
        format!("{}:{}:{}", self.epoch, i, self.slots[i].revision)
    }
    fn check(&self, lease: &str) -> Result<&Pending, String> {
        self.pending
            .as_ref()
            .filter(|p| p.lease == lease)
            .ok_or_else(|| "staleLease".into())
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl KernelSession {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn open(snapshot: &str) -> Result<KernelSession, String> {
        // Borrow one raw slice per body. Validate the same named records as
        // body_command without materializing a second whole document tree.
        let records: Vec<&serde_json::value::RawValue> =
            serde_json::from_str(snapshot).map_err(|_| "invalidBody")?;
        let bodies = records
            .into_iter()
            .map(|record| BrepBody::from_archive_json(record.get()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "invalidBody")?;
        let mut seen = BTreeSet::new();
        for b in &bodies {
            if !seen.insert(b.shell_id()) {
                return Err("duplicateShell".into());
            }
        }
        Ok(Self {
            epoch: Uuid::new_v4(),
            slots: bodies
                .into_iter()
                .map(|body| Slot { body, revision: 0 })
                .collect(),
            pending: None,
        })
    }

    pub fn handles(&self) -> String {
        let rows: Vec<_> = self
            .slots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                json!({
                    "shellId":s.body.shell_id(),"handle":self.handle(i)
                })
            })
            .collect();
        json!(rows).to_string()
    }

    pub fn snapshot(&self) -> Result<String, String> {
        let bodies: Vec<_> = self.slots.iter().map(|s| &s.body).collect();
        serde_json::to_string(&bodies).map_err(|_| "invalidBody".into())
    }

    pub fn preview(&mut self, handle: &str, face: &str, distance: f64) -> Result<Preview, String> {
        // Every FIFO preview supersedes the last candidate, including a
        // rejected handle. Only a successful preview can issue a new lease.
        self.pending = None;
        let i = handle
            .split(':')
            .nth(1)
            .and_then(|id| id.parse::<usize>().ok())
            .filter(|&i| i < self.slots.len() && self.handle(i) == handle)
            .ok_or("staleHandle")?;
        let body = self.slots[i]
            .body
            .resize_face(face, distance)
            .map_err(code)?;
        let display = body.display().map_err(code)?;
        let lease = Uuid::new_v4().to_string();
        let meta = json!({"lease":lease,"handle":handle,"placement":display.placement,
            "volume":display.volume,"triangleFaceIds":display.triangle_face_ids})
        .to_string();
        let mesh = display.local_mesh;
        self.pending = Some(Pending {
            slot: i,
            body,
            lease,
        });
        Ok(Preview {
            meta,
            positions: mesh.positions.into_flattened(),
            normals: mesh.normals.into_flattened(),
            edges: mesh.edges.into_flattened(),
            indices: mesh.indices,
        })
    }

    pub fn cancel(&mut self, lease: &str) -> Result<(), String> {
        self.check(lease)?;
        self.pending = None;
        Ok(())
    }

    pub fn commit(&mut self, lease: &str) -> Result<String, String> {
        let p = self.check(lease)?;
        let i = p.slot;
        let next = self.slots[i]
            .revision
            .checked_add(1)
            .ok_or("revisionLimit")?;
        let handle = format!("{}:{}:{}", self.epoch, i, next);
        // Serialize the body directly so its canonical record order is preserved.
        let receipt = serde_json::to_string(&(handle, &p.body)).map_err(|_| "invalidBody")?;
        self.slots[i] = Slot {
            body: self.pending.take().ok_or("staleLease")?.body,
            revision: next,
        };
        Ok(receipt)
    }
}

// WASM linear memory is not transferred; wasm-bindgen copies each owned
// vector once into JS. The Worker transfers those buffers, not JSON arrays.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Preview {
    meta: String,
    positions: Vec<f32>,
    normals: Vec<f32>,
    indices: Vec<u32>,
    edges: Vec<f32>,
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Preview {
    pub fn metadata(&self) -> String {
        self.meta.clone()
    }
    pub fn positions(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.positions)
    }
    pub fn normals(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.normals)
    }
    pub fn indices(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.indices)
    }
    pub fn edges(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.edges)
    }
}
