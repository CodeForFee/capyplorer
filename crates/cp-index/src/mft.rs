//! Read every file name on an NTFS volume straight from the MFT via
//! FSCTL_ENUM_USN_DATA, the same trick Everything uses. Needs admin rights
//! (a volume handle), so it runs in the elevated indexer service or when the
//! app itself is elevated.

use crate::Rec;
use std::io;

/// Enumerate the MFT of `drive` ("C:"). Fails with PermissionDenied when not elevated.
pub fn enum_volume(drive: &str) -> io::Result<Vec<Rec>> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, ERROR_HANDLE_EOF, GENERIC_READ};
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Ioctl::{FSCTL_ENUM_USN_DATA, MFT_ENUM_DATA_V0};
    use windows::Win32::System::IO::DeviceIoControl;

    let dev = HSTRING::from(format!("\\\\.\\{}", drive.trim_end_matches('\\')));
    let h = unsafe {
        CreateFileW(
            &dev,
            GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    struct Close(windows::Win32::Foundation::HANDLE);
    impl Drop for Close {
        fn drop(&mut self) {
            unsafe { let _ = CloseHandle(self.0); }
        }
    }
    let _c = Close(h);

    let mut input = MFT_ENUM_DATA_V0 { StartFileReferenceNumber: 0, LowUsn: 0, HighUsn: i64::MAX };
    let mut buf = vec![0u8; 1 << 20];
    let mut out = Vec::with_capacity(500_000);
    loop {
        let mut got = 0u32;
        let r = unsafe {
            DeviceIoControl(
                h,
                FSCTL_ENUM_USN_DATA,
                Some(&input as *const _ as *const _),
                std::mem::size_of::<MFT_ENUM_DATA_V0>() as u32,
                Some(buf.as_mut_ptr() as *mut _),
                buf.len() as u32,
                Some(&mut got),
                None,
            )
        };
        if let Err(e) = r {
            if e.code() == ERROR_HANDLE_EOF.to_hresult() {
                break;
            }
            return Err(io::Error::from_raw_os_error(e.code().0 & 0xFFFF));
        }
        if got <= 8 {
            break;
        }
        input.StartFileReferenceNumber = u64::from_le_bytes(buf[..8].try_into().unwrap());
        parse_records(&buf[8..got as usize], &mut out);
    }
    Ok(out)
}

/// Parse a run of USN_RECORD_V2 structures.
pub fn parse_records(mut b: &[u8], out: &mut Vec<Rec>) {
    while b.len() >= 60 {
        let len = u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize;
        if len < 60 || len > b.len() {
            break;
        }
        let major = u16::from_le_bytes([b[4], b[5]]);
        if major == 2 {
            let frn = u64::from_le_bytes(b[8..16].try_into().unwrap());
            let parent = u64::from_le_bytes(b[16..24].try_into().unwrap());
            let attrs = u32::from_le_bytes(b[52..56].try_into().unwrap());
            let nlen = u16::from_le_bytes([b[56], b[57]]) as usize;
            let noff = u16::from_le_bytes([b[58], b[59]]) as usize;
            if noff + nlen <= len {
                let u16s: Vec<u16> = b[noff..noff + nlen].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                out.push(Rec { frn, parent, attrs, name: String::from_utf16_lossy(&u16s) });
            }
        }
        b = &b[len..];
    }
}

/// Compact wire format between the indexer service and the app:
/// `[u64 frn][u64 parent][u32 attrs][u16 len][utf8 name]` repeated.
pub fn encode(recs: &[Rec], out: &mut Vec<u8>) {
    for r in recs {
        out.extend_from_slice(&r.frn.to_le_bytes());
        out.extend_from_slice(&r.parent.to_le_bytes());
        out.extend_from_slice(&r.attrs.to_le_bytes());
        let n = &r.name.as_bytes()[..r.name.len().min(u16::MAX as usize)];
        out.extend_from_slice(&(n.len() as u16).to_le_bytes());
        out.extend_from_slice(n);
    }
}

pub fn decode(mut b: &[u8]) -> io::Result<Vec<Rec>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        if b.len() < 22 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "truncated record"));
        }
        let frn = u64::from_le_bytes(b[0..8].try_into().unwrap());
        let parent = u64::from_le_bytes(b[8..16].try_into().unwrap());
        let attrs = u32::from_le_bytes(b[16..20].try_into().unwrap());
        let n = u16::from_le_bytes([b[20], b[21]]) as usize;
        let name = b.get(22..22 + n).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "truncated name"))?;
        out.push(Rec { frn, parent, attrs, name: String::from_utf8_lossy(name).into_owned() });
        b = &b[22 + n..];
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_roundtrip() {
        let recs = vec![
            Rec { frn: 1, parent: 5, attrs: 0x10, name: "Thư mục".into() },
            Rec { frn: u64::MAX, parent: 0, attrs: 0, name: String::new() },
        ];
        let mut b = vec![];
        encode(&recs, &mut b);
        assert_eq!(decode(&b).unwrap(), recs);
        assert!(decode(&b[..b.len() - 1]).is_err());
    }

    #[test]
    fn usn_v2_parse() {
        let name: Vec<u8> = "ab.txt".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        let len = 60 + name.len() + 4; // padded
        let mut r = vec![0u8; len];
        r[0..4].copy_from_slice(&(len as u32).to_le_bytes());
        r[4..6].copy_from_slice(&2u16.to_le_bytes());
        r[8..16].copy_from_slice(&42u64.to_le_bytes());
        r[16..24].copy_from_slice(&5u64.to_le_bytes());
        r[52..56].copy_from_slice(&0x20u32.to_le_bytes());
        r[56..58].copy_from_slice(&(name.len() as u16).to_le_bytes());
        r[58..60].copy_from_slice(&60u16.to_le_bytes());
        r[60..60 + name.len()].copy_from_slice(&name);
        let mut two = r.clone();
        two.extend_from_slice(&r);
        let mut out = vec![];
        parse_records(&two, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], Rec { frn: 42, parent: 5, attrs: 0x20, name: "ab.txt".into() });
    }
}
