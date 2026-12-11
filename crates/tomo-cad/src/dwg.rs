//! Binary DWG header inspection.
//!
//! The TOMO3D engine imports DXF natively in pure Rust. DWG is a proprietary
//! binary format, so these helpers only *detect* a DWG and report a clear,
//! bilingual migration path to DXF (or an ODA/LibreDWG conversion).

use serde::{Deserialize, Serialize};

/// Result of inspecting the first bytes of a candidate CAD file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DwgHeaderInfo {
    pub is_dwg: bool,
    pub version_code: String,
    pub release_name: String,
    pub supported_directly: bool,
    pub hint_en: String,
    pub hint_zh: String,
}

/// Recognized DWG version signatures (6-byte ASCII codes at offset 0).
const DWG_VERSIONS: &[(&str, &str)] = &[
    ("AC1006", "AutoCAD R10"),
    ("AC1009", "AutoCAD R11/R12"),
    ("AC1012", "AutoCAD R13"),
    ("AC1014", "AutoCAD R14"),
    ("AC1015", "AutoCAD 2000"),
    ("AC1018", "AutoCAD 2004"),
    ("AC1021", "AutoCAD 2007"),
    ("AC1024", "AutoCAD 2010"),
    ("AC1027", "AutoCAD 2013"),
    ("AC1032", "AutoCAD 2018-2026"),
];

fn signature(bytes: &[u8]) -> Option<&str> {
    if bytes.len() < 6 {
        return None;
    }
    std::str::from_utf8(&bytes[..6]).ok()
}

/// Returns true when the byte stream starts with a known DWG version code.
pub fn is_binary_dwg(bytes: &[u8]) -> bool {
    signature(bytes)
        .map(|sig| DWG_VERSIONS.iter().any(|(code, _)| *code == sig))
        .unwrap_or(false)
}

/// Inspect a file's leading bytes and describe any DWG version found.
pub fn inspect_dwg_bytes(bytes: &[u8]) -> DwgHeaderInfo {
    let sig = signature(bytes).unwrap_or("");
    let matched = DWG_VERSIONS.iter().find(|(code, _)| *code == sig);

    if let Some((_, release_name)) = matched {
        DwgHeaderInfo {
            is_dwg: true,
            version_code: sig.to_string(),
            release_name: (*release_name).to_string(),
            supported_directly: false,
            hint_en: format!(
                "This is a binary DWG file ({}). TOMO3D's pure-Rust DXF engine opens .dxf files natively with zero external dependencies. Please re-save this drawing as DXF (AutoCAD: FILE > Save As > DXF, e.g. R2010/R2013) or convert it with a free tool such as ODA File Converter or LibreDWG, then open the resulting .dxf in TOMO3D.",
                release_name
            ),
            hint_zh: format!(
                "这是一个二进制 DWG 文件（{}）。TOMO3D 的纯 Rust DXF 引擎可直接原生打开 .dxf，无需任何外部依赖。请将此图纸另存为 DXF（AutoCAD：文件 > 另存为 > DXF，建议 R2010/R2013），或使用 ODA File Converter、LibreDWG 等免费工具转换后再在 TOMO3D 中打开生成的 .dxf 文件。",
                release_name
            ),
        }
    } else {
        DwgHeaderInfo {
            is_dwg: false,
            version_code: sig.to_string(),
            release_name: "Not a recognized binary DWG".to_string(),
            supported_directly: false,
            hint_en: "No DWG signature detected. Provide an ASCII or binary DXF file for native pure-Rust import.".to_string(),
            hint_zh: "未检测到 DWG 文件签名。请提供 ASCII 或二进制 DXF 文件，以便纯 Rust 引擎原生导入。".to_string(),
        }
    }
}
