//! Exercise the actual local-file CLI carrier using authored drawing entities.
//! Each note is a real MTEXT annotation, not comments or artificial padding.
use serde_json::Value;
use std::{fmt::Write as _, fs, path::PathBuf, process::Command, time::Instant};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn industrial_dxf_cli_review_keeps_every_source_byte_and_terminal_curve() {
    let root = Scratch(std::env::temp_dir().join(format!("tomo-industrial-dxf-{}", uuid::Uuid::new_v4())));
    fs::create_dir(&root.0).unwrap();
    let mut dxf = String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let line = |dxf: &mut String, id: usize, x: usize| {
        writeln!(dxf, "0\nLINE\n5\n{id:X}\n8\n0\n10\n{x}\n20\n230\n30\n0\n11\n{}\n21\n3230\n31\n0", x+2400).unwrap();
    };
    for n in 0..128 { line(&mut dxf,n+1,n*3000+150); }
    let mut note_count=0usize;
    while dxf.len() < 41*1024*1024 {
        let id = 129+note_count;
        writeln!(dxf, "0\nMTEXT\n5\n{id:X}\n8\n0\n10\n{}\n20\n{}\n30\n0\n40\n250\n41\n9000\n71\n1", (note_count%200)*3000,(note_count/200)*1500).unwrap();
        let mut msg = String::new();
        for (component, detail) in [
            ("Wall", "Verify partition alignment, finishes, movement joints, fire separation and services before closure."),
            ("Opening", "Verify head datum, clear width, threshold, door hardware, accessibility and the opening schedule."),
            ("Floor", "Coordinate slab steps, drainage falls, floor finishes, service routes and construction tolerances."),
            ("Roof", "Review slopes and drainage, roof penetration details, membrane transitions and access provisions."),
            ("Handover", "Record room datum, measured dimensions, inspection status, issue number and updated drawing reference."),
        ] {
            write!(msg, "Room {note_count:06}, {component}: {detail}\\P").unwrap();
        }
        let mut chunks=msg.as_bytes().chunks_exact(250);
        for chunk in &mut chunks { writeln!(dxf,"3\n{}",std::str::from_utf8(chunk).unwrap()).unwrap(); }
        writeln!(dxf,"1\n{}",std::str::from_utf8(chunks.remainder()).unwrap()).unwrap();
        note_count+=1;
    }
    line(&mut dxf,129+note_count,975150);
    dxf.push_str("0\nENDSEC\n0\nEOF\n");
    let input=root.0.join("building.dxf");
    let output=root.0.join("review.json");
    fs::write(&input,dxf.as_bytes()).unwrap();
    let start=Instant::now();
    let result=Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel","dxf-import-exact"]).arg(&input)
        .arg("--reviewed-partial-out").arg(&output)
        .arg("--with-source-evidence").output().unwrap();
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let receipt: Value=serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(receipt["source_records"].as_u64(),Some((129+note_count) as u64));
    assert_eq!(receipt["admitted_segments"],129);
    assert_eq!(receipt["omitted_source_records"].as_u64(),Some(note_count as u64));
    assert_eq!(receipt["complete_drawing"],false);
    let wire_bytes=fs::metadata(&output).unwrap().len();
    assert!(wire_bytes>41*1024*1024);
    let wire: Value=serde_json::from_reader(std::io::BufReader::new(fs::File::open(&output).unwrap())).unwrap();
    assert_eq!(wire["source_utf8"].as_str(),Some(dxf.as_str()));
    assert_eq!(wire["source_records"].as_array().unwrap().len(),129+note_count);
    assert_eq!(wire["source_records"].as_array().unwrap().last().unwrap()["kind"],"LINE");
    let cp=wire["checkpoint"].as_str().unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("industrial-dxf-cold",cp).unwrap();
    assert_eq!(cold.entities().count(),129);
    eprintln!("industrial CLI DXF: {} source bytes, {} notes, {} bundle bytes, {} cold curves, {:.3}s",dxf.len(),note_count,wire_bytes,cold.entities().count(),start.elapsed().as_secs_f64());
}
