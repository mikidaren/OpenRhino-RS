//! Reproducible post-parse scale workload for the DXF building detectors.
//!
//! Build once: cargo build --locked --release -p tomo-cad --example dxf_building_evidence_scale
//! Run twice per size: /usr/bin/time -f 'wall=%e peak_rss_kib=%M' target/release/examples/dxf_building_evidence_scale 100000
//! Repeat with 1000000. Compare digest/count lines separately from elapsed_ms.
//! This exercises real detector inputs, not a bypass or a DXF parser benchmark.
use std::error::Error;
use std::fmt::{self, Debug, Write};
use std::time::Instant;
use tomo_cad::{
    dxf_architectural_evidence::{ArchitecturalLabel, ArchitecturalLine},
    dxf_axis_chain_evidence::{axis_chain_evidence, AxisChainOptions, AxisCircle, AxisDimension},
    dxf_parallel_window_evidence::{parallel_window_evidence, ParallelWindowEvidenceOptions},
    dxf_stair_evidence::stair_evidence,
    exact_dxf_profile::label_locator::LabelSourceKey,
};

type Point = [f64; 3];

#[derive(Default)]
struct Drawing {
    lines: Vec<ArchitecturalLine>,
    labels: Vec<ArchitecturalLabel>,
    circles: Vec<AxisCircle>,
    dimensions: Vec<AxisDimension>,
}

fn point(x: f64, y: f64) -> Point {
    [x, y, 0.]
}

fn transformed(o: Point, s: f64, c: f64, [x, y]: [f64; 2]) -> Point {
    [o[0] + c * x - s * y, o[1] + s * x + c * y, o[2]]
}

impl Drawing {
    fn line(&mut self, a: Point, b: Point) {
        let id = self.lines.len();
        // Model-source witnesses rather than repeated padding.
        self.lines.push(ArchitecturalLine {
            ordinal: id,
            source_line: 11 + 18 * id,
            handle: Some(format!("{:X}", id + 32)),
            source_kind: "LINE".into(),
            occurrence_path: Vec::new(),
            array_cells: vec![],
            segment: 0,
            endpoints_m: [a, b],
        });
    }

    fn label(&mut self, label: String, anchor_m: Point) {
        let id = self.labels.len();
        self.labels.push(ArchitecturalLabel {
            source: LabelSourceKey {
                line: 40_000_011 + 18 * id,
                handle: Some(format!("{:X}", 4_000_000 + id)),
                array_cell: None,
            },
            occurrence_path: Vec::new(),
            raw_text: label.clone(),
            display_text: label,
            text_encoding:None,
            anchor_m,
        });
    }

    fn opening(&mut self, origin: Point, angle: f64, label: &str) {
        let (s, c) = angle.sin_cos();
        let p = |x, y| transformed(origin, s, c, [x, y]);
        for y in [-0.045, 0.045] {
            self.line(p(0., y), p(2., y));
        }
        for x in [0., 2.] {
            self.line(p(x, -0.135), p(x, 0.135));
        }
        for y in [-0.135, 0.135] {
            self.line(p(-1.1, y), p(0., y));
            self.line(p(2., y), p(3.3, y));
        }
        self.label(label.into(), p(1., 0.24));
    }

    fn flight(&mut self, origin: Point, angle: f64, up: bool) {
        let (s, c) = angle.sin_cos();
        let p = |x, y| transformed(origin, s, c, [x, y]);
        for i in 0..7 {
            let y = i as f64 * 0.28;
            self.line(p(0., y), p(1.2, y));
        }
        for x in [0., 1.2] {
            self.line(p(x, -0.8), p(x, 0.));
            self.line(p(x, 0.), p(x, 1.68));
            self.line(p(x, 1.68), p(x, 2.45));
        }
        self.line(p(0., -0.8), p(1.2, -0.8));
        self.line(p(0., 2.45), p(1.2, 2.45));
        self.line(p(-0.08, 0.72), p(1.28, 0.98));
        let (tail, head, back) = if up {
            (0.14, 1.55, 1.35)
        } else {
            (1.55, 0.14, 0.34)
        };
        self.line(p(0.6, tail), p(0.6, head));
        self.line(p(0.45, back), p(0.6, head));
        self.line(p(0.75, back), p(0.6, head));
    }

    fn axis_grid(&mut self, origin: Point, angle: f64) {
        let (s, c) = angle.sin_cos();
        let p = |x, y| transformed(origin, s, c, [x, y]);
        for (offset, label) in [
            (0., "A"),
            (3.5, "B"),
            (7.5, "C"),
            (12., "D"),
            (16.5, "E"),
            (20., "F"),
        ] {
            self.line(p(offset, -3.), p(offset, 18.));
            let center_m = p(offset, -3.2);
            self.circles.push(AxisCircle {
                center_m,
                radius_m: 0.2,
            });
            self.label(label.into(), center_m);
        }
        for (offset, label) in [(0., "1"), (4., "2"), (10., "3"), (15., "4")] {
            self.line(p(-3., offset), p(23., offset));
            let center_m = p(-3.2, offset);
            self.circles.push(AxisCircle {
                center_m,
                radius_m: 0.2,
            });
            self.label(label.into(), center_m);
        }
        for (from, to, nominal_m) in [(0., 3.5, 3.5), (0., 20., 20.)] {
            self.dimensions.push(AxisDimension {
                extension_points_m: [p(from, -1.), p(to, -1.)],
                baseline_direction: [c, s, 0.],
                nominal_m: Some(nominal_m),
            });
        }
        self.dimensions.push(AxisDimension {
            extension_points_m: [p(-1., 15.), p(-1., 10.)],
            baseline_direction: [s, -c, 0.],
            nominal_m: Some(5.),
        });
    }

    fn common_endpoint_strokes(&mut self, count: usize) {
        let a = point(-1600., -1700.);
        for i in 0..count {
            // A dense fan has identical first endpoints and changing spans.
            // A start-only spatial bin still causes quadratic pair checking.
            let length = 3. + 0.021 * i as f64;
            let angle = ((i % 67) as f64 - 33.) * 0.0061;
            let (s, c) = angle.sin_cos();
            self.line(a, point(a[0] + c * length, a[1] + s * length));
        }
    }

    fn fill_to(&mut self, count: usize) {
        let mut cell = 0usize;
        while self.lines.len() < count {
            // Distinct bays, with four orientations. Include same-length rails,
            // longer wall edges, and almost regular treads to stress candidate
            // searches, not just trivial rejection of short line segments.
            let o = point(
                12. * (cell % 208) as f64 + 0.137,
                11. * (cell / 208) as f64 + 0.231,
            );
            let angle = [0., std::f64::consts::FRAC_PI_2, 0.37, -0.71][cell % 4];
            let (s, c) = angle.sin_cos();
            let p = |x, y| transformed(o, s, c, [x, y]);
            let mut lines = [
                ([0., 0.], [2.4, 0.]),
                ([0., 0.08], [2.4, 0.08]),
                ([0., 0.16], [2.4, 0.16]),
                ([0., -0.06], [0., 0.29]), // one end only; no wall proof
                ([0., 0.52], [2.4, 0.52]),
                ([0., 0.93], [2.4, 0.93]),
                ([0., 1.19], [2.4, 1.19]),
                ([0., 1.6], [2.4, 1.6]), // alternates inside/outside tread range
                ([0., -1.4], [5.5, -1.4]),
                ([0., -1.23], [5.5, -1.23]),
                ([2.7, 0.], [5.5, 2.9]),
                ([3.1, 0.], [5.5, 3.3]),
                ([3.3, -0.4], [5.8, -0.4]),
                ([3.3, -0.1], [5.8, -0.1]),
                ([3.3, 0.38], [5.8, 0.38]),
                ([3.3, 0.63], [5.8, 0.63]),
            ];
            // Real small authored decimal variation, with each bay still
            // retaining the same misleading local patterns.
            let jog = (cell % 5) as f64 * 0.001;
            lines[11].1[0] += jog;
            for ([x0, y0], [x1, y1]) in lines {
                if self.lines.len() == count {
                    break;
                }
                self.line(p(x0, y0), p(x1, y1));
            }
            if cell % 3 == 0 {
                self.label(format!("ROOM {}", cell + 10), p(0.2, 1.35));
            }
            cell += 1;
        }
    }
}

struct StableFingerprint(u64);
impl Write for StableFingerprint {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
        Ok(())
    }
}
fn receipt(value: &impl Debug) -> Result<u64, fmt::Error> {
    let mut hash = StableFingerprint(0xcbf29ce484222325);
    write!(&mut hash, "{value:?}")?;
    Ok(hash.0)
}

fn main() -> Result<(), Box<dyn Error>> {
    let n = std::env::args()
        .nth(1)
        .as_deref()
        .unwrap_or("100000")
        .parse::<usize>()?;
    if !(100..=2_000_000).contains(&n) {
        return Err("segment count must be between 100 and 2000000".into());
    }
    let start = Instant::now();
    let mut fixture = Drawing {
        lines: Vec::with_capacity(n),
        ..Drawing::default()
    };
    fixture.opening(point(-200., -60.), 0., "C1821");
    fixture.opening(point(-180., -60.), 0.52, "MQ-07");
    fixture.flight(point(-160., -60.), -0.39, true);
    fixture.flight(point(-150., -60.), 0.42, false);
    fixture.axis_grid(point(-60., -60.), std::f64::consts::FRAC_PI_2);
    let common_endpoint_lines = n / 100;
    fixture.common_endpoint_strokes(common_endpoint_lines);
    fixture.fill_to(n);
    println!("lines={} labels={} circles={} dimensions={} common_endpoint_lines={} fixture_elapsed_ms={:.3}",
        fixture.lines.len(), fixture.labels.len(), fixture.circles.len(), fixture.dimensions.len(), common_endpoint_lines,
        start.elapsed().as_secs_f64() * 1000.);

    let start = Instant::now();
    let windows = parallel_window_evidence(
        &fixture.lines,
        &fixture.labels,
        ParallelWindowEvidenceOptions::default(),
    )?;
    let elapsed = start.elapsed();
    if ![[0, 1], [8, 9]].iter().all(|witnesses| {
        windows
            .iter()
            .any(|w| witnesses.iter().all(|i| w.parallel_lines.contains(i)))
    }) {
        return Err("missing seeded window evidence".into());
    }
    println!(
        "windows={} digest={:016x} elapsed_ms={:.3}",
        windows.len(),
        receipt(&windows)?,
        elapsed.as_secs_f64() * 1000.
    );

    let start = Instant::now();
    let stairs = stair_evidence(&fixture.lines, &fixture.labels, 0.005);
    let elapsed = start.elapsed();
    if ![16, 35].iter().all(|i| {
        stairs
            .iter()
            .any(|s| s.tread_count == 7 && s.tread_lines.contains(i))
    }) {
        return Err("missing seeded stair evidence".into());
    }
    println!(
        "stairs={} digest={:016x} elapsed_ms={:.3}",
        stairs.len(),
        receipt(&stairs)?,
        elapsed.as_secs_f64() * 1000.
    );

    let start = Instant::now();
    let grid = axis_chain_evidence(
        &fixture.lines,
        &fixture.labels,
        &fixture.circles,
        &fixture.dimensions,
        AxisChainOptions::default(),
    )?;
    let elapsed = start.elapsed();
    if grid.families.len() < 2 || grid.registrations.is_empty() || grid.matched_dimension_count < 3
    {
        return Err("missing seeded axis and cumulative dimensions evidence".into());
    }
    println!(
        "axis_families={} registrations={} matched_dimensions={} digest={:016x} elapsed_ms={:.3}",
        grid.families.len(),
        grid.registrations.len(),
        grid.matched_dimension_count,
        receipt(&grid)?,
        elapsed.as_secs_f64() * 1000.
    );
    Ok(())
}
