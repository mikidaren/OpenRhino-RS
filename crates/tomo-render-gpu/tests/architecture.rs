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

#[test]
fn science_uses_instanced_district_and_garden_cutouts() {
    let district = scene("district");
    let mut labels = vec![2; district.vertices.len() / 36];
    labels[..12].fill(3);
    let still = district.still();
    let probes: Vec<_> = (0..33)
        .flat_map(|i| [i as f32 - 16., 0., 1.5, 0., 0., 1.])
        .collect();
    let start = Instant::now();
    let result = still
        .view_factors(&probes, &labels, 1024, workers())
        .unwrap();
    eprintln!(
        "district 110 instances, 33 x 2048 rays: {:?}",
        start.elapsed()
    );
    for r in result.chunks_exact(8) {
        assert!(r[0] > 0. && r[2] > 0. && r[7] > 0.);
        assert!((r[0] + r[2] - 1.).abs() < 1e-10);
    }
    let mut garden = scene("garden");
    let mut labels = vec![2; garden.vertices.len() / 36];
    labels.iter_mut().rev().take(2).for_each(|v| *v = 1);
    let eye = [0., -2., 1.5, 0., 1., 0.];
    let masked = garden.still().view_factors(&eye, &labels, 4096, 1).unwrap();
    garden.atlas.chunks_exact_mut(4).for_each(|px| px[3] = 255);
    let solid = garden.still().view_factors(&eye, &labels, 4096, 1).unwrap();
    assert!(masked[5] > 0. && masked[5] < solid[5]);
}

#[test]
fn shared_canopies_at_pedestrian_height() {
    use glam::{Mat4, Vec3};
    // 128 copies of a porous crown, each with 13,107 individually tilted leaf quads.
    let mut model = scene("district");
    let first = model.vertices.len() / 12;
    let mut state = 42u32;
    let mut rand = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.
    };
    for _ in 0..13107 {
        let z = 2. * rand() - 1.;
        let (s, c) = (std::f32::consts::TAU * rand()).sin_cos();
        let r = (1. - z * z).sqrt();
        let p = Vec3::Z * 3.5 + Vec3::new(r * c, r * s, z) * 1.4 * rand().cbrt();
        let u = Vec3::new(-s, c, 0.) * 0.08;
        let v = Vec3::new(c, s, rand() - 0.5) * 0.04;
        let n = u.cross(v).normalize();
        for a in [p, p + u, p + u + v, p, p + u + v, p + v] {
            model.vertices.extend(a.to_array());
            model.vertices.extend(n.to_array());
            model.vertices.extend([0.1, 0.6, 0.1, 1., 0., 0.8]);
        }
    }
    model.placements.extend([
        first as f32,
        (model.vertices.len() / 12 - first) as f32,
        128.,
        0.,
    ]);
    let mut probes = Vec::new();
    for i in 0..128 {
        let x = (i % 16) as f32 * 4. - 30.;
        let y = (i / 16) as f32 * 7. - 21.;
        model
            .placements
            .extend(Mat4::from_translation(Vec3::new(x, y, 0.)).to_cols_array());
        probes.extend([x, y, 1.5, 0., 0., 1.]);
    }
    let mut labels = vec![1; model.vertices.len() / 36];
    labels[..12].fill(3);
    labels[12..first / 3].fill(2);
    let start = Instant::now();
    let still = model.still();
    let build = start.elapsed();
    let start = Instant::now();
    let f = still
        .view_factors(&probes, &labels, 512, workers())
        .unwrap();
    eprintln!(
        "3355392 leaf + 2652 district triangles, {} workers, build {:?}, 131072 rays {:?}",
        workers(),
        build,
        start.elapsed()
    );
    for row in f.chunks_exact(8) {
        assert!(row[5] > 0. && row[6] > 0. && row[7] > 0.);
        assert!((row[4..].iter().sum::<f64>() - 1.).abs() < 1e-10);
    }
}
