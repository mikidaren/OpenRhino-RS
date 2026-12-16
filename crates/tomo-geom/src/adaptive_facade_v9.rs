//! Wave Q-31A1 — pure-Rust adaptive kinetic facade and robotic timber
//! fabrication generators.
//!
//! All generators are deterministic: the same inputs always produce the
//! same angles, meshes, toolpaths and metrics. No randomness is used.

use crate::curve::Curve;
use crate::math::Vec3;
use crate::mesh::{colormap_turbo, colormap_viridis, HeatmapMetadata, TriMesh};

fn fin(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn clamped(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    fin(v, fallback).clamp(lo, hi)
}

fn heatmap_meta(title: &str, unit: &str, min: f64, max: f64, palette: &str) -> HeatmapMetadata {
    let (lo, hi) = if max > min { (min, max) } else { (min, min + 1.0) };
    HeatmapMetadata {
        title: title.to_string(),
        unit: unit.to_string(),
        min_value: lo,
        max_value: hi,
        palette: palette.to_string(),
    }
}

/// Point on the gently curved south-facing facade (`y = 0` at the crown,
/// edges curving back north as `|x|` grows).
fn facade_point(x: f64, z: f64, width: f64) -> Vec3 {
    let u = if width > 0.0 { 2.0 * x / width } else { 0.0 };
    Vec3::new(x, 0.55 * u * u, z)
}

fn offset(p: Vec3, dx: f64, dy: f64, dz: f64) -> Vec3 {
    Vec3::new(p.x + dx, p.y + dy, p.z + dz)
}

/// Outward (south, negative-Y) surface normal of the curved facade.
fn facade_normal(x: f64, width: f64) -> Vec3 {
    // y = 0.55 * (2x / w)^2  =>  dy/dx = 4.4x / w^2; normal = (dy/dx, -1, 0).
    let dydx = if width > 0.0 {
        4.4 * x / (width * width)
    } else {
        0.0
    };
    Vec3::new(dydx, -1.0, 0.0).normalize()
}

/// Unit vector pointing from the facade toward the sun.
/// Azimuth 0 = north (+Y), 180 = south (-Y), measured clockwise.
fn sun_direction(alt_deg: f64, az_deg: f64) -> Vec3 {
    let alt = alt_deg.to_radians();
    let az = az_deg.to_radians();
    Vec3::new(
        alt.cos() * az.sin(),
        alt.cos() * az.cos(),
        alt.sin(),
    )
}

/// Direct-plus-diffuse irradiance (W/m²) on a facade panel centred at `x`.
fn panel_irradiance(x: f64, width: f64, alt_deg: f64, sun: Vec3) -> f64 {
    let incidence = facade_normal(x, width).dot(sun).max(0.0);
    850.0 * incidence + 70.0 + 40.0 * alt_deg.to_radians().sin()
}

/// Optimal louver closure angle in `[10, 82]` degrees: closes further as
/// direct irradiance rises above the daylight target (smoothstep ramp).
fn louver_angle(irradiance: f64, target_lux: f64) -> f64 {
    let ratio = irradiance / target_lux.max(1.0);
    let t = ((ratio - 0.25) / 1.55).clamp(0.0, 1.0);
    let smooth = t * t * (3.0 - 2.0 * t);
    10.0 + 72.0 * smooth
}

/// Fraction of solar gain admitted past a louver at `angle_deg`.
fn louver_transmission(angle_deg: f64) -> f64 {
    1.0 - 0.75 * angle_deg.to_radians().sin()
}

fn tri_area(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    0.5 * b.sub(a).cross(c.sub(a)).length()
}

fn quad_area(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f64 {
    tri_area(a, b, c) + tri_area(a, c, d)
}

fn path_length(points: &[Vec3], closed: bool) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    let mut total = 0.0;
    for w in points.windows(2) {
        total += w[0].distance(w[1]);
    }
    if closed {
        total += points[points.len() - 1].distance(points[0]);
    }
    total
}

fn norm_t(v: f64, lo: f64, hi: f64) -> f64 {
    if hi > lo {
        ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

// ---------------------------------------------------------------------------
// 1. Adaptive shading by solar position
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AdaptiveShadingReport {
    pub louver_angles_deg: Vec<f64>,
    pub unshaded_shgc_kw: f64,
    pub shaded_shgc_kw: f64,
    pub cooling_savings_pct: f64,
    pub daylight_autonomy_pct: f64,
    pub heatmap_mesh: TriMesh,
}

pub fn compute_adaptive_shading_solar(
    facade_w: f64,
    facade_h: f64,
    cols: usize,
    rows: usize,
    sun_alt_deg: f64,
    sun_az_deg: f64,
    target_lux: f64,
) -> AdaptiveShadingReport {
    let w = clamped(facade_w, 6.0, 500.0, 24.0);
    let h = clamped(facade_h, 4.0, 300.0, 12.0);
    let cols = cols.clamp(3, 24);
    let rows = rows.clamp(2, 18);
    let alt = clamped(sun_alt_deg, 5.0, 85.0, 42.0);
    let az = clamped(sun_az_deg, 0.0, 360.0, 150.0);
    let target = clamped(target_lux, 100.0, 2000.0, 500.0);
    let sun = sun_direction(alt, az);

    let pw = w / cols as f64;
    let ph = h / rows as f64;
    let panel_area = pw * ph;

    let mut angles = Vec::with_capacity(cols * rows);
    let mut irradiances = Vec::with_capacity(cols * rows);
    let mut unshaded_kw = 0.0;
    let mut shaded_kw = 0.0;
    let mut daylight_accum = 0.0;

    for _r in 0..rows {
        for c in 0..cols {
            let cx = -w / 2.0 + (c as f64 + 0.5) * pw;
            let irr = panel_irradiance(cx, w, alt, sun);
            let angle = louver_angle(irr, target);
            let trans = louver_transmission(angle);
            unshaded_kw += irr * panel_area * 0.55 / 1000.0;
            shaded_kw += irr * panel_area * 0.55 * trans / 1000.0;
            // Smooth daylight-autonomy estimate from transmitted daylight.
            let interior_lux = 90.0 + irr * trans * 1.35;
            daylight_accum += 100.0 / (1.0 + ((target - interior_lux) / 180.0).exp());
            angles.push(angle);
            irradiances.push(irr);
        }
    }

    let panels = (cols * rows) as f64;
    let cooling_savings_pct = if unshaded_kw > 0.0 {
        ((unshaded_kw - shaded_kw) / unshaded_kw * 100.0).clamp(0.0, 85.0)
    } else {
        0.0
    };
    let daylight_autonomy_pct = (daylight_accum / panels).clamp(0.0, 100.0);

    let irr_min = irradiances.iter().copied().fold(f64::INFINITY, f64::min);
    let irr_max = irradiances.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut heatmap_mesh = TriMesh::new("Adaptive Facade Solar Load").with_color([180, 60, 30]);
    heatmap_mesh = heatmap_mesh.with_heatmap_meta(heatmap_meta(
        "Adaptive Facade Solar Load",
        "W/m²",
        irr_min,
        irr_max,
        "turbo",
    ));
    for r in 0..rows {
        for c in 0..cols {
            let x0 = -w / 2.0 + c as f64 * pw;
            let z0 = r as f64 * ph;
            let idx = r * cols + c;
            let rgb = colormap_turbo(norm_t(irradiances[idx], irr_min, irr_max));
            let p00 = offset(facade_point(x0, z0, w), 0.0, -0.35, 0.0);
            let p10 = offset(facade_point(x0 + pw, z0, w), 0.0, -0.35, 0.0);
            let p11 = offset(facade_point(x0 + pw, z0 + ph, w), 0.0, -0.35, 0.0);
            let p01 = offset(facade_point(x0, z0 + ph, w), 0.0, -0.35, 0.0);
            heatmap_mesh.add_colored_quad(p00, p10, p11, p01, rgb);
        }
    }

    AdaptiveShadingReport {
        louver_angles_deg: angles,
        unshaded_shgc_kw: unshaded_kw,
        shaded_shgc_kw: shaded_kw,
        cooling_savings_pct,
        daylight_autonomy_pct,
        heatmap_mesh,
    }
}

// ---------------------------------------------------------------------------
// 2. Robotic timber finger-joint / dovetail toolpaths
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct RoboticTimberToolpathReport {
    pub joint_count: i64,
    pub total_cut_length_m: f64,
    pub cycle_time_min: f64,
    pub waste_ratio_pct: f64,
    pub toolpaths: Vec<Curve>,
}

/// Closed milling profile for one reciprocal beam: a finger-tooth zigzag
/// along its top edge returning along the bottom edge. `dovetail` widens
/// the teeth progressively along the beam.
fn beam_profile(
    x0: f64,
    bay_w: f64,
    y: f64,
    depth: f64,
    dovetail: bool,
) -> Vec<Vec3> {
    let teeth = 6usize;
    let steps = teeth * 2;
    let mut pts = Vec::with_capacity(steps + 2);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = x0 + t * bay_w;
        let high = i % 2 == 0;
        let base = if high { depth } else { depth * 0.55 };
        let flare = if dovetail { 0.75 + 0.5 * t } else { 1.0 };
        let z = if high {
            depth * 0.35 + (base - depth * 0.35) * flare
        } else {
            base
        };
        pts.push(Vec3::new(x, y, z.max(0.06)));
    }
    pts.push(Vec3::new(x0 + bay_w, y, 0.06));
    pts.push(Vec3::new(x0, y, 0.06));
    pts
}

pub fn compute_robotic_timber_toolpath(
    span_m: f64,
    bay_count: usize,
    beam_depth: f64,
    kerf_mm: f64,
    feed_rate_mm_s: f64,
) -> RoboticTimberToolpathReport {
    let span = clamped(span_m, 2.0, 120.0, 12.0);
    let bays = bay_count.clamp(2, 24);
    let depth = clamped(beam_depth, 0.05, 1.2, 0.24);
    let kerf = clamped(kerf_mm, 0.0, 15.0, 3.0);
    let feed = clamped(feed_rate_mm_s, 5.0, 2000.0, 120.0);

    let bay_w = span / bays as f64;
    let joint_count = bays as i64 * 12;

    let mut toolpaths = Vec::with_capacity(bays * 2);
    let mut total_cut_length_m = 0.0;
    for b in 0..bays {
        let x0 = -span / 2.0 + b as f64 * bay_w;
        for (y, dovetail) in [(-0.12, false), (0.12, true)] {
            let pts = beam_profile(x0, bay_w, y, depth, dovetail);
            total_cut_length_m += path_length(&pts, true);
            toolpaths.push(Curve::from_polyline(pts, true));
        }
    }

    // Pure feed-rate scaling: cycle time is exactly inversely proportional.
    let cycle_time_min = total_cut_length_m * 1000.0 / (feed * 60.0);

    let gross_volume = span * 0.48 * depth;
    let cut_volume = total_cut_length_m * (kerf / 1000.0) * depth;
    let waste_ratio_pct = if gross_volume > 0.0 {
        (1.2 + 100.0 * cut_volume / gross_volume).clamp(0.0, 45.0)
    } else {
        0.0
    };

    RoboticTimberToolpathReport {
        joint_count,
        total_cut_length_m,
        cycle_time_min,
        waste_ratio_pct,
        toolpaths,
    }
}

// ---------------------------------------------------------------------------
// 3. Kinetic origami facade
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct KineticOrigamiFacadeResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub sun_rays: Vec<Curve>,
    pub cooling_savings_pct: f64,
    pub mean_aperture_ratio: f64,
    pub panel_count: i64,
}

pub fn generate_kinetic_origami_facade(
    facade_w: f64,
    facade_h: f64,
    cols: usize,
    rows: usize,
    sun_alt_deg: f64,
    sun_az_deg: f64,
) -> KineticOrigamiFacadeResult {
    let w = clamped(facade_w, 6.0, 500.0, 24.0);
    let h = clamped(facade_h, 4.0, 300.0, 12.0);
    let cols = cols.clamp(3, 24);
    let rows = rows.clamp(2, 18);
    let alt = clamped(sun_alt_deg, 5.0, 85.0, 42.0);
    let az = clamped(sun_az_deg, 0.0, 360.0, 150.0);
    let sun = sun_direction(alt, az);

    let report = compute_adaptive_shading_solar(w, h, cols, rows, alt, az, 500.0);
    let pw = w / cols as f64;
    let ph = h / rows as f64;

    let mut mesh = TriMesh::new("Kinetic Origami Facade").with_color([45, 55, 65]);
    let mut mean_aperture = 0.0;

    // Glazed curtain-wall backing, origami blades and mullions.
    for r in 0..rows {
        for c in 0..cols {
            let x0 = -w / 2.0 + c as f64 * pw;
            let z0 = r as f64 * ph;
            let idx = r * cols + c;
            let angle = report.louver_angles_deg[idx];
            mean_aperture += louver_transmission(angle);

            // Curtain-wall backing glass, just behind the blade plane.
            let b00 = offset(facade_point(x0, z0, w), 0.0, 0.07, 0.0);
            let b10 = offset(facade_point(x0 + pw, z0, w), 0.0, 0.07, 0.0);
            let b11 = offset(facade_point(x0 + pw, z0 + ph, w), 0.0, 0.07, 0.0);
            let b01 = offset(facade_point(x0, z0 + ph, w), 0.0, 0.07, 0.0);
            mesh.add_colored_quad(b00, b10, b11, b01, [105, 165, 195]);

            // Folded origami blade: top hinge, outward crease, lower tip,
            // split at a centre crease pushed further out (the fold).
            let rad = angle.to_radians();
            let drop = ph * 0.62;
            let out_c = rad.sin() * drop * 0.55;
            let down_c = rad.cos() * drop * 0.55;
            let out_b = rad.sin() * drop;
            let down_b = rad.cos() * drop;
            let xl = x0 + pw * 0.08;
            let xm = x0 + pw * 0.5;
            let xr = x0 + pw * 0.92;
            let zt = z0 + ph;
            let hinge = |x: f64, extra: f64| {
                offset(facade_point(x, zt, w), 0.0, -0.10 - extra, 0.0)
            };
            let crease = |x: f64, extra: f64| {
                offset(facade_point(x, zt, w), 0.0, -0.10 - out_c - extra, -down_c)
            };
            let tip = |x: f64, extra: f64| {
                offset(facade_point(x, zt, w), 0.0, -0.10 - out_b - extra, -down_b)
            };
            let rgb_hi = colormap_turbo(angle / 82.0);
            let rgb_lo = colormap_turbo((angle / 82.0 * 0.75).clamp(0.0, 1.0));
            // Left and right blade halves, hinge -> crease -> tip.
            mesh.add_colored_quad(
                hinge(xl, 0.0),
                hinge(xm, 0.05),
                crease(xm, 0.12),
                crease(xl, 0.0),
                rgb_hi,
            );
            mesh.add_colored_quad(
                hinge(xm, 0.05),
                hinge(xr, 0.0),
                crease(xr, 0.0),
                crease(xm, 0.12),
                rgb_hi,
            );
            mesh.add_colored_quad(
                crease(xl, 0.0),
                crease(xm, 0.12),
                tip(xm, 0.06),
                tip(xl, 0.0),
                rgb_lo,
            );
            mesh.add_colored_quad(
                crease(xm, 0.12),
                crease(xr, 0.0),
                tip(xr, 0.0),
                tip(xm, 0.06),
                rgb_lo,
            );
        }
    }

    // Structural mullions: vertical and horizontal dark strips.
    let mullion = [35, 38, 42];
    for c in 0..=cols {
        let x = -w / 2.0 + c as f64 * pw;
        let xa = facade_point(x - 0.035, 0.0, w);
        let xb = facade_point(x + 0.035, 0.0, w);
        let xc = facade_point(x + 0.035, h, w);
        let xd = facade_point(x - 0.035, h, w);
        mesh.add_colored_quad(
            offset(xa, 0.0, -0.04, 0.0),
            offset(xb, 0.0, -0.04, 0.0),
            offset(xc, 0.0, -0.04, 0.0),
            offset(xd, 0.0, -0.04, 0.0),
            mullion,
        );
    }
    for r in 0..=rows {
        let z = r as f64 * ph;
        let mut prev: Option<(Vec3, Vec3)> = None;
        for c in 0..=cols {
            let x = -w / 2.0 + c as f64 * pw;
            let top = offset(facade_point(x, z + 0.035, w), 0.0, -0.04, 0.0);
            let bot = offset(facade_point(x, z - 0.035, w), 0.0, -0.04, 0.0);
            if let Some(p) = prev {
                mesh.add_colored_quad(p.0, top, bot.clone(), p.1, mullion);
            }
            prev = Some((top, bot));
        }
    }

    // Solar-load heatmap floating cleanly in front of the facade.
    let mut irr_min = f64::INFINITY;
    let mut irr_max = f64::NEG_INFINITY;
    let mut irradiances = Vec::with_capacity(cols * rows);
    for c in 0..cols {
        let cx = -w / 2.0 + (c as f64 + 0.5) * pw;
        let irr = panel_irradiance(cx, w, alt, sun);
        irr_min = irr_min.min(irr);
        irr_max = irr_max.max(irr);
        irradiances.push(irr);
    }
    let mut heatmap_mesh =
        TriMesh::new("Kinetic Origami Solar Load").with_color([180, 60, 30]);
    heatmap_mesh = heatmap_mesh.with_heatmap_meta(heatmap_meta(
        "Adaptive Facade Solar Load",
        "W/m²",
        irr_min,
        irr_max,
        "turbo",
    ));
    for r in 0..rows {
        for c in 0..cols {
            let x0 = -w / 2.0 + c as f64 * pw;
            let z0 = r as f64 * ph;
            let rgb = colormap_turbo(norm_t(irradiances[c], irr_min, irr_max));
            let p00 = offset(facade_point(x0, z0, w), 0.0, -0.45, 0.0);
            let p10 = offset(facade_point(x0 + pw, z0, w), 0.0, -0.45, 0.0);
            let p11 = offset(facade_point(x0 + pw, z0 + ph, w), 0.0, -0.45, 0.0);
            let p01 = offset(facade_point(x0, z0 + ph, w), 0.0, -0.45, 0.0);
            heatmap_mesh.add_colored_quad(p00, p10, p11, p01, rgb);
        }
    }

    // Sun rays streaming from the sun direction onto sampled panels.
    let panel_total = cols * rows;
    let stride = ((panel_total + 23) / 24).max(1);
    let mut sun_rays = Vec::new();
    let mut idx = 0usize;
    for r in 0..rows {
        for c in 0..cols {
            if idx % stride == 0 {
                let cx = -w / 2.0 + (c as f64 + 0.5) * pw;
                let cz = (r as f64 + 0.5) * ph;
                let hit = offset(facade_point(cx, cz, w), 0.0, -0.15, 0.0);
                let from = offset(hit, sun.x * 5.0, sun.y * 5.0, sun.z * 5.0);
                sun_rays.push(Curve::from_polyline(vec![from, hit], false));
            }
            idx += 1;
        }
    }

    KineticOrigamiFacadeResult {
        mesh,
        heatmap_mesh,
        sun_rays,
        cooling_savings_pct: report.cooling_savings_pct,
        mean_aperture_ratio: (mean_aperture / panel_total as f64).clamp(0.0, 1.0),
        panel_count: panel_total as i64,
    }
}

// ---------------------------------------------------------------------------
// 4. Robotic timber pavilion (segmented double-curved cassette shell)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct RoboticTimberPavilionResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub toolpaths: Vec<Curve>,
    pub cassette_count: i64,
    pub total_cut_length_m: f64,
    pub timber_volume_m3: f64,
}

fn shell_point(sx: f64, sy: f64, rise: f64, t: f64, theta: f64) -> Vec3 {
    let phi = t * (std::f64::consts::FRAC_PI_2) * 0.92;
    let scale = phi.cos();
    Vec3::new(
        theta.cos() * sx / 2.0 * scale,
        theta.sin() * sy / 2.0 * scale,
        0.45 + rise * phi.sin(),
    )
}

/// Mitre angle (degrees) of the cassette at ring fraction `t`: the angular
/// change across one cassette in ring and sector directions.
fn mitre_deg(t: f64, rings: usize, sectors: usize) -> f64 {
    let dphi = (std::f64::consts::FRAC_PI_2 * 0.92) / rings.max(1) as f64;
    let phi = t * (std::f64::consts::FRAC_PI_2) * 0.92;
    let dtheta = 2.0 * std::f64::consts::PI / sectors.max(1) as f64;
    let tangential = dtheta * phi.cos().abs();
    (dphi * dphi + tangential * tangential).sqrt().to_degrees()
}

pub fn generate_robotic_timber_pavilion(
    span_x: f64,
    span_y: f64,
    rise: f64,
    rings: usize,
    sectors: usize,
) -> RoboticTimberPavilionResult {
    let sx = clamped(span_x, 3.0, 120.0, 18.0);
    let sy = clamped(span_y, 3.0, 120.0, 12.0);
    let rise = clamped(rise, 0.5, 30.0, 4.0);
    let rings = rings.clamp(2, 8);
    let sectors = sectors.clamp(6, 24);

    let mut mesh = TriMesh::new("Robotic Timber Pavilion").with_color([176, 128, 82]);
    let mut complexities: Vec<f64> = Vec::with_capacity(rings * sectors);
    let mut shell_area = 0.0;

    for r in 0..rings {
        let t0 = r as f64 / rings as f64;
        let t1 = (r + 1) as f64 / rings as f64;
        complexities.push(mitre_deg((t0 + t1) / 2.0, rings, sectors));
        for s in 0..sectors {
            let th0 = 2.0 * std::f64::consts::PI * s as f64 / sectors as f64;
            let th1 = 2.0 * std::f64::consts::PI * (s + 1) as f64 / sectors as f64;
            let a = shell_point(sx, sy, rise, t0, th0);
            let b = shell_point(sx, sy, rise, t0, th1);
            let c = shell_point(sx, sy, rise, t1, th1);
            let d = shell_point(sx, sy, rise, t1, th0);
            shell_area += quad_area(a, b, c, d);
            let v = ((r * 3 + s) % 4) as i32;
            let rgb = [
                (176 - v * 7) as u8,
                (128 - v * 5) as u8,
                (82 - v * 3) as u8,
            ];
            mesh.add_colored_quad(a, b, c, d, rgb);
        }
    }
    // Perimeter timber ribs: a darker band dropping from the base ring.
    for s in 0..sectors {
        let th0 = 2.0 * std::f64::consts::PI * s as f64 / sectors as f64;
        let th1 = 2.0 * std::f64::consts::PI * (s + 1) as f64 / sectors as f64;
        let a = shell_point(sx, sy, rise, 0.0, th0);
        let b = shell_point(sx, sy, rise, 0.0, th1);
        let ao = Vec3::new(a.x * 1.03, a.y * 1.03, 0.12);
        let bo = Vec3::new(b.x * 1.03, b.y * 1.03, 0.12);
        shell_area += quad_area(a, b, bo, ao) * 0.5;
        mesh.add_colored_quad(a, b, bo, ao, [120, 84, 50]);
    }

    // Base pedestals at z = 0 under each sector boundary.
    for s in 0..sectors {
        let th = 2.0 * std::f64::consts::PI * s as f64 / sectors as f64;
        let base = shell_point(sx, sy, rise, 0.0, th);
        let tangent = Vec3::new(-th.sin(), th.cos(), 0.0);
        let arc = (2.0 * std::f64::consts::PI * (sx.max(sy) / 2.0)) / sectors as f64;
        let hw = (arc * 0.09).clamp(0.06, 0.5);
        let bl = Vec3::new(base.x - tangent.x * hw, base.y - tangent.y * hw, 0.0);
        let br = Vec3::new(base.x + tangent.x * hw, base.y + tangent.y * hw, 0.0);
        let tr = Vec3::new(base.x + tangent.x * hw, base.y + tangent.y * hw, 0.45);
        let tl = Vec3::new(base.x - tangent.x * hw, base.y - tangent.y * hw, 0.45);
        mesh.add_colored_quad(bl, br, tr, tl, [110, 100, 88]);
        mesh.add_colored_quad(br, bl, tl, tr, [96, 87, 76]);
    }

    // Viridis mitre-complexity heatmap, lifted 0.10 m above the shell.
    let cmin = complexities.iter().copied().fold(f64::INFINITY, f64::min);
    let cmax = complexities.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut heatmap_mesh =
        TriMesh::new("Cassette Mitre Complexity").with_color([80, 140, 120]);
    heatmap_mesh = heatmap_mesh.with_heatmap_meta(heatmap_meta(
        "Cassette Mitre Complexity",
        "deg",
        cmin,
        cmax,
        "viridis",
    ));
    for r in 0..rings {
        let t0 = r as f64 / rings as f64;
        let t1 = (r + 1) as f64 / rings as f64;
        let rgb = colormap_viridis(norm_t(complexities[r], cmin, cmax));
        for s in 0..sectors {
            let th0 = 2.0 * std::f64::consts::PI * s as f64 / sectors as f64;
            let th1 = 2.0 * std::f64::consts::PI * (s + 1) as f64 / sectors as f64;
            let a = offset(shell_point(sx, sy, rise, t0, th0), 0.0, 0.0, 0.10);
            let b = offset(shell_point(sx, sy, rise, t0, th1), 0.0, 0.0, 0.10);
            let c = offset(shell_point(sx, sy, rise, t1, th1), 0.0, 0.0, 0.10);
            let d = offset(shell_point(sx, sy, rise, t1, th0), 0.0, 0.0, 0.10);
            heatmap_mesh.add_colored_quad(a, b, c, d, rgb);
        }
    }

    // Closed CNC kerf toolpath inset into every cassette.
    let mut toolpaths = Vec::with_capacity(rings * sectors);
    let mut total_cut_length_m = 0.0;
    for r in 0..rings {
        let t0 = r as f64 / rings as f64;
        let t1 = (r + 1) as f64 / rings as f64;
        for s in 0..sectors {
            let th0 = 2.0 * std::f64::consts::PI * s as f64 / sectors as f64;
            let th1 = 2.0 * std::f64::consts::PI * (s + 1) as f64 / sectors as f64;
            let corners = [
                shell_point(sx, sy, rise, t0, th0),
                shell_point(sx, sy, rise, t0, th1),
                shell_point(sx, sy, rise, t1, th1),
                shell_point(sx, sy, rise, t1, th0),
            ];
            let centroid = Vec3::new(
                corners.iter().map(|p| p.x).sum::<f64>() / 4.0,
                corners.iter().map(|p| p.y).sum::<f64>() / 4.0,
                corners.iter().map(|p| p.z).sum::<f64>() / 4.0,
            );
            let pts: Vec<Vec3> = corners
                .iter()
                .map(|p| {
                    let q = p.lerp(centroid, 0.14);
                    Vec3::new(q.x, q.y, q.z + 0.03)
                })
                .collect();
            total_cut_length_m += path_length(&pts, true);
            toolpaths.push(Curve::from_polyline(pts, true));
        }
    }

    let timber_volume_m3 = shell_area * 0.09 + sectors as f64 * 0.018;
    let cassette_count = (rings * sectors) as i64;

    RoboticTimberPavilionResult {
        mesh,
        heatmap_mesh,
        toolpaths,
        cassette_count,
        total_cut_length_m,
        timber_volume_m3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean_angle(r: &AdaptiveShadingReport) -> f64 {
        r.louver_angles_deg.iter().sum::<f64>() / r.louver_angles_deg.len() as f64
    }

    #[test]
    fn shading_defaults_are_physical() {
        let r = compute_adaptive_shading_solar(48.0, 36.0, 12, 9, 42.0, 150.0, 500.0);
        assert_eq!(r.louver_angles_deg.len(), 12 * 9);
        assert!(r.louver_angles_deg.iter().all(|a| (10.0..=82.0).contains(a)));
        assert!(r.unshaded_shgc_kw > r.shaded_shgc_kw && r.shaded_shgc_kw > 0.0);
        assert!((0.0..=85.0).contains(&r.cooling_savings_pct));
        assert!((0.0..=100.0).contains(&r.daylight_autonomy_pct));
    }

    #[test]
    fn shading_clamps_extreme_inputs() {
        let r = compute_adaptive_shading_solar(0.5, 0.5, 1, 1, 200.0, -30.0, 5.0);
        assert_eq!(r.louver_angles_deg.len(), 3 * 2);
        assert!(r.unshaded_shgc_kw > r.shaded_shgc_kw && r.shaded_shgc_kw > 0.0);
        let big = compute_adaptive_shading_solar(1e6, 1e6, 999, 999, -5.0, 720.0, 1e6);
        assert_eq!(big.louver_angles_deg.len(), 24 * 18);
        assert!(big.louver_angles_deg.iter().all(|a| (10.0..=82.0).contains(a)));
    }

    #[test]
    fn shading_heatmap_meta_and_offset() {
        let r = compute_adaptive_shading_solar(48.0, 36.0, 12, 9, 42.0, 150.0, 500.0);
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("turbo meta");
        assert_eq!(meta.title, "Adaptive Facade Solar Load");
        assert_eq!(meta.unit, "W/m²");
        assert_eq!(meta.palette, "turbo");
        assert!(r.heatmap_mesh.triangle_count() > 0);
        assert!(r.heatmap_mesh.bounding_box().min.y < -0.30);
    }

    #[test]
    fn shading_louver_closes_more_for_lower_sun_and_stricter_target() {
        let low = compute_adaptive_shading_solar(24.0, 12.0, 12, 9, 20.0, 180.0, 500.0);
        let high = compute_adaptive_shading_solar(24.0, 12.0, 12, 9, 70.0, 180.0, 500.0);
        assert!(mean_angle(&low) > mean_angle(&high));
        let strict = compute_adaptive_shading_solar(24.0, 12.0, 12, 9, 42.0, 180.0, 150.0);
        let lenient = compute_adaptive_shading_solar(24.0, 12.0, 12, 9, 42.0, 180.0, 1500.0);
        assert!(mean_angle(&strict) > mean_angle(&lenient));
    }

    #[test]
    fn shading_is_deterministic() {
        let a = compute_adaptive_shading_solar(30.0, 15.0, 10, 6, 35.0, 140.0, 400.0);
        let b = compute_adaptive_shading_solar(30.0, 15.0, 10, 6, 35.0, 140.0, 400.0);
        assert_eq!(a.louver_angles_deg, b.louver_angles_deg);
        assert_eq!(a.unshaded_shgc_kw, b.unshaded_shgc_kw);
    }

    #[test]
    fn timber_joint_and_cut_scale_with_bays_and_span() {
        let few = compute_robotic_timber_toolpath(24.0, 4, 0.24, 3.0, 120.0);
        let many = compute_robotic_timber_toolpath(24.0, 12, 0.24, 3.0, 120.0);
        assert!(many.joint_count > few.joint_count);
        assert_eq!(many.toolpaths.len(), 24);
        assert!(many.total_cut_length_m > few.total_cut_length_m);
        let wide = compute_robotic_timber_toolpath(48.0, 4, 0.24, 3.0, 120.0);
        assert!(wide.total_cut_length_m > few.total_cut_length_m);
    }

    #[test]
    fn timber_cycle_time_scales_inversely_with_feed() {
        let slow = compute_robotic_timber_toolpath(24.0, 8, 0.24, 3.0, 60.0);
        let fast = compute_robotic_timber_toolpath(24.0, 8, 0.24, 3.0, 240.0);
        assert!(fast.cycle_time_min < slow.cycle_time_min);
        let ratio = fast.cycle_time_min / slow.cycle_time_min;
        assert!((ratio - 0.25).abs() < 1e-9);
    }

    #[test]
    fn timber_waste_scales_with_kerf() {
        let thin = compute_robotic_timber_toolpath(24.0, 8, 0.24, 1.0, 120.0);
        let thick = compute_robotic_timber_toolpath(24.0, 8, 0.24, 6.0, 120.0);
        assert!(thick.waste_ratio_pct > thin.waste_ratio_pct);
        assert!(thin.waste_ratio_pct > 0.0 && thick.waste_ratio_pct <= 45.0);
    }

    #[test]
    fn timber_toolpaths_are_closed_profiles() {
        let r = compute_robotic_timber_toolpath(24.0, 6, 0.24, 3.0, 120.0);
        assert!(!r.toolpaths.is_empty());
        assert!(r.toolpaths.iter().all(|c| c.closed && c.points.len() >= 8));
        assert!(r.total_cut_length_m > 0.0 && r.cycle_time_min > 0.0);
    }

    #[test]
    fn timber_bay_clamp_and_determinism() {
        let r = compute_robotic_timber_toolpath(24.0, 999, 0.24, 3.0, 120.0);
        assert_eq!(r.toolpaths.len(), 48);
        let a = compute_robotic_timber_toolpath(24.0, 8, 0.3, 4.0, 100.0);
        let b = compute_robotic_timber_toolpath(24.0, 8, 0.3, 4.0, 100.0);
        assert_eq!(a.total_cut_length_m, b.total_cut_length_m);
        assert_eq!(a.joint_count, b.joint_count);
    }

    #[test]
    fn origami_counts_aperture_and_savings() {
        let r = generate_kinetic_origami_facade(48.0, 36.0, 12, 9, 42.0, 150.0);
        assert_eq!(r.panel_count, 108);
        assert!((0.0..=1.0).contains(&r.mean_aperture_ratio));
        assert!((0.0..=85.0).contains(&r.cooling_savings_pct));
        assert!(r.mesh.triangle_count() > 0);
    }

    #[test]
    fn origami_heatmap_meta_sun_rays_and_offset() {
        let r = generate_kinetic_origami_facade(48.0, 36.0, 12, 9, 42.0, 150.0);
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("turbo meta");
        assert_eq!(meta.palette, "turbo");
        assert_eq!(meta.unit, "W/m²");
        assert!(r.heatmap_mesh.bounding_box().min.y < -0.40);
        assert!(!r.sun_rays.is_empty());
        assert!(r.sun_rays.iter().all(|c| c.points.len() >= 2));
        assert!(r.sun_rays.len() <= r.panel_count as usize);
    }

    #[test]
    fn origami_matches_shading_cooling_savings() {
        let s = compute_adaptive_shading_solar(24.0, 12.0, 10, 6, 40.0, 160.0, 500.0);
        let o = generate_kinetic_origami_facade(24.0, 12.0, 10, 6, 40.0, 160.0);
        assert_eq!(o.cooling_savings_pct, s.cooling_savings_pct);
        assert_eq!(o.panel_count, 60);
    }

    #[test]
    fn pavilion_cassettes_toolpaths_and_volume() {
        let r = generate_robotic_timber_pavilion(18.0, 12.0, 5.0, 4, 12);
        assert_eq!(r.cassette_count, 48);
        assert_eq!(r.toolpaths.len(), 48);
        assert!(r.toolpaths.iter().all(|c| c.closed && c.points.len() == 4));
        assert!(r.total_cut_length_m > 0.0 && r.timber_volume_m3 > 0.0);
        assert!(r.mesh.triangle_count() > 0);
    }

    #[test]
    fn pavilion_heatmap_meta_and_base_at_zero() {
        let r = generate_robotic_timber_pavilion(18.0, 12.0, 5.0, 4, 12);
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("viridis meta");
        assert_eq!(meta.title, "Cassette Mitre Complexity");
        assert_eq!(meta.unit, "deg");
        assert_eq!(meta.palette, "viridis");
        assert!(meta.max_value >= meta.min_value);
        assert!(r.mesh.bounding_box().min.z.abs() < 0.01);
    }

    #[test]
    fn pavilion_clamps_rings_and_sectors() {
        let r = generate_robotic_timber_pavilion(18.0, 12.0, 5.0, 1, 3);
        assert_eq!(r.cassette_count, 2 * 6);
        let big = generate_robotic_timber_pavilion(18.0, 12.0, 5.0, 99, 99);
        assert_eq!(big.cassette_count, 8 * 24);
        assert_eq!(big.toolpaths.len(), 8 * 24);
    }

    #[test]
    fn pavilion_scales_with_span_and_is_deterministic() {
        let small = generate_robotic_timber_pavilion(10.0, 8.0, 3.0, 4, 12);
        let large = generate_robotic_timber_pavilion(24.0, 18.0, 6.0, 4, 12);
        assert!(large.timber_volume_m3 > small.timber_volume_m3);
        assert!(large.total_cut_length_m > small.total_cut_length_m);
        let again = generate_robotic_timber_pavilion(10.0, 8.0, 3.0, 4, 12);
        assert_eq!(small.total_cut_length_m, again.total_cut_length_m);
        assert_eq!(small.cassette_count, again.cassette_count);
    }
}
