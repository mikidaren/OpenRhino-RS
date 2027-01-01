//! A session owns one Still and a bounded binary output queue. No CAD state is borrowed.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{Manager, State, WebviewWindow};
use tomo_render_gpu::trace::{
    parallel::{workers, Pass},
    Still,
};

struct Packet<'a>(&'a [u8]);
type Result<T> = std::result::Result<T, &'static str>;

impl<'a> Packet<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (data, rest) = self
            .0
            .split_at_checked(n)
            .ok_or("Truncated render packet")?;
        self.0 = rest;
        Ok(data)
    }
    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn bytes(&mut self) -> Result<&'a [u8]> {
        let len = self.word()? as usize;
        self.take(len)
    }
    fn floats(&mut self) -> Result<Vec<f32>> {
        Ok(self
            .bytes()?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|x| f32::from_le_bytes(*x))
            .collect())
    }
}

struct Snapshot {
    vertices: Vec<f32>,
    placements: Vec<f32>,
    tiles: Vec<f32>,
    emission: Vec<f32>,
    atlas: Vec<u8>,
    base: usize,
    layers: Vec<u8>,
    settings: Vec<f32>,
}
struct Frame {
    snapshot: Option<Snapshot>,
    params: Vec<f32>,
    sky: Vec<u8>,
    stride: usize,
    grading: Vec<f32>,
    lights: Vec<f32>,
    spp: usize,
    transparent: bool,
    shadows_enabled: bool,
    denoise: bool,
    labels: Vec<u32>,
    far: f32,
    segments: Vec<f32>,
    stroke: f32,
}

impl Frame {
    // TR01, job ID, option bits, scalar fields, then length-prefixed little-endian arrays.
    fn read(bytes: &[u8]) -> Result<(u32, Self)> {
        let mut p = Packet(bytes);
        if p.take(4)? != b"TR01" {
            return Err("Unknown render packet");
        }
        let id = p.word()?;
        let flags = p.word()?;
        let spp = p.word()? as usize;
        let stride = p.word()? as usize;
        let far = f32::from_bits(p.word()?);
        let stroke = f32::from_bits(p.word()?);
        let params = p.floats()?;
        let grading = p.floats()?;
        let lights = p.floats()?;
        let sky = p.bytes()?.to_vec();
        let labels = p
            .bytes()?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|x| u32::from_le_bytes(*x))
            .collect();
        let segments = p.floats()?;
        let snapshot = if flags & 1 != 0 {
            Some(Snapshot {
                base: p.word()? as usize,
                vertices: p.floats()?,
                placements: p.floats()?,
                tiles: p.floats()?,
                emission: p.floats()?,
                atlas: p.bytes()?.to_vec(),
                layers: p.bytes()?.to_vec(),
                settings: p.floats()?,
            })
        } else {
            None
        };
        if !p.0.is_empty()
            || !matches!(params.len(), 30 | 34)
            || (params.len() == 34 && (params[32] < 1. || params[33] < 1.
                || params[30] < 0. || params[31] < 0.
                || params[30] + params[32] > params[21]
                || params[31] + params[33] > params[22]))
            || !matches!(grading.len(), 8 | 9)
            || stride == 0
            || ((snapshot.is_some() || !sky.is_empty()) && sky.len() < stride * 4)
        {
            return Err("Invalid render frame");
        }
        Ok((
            id,
            Self {
                snapshot,
                params,
                sky,
                stride,
                grading,
                lights,
                spp,
                transparent: flags & 2 != 0,
                shadows_enabled: flags & 8 == 0,
                denoise: flags & 4 != 0,
                labels,
                far,
                segments,
                stroke,
            },
        ))
    }
    fn render(
        self,
        cache: &mut Option<Still>,
        cancel: &AtomicBool,
        tx: &SyncSender<Vec<u8>>,
    ) -> bool {
        if let Some(s) = self.snapshot {
            *cache = None;
            let mut still = Still::placed(
                &s.vertices,
                self.sky,
                self.stride,
                &self.params,
                &s.placements,
            );
            still.textures(s.tiles, s.atlas, s.base);
            still.emission(s.emission);
            still.surface_detail(s.layers, s.settings);
            *cache = Some(still);
        } else if let Some(still) = cache {
            still.set_frame(&self.params, self.sky, self.stride);
        } else {
            return false;
        }
        let still = cache.as_mut().unwrap();
        still.grade(&self.grading);
        still.set_fixtures(&self.lights);
        still.set_transparent(self.transparent);
        still.set_shadows_enabled(self.shadows_enabled);
        let pass = if self.spp == 0 {
            Pass::Guides {
                ids: &self.labels,
                far: self.far,
            }
        } else {
            Pass::Color {
                spp: self.spp,
                denoise: self.denoise,
            }
        };
        if !still.render_strips(pass, workers(), cancel, |strip| {
            if tx
                .send(block(strip.first, strip.rows, &strip.bytes))
                .is_err()
            {
                cancel.store(true, Ordering::Relaxed);
            }
        }) {
            return false;
        }
        let lines = if self.stroke > 0. {
            still.linework(&self.segments, self.stroke)
        } else {
            vec![]
        };
        tx.send(block(0, 0, &lines)).is_ok()
    }
}

// A zero-row record terminates a frame and carries its optional linework mask.
fn block(first: usize, rows: usize, bytes: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(8 + bytes.len());
    raw.extend((first as u32).to_le_bytes());
    raw.extend((rows as u32).to_le_bytes());
    raw.extend(bytes);
    raw
}

type Output = Arc<Mutex<Receiver<Vec<u8>>>>;
struct Job {
    input: SyncSender<Frame>,
    output: Output,
    cancel: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Job {
    fn new() -> Self {
        let (input, frames) = sync_channel::<Frame>(1);
        let (tx, output) = sync_channel(2);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let mut cache = None;
            for frame in frames {
                if flag.load(Ordering::Relaxed) || !frame.render(&mut cache, &flag, &tx) {
                    break;
                }
            }
        });
        Self {
            input,
            output: Arc::new(Mutex::new(output)),
            cancel,
        }
    }
}
#[derive(Default)]
pub struct Jobs(Mutex<HashMap<u32, Job>>);
impl Jobs {
    fn start(&self, bytes: &[u8]) -> Result<()> {
        let (id, frame) = Frame::read(bytes)?;
        let mut active = self.0.lock().unwrap();
        if frame.snapshot.is_none() && !active.contains_key(&id) {
            return Err("Render snapshot expired");
        }
        let job = active.entry(id).or_insert_with(Job::new);
        if job.input.try_send(frame).is_err() {
            active.remove(&id);
            return Err("Render session unavailable");
        }
        Ok(())
    }
    fn output(&self, id: u32) -> Result<Output> {
        self.0
            .lock()
            .unwrap()
            .get(&id)
            .map(|j| j.output.clone())
            .ok_or("Render session closed")
    }
    fn close(&self, id: u32) {
        self.0.lock().unwrap().remove(&id);
    }
}
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
        window.state::<Jobs>().0.lock().unwrap().clear();
    }
}

#[tauri::command]
pub async fn render_science<R: tauri::Runtime>(
    window: WebviewWindow<R>,
    request: Request<'_>,
) -> std::result::Result<Response, String> {
    if window.label() != "main" {
        return Err("Main window required".into());
    }
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Binary science packet required".into());
    };
    let packet = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tomo_render_gpu::trace::science_packet::solve(&packet).map(Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn render_trace_start<R: tauri::Runtime>(
    window: WebviewWindow<R>,
    jobs: State<'_, Jobs>,
    request: Request<'_>,
) -> Result<()> {
    if window.label() != "main" {
        return Err("Main window required");
    }
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Binary render packet required");
    };
    jobs.start(bytes)
}
#[tauri::command]
pub async fn render_trace_next<R: tauri::Runtime>(
    window: WebviewWindow<R>,
    jobs: State<'_, Jobs>,
    id: u32,
) -> Result<Response> {
    if window.label() != "main" {
        return Err("Main window required");
    }
    let output = jobs.output(id)?;
    let result = tauri::async_runtime::spawn_blocking(move || output.lock().unwrap().recv()).await;
    match result {
        Ok(Ok(bytes)) => Ok(Response::new(bytes)),
        _ => {
            jobs.close(id);
            Err("Render stopped")
        }
    }
}
#[tauri::command]
pub fn render_trace_close<R: tauri::Runtime>(
    window: WebviewWindow<R>,
    jobs: State<'_, Jobs>,
    id: u32,
) {
    if window.label() == "main" {
        jobs.close(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn floats(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }
    fn array(packet: &mut Vec<u8>, bytes: &[u8]) {
        packet.extend((bytes.len() as u32).to_le_bytes());
        packet.extend(bytes);
    }
    fn request(upload: bool, spp: u32, shift: f32) -> Vec<u8> {
        let mut packet = b"TR01".to_vec();
        for word in [
            17,
            6 | u32::from(upload),
            spp,
            1,
            4f32.to_bits(),
            1f32.to_bits(),
        ] {
            packet.extend(word.to_le_bytes());
        }
        let params = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., shift, 0., 0., 1., 0., 0., -1., 1., 1.,
            11., 13., 0., 10., 0., 0., 1., 0., 1.,
        ];
        array(&mut packet, &floats(&params));
        array(&mut packet, &floats(&[1., 1., 1., 1., 1., 1., 0., 0.]));
        array(&mut packet, &[]);
        array(&mut packet, if upload { &[127, 100, 88, 255] } else { &[] });
        array(&mut packet, &0x123456u32.to_le_bytes());
        array(&mut packet, &floats(&[-1., 0., 0.5, 1., 0., 0.5]));
        if upload {
            packet.extend(0u32.to_le_bytes());
            let mut vertices = vec![];
            for (x, y) in [(-1., -1.), (1., -1.), (0., 1.)] {
                vertices.extend([x, y, 1., 0., 0., -1., 0.9, 0.7, 0.3, 1., 0., 0.5]);
            }
            array(&mut packet, &floats(&vertices));
            array(&mut packet, &[]);
            array(&mut packet, &floats(&[0.; 13]));
            for _ in 0..4 {
                array(&mut packet, &[])
            }
        }
        packet
    }
    fn read(jobs: &Jobs, stride: usize) -> Vec<u8> {
        let output = jobs.output(17).unwrap();
        let mut frame = vec![0; 13 * 11 * stride];
        let mut rows = 0;
        loop {
            let raw = output
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            let mut block = Packet(&raw);
            let first = block.word().unwrap() as usize;
            let count = block.word().unwrap() as usize;
            if count == 0 {
                assert_eq!(block.0.len(), 11 * 13);
                assert_eq!(rows, 13);
                return frame;
            }
            rows += count;
            frame[first * 11 * stride..(first + count) * 11 * stride].copy_from_slice(block.0);
        }
    }

    #[test]
    fn solar_shadow_flag_is_backward_compatible_for_upload_and_reused_frames() {
        for upload in [false, true] {
            let mut packet = request(upload, 4, 0.);
            assert!(Frame::read(&packet).unwrap().1.shadows_enabled);
            packet[8] |= 8;
            assert!(!Frame::read(&packet).unwrap().1.shadows_enabled);
            assert_eq!(Frame::read(&packet).unwrap().1.snapshot.is_some(), upload);
        }
    }

    #[test]
    fn binary_guides_and_reused_camera_equal_fresh_upload() {
        let jobs = Jobs::default();
        jobs.start(&request(true, 0, 0.)).unwrap();
        let guides = read(&jobs, 12);
        assert_eq!(&guides[71 * 12..71 * 12 + 3], &[0x12, 0x34, 0x56]);
        jobs.start(&request(false, 4, 0.)).unwrap();
        let original = read(&jobs, 4);
        jobs.start(&request(false, 4, 0.4)).unwrap();
        let shifted = read(&jobs, 4);
        assert_ne!(original, shifted);
        jobs.close(17);
        jobs.start(&request(true, 4, 0.4)).unwrap();
        assert_eq!(shifted, read(&jobs, 4));
        jobs.close(17);
        assert!(jobs.output(17).is_err());
    }

    #[test]
    fn region_reuses_uploaded_frame_and_sends_only_selected_pixels() {
        let jobs = Jobs::default();
        jobs.start(&request(true, 4, 0.)).unwrap();
        let full = read(&jobs, 4);
        let mut patch = request(false, 4, 0.);
        patch[28..32].copy_from_slice(&136u32.to_le_bytes());
        patch.splice(152..152, floats(&[3., 5., 4., 3.]));
        jobs.start(&patch).unwrap();
        let output = jobs.output(17).unwrap();
        let mut count = 0;
        loop {
            let bytes = output.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
            let mut block = Packet(&bytes);
            let y = block.word().unwrap() as usize;
            let rows = block.word().unwrap() as usize;
            if rows == 0 { break; }
            assert_eq!(block.0.len(), rows * 16);
            for (i,row) in block.0.chunks_exact(16).enumerate() {
                let start = ((5+y+i)*11+3)*4;
                assert_eq!(row, &full[start..start+16]);
                count += 1;
            }
        }
        assert_eq!(count, 3);
    }

    #[test]
    fn malformed_first_request_and_cancellation_do_not_retain_jobs() {
        let jobs = Jobs::default();
        let packet = request(true, 128, 0.);
        assert!(jobs.start(&packet[..packet.len() - 1]).is_err());
        assert!(jobs.start(&request(false, 4, 0.)).is_err());
        assert!(jobs.0.lock().unwrap().is_empty());
        jobs.start(&packet).unwrap();
        let flag = jobs.0.lock().unwrap()[&17].cancel.clone();
        jobs.close(17);
        assert!(flag.load(Ordering::Relaxed));
        assert!(jobs.output(17).is_err());
        jobs.start(&request(true, 4, 0.)).unwrap();
        assert_eq!(read(&jobs, 4)[71 * 4 + 3], 255);
        jobs.close(17);
    }
}
