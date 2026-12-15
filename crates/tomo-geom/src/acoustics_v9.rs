//! Architectural acoustics: Sabine/Eyring reverberation, auditorium
//! image-source ray tracing, concert-hall shell synthesis and suspended
//! acoustic canopy arrays (Wave Q-29A1).
//!
//! Every routine is deterministic: identical inputs produce identical
//! outputs, with no random sampling.

use crate::curve::Curve;
use crate::math::Vec3;
use crate::mesh::{colormap_turbo, colormap_viridis, HeatmapMetadata, TriMesh};

/// Speed of sound in air at 20 deg C (m/s).
const SPEED_OF_SOUND: f64 = 343.0;
/// Early/late split used by clarity C80 (s).
const EARLY_LIMIT_S: f64 = 0.080;
/// Per-octave-band absorption multipliers (125 Hz ... 4 kHz).
const BAND_ABSORPTION: [f64; 6] = [0.78, 0.88, 1.00, 1.06, 1.12, 1.18];
/// ISO 9613-1 air-absorption coefficients in 1/m (125 Hz ... 4 kHz).
const AIR_ABSORPTION: [f64; 6] = [0.0001, 0.0003, 0.0008, 0.0018, 0.0045, 0.0110];
/// Equivalent absorption area per seated listener (m^2).
const AUDIENCE_ABSORPTION: f64 = 0.48;

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

fn clamp_grid(value: usize, min: usize, max: usize, default: usize) -> usize {
    if value == 0 {
        default
    } else {
        value.clamp(min, max)
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// ISO 3382 target reverberation range `[lo, hi]` seconds per hall type:
/// 0 = Symphony, 1 = Chamber, 2 = Speech.
fn hall_range(code: i32) -> (f64, f64) {
    match code {
        1 => (1.3, 1.6),
        2 => (0.7, 1.0),
        _ => (1.8, 2.1),
    }
}

fn normalized_color(value: f64, min: f64, max: f64) -> f64 {
    if (max - min).abs() < 1e-9 {
        0.5
    } else {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    }
}

fn reflect_across(point: Vec3, plane_point: Vec3, normal: Vec3) -> Vec3 {
    let n = normal.normalize();
    point.sub(n.scale(2.0 * point.sub(plane_point).dot(n)))
}

/// Intersection of the segment `image -> target` with a plane, clamped to
/// the segment. Used to place image-source reflection points on surfaces.
fn plane_hit(image: Vec3, target: Vec3, plane_point: Vec3, normal: Vec3) -> Vec3 {
    let n = normal.normalize();
    let direction = target.sub(image);
    let denominator = direction.dot(n);
    if denominator.abs() < 1e-9 {
        return plane_point;
    }
    let t = plane_point.sub(image).dot(n) / denominator;
    image.add(direction.scale(t.clamp(0.0, 1.0)))
}

fn add_box(mesh: &mut TriMesh, min: Vec3, max: Vec3) {
    let (x0, y0, z0) = (min.x, min.y, min.z);
    let (x1, y1, z1) = (max.x, max.y, max.z);
    mesh.add_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x0, y1, z0),
    );
    mesh.add_quad(
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
    );
    mesh.add_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y0, z1),
        Vec3::new(x0, y0, z1),
    );
    mesh.add_quad(
        Vec3::new(x0, y1, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
    );
    mesh.add_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y1, z1),
        Vec3::new(x0, y0, z1),
    );
    mesh.add_quad(
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y1, z1),
        Vec3::new(x1, y0, z1),
    );
}

// ---------------------------------------------------------------------------
// 1. Sabine / Eyring reverberation time
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct SabineRt60Report {
    pub rt60_sabine_s: f64,
    pub rt60_eyring_s: f64,
    pub band_rt60_s: Vec<f64>,
    pub optimal_deviation_s: f64,
    pub iso3382_compliant: f64,
}

/// Sabine and Eyring RT60 plus six octave bands with ISO 9613-1 air
/// absorption and the ISO 3382 target deviation for the hall type.
pub fn compute_sabine_eyring_rt60(
    volume_m3: f64,
    surface_area_m2: f64,
    mean_absorption: f64,
    audience_count: usize,
    hall_type_code: i32,
) -> SabineRt60Report {
    let volume = finite_or(volume_m3, 15000.0).max(100.0);
    let surface = finite_or(surface_area_m2, 4200.0).max(100.0);
    let alpha = finite_or(mean_absorption, 0.22).clamp(0.04, 0.92);
    let audience = audience_count.min(10_000);
    let code = if (0..=2).contains(&hall_type_code) {
        hall_type_code
    } else {
        0
    };

    let a_sabine = (surface * alpha + audience as f64 * AUDIENCE_ABSORPTION).max(1.0);
    let alpha_eff = (a_sabine / surface).clamp(0.02, 0.95);
    let rt60_sabine_s = 0.161 * volume / a_sabine;
    let rt60_eyring_s = 0.161 * volume / (-surface * (1.0 - alpha_eff).ln());

    let mut band_rt60_s = Vec::with_capacity(6);
    for (multiplier, air_coefficient) in BAND_ABSORPTION.iter().zip(AIR_ABSORPTION.iter()) {
        let band_absorption = (surface * alpha * multiplier
            + audience as f64 * AUDIENCE_ABSORPTION)
            .max(1.0);
        let air_absorption = 4.0 * air_coefficient * volume;
        band_rt60_s.push(0.161 * volume / (band_absorption + air_absorption));
    }

    let (lo, hi) = hall_range(code);
    let mid = 0.5 * (lo + hi);
    let iso3382_compliant = if rt60_eyring_s >= lo && rt60_eyring_s <= hi {
        1.0
    } else {
        0.0
    };

    SabineRt60Report {
        rt60_sabine_s,
        rt60_eyring_s,
        band_rt60_s,
        optimal_deviation_s: (rt60_eyring_s - mid).abs(),
        iso3382_compliant,
    }
}

// ---------------------------------------------------------------------------
// 2. Auditorium image-source ray tracing
// ---------------------------------------------------------------------------

struct Reflector {
    image: Vec3,
    coeff: f64,
    plane: Vec3,
    normal: Vec3,
}

fn reflectors(source: Vec3, length: f64, width: f64, height: f64, tilt: f64) -> Vec<Reflector> {
    let ceiling_plane = Vec3::new(length / 2.0, 0.0, height);
    let ceiling_normal = Vec3::new(-tilt.tan(), 0.0, 1.0);
    let left_plane = Vec3::new(0.0, -width / 2.0, 0.0);
    let left_normal = Vec3::new(0.0, 1.0, 0.0);
    let right_plane = Vec3::new(0.0, width / 2.0, 0.0);
    let right_normal = Vec3::new(0.0, -1.0, 0.0);
    let rear_plane = Vec3::new(length, 0.0, 0.0);
    let rear_normal = Vec3::new(-1.0, 0.0, 0.0);

    let ceiling = reflect_across(source, ceiling_plane, ceiling_normal);
    let left = reflect_across(source, left_plane, left_normal);
    let right = reflect_across(source, right_plane, right_normal);
    let rear = reflect_across(source, rear_plane, rear_normal);
    let ceiling_left = reflect_across(ceiling, left_plane, left_normal);
    let ceiling_right = reflect_across(ceiling, right_plane, right_normal);

    vec![
        Reflector {
            image: ceiling,
            coeff: 0.55,
            plane: ceiling_plane,
            normal: ceiling_normal,
        },
        Reflector {
            image: left,
            coeff: 0.45,
            plane: left_plane,
            normal: left_normal,
        },
        Reflector {
            image: right,
            coeff: 0.45,
            plane: right_plane,
            normal: right_normal,
        },
        Reflector {
            image: rear,
            coeff: 0.40,
            plane: rear_plane,
            normal: rear_normal,
        },
        Reflector {
            image: ceiling_left,
            coeff: 0.55 * 0.45,
            plane: left_plane,
            normal: left_normal,
        },
        Reflector {
            image: ceiling_right,
            coeff: 0.55 * 0.45,
            plane: right_plane,
            normal: right_normal,
        },
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditoriumRaytraceReport {
    pub clarity_c80_db: Vec<f64>,
    pub mean_c80_db: f64,
    pub mean_sti: f64,
    pub early_energy_ratio: f64,
    pub heatmap_mesh: TriMesh,
    pub rays: Vec<Curve>,
}

/// Direct sound, first-order canopy/ceiling and wall reflections plus
/// second-order ceiling+side paths over a receiver grid; returns clarity
/// C80, an STI estimate, a Viridis heatmap and reflection rays.
pub fn compute_auditorium_raytrace(
    length: f64,
    width: f64,
    height: f64,
    cols: usize,
    rows: usize,
    canopy_tilt_deg: f64,
) -> AuditoriumRaytraceReport {
    let length = finite_or(length, 30.0).max(12.0);
    let width = finite_or(width, 20.0).max(6.0);
    let height = finite_or(height, 14.0).max(4.0);
    let tilt = finite_or(canopy_tilt_deg, 8.0).clamp(-35.0, 35.0).to_radians();
    let cols = clamp_grid(cols, 4, 28, 14);
    let rows = clamp_grid(rows, 4, 20, 10);

    let source = Vec3::new(4.0, 0.0, 2.2);
    let image_paths = reflectors(source, length, width, height, tilt);

    let mut clarity_c80_db = Vec::with_capacity(cols * rows);
    let mut points = Vec::with_capacity(cols * rows);
    let mut ratio_sum = 0.0;

    for i in 0..cols {
        for j in 0..rows {
            let x = lerp(8.0, length - 2.0, i as f64 / (cols - 1) as f64);
            let y = lerp(-width / 2.0 + 1.5, width / 2.0 - 1.5, j as f64 / (rows - 1) as f64);
            let receiver = Vec3::new(x, y, 1.25);
            points.push(receiver);

            let direct_distance = receiver.distance(source).max(0.1);
            let mut early = 1.0 / (direct_distance * direct_distance);
            let mut late = 1e-9;
            for path in &image_paths {
                let distance = receiver.distance(path.image).max(0.1);
                let energy = path.coeff / (distance * distance);
                if distance / SPEED_OF_SOUND <= EARLY_LIMIT_S {
                    early += energy;
                } else {
                    late += energy;
                }
            }
            // Diffuse reverberant tail: a small fraction of the total
            // reflected field arrives after the 80 ms early window.
            late += 0.05 * (early + late);
            ratio_sum += early / (early + late);
            clarity_c80_db.push((10.0 * (early / late).log10()).clamp(-15.0, 25.0));
        }
    }

    let count = clarity_c80_db.len() as f64;
    let mean_c80_db = clarity_c80_db.iter().sum::<f64>() / count;
    let mean_sti = (0.5 + 0.055 * mean_c80_db).clamp(0.15, 0.96);
    let early_energy_ratio = ratio_sum / count;

    let min_c80 = clarity_c80_db.iter().copied().fold(f64::INFINITY, f64::min);
    let max_c80 = clarity_c80_db
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let mut heatmap_mesh = TriMesh::new("Auditorium C80 Heatmap")
        .with_color([33, 145, 140])
        .with_heatmap_meta(HeatmapMetadata {
            title: "Acoustic Clarity C80".to_string(),
            unit: "dB".to_string(),
            min_value: min_c80,
            max_value: max_c80,
            palette: "viridis".to_string(),
        });
    for i in 0..cols - 1 {
        for j in 0..rows - 1 {
            let c00 = clarity_c80_db[i * rows + j];
            let c10 = clarity_c80_db[(i + 1) * rows + j];
            let c11 = clarity_c80_db[(i + 1) * rows + j + 1];
            let c01 = clarity_c80_db[i * rows + j + 1];
            let value = 0.25 * (c00 + c10 + c11 + c01);
            let rgb = colormap_viridis(normalized_color(value, min_c80, max_c80));
            heatmap_mesh.add_colored_quad(
                points[i * rows + j],
                points[(i + 1) * rows + j],
                points[(i + 1) * rows + j + 1],
                points[i * rows + j + 1],
                rgb,
            );
        }
    }

    let target = Vec3::new(lerp(8.0, length - 2.0, 0.5), 0.0, 1.25);
    let mut rays = Vec::with_capacity(12);
    rays.push(Curve::from_polyline(vec![source, target], false));
    for fraction in [0.25, 0.5, 0.75] {
        let aim = Vec3::new(lerp(8.0, length - 2.0, fraction), 0.0, 1.25);
        let hit = plane_hit(
            image_paths[0].image,
            aim,
            image_paths[0].plane,
            image_paths[0].normal,
        );
        rays.push(Curve::from_polyline(vec![source, hit, aim], false));
    }
    for fraction in [0.35, 0.7] {
        let aim = Vec3::new(lerp(8.0, length - 2.0, fraction), 0.0, 1.25);
        for index in [1usize, 2] {
            let hit = plane_hit(
                image_paths[index].image,
                aim,
                image_paths[index].plane,
                image_paths[index].normal,
            );
            rays.push(Curve::from_polyline(vec![source, hit, aim], false));
        }
    }
    for fraction in [-0.3, 0.3] {
        let aim = Vec3::new(length - 2.0, width * 0.5 * fraction, 1.25);
        let hit = plane_hit(
            image_paths[3].image,
            aim,
            image_paths[3].plane,
            image_paths[3].normal,
        );
        rays.push(Curve::from_polyline(vec![source, hit, aim], false));
    }
    for index in [4usize, 5] {
        let aim = Vec3::new(lerp(8.0, length - 2.0, 0.5), 0.0, 1.25);
        let hit = plane_hit(
            image_paths[index].image,
            aim,
            image_paths[index].plane,
            image_paths[index].normal,
        );
        rays.push(Curve::from_polyline(vec![source, hit, aim], false));
    }

    AuditoriumRaytraceReport {
        clarity_c80_db,
        mean_c80_db,
        mean_sti,
        early_energy_ratio,
        heatmap_mesh,
        rays,
    }
}

// ---------------------------------------------------------------------------
// 3. Concert hall shell synthesis
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ConcertHallResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub rays: Vec<Curve>,
    pub rt60_eyring_s: f64,
    pub mean_c80_db: f64,
    pub mean_sti: f64,
    pub seat_count: i64,
}

/// Timber stage, raked audience tiers, faceted diffuser ribs, rear
/// balcony and tilted canopy panels, coupled with the Sabine/Eyring and
/// ray-tracing solvers.
pub fn generate_concert_hall_shell(
    length: f64,
    width: f64,
    height: f64,
    rake_deg: f64,
    canopy_panels: usize,
    canopy_tilt_deg: f64,
) -> ConcertHallResult {
    let length = finite_or(length, 32.0).max(16.0);
    let width = finite_or(width, 22.0).max(8.0);
    let height = finite_or(height, 15.0).max(6.0);
    let rake = finite_or(rake_deg, 8.0).clamp(0.0, 30.0);
    let slope = rake.to_radians().tan();
    let panels = canopy_panels.clamp(1, 12);
    let canopy_tilt = finite_or(canopy_tilt_deg, 8.0).clamp(-35.0, 35.0);

    let mut mesh = TriMesh::new("Concert Hall Shell").with_color([188, 155, 108]);

    // Floor and timber stage.
    mesh.add_quad(
        Vec3::new(0.0, -width / 2.0, 0.0),
        Vec3::new(length, -width / 2.0, 0.0),
        Vec3::new(length, width / 2.0, 0.0),
        Vec3::new(0.0, width / 2.0, 0.0),
    );
    add_box(
        &mut mesh,
        Vec3::new(0.0, -width / 2.0, 0.0),
        Vec3::new(6.0, width / 2.0, 1.1),
    );

    // Raked audience tiers.
    let tier_count = 8usize;
    let tier_depth = (length - 8.0) / tier_count as f64;
    let seats_per_row = ((width - 1.6) / 0.55).floor().max(1.0) as i64;
    let mut seat_count = 0i64;
    for tier in 0..tier_count {
        let x0 = 8.0 + tier as f64 * tier_depth;
        let x1 = x0 + tier_depth;
        let top = ((x1 - 8.0) * slope).max(0.3);
        add_box(
            &mut mesh,
            Vec3::new(x0, -width / 2.0 + 0.8, 0.0),
            Vec3::new(x1, width / 2.0 - 0.8, top),
        );
        seat_count += seats_per_row;
    }

    // Side walls, rear wall and front wall.
    mesh.add_quad(
        Vec3::new(0.0, -width / 2.0, 0.0),
        Vec3::new(length, -width / 2.0, 0.0),
        Vec3::new(length, -width / 2.0, height),
        Vec3::new(0.0, -width / 2.0, height),
    );
    mesh.add_quad(
        Vec3::new(0.0, width / 2.0, 0.0),
        Vec3::new(length, width / 2.0, 0.0),
        Vec3::new(length, width / 2.0, height),
        Vec3::new(0.0, width / 2.0, height),
    );
    mesh.add_quad(
        Vec3::new(length, -width / 2.0, 0.0),
        Vec3::new(length, width / 2.0, 0.0),
        Vec3::new(length, width / 2.0, height),
        Vec3::new(length, -width / 2.0, height),
    );
    mesh.add_quad(
        Vec3::new(0.0, -width / 2.0, 0.0),
        Vec3::new(0.0, width / 2.0, 0.0),
        Vec3::new(0.0, width / 2.0, height),
        Vec3::new(0.0, -width / 2.0, height),
    );

    // Faceted side-wall diffuser ribs.
    for k in 0..6 {
        let x = lerp(8.0, length - 2.0, k as f64 / 5.0);
        let z0 = 1.5;
        let z1 = height - 2.5;
        mesh.add_quad(
            Vec3::new(x, -width / 2.0, z0),
            Vec3::new(x + 1.2, -width / 2.0, z0),
            Vec3::new(x + 1.2, -width / 2.0 + 0.6, z1),
            Vec3::new(x, -width / 2.0 + 0.6, z1),
        );
        mesh.add_quad(
            Vec3::new(x, width / 2.0, z0),
            Vec3::new(x + 1.2, width / 2.0, z0),
            Vec3::new(x + 1.2, width / 2.0 - 0.6, z1),
            Vec3::new(x, width / 2.0 - 0.6, z1),
        );
    }

    // Rear balcony slab.
    add_box(
        &mut mesh,
        Vec3::new(length - 4.0, -width / 2.0, height * 0.45),
        Vec3::new(length, width / 2.0, height * 0.50),
    );

    // Tilted overhead canopy reflector panels.
    let canopy_slope = canopy_tilt.to_radians().tan();
    for p in 0..panels {
        let x = lerp(7.0, length - 2.0, (p as f64 + 1.0) / (panels as f64 + 1.0));
        let half = 1.2;
        let base = height - 1.5 + (x - length / 2.0) * canopy_slope;
        let far = base + 2.0 * half * canopy_slope;
        mesh.add_quad(
            Vec3::new(x - half, -width * 0.35, base),
            Vec3::new(x + half, -width * 0.35, far),
            Vec3::new(x + half, width * 0.35, far),
            Vec3::new(x - half, width * 0.35, base),
        );
    }

    let volume = length * width * height;
    let surface = 2.0 * (length * width + length * height + width * height);
    let rt60 = compute_sabine_eyring_rt60(
        volume,
        surface,
        0.21,
        seat_count as usize,
        0,
    );
    let raytrace = compute_auditorium_raytrace(length, width, height, 14, 10, canopy_tilt);

    let mut heatmap_mesh = raytrace.heatmap_mesh.clone();
    heatmap_mesh.name = "Concert Hall C80 Heatmap".to_string();
    for position in &mut heatmap_mesh.positions {
        let x = position[0] as f64;
        position[2] = ((x - 8.0).max(0.0) * slope + 0.20) as f32;
    }

    ConcertHallResult {
        mesh,
        heatmap_mesh,
        rays: raytrace.rays,
        rt60_eyring_s: rt60.rt60_eyring_s,
        mean_c80_db: raytrace.mean_c80_db,
        mean_sti: raytrace.mean_sti,
        seat_count,
    }
}

// ---------------------------------------------------------------------------
// 4. Suspended acoustic canopy array
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct AcousticCanopyResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub rays: Vec<Curve>,
    pub coverage_uniformity: f64,
    pub mean_gain_db: f64,
}

/// Suspended angled timber reflector panels with hanger rods, a Turbo
/// coverage-gain heatmap and focus reflection rays.
pub fn generate_acoustic_canopy_array(
    span_x: f64,
    span_y: f64,
    mount_height: f64,
    panel_rows: usize,
    panel_cols: usize,
    target_focus_y: f64,
) -> AcousticCanopyResult {
    let span_x = finite_or(span_x, 18.0).max(4.0);
    let span_y = finite_or(span_y, 12.0).max(4.0);
    let mount = finite_or(mount_height, 8.0).max(2.5);
    let rows = panel_rows.clamp(1, 8);
    let cols = panel_cols.clamp(1, 8);
    let focus_y = finite_or(target_focus_y, 0.0).clamp(-span_y / 2.0, span_y / 2.0);

    let source = Vec3::new(0.0, 0.0, 1.6);
    let panel_width = span_x / cols as f64;
    let panel_depth = span_y / rows as f64;

    let mut mesh = TriMesh::new("Acoustic Canopy Array").with_color([214, 178, 122]);
    let mut panels: Vec<(Vec3, Vec3)> = Vec::with_capacity(rows * cols);
    for row in 0..rows {
        for col in 0..cols {
            let cx = -span_x / 2.0 + (col as f64 + 0.5) * panel_width;
            let cy = -span_y / 2.0 + (row as f64 + 0.5) * panel_depth;
            let tilt = ((focus_y - cy) / mount).atan().clamp(-0.9, 0.9);
            let normal = Vec3::new(0.0, tilt.tan(), 1.0).normalize();
            let half_x = panel_width * 0.45;
            let half_y = panel_depth * 0.45;
            let corner_z = |y: f64| mount - (y - cy) * tilt.tan();
            let c0 = Vec3::new(cx - half_x, cy - half_y, corner_z(cy - half_y));
            let c1 = Vec3::new(cx + half_x, cy - half_y, corner_z(cy - half_y));
            let c2 = Vec3::new(cx + half_x, cy + half_y, corner_z(cy + half_y));
            let c3 = Vec3::new(cx - half_x, cy + half_y, corner_z(cy + half_y));
            mesh.add_quad(c0, c1, c2, c3);
            for corner in [c0, c1, c2, c3] {
                mesh.add_edge(corner, Vec3::new(corner.x, corner.y, mount + 1.4));
            }
            let center = Vec3::new(cx, cy, mount);
            panels.push((center, reflect_across(source, center, normal)));
        }
    }

    const GRID: usize = 20;
    let point_at = |i: usize, j: usize| {
        Vec3::new(
            lerp(-span_x * 0.6, span_x * 0.6, i as f64 / (GRID - 1) as f64),
            lerp(-span_y * 0.6, span_y * 0.6, j as f64 / (GRID - 1) as f64),
            0.02,
        )
    };

    let mut gains = Vec::with_capacity(GRID * GRID);
    let mut min_gain = f64::INFINITY;
    let mut max_gain = f64::NEG_INFINITY;
    for i in 0..GRID {
        for j in 0..GRID {
            let receiver = point_at(i, j);
            let direct = 1.0 / receiver.distance(source).max(0.1).powi(2);
            let mut reflected = 0.0;
            for (_, image) in &panels {
                let distance = receiver.distance(*image).max(0.1);
                reflected += 0.8 / (distance * distance);
            }
            let gain_db = 10.0 * (1.0 + reflected / direct).log10();
            gains.push(gain_db);
            min_gain = min_gain.min(gain_db);
            max_gain = max_gain.max(gain_db);
        }
    }

    let count = gains.len() as f64;
    let mean_gain_db = gains.iter().sum::<f64>() / count;
    let variance = gains
        .iter()
        .map(|gain| (gain - mean_gain_db).powi(2))
        .sum::<f64>()
        / count;
    let coverage_uniformity =
        1.0 - (variance.sqrt() / mean_gain_db.abs().max(1e-9)).clamp(0.0, 1.0);

    let mut heatmap_mesh = TriMesh::new("Canopy Coverage Heatmap")
        .with_color([164, 252, 60])
        .with_heatmap_meta(HeatmapMetadata {
            title: "Canopy Acoustic Gain".to_string(),
            unit: "dB".to_string(),
            min_value: min_gain,
            max_value: max_gain,
            palette: "turbo".to_string(),
        });
    for i in 0..GRID - 1 {
        for j in 0..GRID - 1 {
            let g00 = gains[i * GRID + j];
            let g10 = gains[(i + 1) * GRID + j];
            let g11 = gains[(i + 1) * GRID + j + 1];
            let g01 = gains[i * GRID + j + 1];
            let value = 0.25 * (g00 + g10 + g11 + g01);
            let rgb = colormap_turbo(normalized_color(value, min_gain, max_gain));
            heatmap_mesh.add_colored_quad(
                point_at(i, j),
                point_at(i + 1, j),
                point_at(i + 1, j + 1),
                point_at(i, j + 1),
                rgb,
            );
        }
    }

    let focus = Vec3::new(0.0, focus_y, 0.02);
    let rays = panels
        .iter()
        .map(|(center, _)| Curve::from_polyline(vec![source, *center, focus], false))
        .collect();

    AcousticCanopyResult {
        mesh,
        heatmap_mesh,
        rays,
        coverage_uniformity,
        mean_gain_db,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} != {expected} within {tolerance}"
        );
    }

    #[test]
    fn sabine_reports_positive_and_finite() {
        let report = compute_sabine_eyring_rt60(15000.0, 4200.0, 0.22, 800, 0);
        assert!(report.rt60_sabine_s.is_finite() && report.rt60_sabine_s > 0.0);
        assert!(report.rt60_eyring_s.is_finite() && report.rt60_eyring_s > 0.0);
        assert_eq!(report.band_rt60_s.len(), 6);
        assert!(report
            .band_rt60_s
            .iter()
            .all(|value| value.is_finite() && *value > 0.0));
    }

    #[test]
    fn eyring_is_never_longer_than_sabine() {
        let report = compute_sabine_eyring_rt60(12000.0, 3800.0, 0.25, 500, 1);
        assert!(report.rt60_eyring_s <= report.rt60_sabine_s);
    }

    #[test]
    fn invalid_inputs_fall_back_to_defaults() {
        let report = compute_sabine_eyring_rt60(f64::NAN, f64::NAN, f64::NAN, 20_000, 9);
        let expected = compute_sabine_eyring_rt60(15000.0, 4200.0, 0.22, 10_000, 0);
        assert_close(report.rt60_sabine_s, expected.rt60_sabine_s, 1e-12);
        assert_close(report.rt60_eyring_s, expected.rt60_eyring_s, 1e-12);
    }

    #[test]
    fn small_values_are_clamped_upward() {
        let report = compute_sabine_eyring_rt60(10.0, 10.0, 0.0, 0, 0);
        let expected = compute_sabine_eyring_rt60(100.0, 100.0, 0.04, 0, 0);
        assert_close(report.rt60_sabine_s, expected.rt60_sabine_s, 1e-12);
        assert_close(report.rt60_eyring_s, expected.rt60_eyring_s, 1e-12);
    }

    #[test]
    fn hall_type_ranges_drive_compliance() {
        for code in 0..=2 {
            let report = compute_sabine_eyring_rt60(9000.0, 2600.0, 0.2, 300, code);
            let (lo, hi) = hall_range(code);
            let expected = if report.rt60_eyring_s >= lo && report.rt60_eyring_s <= hi {
                1.0
            } else {
                0.0
            };
            assert_eq!(report.iso3382_compliant, expected);
            assert!(report.optimal_deviation_s >= 0.0);
        }
    }

    #[test]
    fn band_rt60_decreases_with_frequency_absorption() {
        let report = compute_sabine_eyring_rt60(15000.0, 4200.0, 0.22, 800, 0);
        assert!(report.band_rt60_s[0] > report.band_rt60_s[5]);
    }

    #[test]
    fn auditorium_grid_matches_requested_size() {
        let report = compute_auditorium_raytrace(30.0, 20.0, 14.0, 9, 7, 8.0);
        assert_eq!(report.clarity_c80_db.len(), 63);
        assert!(report.clarity_c80_db.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn auditorium_grid_is_clamped() {
        let report = compute_auditorium_raytrace(30.0, 20.0, 14.0, 1, 999, 8.0);
        assert_eq!(report.clarity_c80_db.len(), 4 * 20);
    }

    #[test]
    fn auditorium_mean_matches_the_grid() {
        let report = compute_auditorium_raytrace(30.0, 20.0, 14.0, 8, 6, 8.0);
        let mean =
            report.clarity_c80_db.iter().sum::<f64>() / report.clarity_c80_db.len() as f64;
        assert_close(report.mean_c80_db, mean, 1e-12);
    }

    #[test]
    fn auditorium_sti_is_clamped() {
        let report = compute_auditorium_raytrace(30.0, 20.0, 14.0, 10, 8, 8.0);
        assert!(report.mean_sti >= 0.15 && report.mean_sti <= 0.96);
        assert!(report.early_energy_ratio > 0.0 && report.early_energy_ratio <= 1.0);
    }

    #[test]
    fn auditorium_heatmap_has_metadata_and_colors() {
        let report = compute_auditorium_raytrace(30.0, 20.0, 14.0, 6, 5, 8.0);
        let meta = report.heatmap_mesh.heatmap_meta.as_ref().expect("metadata");
        assert_eq!(meta.title, "Acoustic Clarity C80");
        assert_eq!(meta.unit, "dB");
        assert_eq!(meta.palette, "viridis");
        assert!(meta.min_value <= meta.max_value);
        assert!(!report.heatmap_mesh.positions.is_empty());
        assert_eq!(
            report.heatmap_mesh.positions.len(),
            report.heatmap_mesh.vertex_colors.len()
        );
    }

    #[test]
    fn auditorium_emits_at_least_twelve_rays() {
        let report = compute_auditorium_raytrace(30.0, 20.0, 14.0, 10, 8, 8.0);
        assert!(report.rays.len() >= 12);
        assert!(report
            .rays
            .iter()
            .all(|curve| curve.points.len() >= 2 && !curve.closed));
    }

    #[test]
    fn auditorium_is_deterministic() {
        let a = compute_auditorium_raytrace(28.0, 18.0, 12.0, 7, 6, 10.0);
        let b = compute_auditorium_raytrace(28.0, 18.0, 12.0, 7, 6, 10.0);
        assert_eq!(a.clarity_c80_db, b.clarity_c80_db);
        assert_eq!(a.heatmap_mesh.positions, b.heatmap_mesh.positions);
        assert_eq!(a.rays, b.rays);
    }

    #[test]
    fn concert_hall_reports_seats_and_rt60() {
        let hall = generate_concert_hall_shell(32.0, 22.0, 15.0, 8.0, 5, 10.0);
        assert!(hall.seat_count > 0);
        assert!(hall.rt60_eyring_s.is_finite() && hall.rt60_eyring_s > 0.0);
        assert!(hall.mean_sti >= 0.15 && hall.mean_sti <= 0.96);
        assert!(!hall.mesh.positions.is_empty());
        assert!(!hall.rays.is_empty());
    }

    #[test]
    fn concert_hall_heatmap_floats_above_the_rake() {
        let rake_deg = 10.0;
        let hall = generate_concert_hall_shell(32.0, 22.0, 15.0, rake_deg, 4, 10.0);
        let slope = rake_deg.to_radians().tan();
        assert!(!hall.heatmap_mesh.positions.is_empty());
        for position in &hall.heatmap_mesh.positions {
            let expected = ((position[0] as f64) - 8.0).max(0.0) * slope + 0.20;
            assert!((position[2] as f64 - expected).abs() < 1e-4);
        }
    }

    #[test]
    fn concert_hall_heatmap_keeps_c80_metadata() {
        let hall = generate_concert_hall_shell(30.0, 20.0, 14.0, 8.0, 3, 8.0);
        let meta = hall.heatmap_mesh.heatmap_meta.as_ref().expect("metadata");
        assert_eq!(meta.palette, "viridis");
        assert_eq!(meta.unit, "dB");
    }

    #[test]
    fn canopy_panel_count_drives_rays() {
        let canopy = generate_acoustic_canopy_array(18.0, 12.0, 8.0, 3, 4, 2.0);
        assert_eq!(canopy.rays.len(), 12);
        assert!(!canopy.mesh.positions.is_empty());
        assert!(!canopy.mesh.edges.is_empty());
        assert!(canopy.mean_gain_db.is_finite());
        assert!(canopy.coverage_uniformity >= 0.0 && canopy.coverage_uniformity <= 1.0);
    }

    #[test]
    fn canopy_heatmap_uses_turbo() {
        let canopy = generate_acoustic_canopy_array(18.0, 12.0, 8.0, 2, 3, 0.0);
        let meta = canopy.heatmap_mesh.heatmap_meta.as_ref().expect("metadata");
        assert_eq!(meta.title, "Canopy Acoustic Gain");
        assert_eq!(meta.unit, "dB");
        assert_eq!(meta.palette, "turbo");
        assert!(meta.min_value <= meta.max_value);
        assert_eq!(
            canopy.heatmap_mesh.positions.len(),
            canopy.heatmap_mesh.vertex_colors.len()
        );
    }

    #[test]
    fn canopy_focus_shifts_gain() {
        let centered = generate_acoustic_canopy_array(16.0, 12.0, 8.0, 3, 3, 0.0);
        let shifted = generate_acoustic_canopy_array(16.0, 12.0, 8.0, 3, 3, 3.0);
        assert!(
            (centered.mean_gain_db - shifted.mean_gain_db).abs() > 1e-9
                || (centered.coverage_uniformity - shifted.coverage_uniformity).abs() > 1e-9
        );
    }

    #[test]
    fn canopy_is_deterministic() {
        let a = generate_acoustic_canopy_array(18.0, 12.0, 8.0, 2, 3, 1.5);
        let b = generate_acoustic_canopy_array(18.0, 12.0, 8.0, 2, 3, 1.5);
        assert_eq!(a.mean_gain_db, b.mean_gain_db);
        assert_eq!(a.heatmap_mesh.positions, b.heatmap_mesh.positions);
        assert_eq!(a.rays, b.rays);
    }
}
