//! Fixed local fields only. No remote query API, machine identifiers or domain names.
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        NetworkManagement::NetManagement::*,
        System::{Registry::*, Services::*},
    },
};

fn windows_build() -> Option<String> {
    let mut buf = [0u16; 32];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: Static NUL-terminated strings, aligned storage and byte capacity.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    let end = buf.iter().position(|n| *n == 0)?;
    let build = String::from_utf16(&buf[..end]).ok()?;
    build.parse::<u32>().ok().map(|n| n.to_string())
}

fn membership() -> &'static str {
    let mut name = PWSTR::null();
    let mut status = NETSETUP_JOIN_STATUS::default();
    // SAFETY: Null server means this device. Free the API-owned name without reading it.
    unsafe {
        if NetGetJoinInformation(PCWSTR::null(), &mut name, &mut status) != 0 {
            return "unknown";
        }
        if !name.is_null() {
            let _ = NetApiBufferFree(Some(name.0.cast()));
        }
    }
    if status == NetSetupDomainName {
        "domain"
    } else if status == NetSetupWorkgroupName {
        "workgroup"
    } else if status == NetSetupUnjoined {
        "unjoined"
    } else {
        "unknown"
    }
}

fn service(name: PCWSTR) -> &'static str {
    let mut status = SERVICE_STATUS::default();
    // SAFETY: Only the local manager is opened. Callers use static service names.
    // Release each successful handle even when the next operation fails.
    unsafe {
        let Ok(manager) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return "unavailable";
        };
        let handle = OpenServiceW(manager, name, SERVICE_QUERY_STATUS);
        let _ = CloseServiceHandle(manager);
        let Ok(handle) = handle else {
            return "unavailable";
        };
        let result = QueryServiceStatus(handle, &mut status);
        let _ = CloseServiceHandle(handle);
        if result.is_err() {
            return "unavailable";
        }
    }
    match status.dwCurrentState {
        SERVICE_STOPPED => "stopped",
        SERVICE_RUNNING => "running",
        SERVICE_PAUSED => "paused",
        _ => "transitioning",
    }
}

pub(super) fn report() -> String {
    format!(
        "Windows build {} · {}\nPrint Spooler: {}\nWindows Time: {}\nDNS Client: {}",
        windows_build().as_deref().unwrap_or("unknown"),
        membership(),
        service(w!("Spooler")),
        service(w!("W32Time")),
        service(w!("Dnscache"))
    )
}

#[test]
fn bounded_local_report() {
    let report = report();
    assert_eq!(report.lines().count(), 4);
    assert!(report.len() < 256);
    assert!(!report.contains('\\'));
    assert!(windows_build().is_some());
}
