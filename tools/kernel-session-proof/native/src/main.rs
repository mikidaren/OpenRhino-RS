#![forbid(unsafe_code)]
#[path = "../../../../apps/desktop/src-tauri/src/kernel_session_host.rs"]
mod kernel_session_host;
use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let host = kernel_session_host::NativeKernelSession::default();
    let stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    for line in stdin.lines() {
        let input = line?;
        let reply = host.dispatch(&input).map_err(io::Error::other)?;
        writeln!(stdout, "{}", reply)?;
        stdout.flush()?;
    }
    Ok(())
}
