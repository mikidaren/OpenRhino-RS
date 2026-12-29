use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("tomo-dxf-building-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).expect("create isolated CLI test directory");
        Self(path)
    }

    fn invoke(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(["kernel", "dxf-building-evidence", "building.dxf"])
            .args(args)
            .output()
            .expect("launch actual tomo3d binary")
    }

    fn read_report(&self, args: &[&str]) -> (Vec<u8>, Value) {
        let output = self.invoke(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value = serde_json::from_slice(&output.stdout).expect("valid CLI JSON");
        (output.stdout, value)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Point = [f64; 2];

struct Drawing {
    contents: String,
    dimension_blocks: Vec<([Point; 2], Point)>,
    handle: u32,
    units_per_metre: f64,
    origin_m: Point,
    sin_cos: (f64, f64),
}

impl Drawing {
    fn new(degrees: f64, millimetres: bool) -> Self {
        let mut contents = format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n{}\n0\nENDSEC\n",
            if millimetres { 4 } else { 6 }
        );
        contents.push_str(
            "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n5\n80\n100\nAcDbSymbolTable\n70\n3\n",
        );
        for layer in ["MixedGeometry", "TextNotes", "Auxiliary"] {
            write!(
                contents,
                "0\nLAYER\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{layer}\n70\n0\n62\n7\n6\nCONTINUOUS\n"
            )
            .unwrap();
        }
        contents.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
        Self {
            contents,
            dimension_blocks: Vec::new(),
            handle: 0x100,
            units_per_metre: if millimetres { 1000. } else { 1. },
            origin_m: [310.125, -128.775],
            sin_cos: degrees.to_radians().sin_cos(),
        }
    }

    fn world_m(&self, [x, y]: Point) -> Point {
        let (sin, cos) = self.sin_cos;
        [
            self.origin_m[0] + x * cos - y * sin,
            self.origin_m[1] + x * sin + y * cos,
        ]
    }

    fn entity(&mut self, kind: &str, layer: &str) -> String {
        let handle = format!("{:X}", self.handle);
        self.handle += 1;
        let subclass = match kind {
            "LINE" => "AcDbLine",
            "LWPOLYLINE" => "AcDbPolyline",
            "CIRCLE" => "AcDbCircle",
            "TEXT" => "AcDbText",
            "DIMENSION" => "AcDbDimension",
            _ => panic!("unexpected fixture entity {kind}"),
        };
        write!(
            self.contents,
            "0\n{kind}\n5\n{handle}\n100\nAcDbEntity\n8\n{layer}\n100\n{subclass}\n"
        )
        .unwrap();
        handle
    }

    fn point(&mut self, group: u8, point: Point) {
        let [x, y] = self.world_m(point).map(|v| v * self.units_per_metre);
        write!(
            self.contents,
            "{group}\n{x:.9}\n{}\n{y:.9}\n{}\n0\n",
            group + 10,
            group + 20
        )
        .unwrap();
    }

    fn line(&mut self, a: Point, b: Point) -> String {
        let handle = self.entity("LINE", "MixedGeometry");
        self.point(10, a);
        self.point(11, b);
        handle
    }

    fn polyline(&mut self, vertices: &[Point], closed: bool) -> String {
        let handle = self.entity("LWPOLYLINE", "Auxiliary");
        write!(
            self.contents,
            "90\n{}\n70\n{}\n",
            vertices.len(),
            u8::from(closed)
        )
        .unwrap();
        for point in vertices {
            let [x, y] = self.world_m(*point).map(|v| v * self.units_per_metre);
            write!(self.contents, "10\n{x:.9}\n20\n{y:.9}\n").unwrap();
        }
        handle
    }

    fn text(&mut self, at: Point, text: &str) -> String {
        let handle = self.entity("TEXT", "TextNotes");
        self.point(10, at);
        write!(
            self.contents,
            "40\n{}\n1\n{text}\n100\nAcDbText\n",
            0.08 * self.units_per_metre
        )
        .unwrap();
        handle
    }

    fn bubble(&mut self, at: Point, label: &str) -> String {
        let handle = self.entity("CIRCLE", "Auxiliary");
        self.point(10, at);
        write!(self.contents, "40\n{}\n", 0.11 * self.units_per_metre).unwrap();
        self.text(at, label);
        handle
    }

    fn aligned_dimension(&mut self, a: Point, b: Point, trace: Point, nominal_m: f64) -> String {
        let handle = self.entity("DIMENSION", "TextNotes");
        self.dimension_blocks.push(([a, b], trace));
        write!(
            self.contents,
            "2\n*D{}\n70\n33\n",
            self.dimension_blocks.len()
        )
        .unwrap();
        self.point(10, trace);
        write!(
            self.contents,
            "1\n{:.4}\n",
            nominal_m * self.units_per_metre
        )
        .unwrap();
        self.contents.push_str("100\nAcDbAlignedDimension\n");
        self.point(13, a);
        self.point(14, b);
        handle
    }

    fn finish(mut self) -> String {
        // A normal DIMENSION has an anonymous display block. Its strokes
        // remain a separate source definition, not extra model-space lines.
        let mut blocks = String::from("0\nSECTION\n2\nBLOCKS\n");
        for (i, ([a, b], trace)) in self.dimension_blocks.iter().copied().enumerate() {
            let name = format!("*D{}", i + 1);
            let handle = 0x40 + i * 6;
            write!(blocks, "0\nBLOCK\n5\n{handle:X}\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockBegin\n2\n{name}\n70\n1\n10\n0\n20\n0\n30\n0\n3\n{name}\n1\n\n").unwrap();
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let length = dx.hypot(dy);
            let normal = [-dy / length, dx / length];
            let offset = (trace[0] - a[0]) * normal[0] + (trace[1] - a[1]) * normal[1];
            let shifted = |p: Point| [p[0] + normal[0] * offset, p[1] + normal[1] * offset];
            for (k, (u, v)) in [(a, shifted(a)), (shifted(a), shifted(b)), (b, shifted(b))]
                .into_iter()
                .enumerate()
            {
                let [ux, uy] = self.world_m(u).map(|p| p * self.units_per_metre);
                let [vx, vy] = self.world_m(v).map(|p| p * self.units_per_metre);
                write!(blocks, "0\nLINE\n5\n{:X}\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n10\n{ux:.9}\n20\n{uy:.9}\n30\n0\n11\n{vx:.9}\n21\n{vy:.9}\n31\n0\n", handle + 1 + k).unwrap();
            }
            write!(
                blocks,
                "0\nENDBLK\n5\n{:X}\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockEnd\n",
                handle + 4
            )
            .unwrap();
        }
        blocks.push_str("0\nENDSEC\n");
        let section = self
            .contents
            .find("0\nSECTION\n2\nENTITIES\n")
            .expect("fixture entities");
        self.contents.insert_str(section, &blocks);
        self.contents.push_str("0\nENDSEC\n0\nEOF\n");
        self.contents
    }
}

struct SourceWitnesses {
    rails: [String; 2],
    jambs: [String; 2],
    window_note: String,
    curtain_note: String,
    treads: [String; 2],
    break_line: String,
    arrow: String,
    landing: String,
    axis_line: String,
    bubble: String,
    cumulative_dimension: String,
    reverse_dimension: String,
}

fn opening(
    d: &mut Drawing,
    x: f64,
    y: f64,
    width: f64,
    rail_offsets: &[f64],
    label: &str,
) -> (String, [String; 2], String) {
    let end = x + width;
    let first = d.line([x, y + rail_offsets[0]], [end, y + rail_offsets[0]]);
    for offset in &rail_offsets[1..] {
        // Reversed source direction and ordinary 2 mm drafting endpoint drift.
        d.line([end - 0.002, y + *offset], [x + 0.002, y + *offset]);
    }
    let half_wall = 0.13;
    let jambs = [
        d.line([x, y - half_wall], [x, y + half_wall]),
        d.line([end, y - half_wall], [end, y + half_wall]),
    ];
    for off in [-half_wall, half_wall] {
        d.line([x - 1.2, y + off], [x, y + off]);
        d.line([end, y + off], [end + 1.2, y + off]);
    }
    let note = d.text([x + width / 2., y + 0.32], label);
    (first, jambs, note)
}

fn fixture(degrees: f64, millimetres: bool) -> (String, SourceWitnesses) {
    let mut d = Drawing::new(degrees, millimetres);
    let columns = [0., 3.6, 7.8, 12.3];
    let rows = [0., 2.65, 5.45, 8.35, 11.45, 14.75];
    let mut first_axis = None;
    let mut first_bubble = None;
    for (i, x) in columns.into_iter().enumerate() {
        let axis = d.line([x, -0.5], [x, 15.25]);
        let b = d.bubble([x, -0.5], &(i + 1).to_string());
        d.bubble([x, 15.25], &(i + 1).to_string());
        if i == 0 {
            first_axis = Some(axis);
            first_bubble = Some(b);
        }
    }
    for (y, label) in rows.into_iter().zip(["A", "B", "C", "D", "E", "F"]) {
        d.line([-0.5, y], [12.8, y]);
        d.bubble([-0.5, y], label);
        d.bubble([12.8, y], label);
    }
    let cumulative_dimension = d.aligned_dimension([-0.5, 14.75], [-0.5, 0.], [-1.2, 0.], 14.75);
    let reverse_dimension = d.aligned_dimension([12.3, -0.5], [7.8, -0.5], [7.8, -1.2], 4.5);
    d.aligned_dimension([0., -0.5], [3.6, -0.5], [3.6, -1.2], 3.6);
    let (rail_a, jambs, window_note) = opening(&mut d, 2., -9., 2., &[-0.045, 0.045], "C1821");
    let (rail_b, _, curtain_note) = opening(
        &mut d,
        8.,
        -9.,
        2.4,
        &[-0.075, -0.025, 0.025, 0.075],
        "MQ-07",
    );

    let stair_y = -17.;
    let mut treads = Vec::with_capacity(2);
    for (x, width) in [(0., 1.1), (1.4, 1.15)] {
        for i in 0..6 {
            let y = stair_y + 0.28 * f64::from(i);
            let drift = if i % 2 == 0 { 0. } else { 0.002 };
            let tread = d.line([x + drift, y], [x + width, y + drift]);
            if i == 0 {
                treads.push(tread);
            }
        }
    }
    let break_line = d.line([0., stair_y + 0.60], [1.1, stair_y + 0.72]);
    let arrow_end = [0.55, stair_y + 1.15];
    d.line([0.55, stair_y + 0.15], arrow_end);
    let arrow = d.polyline(
        &[[0.47, stair_y + 1.05], arrow_end, [0.63, stair_y + 1.05]],
        false,
    );
    d.text([0.66, stair_y + 1.18], "UP");
    d.line([1.95, stair_y + 1.23], [1.95, stair_y + 0.22]);
    d.polyline(
        &[
            [1.87, stair_y + 0.32],
            [1.95, stair_y + 0.22],
            [2.03, stair_y + 0.32],
        ],
        false,
    );
    d.text([2.08, stair_y + 0.19], "UP");
    let landing = d.polyline(
        &[
            [0., stair_y + 1.4],
            [2.55, stair_y + 1.4],
            [2.55, stair_y + 2.5],
            [0., stair_y + 2.5],
        ],
        true,
    );
    (
        d.finish(),
        SourceWitnesses {
            rails: [rail_a, rail_b],
            jambs,
            window_note,
            curtain_note,
            treads: treads.try_into().expect("two flight sources"),
            break_line,
            arrow,
            landing,
            axis_line: first_axis.expect("numbered grid"),
            bubble: first_bubble.expect("grid bubble"),
            cumulative_dimension,
            reverse_dimension,
        },
    )
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn array(value: &Value) -> &[Value] {
    value
        .as_array()
        .unwrap_or_else(|| panic!("expected array, got {value}"))
}

fn index(value: &Value) -> usize {
    value
        .as_u64()
        .unwrap_or_else(|| panic!("expected index, got {value}")) as usize
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("expected number, got {value}"))
}

fn near(value: &Value, expected: f64, tolerance: f64) {
    assert!(
        (number(value) - expected).abs() <= tolerance,
        "wanted {expected} ± {tolerance}, got {value}"
    );
}

fn line_ref(report: &Value, handle: &str) -> usize {
    array(&report["lines"])
        .iter()
        .position(|row| row["handle"] == handle)
        .unwrap_or_else(|| panic!("missing source line {handle}"))
}

fn locator_ref(report: &Value, handle: &str) -> usize {
    array(&report["labels"])
        .iter()
        .position(|row| row["source"]["handle"] == handle)
        .unwrap_or_else(|| panic!("missing text locator {handle}"))
}

fn has_ref(values: &Value, expected: usize) -> bool {
    array(values)
        .iter()
        .any(|v| v.as_u64() == Some(expected as u64))
}

fn assert_nominated_building_items(report: &Value, source: &SourceWitnesses, degrees: f64) {
    assert_eq!(report["measurement_verified"], false);
    assert_eq!(report["construction_approved"], false);

    for (opening_id, label_handle, width, thickness) in [
        (&source.rails[0], &source.window_note, 2., 0.09),
        (&source.rails[1], &source.curtain_note, 2.4, 0.15),
    ] {
        let rail = line_ref(report, opening_id);
        let label = locator_ref(report, label_handle);
        let windows = array(&report["windows"]);
        let opening = windows
            .iter()
            .find(|r| has_ref(&r["parallel_lines"], rail))
            .unwrap_or_else(|| panic!("missing opening containing rail {opening_id}: {windows:?}"));
        near(&opening["width_m"], width, 0.005);
        near(&opening["thickness_m"], thickness, 0.005);
        assert!(
            array(&opening["labels"])
                .iter()
                .any(|l| l[0].as_u64() == Some(label as u64)),
            "opening did not cite nearby annotation {label_handle}: {opening}"
        );
        if opening_id == &source.rails[0] {
            let serialized_end_lines = array(&opening["wall_end_lines"]);
            for handle in &source.jambs {
                let jamb = line_ref(report, handle);
                assert!(
                    serialized_end_lines
                        .iter()
                        .any(|lines| has_ref(lines, jamb)),
                    "missing jamb geometry {handle}: {opening}"
                );
            }
        }
    }

    let flights = array(&report["stairs"]);
    let mut matched = Vec::new();
    for tread in &source.treads {
        let line = line_ref(report, tread);
        let flight = flights
            .iter()
            .position(|r| has_ref(&r["tread_lines"], line))
            .unwrap_or_else(|| panic!("missing flight containing tread {tread}: {flights:?}"));
        matched.push(&flights[flight]);
        let flight = &flights[flight];
        assert_eq!(flight["tread_count"], 6);
        near(&flight["tread_spacing_m"], 0.28, 0.005);
        assert!(
            !flight["run_direction"].is_null(),
            "missing drawn arrow: {flight}"
        );
        assert!(
            array(&flight["landing_boundaries"]).iter().any(|line| {
                report["lines"][index(&line["transverse_boundary_line"])]["handle"]
                    == source.landing
            }),
            "missing adjacent landing evidence: {flight}"
        );
    }
    let left = matched[0];
    assert!(has_ref(
        &left["break_lines"],
        line_ref(report, &source.break_line)
    ));
    assert!(
        array(&left["arrow"]["head_lines"])
            .iter()
            .all(|line| { report["lines"][index(line)]["handle"] == source.arrow }),
        "arrowhead references must resolve to the authored LWPOLYLINE"
    );
    let direction = |flight: &Value| -> [f64; 2] {
        [
            number(&flight["run_direction"][0]),
            number(&flight["run_direction"][1]),
        ]
    };
    let (a, b) = (direction(matched[0]), direction(matched[1]));
    assert!(
        a[0] * b[0] + a[1] * b[1] < -0.99,
        "arrow directions disagree with switchback"
    );

    let grid = &report["axis_grid"];
    let families = array(&grid["families"]);
    let mut found = [false; 2];
    let find_dimension = |handle: &str| {
        array(&report["dimensions"])
            .iter()
            .position(|dim| dim["source"]["source"]["handle"] == handle)
            .unwrap_or_else(|| panic!("missing authored DIMENSION {handle}"))
    };
    let expected = [
        (
            find_dimension(&source.cumulative_dimension),
            "F",
            "A",
            5,
            14.75,
        ),
        (find_dimension(&source.reverse_dimension), "4", "3", 1, 4.5),
    ];
    for family in families {
        for witness in array(&family["dimension_matches"]) {
            for (slot, (dim, a, b, spans, distance)) in expected.iter().enumerate() {
                if witness["dimension"].as_u64() != Some(*dim as u64) {
                    continue;
                }
                let axes = array(&family["axes"]);
                assert_eq!(axes[index(&witness["from_axis"])]["label"], *a);
                assert_eq!(axes[index(&witness["to_axis"])]["label"], *b);
                assert_eq!(witness["span_count"], *spans);
                near(&witness["geometry_distance_m"], *distance, 0.005);
                near(&witness["nominal_m"], *distance, 1e-9);
                near(&witness["residual_m"], 0., 0.005);
                found[slot] = true;
            }
        }
    }
    assert_eq!(
        found,
        [true, true],
        "both directed span witnesses required: {grid}"
    );

    let axis_line = line_ref(report, &source.axis_line);
    let bubble_index = array(&report["circles"])
        .iter()
        .position(|circle| circle["source"]["handle"] == source.bubble)
        .expect("grid bubble source handle");
    assert!(
        families.iter().flat_map(|f| array(&f["axes"])).any(|axis| {
            axis["label"] == "1"
                && array(&axis["witnesses"]).iter().any(|witness| {
                    witness["line"].as_u64() == Some(axis_line as u64)
                        && array(&witness["bubbles"])
                            .iter()
                            .any(|bubble| bubble["circle"].as_u64() == Some(bubble_index as u64))
                })
        }),
        "numbered axis must reference its actual authored line and bubble"
    );

    let registration = &array(&grid["registrations"])[0];
    near(&registration["origin_m"][0], 310.125, 0.005);
    near(&registration["origin_m"][1], -128.775, 0.005);
    let (sin, cos) = degrees.to_radians().sin_cos();
    for (index, component) in [cos, sin].into_iter().enumerate() {
        near(&registration["x_positive"][index], component, 0.005);
    }
    for (index, component) in [-sin, cos].into_iter().enumerate() {
        near(&registration["y_positive"][index], component, 0.005);
    }
}

fn verify_source_pages(scratch: &Scratch, report: &Value, sha: &str, limit: usize) {
    let output = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .current_dir(&scratch.0)
        .args([
            "kernel",
            "dxf-prepare-source-pages",
            "building.dxf",
            "--include-ordinary-attributed",
            "--out",
            "pages",
            "--limit",
            &limit.to_string(),
            "--expect-source-sha256",
            sha,
        ])
        .output()
        .expect("launch source paging CLI");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let dir = scratch.0.join("pages");
    let manifest: Value =
        serde_json::from_slice(&fs::read(dir.join("index.json")).unwrap()).unwrap();
    assert_eq!(manifest["source_sha256"], sha);
    let decode = |entries: &Value| {
        array(entries)
            .iter()
            .map(|entry| {
                let bytes = fs::read(dir.join(entry["relative_path"].as_str().unwrap())).unwrap();
                assert_eq!(entry["sha256"], digest(&bytes));
                serde_json::from_slice::<Value>(&bytes).unwrap()
            })
            .collect::<Vec<_>>()
    };
    let geometry = decode(&manifest["geometry_pages"]);
    let locators = decode(&manifest["label_pages"]);
    assert!(
        geometry.len() > 1 && locators.len() > 1,
        "fixture must span multiple real pages"
    );
    let line_pages = array(&report["line_pages"]);
    assert_eq!(array(&report["lines"]).len(), line_pages.len());
    for (line, refs) in array(&report["lines"]).iter().zip(line_pages) {
        let record_page = index(&refs["record_page"]);
        let curve_page = index(&refs["curve_page"]);
        let record = &geometry[record_page]["report"]["source_records"]
            [index(&refs["record_index"]) % limit];
        let curve = &geometry[curve_page]["report"]["curves"][index(&refs["curve_index"]) % limit];
        assert_eq!(record["handle"], line["handle"]);
        assert_eq!(record["line"], line["source_line"]);
        assert_eq!(record["ordinal"], line["ordinal"]);
        assert_eq!(curve["segment"], line["segment"]);
        assert_eq!(curve["source_record"], line["ordinal"]);
    }
    for circle in array(&report["circles"]) {
        let page = &circle["page"];
        let record = &geometry[index(&page["record_page"])]["report"]["source_records"]
            [index(&page["record_index"]) % limit];
        assert_eq!(record, &circle["source"]);
        let curve = &geometry[index(&page["curve_page"])]["report"]["curves"]
            [index(&page["curve_index"]) % limit];
        assert_eq!(curve["source_record"], record["ordinal"]);
        assert_eq!(curve["segment"], circle["segment"]);
    }
    for dimension in array(&report["dimensions"]) {
        let page = &dimension["page"];
        let locator =
            &locators[index(&page["locator_page"])]["rows"][index(&page["locator_index"]) % limit];
        assert_eq!(locator, &dimension["source"]);
    }
    let label_pages = array(&report["label_pages"]);
    assert_eq!(array(&report["labels"]).len(), label_pages.len());
    for (label, refs) in array(&report["labels"]).iter().zip(label_pages) {
        let locator_page = index(&refs["locator_page"]);
        let source = &locators[locator_page]["rows"][index(&refs["locator_index"]) % limit];
        assert_eq!(source["source"], label["source"]);
        assert_eq!(source["occurrence_path"], label["occurrence_path"]);
        assert_eq!(source["display_text"], label["display_text"]);
    }
}

#[test]
fn actual_mm_dxf_rotated_grid_stairs_and_openings_prove_authored_source_pages() {
    let d = Scratch::new();
    let (source, witnesses) = fixture(90., true);
    let sha = digest(source.as_bytes());
    fs::write(d.0.join("building.dxf"), &source).unwrap();
    let args = [
        "--page-size",
        "7",
        "--tolerance-mm",
        "5",
        "--expect-source-sha256",
        &sha,
        "--include-ordinary-attributed",
    ];
    let (bytes, response) = d.read_report(&args);
    assert_eq!(response["inspection_only"], true);
    assert_eq!(response["source"]["source_sha256"], sha);
    assert_eq!(response["source"]["source_bytes"], source.len());
    let report = &response["report"];
    assert_nominated_building_items(report, &witnesses, 90.);
    verify_source_pages(&d, report, &sha, 7);
    assert_eq!(
        d.read_report(&args).0,
        bytes,
        "stdout evidence must be byte deterministic"
    );
    d.read_report(&[
        "--page-size",
        "7",
        "--out",
        "building-evidence.json",
        "--include-ordinary-attributed",
    ]);
    let file: Value =
        serde_json::from_slice(&fs::read(d.0.join("building-evidence.json")).unwrap()).unwrap();
    assert_eq!(file, response);
    assert_eq!(
        fs::read(d.0.join("building.dxf")).unwrap(),
        source.as_bytes()
    );
}

#[test]
fn actual_metres_dxf_preserves_oblique_decimal_building_measurements() {
    let d = Scratch::new();
    let (source, witnesses) = fixture(30., false);
    fs::write(d.0.join("building.dxf"), source).unwrap();
    let (_, response) = d.read_report(&["--units", "declared", "--tolerance-mm", "5"]);
    assert_nominated_building_items(&response["report"], &witnesses, 30.);
}

#[test]
fn pinned_source_mismatch_publishes_no_report_or_doc_edits() {
    let d = Scratch::new();
    let (source, _) = fixture(90., true);
    let path = d.0.join("building.dxf");
    fs::write(&path, &source).unwrap();
    let output = d.invoke(&[
        "--expect-source-sha256",
        &"0".repeat(64),
        "--out",
        "wrong-source.json",
    ]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .to_ascii_lowercase()
        .contains("mismatch"));
    assert!(!d.0.join("wrong-source.json").exists());
    assert_eq!(fs::read(path).unwrap(), source.as_bytes());
}
