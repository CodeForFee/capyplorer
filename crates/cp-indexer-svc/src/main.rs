//! capyplorer-indexer.exe
//!
//!   install    register + start the service (run elevated; the app does this through UAC once)
//!   uninstall  stop + remove it
//!   run        serve the pipe in the foreground (debugging, elevated console)
//!   (none)     entry point used by the Service Control Manager
//!
//! The service only ever answers "ENUM <drive>" with file names from the MFT.
//! It never writes, never touches file contents, and the pipe only accepts
//! interactive users on this machine (no network logons).

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use windows_service::service::*;
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

const NAME: &str = "CapyplorerIndexer";

define_windows_service!(ffi_main, service_main);

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("install") => exit(install()),
        Some("uninstall") => exit(uninstall()),
        Some("run") => serve(Arc::new(AtomicBool::new(false))),
        _ => {
            if let Err(e) = service_dispatcher::start(NAME, ffi_main) {
                eprintln!("not started by the service manager ({e}); try: capyplorer-indexer run");
                std::process::exit(1);
            }
        }
    }
}

fn exit(r: windows_service::Result<()>) {
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn install() -> windows_service::Result<()> {
    let mgr = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
    let info = ServiceInfo {
        name: OsString::from(NAME),
        display_name: OsString::from("Capyplorer Indexer"),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: std::env::current_exe().map_err(windows_service::Error::Winapi)?,
        launch_arguments: vec![],
        dependencies: vec![],
        account_name: None, // LocalSystem: needed to open volume handles
        account_password: None,
    };
    let svc = match mgr.create_service(&info, ServiceAccess::START | ServiceAccess::CHANGE_CONFIG) {
        Ok(s) => s,
        Err(_) => mgr.open_service(NAME, ServiceAccess::START)?, // already installed
    };
    let _ = svc.set_description("Reads NTFS file tables so Capyplorer search is instant. Names only, read-only.");
    let _ = svc.start::<&str>(&[]);
    Ok(())
}

fn uninstall() -> windows_service::Result<()> {
    let mgr = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    let svc = mgr.open_service(NAME, ServiceAccess::STOP | ServiceAccess::DELETE | ServiceAccess::QUERY_STATUS)?;
    let _ = svc.stop();
    svc.delete()
}

fn service_main(_args: Vec<OsString>) {
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let handle = match service_control_handler::register(NAME, move |c| match c {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            s2.store(true, Ordering::Relaxed);
            // Unblock ConnectNamedPipe by connecting once ourselves.
            let _ = std::fs::OpenOptions::new().read(true).write(true).open(cp_index::pipe::PIPE_NAME);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    }) {
        Ok(h) => h,
        Err(_) => return,
    };
    let status = |state, accept| ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: accept,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    };
    let _ = handle.set_service_status(status(ServiceState::Running, ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN));
    serve(stop);
    let _ = handle.set_service_status(status(ServiceState::Stopped, ServiceControlAccept::empty()));
}

/// Accept clients one at a time; each request is answered on its own thread.
fn serve(stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        let pipe = match create_pipe() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("pipe: {e}");
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        std::thread::spawn(move || {
            let mut reader = BufReader::new(&pipe);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                return;
            }
            let reply = handle(line.trim());
            let mut w = &pipe;
            let _ = w.write_all(&reply);
            let _ = w.flush();
        });
    }
}

fn handle(req: &str) -> Vec<u8> {
    let Some(drive) = req.strip_prefix("ENUM ") else {
        return b"ERR unknown request\n".to_vec();
    };
    // Only plain drive letters: "C:".
    let d = drive.as_bytes();
    if d.len() != 2 || !d[0].is_ascii_alphabetic() || d[1] != b':' {
        return b"ERR bad drive\n".to_vec();
    }
    match cp_index::mft::enum_volume(drive) {
        Ok(recs) => {
            let mut out = b"OK\n".to_vec();
            cp_index::mft::encode(&recs, &mut out);
            out
        }
        Err(e) => format!("ERR {e}\n").into_bytes(),
    }
}

/// One pipe instance, connected to a client. Interactive users may read/write;
/// SYSTEM and Administrators have full control; remote clients are rejected.
fn create_pipe() -> std::io::Result<std::fs::File> {
    use std::os::windows::io::FromRawHandle;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::*;

    let sddl = HSTRING::from("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)");
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(sddl.as_ptr()), SDDL_REVISION_1, &mut sd, None) }
        .map_err(std::io::Error::other)?;
    let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
    let name = HSTRING::from(cp_index::pipe::PIPE_NAME);
    let h = unsafe {
        CreateNamedPipeW(
            &name,
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            1 << 20,
            4096,
            0,
            Some(&sa),
        )
    };
    unsafe { let _ = LocalFree(Some(HLOCAL(sd.0))); }
    if h.is_invalid() {
        return Err(std::io::Error::last_os_error());
    }
    if let Err(e) = unsafe { ConnectNamedPipe(h, None) } {
        if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
            return Err(std::io::Error::other(e));
        }
    }
    Ok(unsafe { std::fs::File::from_raw_handle(h.0) })
}
