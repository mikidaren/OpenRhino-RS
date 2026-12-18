#![forbid(unsafe_code)]
// Validation-only native runner: use the same host type as the desktop.
// Stage temporarily as crates/tomo-kernel-wasm/examples/planar_wire_native.rs.
#[path = "../../../apps/desktop/src-tauri/src/kernel_session_v2_host.rs"]
mod kernel_session_v2_host;

use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let host = kernel_session_v2_host::NativeKernelSessionV2::default();
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        writeln!(stdout, "{}", host.dispatch(&line?).map_err(io::Error::other)?)?;
        stdout.flush()?;
    }
    Ok(())
}
