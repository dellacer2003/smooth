//! Optional, console-subsystem host. It never starts the desktop shell.
#[path = "../wire.rs"]
mod wire;
pub const ORIGIN: &str = "chrome-extension://ndohgencokihkgbkgkojbbhbpdbkflka/";
use std::{fs::OpenOptions, io, os::windows::fs::OpenOptionsExt};

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() != Some(ORIGIN) {
        return Ok(());
    }
    let Some(name) = wire::channel() else { return Ok(()) };
    // Do not permit a pipe server to impersonate the browser host.
    let open = |name: &str| OpenOptions::new().read(true).write(true).custom_flags(0x00100000).open(name);
    let mut outbound = open(&name)?;
    let ticket = wire::read(&mut outbound)?;
    if ticket.len() != 16 {
        return Ok(());
    }
    let mut inbound = open(&format!("{name}-{:032x}", u128::from_le_bytes(ticket.try_into().unwrap())))?;
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(frame) = wire::read(&mut input) {
            if wire::write(&mut outbound, &frame).is_err() {
                break;
            }
        }
        std::process::exit(0);
    });
    let mut output = io::stdout().lock();
    while let Ok(frame) = wire::read(&mut inbound) {
        wire::write(&mut output, &frame)?;
    }
    Ok(())
}
