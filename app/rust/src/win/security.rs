//! Token membership and privilege helpers.

use super::{Error, OwnedHandle, Result, record, wide};
use std::{
    ffi::c_void,
    ptr::NonNull,
    slice,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, ERROR_SUCCESS, GetLastError, HANDLE, LUID,
    NTSTATUS, SetLastError, WIN32_ERROR,
};
use windows::Win32::Security::Authentication::Identity::{
    LSA_HANDLE, LSA_OBJECT_ATTRIBUTES, LsaClose, LsaFreeMemory, LsaNtStatusToWinError,
    LsaOpenPolicy, LsaQueryInformationPolicy, POLICY_ACCOUNT_DOMAIN_INFO,
    POLICY_VIEW_LOCAL_INFORMATION, PolicyAccountDomainInformation,
};
use windows::Win32::Security::{
    AdjustTokenPrivileges, AllocateAndInitializeSid, CheckTokenMembership, FreeSid, GetLengthSid,
    IsValidSid, LUID_AND_ATTRIBUTES, LookupAccountSidW, LookupPrivilegeValueW, PSID,
    SE_PRIVILEGE_ENABLED, SECURITY_NT_AUTHORITY, SID_NAME_USE, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::SystemInformation::{
    ComputerNamePhysicalDnsHostname, GetComputerNameExW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{BOOL, PCWSTR, PWSTR};

pub struct AccountDomain {
    pub name: String,
    pub sid: String,
}

struct LsaPolicy(LSA_HANDLE);
impl Drop for LsaPolicy {
    fn drop(&mut self) {
        // SAFETY: This handle was opened by LsaOpenPolicy and is owned here.
        let status = unsafe { LsaClose(self.0) };
        if status.is_err() {
            record(lsa_error("LsaClose", status));
        }
    }
}

struct LsaBuffer(NonNull<c_void>);
impl Drop for LsaBuffer {
    fn drop(&mut self) {
        // SAFETY: This buffer was allocated by LsaQueryInformationPolicy and is owned here.
        let status = unsafe { LsaFreeMemory(Some(self.0.as_ptr())) };
        if status.is_err() {
            record(lsa_error("LsaFreeMemory", status));
        }
    }
}

fn lsa_error(op: &'static str, status: NTSTATUS) -> Error {
    // SAFETY: LsaNtStatusToWinError only converts the status value.
    let code = unsafe { LsaNtStatusToWinError(status) };
    Error::from_win(
        op,
        windows::core::Error::from_hresult(WIN32_ERROR(code).to_hresult()),
    )
}

pub fn computer_name() -> Result<String> {
    let mut buffer = vec![0_u16; 64];
    for _ in 0..3 {
        let mut size = buffer.len() as u32;
        // SAFETY: buffer is writable for size UTF-16 units and size is a writable count.
        match unsafe {
            GetComputerNameExW(
                ComputerNamePhysicalDnsHostname,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut size,
            )
        } {
            Ok(()) => {
                let text = wide::from_wide(&buffer[..(size as usize).min(buffer.len())]);
                return if text.is_empty() {
                    Err(Error::msg("GetComputerNameExW", "empty host name"))
                } else {
                    Ok(text)
                };
            }
            Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() && size <= 4096 => {
                buffer.resize(size as usize + 1, 0);
            }
            Err(error) => return Err(Error::from_win("GetComputerNameExW", error)),
        }
    }
    Err(Error::msg(
        "GetComputerNameExW",
        "host name kept growing during the read",
    ))
}

pub fn account_domain() -> Result<AccountDomain> {
    let attributes = LSA_OBJECT_ATTRIBUTES {
        Length: size_of::<LSA_OBJECT_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    let mut handle = LSA_HANDLE::default();
    // SAFETY: attributes and handle are live; only local view rights are requested.
    let status = unsafe {
        LsaOpenPolicy(
            None,
            &attributes,
            POLICY_VIEW_LOCAL_INFORMATION as u32,
            &mut handle,
        )
    };
    if status.is_err() {
        return Err(lsa_error("LsaOpenPolicy", status));
    }
    let policy = LsaPolicy(handle);
    let mut raw: *mut c_void = std::ptr::null_mut();
    // SAFETY: The policy handle is live and raw is a writable output pointer.
    let status =
        unsafe { LsaQueryInformationPolicy(policy.0, PolicyAccountDomainInformation, &mut raw) };
    let buffer = NonNull::new(raw).map(LsaBuffer);
    if status.is_err() {
        return Err(lsa_error("LsaQueryInformationPolicy", status));
    }
    let buffer = buffer.ok_or_else(|| {
        Error::msg(
            "LsaQueryInformationPolicy",
            "null account domain on success",
        )
    })?;
    // SAFETY: A successful query returns a POLICY_ACCOUNT_DOMAIN_INFO held by buffer.
    let info = unsafe { &*buffer.0.as_ptr().cast::<POLICY_ACCOUNT_DOMAIN_INFO>() };
    let name = if info.DomainName.Buffer.is_null() {
        String::new()
    } else {
        // SAFETY: Buffer holds Length bytes of UTF-16 owned by the LSA allocation.
        let units = unsafe {
            slice::from_raw_parts(
                info.DomainName.Buffer.0,
                usize::from(info.DomainName.Length) / 2,
            )
        };
        String::from_utf16_lossy(units)
    };
    let sid = sid_from_psid(info.DomainSid)
        .ok_or_else(|| Error::msg("LsaQueryInformationPolicy", "malformed account domain SID"))?;
    Ok(AccountDomain { name, sid })
}

fn sid_from_psid(sid: PSID) -> Option<String> {
    // SAFETY: IsValidSid accepts any pointer the LSA returned for a SID.
    if sid.0.is_null() || !unsafe { IsValidSid(sid) }.as_bool() {
        return None;
    }
    // SAFETY: The SID was validated above, so GetLengthSid reads its own header.
    let length = unsafe { GetLengthSid(sid) } as usize;
    // SAFETY: A valid SID spans exactly GetLengthSid bytes inside its allocation.
    let bytes = unsafe { slice::from_raw_parts(sid.0.cast::<u8>(), length) };
    sid_text(bytes)
}

pub fn account_domains_of(
    sids: Vec<String>,
    budget: Duration,
) -> (Vec<(String, Option<String>)>, Option<Error>) {
    let total = sids.len();
    if total == 0 {
        return (Vec::new(), None);
    }
    let deadline = Instant::now() + budget;
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("sid-domain-lookup".into())
        .spawn(move || {
            for sid in sids {
                let domain = super::catch_panic(|| account_domain_of(&sid))
                    .ok()
                    .and_then(Result::ok);
                if sender.send((sid, domain)).is_err() {
                    return;
                }
            }
        });
    if spawned.is_err() {
        return (
            Vec::new(),
            Some(Error::msg(
                "LookupAccountSidW",
                "unable to start lookup worker",
            )),
        );
    }
    let mut resolved = Vec::new();
    while resolved.len() < total {
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(result) => resolved.push(result),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let error = Error {
                    op: "LookupAccountSidW",
                    code: 1460,
                    detail: format!(
                        "{} of {total} profile lookups exceeded {} ms",
                        total - resolved.len(),
                        budget.as_millis()
                    ),
                };
                return (resolved, Some(error));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return (
                    resolved,
                    Some(Error::msg(
                        "LookupAccountSidW",
                        "lookup worker ended without all results",
                    )),
                );
            }
        }
    }
    (resolved, None)
}

fn account_domain_of(sid: &str) -> Result<String> {
    let bytes =
        sid_bytes(sid).ok_or_else(|| Error::msg("LookupAccountSidW", "malformed SID text"))?;
    let mut words: Vec<u32> = bytes
        .chunks(4)
        .map(|chunk| {
            let mut word = [0_u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            u32::from_ne_bytes(word)
        })
        .collect();
    let mut name = vec![0_u16; 256];
    let mut domain = vec![0_u16; 256];
    for _ in 0..2 {
        let mut name_length = name.len() as u32;
        let mut domain_length = domain.len() as u32;
        let mut kind = SID_NAME_USE::default();
        // SAFETY: The aligned SID copy and both buffers are live for their advertised lengths.
        let result = unsafe {
            LookupAccountSidW(
                PCWSTR::null(),
                PSID(words.as_mut_ptr().cast()),
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_length,
                Some(PWSTR(domain.as_mut_ptr())),
                &mut domain_length,
                &mut kind,
            )
        };
        match result {
            Ok(()) => return Ok(wide::from_wide(&domain)),
            Err(error)
                if error.code() == ERROR_INSUFFICIENT_BUFFER.to_hresult()
                    && name_length <= 4096
                    && domain_length <= 4096 =>
            {
                name.resize((name_length as usize).max(name.len()), 0);
                domain.resize((domain_length as usize).max(domain.len()), 0);
            }
            Err(error) => return Err(Error::from_win("LookupAccountSidW", error)),
        }
    }
    Err(Error::msg(
        "LookupAccountSidW",
        "account name kept growing during the lookup",
    ))
}

pub fn sid_text(bytes: &[u8]) -> Option<String> {
    let revision = *bytes.first()?;
    let count = usize::from(*bytes.get(1)?);
    if bytes.len() != 8 + count * 4 {
        return None;
    }
    let authority = bytes[2..8]
        .iter()
        .fold(0_u64, |value, byte| value << 8 | u64::from(*byte));
    let mut text = if authority >> 32 == 0 {
        format!("S-{revision}-{authority}")
    } else {
        format!("S-{revision}-0x{authority:012X}")
    };
    for chunk in bytes[8..].as_chunks::<4>().0 {
        text.push_str(&format!("-{}", u32::from_le_bytes(*chunk)));
    }
    Some(text)
}

pub fn sid_bytes(text: &str) -> Option<Vec<u8>> {
    let mut parts = text.strip_prefix("S-")?.split('-');
    let revision: u8 = parts.next()?.parse().ok()?;
    let authority: u64 = parts.next()?.parse().ok()?;
    let subs = parts
        .map(|part| part.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if authority >> 48 != 0 || subs.is_empty() || subs.len() > 15 {
        return None;
    }
    let mut bytes = vec![revision, subs.len() as u8];
    bytes.extend_from_slice(&authority.to_be_bytes()[2..]);
    for sub in subs {
        bytes.extend_from_slice(&sub.to_le_bytes());
    }
    Some(bytes)
}

struct OwnedSid(PSID);
impl Drop for OwnedSid {
    fn drop(&mut self) {
        // SAFETY: This SID was allocated by AllocateAndInitializeSid and is owned here.
        unsafe { FreeSid(self.0) };
    }
}

/// Checks enabled membership in the built-in Administrators group for this token.
pub fn is_admin() -> bool {
    let mut sid = PSID::default();
    // SAFETY: The authority and output pointer are valid; two RID subauthorities are supplied.
    if unsafe {
        AllocateAndInitializeSid(
            &SECURITY_NT_AUTHORITY,
            2,
            32,
            544,
            0,
            0,
            0,
            0,
            0,
            0,
            &mut sid,
        )
    }
    .is_err()
    {
        record(super::Error::last("AllocateAndInitializeSid"));
        return false;
    }
    let sid = OwnedSid(sid);
    let mut member = BOOL::default();
    // SAFETY: sid is live; a null token selects the effective token and member is writable.
    match unsafe { CheckTokenMembership(None, sid.0, &mut member) } {
        Ok(()) => member.as_bool(),
        Err(error) => {
            record(super::Error::from_win("CheckTokenMembership", error));
            false
        }
    }
}

/// Enables a named token privilege, returning false if it cannot be assigned.
pub fn enable_privilege(name: &str) -> bool {
    match try_enable_privilege(name) {
        Ok(()) => true,
        Err(error) => {
            record(error);
            false
        }
    }
}

fn try_enable_privilege(name: &str) -> Result<()> {
    if name.is_empty() || name.contains('\0') {
        return Err(Error::msg(
            "LookupPrivilegeValueW",
            "invalid privilege name",
        ));
    }
    let mut token = HANDLE::default();
    // C# parity: Services/Win32/EventLogApi.cs:386
    // SAFETY: The pseudo process handle is borrowed; token is a writable output.
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
    }
    .map_err(|e| Error::from_win("OpenProcessToken", e))?;
    // SAFETY: OpenProcessToken returned a uniquely owned, CloseHandle-compatible handle.
    let token = unsafe { OwnedHandle::from_raw(token) }?;
    let name = wide::to_wide(name);
    let mut luid = LUID::default();
    // SAFETY: The NUL-terminated name and writable LUID live through the call.
    unsafe { LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(name.as_ptr()), &mut luid) }
        .map_err(|e| Error::from_win("LookupPrivilegeValueW", e))?;
    let privileges = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    // SAFETY: The token and SDK structure are live; no previous-state buffer is requested.
    unsafe {
        SetLastError(ERROR_SUCCESS);
        AdjustTokenPrivileges(token.as_raw(), false, Some(&privileges), 0, None, None)
    }
    .map_err(|e| Error::from_win("AdjustTokenPrivileges", e))?;
    // BOOL success can still mean ERROR_NOT_ALL_ASSIGNED; capture before closing the token.
    // SAFETY: GetLastError only reads the calling thread's error state.
    if unsafe { GetLastError() } != ERROR_SUCCESS {
        return Err(Error::last("AdjustTokenPrivileges"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::ERROR_NOT_ALL_ASSIGNED;

    #[test]
    fn assigned_and_missing_privileges_report_their_results() {
        assert!(enable_privilege("SeChangeNotifyPrivilege"));
        assert!(!enable_privilege("HWIDCheckerPhase1MissingPrivilege"));
        assert!(!enable_privilege("SeSecurityPrivilege\0ignored"));
    }

    #[test]
    fn sid_text_and_bytes_round_trip_and_reject_malformed_input() {
        let text = "S-1-5-21-2844193570-1457083921-3920175548-1001";
        let bytes = sid_bytes(text).expect("fabricated SID");
        assert_eq!(bytes.len(), 8 + 5 * 4);
        assert_eq!(&bytes[..8], &[1, 5, 0, 0, 0, 0, 0, 5]);
        assert_eq!(sid_text(&bytes).as_deref(), Some(text));
        assert_eq!(
            sid_text(
                &sid_bytes("S-1-12-1-3125418823-1121049210-2831516053-1597317421")
                    .expect("entra SID")
            )
            .as_deref(),
            Some("S-1-12-1-3125418823-1121049210-2831516053-1597317421")
        );
        assert!(sid_text(&bytes[..bytes.len() - 1]).is_none());
        for malformed in ["", "S-1-5", "S-1-5-21-x", "X-1-5-21", "S-1-5-21-4294967296"] {
            assert!(sid_bytes(malformed).is_none(), "{malformed}");
        }
    }

    #[test]
    fn unassigned_privilege_is_reported() {
        // Ordinary user and administrator tokens do not carry the trusted-computing-base privilege.
        let error =
            try_enable_privilege("SeTcbPrivilege").expect_err("this check must return an error");
        assert_eq!(error.code, ERROR_NOT_ALL_ASSIGNED.0);
        assert!(!enable_privilege("SeTcbPrivilege"));
    }
}
