//! Process-boundary validation: never reinterpret a non-Unicode OS argument
//! as an output path with a replacement character.
#[cfg(any(unix, windows))]
#[test]
fn invalid_argument_encoding_is_structured_and_never_panics() {
    use std::{ffi::OsString, process::Command};
    #[cfg(unix)]
    let bad = {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(vec![0xff])
    };
    #[cfg(windows)]
    let bad = {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[0xd800])
    };
    let result = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .arg("convert")
        .arg(bad)
        .args(["out.dxf", "--report-json"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(error["errorCode"], "INVALID_ARGUMENT_ENCODING");
    assert_eq!(error["error"], "argument 2 is not valid Unicode");
}
