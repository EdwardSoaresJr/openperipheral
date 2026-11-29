// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::inventory::Inventory;
use openperipheral_service::{MAX_REQUEST_BYTES, MockInventory, Mode, Service};
use openperipheral_windows::WindowsInventory;
use std::io::{self, BufRead, Read, Write};

fn serve<I: Inventory>(service: Service<I>) -> io::Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    let mut frame = Vec::new();
    loop {
        frame.clear();
        if (&mut stdin)
            .take((MAX_REQUEST_BYTES + 1) as u64)
            .read_until(b'\n', &mut frame)?
            == 0
        {
            return Ok(());
        }
        let terminated = frame.last() == Some(&b'\n');
        if terminated {
            frame.pop();
        }
        let response = service.dispatch(&frame);
        serde_json::to_writer(&mut stdout, &response).map_err(io::Error::other)?;
        stdout.write_all(b"\n")?;
        stdout.flush()?;
        if !terminated {
            return Ok(());
        }
    }
}

fn main() -> io::Result<()> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => serve(Service::new(WindowsInventory, Mode::PassiveInventory).expect("passive mode")),
        [mode] if mode == "--simulate" => {
            serve(Service::new(MockInventory, Mode::Simulation).expect("simulation mode"))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "use no arguments or --simulate",
        )),
    }
}
