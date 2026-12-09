//! Client side of the indexer service's named pipe.
//! Protocol: client writes `ENUM C:\n`; server answers `OK\n` + wire records, or `ERR <msg>\n`, then closes.

use crate::Rec;
use std::io::{self, Read, Write};

pub const PIPE_NAME: &str = r"\\.\pipe\capyplorer-indexer";

/// Ask the elevated service for the MFT records of `drive`.
pub fn request_enum(drive: &str) -> io::Result<Vec<Rec>> {
    let mut p = std::fs::OpenOptions::new().read(true).write(true).open(PIPE_NAME)?;
    p.write_all(format!("ENUM {}\n", drive.trim_end_matches('\\')).as_bytes())?;
    let mut buf = Vec::new();
    p.read_to_end(&mut buf)?;
    parse_reply(&buf)
}

pub fn parse_reply(buf: &[u8]) -> io::Result<Vec<Rec>> {
    let nl = buf.iter().position(|&b| b == b'\n').ok_or_else(|| io::Error::other("bad reply"))?;
    let head = std::str::from_utf8(&buf[..nl]).unwrap_or("");
    match head {
        "OK" => crate::mft::decode(&buf[nl + 1..]),
        h => Err(io::Error::other(h.strip_prefix("ERR ").unwrap_or(h).to_string())),
    }
}

/// True when the service is listening. Does not consume a pipe instance.
pub fn available() -> bool {
    let name = windows::core::HSTRING::from(PIPE_NAME);
    unsafe { windows::Win32::System::Pipes::WaitNamedPipeW(&name, 1).as_bool() }
}
