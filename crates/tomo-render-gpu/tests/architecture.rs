//! Offline native / browser reference frames. See tests/architecture/README.md.
#![cfg(not(target_arch = "wasm32"))]
#[path = "architecture/scenes.rs"]
mod scenes;
use scenes::*;
use std::{fs, path::Path, sync::atomic::AtomicBool, time::Instant};
use tomo_render_gpu::trace::{
    parallel::{workers, Pass},
    Still,
};

fn frame(s: &Still, spp: usize) -> Vec<u8> {
    let mut out = vec![0; 4 * WIDTH * HEIGHT];
    assert!(s.render_strips(
        Pass::Color { spp, denoise: true },
        workers(),
        &AtomicBool::new(false),
        |strip| {
            let start = 4 * WIDTH * strip.first;
            out[start..start + strip.bytes.len()].copy_from_slice(&strip.bytes);
        }
    ));
    out
}

#[test]
fn fixed_cameras_see_their_subjects() {
    for name in CASES {
        let mut m = scene(name);
        let still = m.still();
        let row = HEIGHT / 2;
        let original = still.strip(row, 1, 2, false);
        assert_eq!(original, still.strip(row, 1, 2, false), "{name}");
        match name {
            "night" => m.fixtures.clear(),
            "garden" => m.atlas.chunks_exact_mut(4).for_each(|v| v[3] = 255),
            "district" => {
                assert_eq!(m.placements.len(), 4 + 110 * 16);
                m.placements[2] = 1.;
                m.placements.truncate(20);
            }
            "curtain" => m.vertices.truncate(m.vertices.len() - 3 * 36 * 12),
            "living" | "museum" => m.vertices.truncate(36 * 12),
            _ => unreachable!(),
        }
        assert_ne!(original, m.still().strip(row, 1, 2, false), "{name}");
    }
}

fn dump(path: &Path, m: &Model) {
    for (key, values) in [
        ("geometry", &m.vertices),
        ("placements", &m.placements),
        ("camera", &m.camera),
        ("fixtures", &m.fixtures),
        ("tiles", &m.tiles),
    ] {
        let data: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        fs::write(path.join(key), data).unwrap();
    }
    fs::write(path.join("sky"), &m.sky).unwrap();
    fs::write(path.join("atlas"), &m.atlas).unwrap();
}

#[test]
#[ignore = "writes reference frames and measures native strip time in release mode"]
fn reference_frames() {
    let root = std::env::var("TOMO_FRAMES").unwrap_or_else(|_| "target/frames".into());
    let spp: usize = std::env::var("TOMO_SPP").map_or(16, |s| s.parse().unwrap());
    assert!(spp > 0);
    let mut summary =
        format!("case,width,height,spp,workers,build_us,render_us,mean_rgb,clipped_pixels\n");
    for name in CASES {
        let m = scene(name);
        let path = Path::new(&root).join(name);
        fs::create_dir_all(&path).unwrap();
        dump(&path, &m);
        let start = Instant::now();
        let s = m.still();
        let build = start.elapsed().as_micros();
        let start = Instant::now();
        let image = frame(&s, spp);
        let time = start.elapsed().as_micros();
        let pixels = image.chunks_exact(4);
        let clipped = pixels.clone().filter(|p| p[..3].contains(&255)).count();
        let sum: u64 = pixels
            .map(|p| p[..3].iter().map(|&v| v as u64).sum::<u64>())
            .sum();
        let mean = sum as f64 / (WIDTH * HEIGHT * 3) as f64;
        summary += &format!(
            "{name},{WIDTH},{HEIGHT},{spp},{},{build},{time},{mean:.3},{clipped}\n",
            workers()
        );
        fs::write(path.join("native.rgba"), image).unwrap();
    }
    println!("{summary}");
    fs::write(Path::new(&root).join("frames.csv"), summary).unwrap();
}
