//! Kinetic animation: pure-Rust GIF89a encoder + blueprint/camera animator.
//!
//! `openrhino animate <input> --out <demo.gif>` renders a sequence of frames
//! into an animated GIF with no external dependencies:
//! - With `--param key=start..end` ramps on a Blueprint JSON input, every
//!   frame re-evaluates the graph with the interpolated slider/parameter
//!   values (a "kinetic ramp"), optionally ping-ponging `0 -> 1 -> 0`.
//! - Without param ramps (static OBJ/STEP/SceneDoc/blueprint), the same
//!   meshes are rendered from an orbiting perspective camera (a turntable).
//!
//! The GIF writer uses a fixed 256-color global table (a uniform 6x7x6 RGB
//! cube plus four exact neutral entries for the dark/light viewport
//! backgrounds, so backgrounds map with zero banding) and a standard
//! variable-width LSB-first LZW stream that auto-clears at code 4096.

use std::collections::HashMap;
use std::path::Path;

use openrhino_blueprint::BlueprintGraph;
use openrhino_geom::TriMesh;
use serde_json::{json, Value};

use crate::render::{encode_png, normalize_views, render_image_orbit, Bg};
use crate::scene::{apply_param_overrides, eval_blueprint_graph, load_any, CliResult};

// ---------------------------------------------------------------------------
// Range / param-ramp parsing
// ---------------------------------------------------------------------------

/// Parse a `start..end` range such as `0..1` or `-30..330`.
pub fn parse_range(raw: &str) -> CliResult<(f64, f64)> {
    let (start_text, end_text) = raw
        .trim()
        .split_once("..")
        .ok_or_else(|| format!("expected a 'start..end' range, got '{raw}'"))?;
    let start_text = start_text.trim();
    let end_text = end_text.trim();
    if start_text.is_empty() || end_text.is_empty() {
        return Err(format!("expected a 'start..end' range, got '{raw}'"));
    }
    let start: f64 = start_text
        .parse()
        .map_err(|_| format!("range start '{start_text}' is not a number in '{raw}'"))?;
    let end: f64 = end_text
        .parse()
        .map_err(|_| format!("range end '{end_text}' is not a number in '{raw}'"))?;
    if !start.is_finite() || !end.is_finite() {
        return Err(format!("range bounds must be finite, got '{raw}'"));
    }
    Ok((start, end))
}

/// Parse a `--param key=start..end` ramp such as `kinetic_t=0.0..1.0`.
/// The key may contain dots (the `<node>.<param>` override form).
pub fn parse_param_ramp(raw: &str) -> CliResult<(String, f64, f64)> {
    let (key, range_text) = raw
        .trim()
        .split_once('=')
        .ok_or_else(|| format!("--param '{raw}': expected key=start..end"))?;
    let key = key.trim();
    if key.is_empty() {
        return Err(format!("--param '{raw}': expected key=start..end"));
    }
    let (start, end) = parse_range(range_text)
        .map_err(|e| format!("--param '{raw}': {e}"))?;
    Ok((key.to_string(), start, end))
}

fn format_param_value(value: f64) -> String {
    // Rust's Display for f64 round-trips through the float/int override
    // parsers (1.0 -> "1", 0.25 -> "0.25").
    format!("{value}")
}

// ---------------------------------------------------------------------------
// GIF89a encoder (fixed 256-color global table + LZW)
// ---------------------------------------------------------------------------

/// Neutral entries appended after the 6x7x6 cube (indices 252..=255) so the
/// exact dark/light Rhino viewport backgrounds (and mid-gray / white) are
/// represented losslessly.
const GIF_NEUTRALS: [[u8; 3]; 4] = [
    [27, 29, 34],
    [238, 239, 242],
    [128, 128, 128],
    [255, 255, 255],
];

fn gif_palette() -> [[u8; 3]; 256] {
    let mut palette = [[0u8; 3]; 256];
    let mut index = 0usize;
    for ri in 0..6u32 {
        for gi in 0..7u32 {
            for bi in 0..6u32 {
                palette[index] = [
                    (ri * 51) as u8,
                    ((gi * 255 + 3) / 6) as u8,
                    (bi * 51) as u8,
                ];
                index += 1;
            }
        }
    }
    for (offset, color) in GIF_NEUTRALS.iter().enumerate() {
        palette[252 + offset] = *color;
    }
    palette
}

fn palette_index(px: [u8; 3]) -> u8 {
    for (offset, color) in GIF_NEUTRALS.iter().enumerate() {
        if px == *color {
            return (252 + offset) as u8;
        }
    }
    let ri = ((u32::from(px[0]) * 5 + 127) / 255).min(5) as usize;
    let gi = ((u32::from(px[1]) * 6 + 127) / 255).min(6) as usize;
    let bi = ((u32::from(px[2]) * 5 + 127) / 255).min(5) as usize;
    ((ri * 7 + gi) * 6 + bi) as u8
}

/// LSB-first bit packer for the GIF LZW stream.
struct BitWriter {
    bytes: Vec<u8>,
    acc: u32,
    nbits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self { bytes: Vec::new(), acc: 0, nbits: 0 }
    }

    fn write(&mut self, code: u32, size: u32) {
        self.acc |= code << self.nbits;
        self.nbits += size;
        while self.nbits >= 8 {
            self.bytes.push((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.nbits -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.nbits > 0 {
            self.bytes.push((self.acc & 0xFF) as u8);
        }
        self.bytes
    }
}

const GIF_CLEAR: u32 = 256;
const GIF_EOI: u32 = 257;
const GIF_FIRST_FREE: u32 = 258;
const GIF_MAX_CODE: u32 = 4096;

/// Variable-width LZW-compresses palette indices (min code size 8). The
/// dictionary maps `(prefix_code, next_index)` to a code, so no string
/// copies are needed. Code width grows (9 -> 12 bits) exactly when the
/// next assignable code passes the current width's range — the encoder,
/// being one code ahead of the decoder, widens when
/// `next_code > (1 << code_size)` after assigning — and the dictionary
/// auto-clears (emitting a clear code at the current width) before it
/// would overflow 4096.
fn lzw_encode(indices: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    let mut dict: HashMap<(u32, u8), u32> = HashMap::new();
    let mut next_code = GIF_FIRST_FREE;
    let mut code_size: u32 = 9;

    writer.write(GIF_CLEAR, code_size);
    if indices.is_empty() {
        writer.write(GIF_EOI, code_size);
        return writer.finish();
    }

    let mut w = u32::from(indices[0]);
    for &k in &indices[1..] {
        if let Some(&code) = dict.get(&(w, k)) {
            w = code;
            continue;
        }
        writer.write(w, code_size);
        if next_code < GIF_MAX_CODE {
            dict.insert((w, k), next_code);
            next_code += 1;
            if next_code > (1u32 << code_size) && code_size < 12 {
                code_size += 1;
            }
        } else {
            writer.write(GIF_CLEAR, code_size);
            dict.clear();
            next_code = GIF_FIRST_FREE;
            code_size = 9;
        }
        w = u32::from(k);
    }
    writer.write(w, code_size);
    writer.write(GIF_EOI, code_size);
    writer.finish()
}

/// Encodes RGB frames as an animated GIF89a with an infinite NETSCAPE2.0
/// loop. `delay_cs` is the per-frame delay in hundredths of a second.
pub fn encode_gif(width: u16, height: u16, frames: &[Vec<[u8; 3]>], delay_cs: u16) -> Vec<u8> {
    let palette = gif_palette();
    let mut gif: Vec<u8> = Vec::new();
    // Header
    gif.extend_from_slice(b"GIF89a");
    // Logical Screen Descriptor: GCT present, 8-bit color resolution,
    // 256-entry global color table (packed 0xF7), background index 0.
    gif.extend_from_slice(&width.to_le_bytes());
    gif.extend_from_slice(&height.to_le_bytes());
    gif.extend_from_slice(&[0xF7, 0, 0]);
    for color in &palette {
        gif.extend_from_slice(color);
    }
    // NETSCAPE2.0 application extension: loop count 0 = forever.
    gif.extend_from_slice(&[0x21, 0xFF, 0x0B]);
    gif.extend_from_slice(b"NETSCAPE2.0");
    gif.extend_from_slice(&[0x03, 0x01, 0x00, 0x00, 0x00]);

    let pixel_count = usize::from(width) * usize::from(height);
    for frame in frames {
        // Graphic Control Extension
        gif.extend_from_slice(&[
            0x21, 0xF9, 0x04, 0x00,
            (delay_cs & 0xFF) as u8,
            (delay_cs >> 8) as u8,
            0x00, 0x00,
        ]);
        // Image Descriptor (full frame, no local table, not interlaced)
        gif.push(0x2C);
        gif.extend_from_slice(&0u16.to_le_bytes());
        gif.extend_from_slice(&0u16.to_le_bytes());
        gif.extend_from_slice(&width.to_le_bytes());
        gif.extend_from_slice(&height.to_le_bytes());
        gif.push(0x00);
        // Image data: min code size 8, then <=255-byte sub-blocks.
        let indices: Vec<u8> = (0..pixel_count)
            .map(|i| palette_index(frame.get(i).copied().unwrap_or([0, 0, 0])))
            .collect();
        let packed = lzw_encode(&indices);
        gif.push(8);
        for chunk in packed.chunks(255) {
            gif.push(chunk.len() as u8);
            gif.extend_from_slice(chunk);
        }
        gif.push(0x00);
    }
    gif.push(0x3B);
    gif
}

// ---------------------------------------------------------------------------
// Blueprint loading for per-frame re-evaluation
// ---------------------------------------------------------------------------

fn blueprint_graph_from_value(value: &Value) -> CliResult<BlueprintGraph> {
    if let Value::Object(map) = value {
        if map.contains_key("nodes") {
            return serde_json::from_value(value.clone())
                .map_err(|e| format!("failed to parse blueprint graph: {e}"));
        }
        for key in ["graph", "blueprint"] {
            if let Some(inner) = map.get(key) {
                return blueprint_graph_from_value(inner);
            }
        }
    }
    Err("input JSON is not a blueprint graph (no 'nodes' key)".to_string())
}

fn load_blueprint_graph(path: &Path) -> CliResult<BlueprintGraph> {
    let is_json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !is_json {
        return Err(format!(
            "--param ramps only apply to blueprint JSON inputs; got {}",
            path.display()
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse JSON {}: {e}", path.display()))?;
    blueprint_graph_from_value(&value).map_err(|e| {
        format!(
            "--param ramps only apply to blueprint JSON inputs ({}): {e}",
            path.display()
        )
    })
}

fn ensure_parent(path: &Path) -> CliResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("failed to create directory {}: {e}", parent.display())
            })?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Animator
// ---------------------------------------------------------------------------

enum AnimSource {
    Static(Vec<TriMesh>),
    Blueprint(BlueprintGraph),
}

/// Renders an animated GIF from `input`.
///
/// With `param_ramps` non-empty, `input` must be a Blueprint JSON file and
/// each frame re-evaluates the graph with every ramped parameter
/// interpolated between its start/end values. Without ramps the input is
/// loaded once (any `load_any` format) and a camera orbit turntable is
/// rendered. The orbit azimuth range defaults to a fixed `-38°` when
/// ramping parameters, or a full `0°..360°` turntable otherwise;
/// `ping_pong` eases the interpolation parameter `0 -> 1 -> 0` via
/// `0.5 - 0.5*cos(2*pi*t)` for seamless breathing loops. When
/// `save_keyframes` is given, `frame_start.png`, `frame_mid.png` and
/// `frame_end.png` are written there for visual QA.
#[allow(clippy::too_many_arguments)]
pub fn animate_blueprint(
    input: &Path,
    param_ramps: &[(String, f64, f64)],
    orbit: Option<(f64, f64)>,
    elevation_deg: f64,
    frames: usize,
    fps: u32,
    ping_pong: bool,
    width: u32,
    height: u32,
    views: &str,
    bg: Bg,
    out: &Path,
    save_keyframes: Option<&Path>,
    freecad_cmd: Option<&str>,
) -> CliResult<Value> {
    let frame_count = frames.clamp(2, 180);
    let fps = fps.clamp(1, 50);
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!(
            "invalid animation size {width}x{height}; expected 1..=8192 per side"
        ));
    }
    if !elevation_deg.is_finite() {
        return Err(format!("--elevation must be finite, got {elevation_deg}"));
    }
    for (key, start, end) in param_ramps {
        if !start.is_finite() || !end.is_finite() {
            return Err(format!("--param '{key}': ramp bounds must be finite"));
        }
    }
    let mode = normalize_views(views)?;
    let (orbit_start, orbit_end) = orbit.unwrap_or_else(|| {
        if param_ramps.is_empty() {
            (0.0, 360.0)
        } else {
            (-38.0, -38.0)
        }
    });
    if !orbit_start.is_finite() || !orbit_end.is_finite() {
        return Err("orbit bounds must be finite".to_string());
    }

    let source = if param_ramps.is_empty() {
        AnimSource::Static(load_any(input, freecad_cmd)?.meshes)
    } else {
        AnimSource::Blueprint(load_blueprint_graph(input)?)
    };

    let mut rendered: Vec<Vec<[u8; 3]>> = Vec::with_capacity(frame_count);
    for i in 0..frame_count {
        let t = if frame_count <= 1 {
            0.0
        } else {
            i as f64 / (frame_count - 1) as f64
        };
        let u = if ping_pong {
            0.5 - 0.5 * (2.0 * std::f64::consts::PI * t).cos()
        } else {
            t
        };
        let azimuth = orbit_start + (orbit_end - orbit_start) * u;
        let owned: Vec<TriMesh>;
        let meshes: &[TriMesh] = match &source {
            AnimSource::Static(meshes) => meshes,
            AnimSource::Blueprint(graph) => {
                let mut graph = graph.clone();
                let overrides: Vec<(String, String)> = param_ramps
                    .iter()
                    .map(|(key, start, end)| {
                        (key.clone(), format_param_value(start + (end - start) * u))
                    })
                    .collect();
                apply_param_overrides(&mut graph, &overrides)?;
                owned = eval_blueprint_graph(&graph)?.meshes;
                &owned
            }
        };
        rendered.push(render_image_orbit(
            meshes,
            width,
            height,
            &mode,
            bg,
            azimuth,
            elevation_deg,
        ));
    }

    let delay_cs = ((100 / fps) as u16).max(2);
    let gif_width = u16::try_from(width).unwrap_or(u16::MAX);
    let gif_height = u16::try_from(height).unwrap_or(u16::MAX);
    let gif = encode_gif(gif_width, gif_height, &rendered, delay_cs);

    let mut keyframe_paths: Vec<String> = Vec::new();
    if let Some(dir) = save_keyframes {
        std::fs::create_dir_all(dir).map_err(|e| {
            format!("failed to create keyframes directory {}: {e}", dir.display())
        })?;
        let picks = [
            ("frame_start.png", 0usize),
            ("frame_mid.png", frame_count / 2),
            ("frame_end.png", frame_count - 1),
        ];
        for (name, index) in picks {
            let path = dir.join(name);
            let png = encode_png(width, height, &rendered[index]);
            std::fs::write(&path, &png).map_err(|e| {
                format!("failed to write keyframe {}: {e}", path.display())
            })?;
            keyframe_paths.push(path.display().to_string());
        }
    }

    ensure_parent(out)?;
    std::fs::write(out, &gif)
        .map_err(|e| format!("failed to write {}: {e}", out.display()))?;

    let ramp_values: Vec<Value> = param_ramps
        .iter()
        .map(|(key, start, end)| json!({"key": key, "start": start, "end": end}))
        .collect();
    Ok(json!({
        "ok": true,
        "command": "animate",
        "input": input.display().to_string(),
        "output": out.display().to_string(),
        "frames": frame_count,
        "fps": fps,
        "delay_cs": delay_cs,
        "width": width,
        "height": height,
        "bytes": gif.len(),
        "views": mode,
        "bg": bg.name(),
        "orbit": [orbit_start, orbit_end],
        "elevation": elevation_deg,
        "ping_pong": ping_pong,
        "keyframes": keyframe_paths,
        "param_ramps": ramp_values,
    }))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_path(name: &str, extension: &str) -> std::path::PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_cli_animate_{}_{}_{}.{}",
            std::process::id(),
            name,
            n,
            extension
        ))
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_cli_animate_{}_{}_{}",
            std::process::id(),
            name,
            n
        ))
    }

    fn height_blueprint() -> String {
        r#"{
          "version": "1.0", "name": "animate-test", "description": "",
          "nodes": [
            {"id":"height_slider","kind":"input.float_slider","position":[0,0],
             "label":"Height",
             "params":{"value":{"kind":"Float","value":1.0},
                       "min":{"kind":"Float","value":0.0},
                       "max":{"kind":"Float","value":10.0}}},
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"width":{"kind":"Float","value":2.0},
                       "depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":1.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w1","from_node":"height_slider","from_pin":"value",
             "to_node":"box","to_pin":"height"},
            {"id":"w2","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#
        .to_string()
    }

    #[test]
    fn gif89a_magic_netscape_loop_and_trailer() {
        let frames = vec![
            vec![[27, 29, 34]; 64],
            vec![[238, 239, 242]; 64],
            vec![[180, 90, 40]; 64],
        ];
        let gif = encode_gif(8, 8, &frames, 8);
        assert_eq!(&gif[..6], b"GIF89a");
        assert_eq!(u16::from_le_bytes(gif[6..8].try_into().unwrap()), 8);
        assert_eq!(u16::from_le_bytes(gif[8..10].try_into().unwrap()), 8);
        // Global color table: 768 bytes right after the 7-byte LSD.
        assert_eq!(&gif[13..16], &[0, 0, 0]);
        let netscape = gif
            .windows(b"NETSCAPE2.0".len())
            .position(|w| w == b"NETSCAPE2.0")
            .expect("NETSCAPE2.0 application extension");
        assert_eq!(gif[netscape - 3], 0x21);
        assert_eq!(gif[netscape - 2], 0xFF);
        assert_eq!(gif[netscape - 1], 0x0B);
        // Infinite loop count 0x0000 after sub-block header (3, 1).
        assert_eq!(&gif[netscape + 11..netscape + 13], &[0x03, 0x01]);
        assert_eq!(&gif[netscape + 13..netscape + 15], &[0x00, 0x00]);
        assert_eq!(*gif.last().unwrap(), 0x3B);
        assert!(gif.len() > 800, "multi-frame GIF too small: {} bytes", gif.len());
        // Exact neutral backgrounds land on their dedicated palette entries:
        // color-table bytes for indices 252/253 are the two backgrounds.
        assert_eq!(&gif[13 + 252 * 3..13 + 253 * 3], &[27, 29, 34]);
        assert_eq!(&gif[13 + 253 * 3..13 + 254 * 3], &[238, 239, 242]);
    }

    #[test]
    fn animate_blueprint_param_ramp_changes_pixels_across_frames() {
        let blueprint_path = temp_path("height_blueprint", "json");
        std::fs::write(&blueprint_path, height_blueprint()).unwrap();
        let gif_path = temp_path("demo", "gif");
        let keyframes = temp_dir("keyframes");

        let value = animate_blueprint(
            &blueprint_path,
            &[("Height".to_string(), 1.0, 6.0)],
            Some((-38.0, -38.0)),
            26.0,
            4,
            12,
            false,
            320,
            240,
            "perspective",
            Bg::Dark,
            &gif_path,
            Some(&keyframes),
            None,
        )
        .unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["command"], json!("animate"));
        assert_eq!(value["frames"], json!(4));
        assert_eq!(value["fps"], json!(12));
        assert_eq!(value["width"], json!(320));
        assert_eq!(value["height"], json!(240));
        assert_eq!(value["param_ramps"].as_array().unwrap().len(), 1);
        assert_eq!(value["param_ramps"][0]["key"], json!("Height"));
        assert_eq!(value["keyframes"].as_array().unwrap().len(), 3);

        let gif = std::fs::read(&gif_path).unwrap();
        assert_eq!(&gif[..6], b"GIF89a");
        assert_eq!(*gif.last().unwrap(), 0x3B);
        assert_eq!(value["bytes"], json!(gif.len()));
        assert!(gif.len() > 1000, "GIF too small: {} bytes", gif.len());

        // All three keyframes are real PNGs, and start/end differ.
        let start_png = std::fs::read(keyframes.join("frame_start.png")).unwrap();
        let mid_png = std::fs::read(keyframes.join("frame_mid.png")).unwrap();
        let end_png = std::fs::read(keyframes.join("frame_end.png")).unwrap();
        for png in [&start_png, &mid_png, &end_png] {
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        }
        assert_ne!(start_png, end_png, "height ramp must change the pixels");

        // Measurable pixel difference between the height=1 and height=6
        // evaluations rendered at the same fixed orbit angle.
        let graph = load_blueprint_graph(&blueprint_path).unwrap();
        let render_at = |h: f64| {
            let mut g = graph.clone();
            apply_param_overrides(&mut g, &[("Height".to_string(), format_param_value(h))])
                .unwrap();
            let doc = eval_blueprint_graph(&g).unwrap();
            render_image_orbit(&doc.meshes, 320, 240, "perspective", Bg::Dark, -38.0, 26.0)
        };
        let first = render_at(1.0);
        let last = render_at(6.0);
        let differing = first
            .iter()
            .zip(last.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(differing > 500, "height 1..6 ramp changed only {differing} pixels");

        let _ = std::fs::remove_file(&blueprint_path);
        let _ = std::fs::remove_file(&gif_path);
        let _ = std::fs::remove_dir_all(&keyframes);
    }

    #[test]
    fn parse_range_valid_and_invalid() {
        assert_eq!(parse_range("0..1").unwrap(), (0.0, 1.0));
        assert_eq!(parse_range("-30..330").unwrap(), (-30.0, 330.0));
        assert_eq!(parse_range(" 2.5 .. 7.5 ").unwrap(), (2.5, 7.5));
        assert_eq!(
            parse_param_ramp("kinetic_t=0.0..1.0").unwrap(),
            ("kinetic_t".to_string(), 0.0, 1.0)
        );
        assert_eq!(
            parse_param_ramp("box.height=1..6").unwrap(),
            ("box.height".to_string(), 1.0, 6.0)
        );

        for bad in ["", "1", "1..", "..2", "a..b", "1..2..3", "nan..1", "1..inf", ".."] {
            assert!(parse_range(bad).is_err(), "expected '{bad}' to be rejected");
        }
        for bad in ["", "noequals", "=0..1", "k=", "k=1", "k=a..b"] {
            assert!(
                parse_param_ramp(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
    }
}
