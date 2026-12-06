//! Windows licensing and installation identifiers, in the legacy SystemInfo order.

use crate::{
    hw::{Ctx, first_ok},
    report::{Out, eq_ignore_case, trim_net},
    win::{self, anticheat, firmware, iphlp, registry, security, time, wmi},
};

const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const PROFILE_LIST: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
const SQM_CLIENT: &str = r"SOFTWARE\Microsoft\SQMClient";
const ONE_SETTINGS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\OneSettings";
const WINDOWS_UPDATE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate";
const TCPIP6: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters";
const DUID_EPOCH: i64 = 946_684_800;
const MACHINE_GUID: &str = r"SOFTWARE\Microsoft\Cryptography";
// C# parity: Hardware/SystemInfo.cs:64-70. Keep profile 0001, not the current profile.
const HARDWARE_PROFILE: &str =
    r"SYSTEM\CurrentControlSet\Control\IDConfigDB\Hardware Profiles\0001";
const ACPI: u32 = u32::from_be_bytes(*b"ACPI");
// GetSystemFirmwareTable uses little endian for table IDs, unlike provider signatures.
const MSDM: u32 = u32::from_le_bytes(*b"MSDM");
const NATIVE_KEY: &str = "native (ACPI MSDM)";
const WMI_KEY: &str = "WMI (SoftwareLicensingService)";
const REGISTRY_ID: &str = "registry (ProductId)";
const WMI_ID: &str = "WMI (Win32_OperatingSystem)";

/// Collects system identifiers with native/registry sources and the legacy WMI fallbacks.
pub fn collect(ctx: &Ctx, out: &mut Out) -> Result<(), win::Error> {
    let mut sources = Vec::new();
    match product_keys(out) {
        Ok((keys, source)) => {
            sources.push(source);
            for key in keys {
                write_product_key(out, key.as_deref());
            }
        }
        Err(error) => unavailable(out, "Windows Product Key", &error),
    }

    let registry_id = || {
        let value = registry::read_string(CURRENT_VERSION, "ProductId")?;
        if value.is_empty() {
            return Err(win::Error::msg("ProductId", "registry value is empty"));
        }
        Ok((vec![value], REGISTRY_ID))
    };
    let wmi_id = || wmi_product_ids().map(|values| (values, WMI_ID));
    match first_ok(
        out,
        "Product ID",
        &[(REGISTRY_ID, &registry_id), (WMI_ID, &wmi_id)],
    ) {
        Ok((values, source)) => {
            sources.push(source);
            for value in values {
                out.id("Product ID", &value);
            }
        }
        Err(error) => unavailable(out, "Product ID", &error),
    }

    // C# parity: Hardware/SystemInfo.cs:49-70. Empty GUIDs are omitted; never trim them.
    for (path, name, label, source) in [
        (
            MACHINE_GUID,
            "MachineGuid",
            "Machine GUID",
            "registry (MachineGuid)",
        ),
        (
            HARDWARE_PROFILE,
            "HwProfileGuid",
            "Hardware Profile GUID",
            "registry (HwProfileGuid)",
        ),
    ] {
        match registry::read_string(path, name) {
            Ok(value) => {
                sources.push(source);
                if !value.is_empty() {
                    out.id(label, &value);
                }
            }
            Err(error) => {
                out.fallback_failed(&format!("registry ({name})"), &error);
                unavailable(out, label, &error);
            }
        }
    }

    let dword = || {
        // C# parity: Hardware/SystemInfo.cs:73-77. Registry DWORDs stringify as signed Int32.
        registry::read_dword(CURRENT_VERSION, "InstallDate").map(|value| i64::from(value as i32))
    };
    let qword = || {
        // C# parity: Hardware/SystemInfo.cs:73-77. Registry QWORDs stringify as signed Int64.
        registry::read_qword(CURRENT_VERSION, "InstallDate").map(|value| value as i64)
    };
    let string = || {
        let value = registry::read_string(CURRENT_VERSION, "InstallDate")?;
        trim_net(&value).parse::<i64>().map_err(|_| {
            win::Error::msg("InstallDate", "registry value is not signed Unix seconds")
        })
    };
    let date = first_ok(
        out,
        "InstallDate",
        &[
            ("registry (InstallDate DWORD)", &dword),
            ("registry (InstallDate QWORD)", &qword),
            ("registry (InstallDate string)", &string),
        ],
    )
    .and_then(|seconds| {
        time::unix_to_local(seconds).ok_or_else(|| {
            let error = win::Error::msg(
                "unix_to_local",
                "InstallDate could not be converted to local time",
            );
            out.fallback_failed("Install Date", &error);
            error
        })
    });
    match date {
        Ok(value) => {
            sources.push("registry (InstallDate)");
            out.info("Install Date", &value);
        }
        Err(error) => {
            unavailable(out, "Install Date", &error);
        }
    }
    append_install_ids(out, &mut sources);
    out.source(&sources.join("; "));
    append_anticheat(ctx.anticheat(), out);
    Ok(())
}

pub(super) fn append_anticheat(snapshot: &anticheat::Detection, out: &mut Out) {
    for failure in &snapshot.failed_layers {
        out.fallback_failed("Anti-cheat", &super::anticheat_error(failure));
    }
    match snapshot.presence() {
        anticheat::Presence::Clear => {
            out.info(
                "Anti-cheat",
                "No supported anti-cheat detected (snapshot only)",
            );
        }
        anticheat::Presence::Unknown => {
            out.info("Anti-cheat", "Status unavailable")
                .text("Hardware check may be less reliable.")
                .text(
                    "Optional driver reads are disabled because anti-cheat status could not be verified.",
                );
        }
        anticheat::Presence::Detected => {
            let names: Vec<_> = snapshot
                .detected
                .iter()
                .map(|entry| entry.name.clone())
                .collect();
            fit_names(
                out,
                &format!("Anti-cheat: Running or detected ({})", names.join(", ")),
                "Anti-cheat: Running or detected",
                &names,
            );
            out.text("Hardware check may be less reliable while anti-cheat is active.")
                .text("Some hardware tools refuse to run.");
            for entry in &snapshot.detected {
                let category = match entry.gate {
                    anticheat::Gate::Must => "kernel anti-cheat",
                    anticheat::Gate::Should => "intrusive",
                    anticheat::Gate::Dont => "lightweight",
                };
                let parent = format!("{} ({category})", entry.name);
                let mut items = vec![("Anti-cheat evidence", parent.as_str(), false)];
                items.extend(entry.evidence.iter().map(|hit| {
                    let layer = match hit.layer {
                        anticheat::Layer::Service => "service",
                        anticheat::Layer::Driver => "loaded driver",
                        anticheat::Layer::Process => "process",
                        anticheat::Layer::Database => "database",
                        anticheat::Layer::Worker => "worker",
                    };
                    (layer, hit.matched_name.as_str(), false)
                }));
                tree(out, &items);
            }
        }
    }
}

const LINE_WIDTH: usize = 96;

pub(super) fn tree(out: &mut Out, items: &[(&str, &str, bool)]) {
    let Some(((label, value, is_id), rest)) = items.split_first() else {
        return;
    };
    out.info(label, value);
    if *is_id {
        out.id_value(value);
    }
    for (index, &(label, value, is_id)) in rest.iter().enumerate() {
        out.text(&format!("{} {label}: {value}", branch(index, rest.len())));
        if is_id {
            out.id_value(value);
        }
    }
}

pub(super) fn tree_list(out: &mut Out, parent: &str, items: &[String]) {
    out.text(parent);
    for (index, item) in items.iter().enumerate() {
        out.text(&format!("{} {item}", branch(index, items.len())));
    }
}

pub(super) fn fit_names(out: &mut Out, line: &str, parent: &str, names: &[String]) {
    if line.encode_utf16().count() <= LINE_WIDTH {
        out.text(line);
    } else {
        tree_list(out, parent, names);
    }
}

fn branch(index: usize, count: usize) -> &'static str {
    if index + 1 == count {
        "└──"
    } else {
        "├──"
    }
}

fn product_keys(out: &mut Out) -> win::Result<(Vec<Option<String>>, &'static str)> {
    // PLAN WP-03: the slow licensing WMI query runs only when MSDM gives no key
    // (absent, unreadable, or malformed), so C# still gets its WMI value (AD-03).
    let native = || {
        firmware::raw_table(ACPI, MSDM)
            .and_then(|raw| parse_msdm(&raw))
            .map(|key| (vec![Some(key)], NATIVE_KEY))
    };
    let wmi = || wmi_product_keys().map(|keys| (keys, WMI_KEY));
    first_ok(
        out,
        "Windows Product Key",
        &[(NATIVE_KEY, &native), (WMI_KEY, &wmi)],
    )
}

fn wmi_product_keys() -> win::Result<Vec<Option<String>>> {
    // C# parity: Hardware/SystemInfo.cs:25-37. Preserve WMI row order and empty keys.
    let rows = wmi::query(
        wmi::Namespace::Cimv2,
        "SELECT OA3xOriginalProductKey FROM SoftwareLicensingService",
    )?;
    if rows.is_empty() {
        return Err(win::Error::msg(
            "SoftwareLicensingService",
            "WMI returned no rows",
        ));
    }
    Ok(rows
        .iter()
        .map(|row| row.str("OA3xOriginalProductKey"))
        .collect())
}

fn wmi_product_ids() -> win::Result<Vec<String>> {
    let rows = wmi::query(
        wmi::Namespace::Cimv2,
        "SELECT SerialNumber FROM Win32_OperatingSystem",
    )?;
    if rows.is_empty() {
        return Err(win::Error::msg(
            "Win32_OperatingSystem",
            "WMI returned no rows",
        ));
    }
    rows.iter()
        .map(|row| {
            row.str("SerialNumber")
                .filter(|value| !value.is_empty())
                .ok_or_else(|| win::Error::msg("Win32_OperatingSystem", "SerialNumber is empty"))
        })
        .collect()
}

fn write_product_key(out: &mut Out, key: Option<&str>) {
    // OA3 reports firmware key presence, not the installed Windows activation state.
    if let Some(key) = key.filter(|key| !key.is_empty()) {
        out.info("OEM Key in Firmware", "Yes");
        out.id("Windows Product Key", key);
    } else {
        out.info("OEM Key in Firmware", "No");
    }
}

fn append_install_ids(out: &mut Out, sources: &mut Vec<&'static str>) {
    match security::computer_name() {
        Ok(name) => {
            sources.push("native (computer name)");
            out.id("Computer Name", &name);
        }
        Err(error) => missing(out, "Computer Name", &error),
    }
    let domain = security::account_domain();
    match &domain {
        Ok(domain) => {
            sources.push("LSA (account domain SID)");
            out.id("Machine SID", &domain.sid);
        }
        Err(error) => missing(out, "Machine SID", error),
    }
    match registry::subkeys(PROFILE_LIST) {
        Ok(keys) => {
            sources.push("registry (ProfileList)");
            let domain = domain.as_ref().ok();
            let keys: Vec<_> = keys
                .iter()
                .filter(|key| key.starts_with("S-1-5-21-") || key.starts_with("S-1-12-1-"))
                .collect();
            let pending = domain.map_or_else(Vec::new, |domain| {
                keys.iter()
                    .map(|key| profile_sid(key))
                    .filter(|sid| sid.starts_with("S-1-5-21-") && !machine_account(sid, domain))
                    .map(str::to_owned)
                    .collect()
            });
            let (lookups, error) =
                security::account_domains_of(pending, std::time::Duration::from_secs(2));
            if let Some(error) = error {
                out.fallback_failed("LookupAccountSidW", &error);
            }
            for key in keys {
                append_profile(out, key, domain, &lookups);
            }
        }
        Err(error) => missing(out, "Profile SID", &error),
    }
    match nonempty(registry::read_string(SQM_CLIENT, "MachineId"), "MachineId") {
        Ok(id) => {
            sources.push("registry (SQMClient)");
            let copies = sqm_copies();
            let summary = format!(
                "{} of {} match",
                copies
                    .iter()
                    .filter(|copy| eq_ignore_case(copy, &id))
                    .count(),
                copies.len()
            );
            let mut items = vec![("SQM Machine ID", id.as_str(), true)];
            if !copies.is_empty() {
                items.push(("Copies", summary.as_str(), false));
            }
            out.combined(&items);
        }
        Err(error) => missing(out, "SQM Machine ID", &error),
    }
    match nonempty(
        registry::read_string(WINDOWS_UPDATE, "SusClientId"),
        "SusClientId",
    ) {
        Ok(id) => {
            sources.push("registry (SusClientId)");
            out.id("Windows Update Client ID", &id);
        }
        Err(error) => missing(out, "Windows Update Client ID", &error),
    }
    match registry::read_binary(TCPIP6, "Dhcpv6DUID") {
        Ok(raw) if !raw.is_empty() => {
            sources.push("registry (Dhcpv6DUID)");
            append_duid(out, &raw, iphlp::interface_table);
        }
        Ok(_) => missing(
            out,
            "DHCPv6 DUID",
            &win::Error::msg("Dhcpv6DUID", "registry value is empty"),
        ),
        Err(error) => missing(out, "DHCPv6 DUID", &error),
    }
}

fn nonempty(value: win::Result<String>, name: &'static str) -> win::Result<String> {
    value.and_then(|value| {
        if value.is_empty() {
            Err(win::Error::msg(name, "registry value is empty"))
        } else {
            Ok(value)
        }
    })
}

fn missing(out: &mut Out, label: &str, error: &win::Error) {
    if matches!(error.code, 2 | 3) {
        out.info(label, "Unavailable (not present)");
    } else {
        unavailable(out, label, error);
    }
}

fn append_profile(
    out: &mut Out,
    key: &str,
    domain: Option<&security::AccountDomain>,
    lookups: &[(String, Option<String>)],
) {
    let (path, read) =
        match registry::read_string(&format!(r"{PROFILE_LIST}\{key}"), "ProfileImagePath") {
            Ok(path) => (path, true),
            Err(error) if matches!(error.code, 2 | 3) => {
                ("Unavailable (not present)".to_owned(), false)
            }
            Err(error) => (format!("Unavailable ({error})"), false),
        };
    let matches = profile_match(key, domain, lookups);
    tree(
        out,
        &[
            ("Profile SID", key, true),
            ("Path", &path, read),
            ("Matches Machine SID", &matches, false),
        ],
    );
}

fn profile_sid(key: &str) -> &str {
    key.strip_suffix(".bak")
        .or_else(|| key.strip_suffix(".BAK"))
        .unwrap_or(key)
}

fn machine_account(sid: &str, domain: &security::AccountDomain) -> bool {
    sid.strip_prefix(domain.sid.as_str())
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|rid| !rid.is_empty() && rid.bytes().all(|byte| byte.is_ascii_digit()))
}

fn profile_match(
    key: &str,
    domain: Option<&security::AccountDomain>,
    lookups: &[(String, Option<String>)],
) -> String {
    let sid = profile_sid(key);
    if sid.starts_with("S-1-12-1-") {
        return "No (Microsoft Entra account)".into();
    }
    let Some(domain) = domain else {
        return "Unavailable (machine SID unavailable)".into();
    };
    if machine_account(sid, domain) {
        return "Yes".into();
    }
    match lookups
        .iter()
        .find(|(looked_up, _)| looked_up == sid)
        .and_then(|(_, name)| name.as_deref())
    {
        Some(name) if !name.is_empty() && !eq_ignore_case(name, &domain.name) => {
            "No (domain account)".into()
        }
        _ => "No".into(),
    }
}

fn sqm_copies() -> Vec<String> {
    let mut copies = Vec::new();
    let mut pending = vec![(ONE_SETTINGS.to_owned(), 0)];
    let mut visited = 0;
    while let Some((path, depth)) = pending.pop() {
        visited += 1;
        if visited > 512 {
            break;
        }
        if let Ok(value) = registry::read_string(&path, "deviceId")
            && !value.is_empty()
        {
            copies.push(value);
        }
        if depth < 3
            && let Ok(children) = registry::subkeys(&path)
        {
            pending.extend(
                children
                    .into_iter()
                    .map(|child| (format!(r"{path}\{child}"), depth + 1)),
            );
        }
    }
    copies
}

struct Duid {
    hex: String,
    mac: Option<[u8; 6]>,
    created: Option<String>,
}

fn decode_duid(raw: &[u8]) -> Duid {
    let hex = raw
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join("-");
    let word = |at: usize| {
        raw.get(at..at + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
    };
    let (address, seconds) = match word(0) {
        Some(1) if raw.len() > 8 => (
            &raw[8..],
            Some(u32::from_be_bytes([raw[4], raw[5], raw[6], raw[7]])),
        ),
        Some(3) if raw.len() > 4 => (&raw[4..], None),
        _ => (&[][..], None),
    };
    Duid {
        hex,
        mac: (word(2) == Some(1))
            .then(|| address.try_into().ok())
            .flatten(),
        created: seconds.map(|seconds| utc_date(DUID_EPOCH + i64::from(seconds))),
    }
}

fn utc_date(unix: i64) -> String {
    let days = unix.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn append_duid(
    out: &mut Out,
    raw: &[u8],
    interfaces: impl FnOnce() -> win::Result<Vec<iphlp::Interface>>,
) {
    let duid = decode_duid(raw);
    let mac = duid.mac.map(|mac| {
        mac.iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    });
    let on_this_pc = duid.mac.map(|mac| match interfaces() {
        Ok(rows) => rows
            .iter()
            .filter(|row| !row.filter)
            .chain(rows.iter().filter(|row| row.filter))
            .find(|row| row.has_address(&mac))
            .map_or_else(
                || "No".to_owned(),
                |row| {
                    if row.description.is_empty() {
                        "Yes".to_owned()
                    } else {
                        format!("Yes ({})", row.description)
                    }
                },
            ),
        Err(error) => format!("Unavailable ({error})"),
    });
    let mut items = vec![("DHCPv6 DUID", duid.hex.as_str(), true)];
    if let (Some(mac), Some(on_this_pc)) = (&mac, &on_this_pc) {
        items.push(("Embedded MAC", mac, true));
        items.push(("On This PC", on_this_pc, false));
    }
    if let Some(created) = &duid.created {
        items.push(("Created", created, false));
    }
    tree(out, &items);
}

fn unavailable(out: &mut Out, label: &str, error: &win::Error) {
    // AD-03: visible only when this item has no successful source; partial data survives.
    out.info(label, &format!("Unavailable ({error})"));
}

fn parse_msdm(raw: &[u8]) -> win::Result<String> {
    let invalid = || win::Error::msg("ACPI MSDM", "invalid or truncated product-key table");
    let header = raw.get(..56).ok_or_else(invalid)?;
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    let data_type = u32::from_le_bytes([header[44], header[45], header[46], header[47]]);
    let data_length = u32::from_le_bytes([header[52], header[53], header[54], header[55]]);
    if &header[..4] != b"MSDM" || length != raw.len() || data_type != 1 || data_length != 29 {
        return Err(invalid());
    }
    let key = raw.get(56..85).ok_or_else(invalid)?;
    if raw.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte)) != 0
        || !key.iter().all(|byte| byte.is_ascii_graphic())
    {
        return Err(invalid());
    }
    String::from_utf8(key.to_vec()).map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path, sync::mpsc, thread, time::Duration};

    fn msdm_fixture() -> Vec<u8> {
        include_str!("../../tests/fixtures/wp-03/msdm.hex")
            .split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).expect("valid fabricated MSDM byte"))
            .collect()
    }

    #[test]
    fn msdm_bounds_checksum_and_ascii_are_checked() {
        let raw = msdm_fixture();
        assert_eq!(
            parse_msdm(&raw).expect("valid MSDM"),
            "7KQ2D-9MX4W-V6R8T-P3Y5H-BNFCJ"
        );
        for length in 0..raw.len() {
            assert!(parse_msdm(&raw[..length]).is_err(), "length {length}");
        }
        for offset in [0, 4, 9, 44, 52, 56] {
            let mut malformed = raw.clone();
            malformed[offset] ^= 0x80;
            assert!(parse_msdm(&malformed).is_err(), "offset {offset}");
        }
        for byte in [0, b'\r', b'\n', 0x80, 0xff] {
            let mut malformed = raw.clone();
            malformed[56] = byte;
            malformed[9] = 0;
            malformed[9] = 0_u8.wrapping_sub(
                malformed
                    .iter()
                    .fold(0_u8, |sum, byte| sum.wrapping_add(*byte)),
            );
            assert!(parse_msdm(&malformed).is_err(), "key byte {byte}");
        }
    }

    #[test]
    fn duid_llt_ll_and_other_types_decode_to_report_lines() {
        let nic = |current: [u8; 6], permanent: [u8; 6]| {
            let mut row = iphlp::Interface {
                description: "Realtek PCIe GbE Family Controller".into(),
                physical_address_length: 6,
                ..Default::default()
            };
            row.physical_address[..6].copy_from_slice(&current);
            row.permanent_physical_address[..6].copy_from_slice(&permanent);
            row
        };
        let mac = [0x00, 0xE0, 0x4C, 0x68, 0x1A, 0xF3];
        let other = [0x02, 0x7C, 0x39, 0x61, 0xB4, 0x8E];
        let llt = [
            0x00, 0x01, 0x00, 0x01, 0x2E, 0x8B, 0x41, 0x5C, 0x00, 0xE0, 0x4C, 0x68, 0x1A, 0xF3,
        ];
        let ll = [0x00, 0x03, 0x00, 0x01, 0x00, 0xE0, 0x4C, 0x68, 0x1A, 0xF3];
        let token = [
            0x00, 0x01, 0x00, 0x06, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xE0, 0x4C, 0x68,
        ];
        let mut out = Out::new();
        append_duid(&mut out, &llt, || Ok(vec![nic(other, other)]));
        append_duid(&mut out, &llt, || Ok(vec![nic(other, mac)]));
        append_duid(&mut out, &ll, || {
            Err(win::Error::msg("GetIfTable2", "fabricated failure"))
        });
        append_duid(&mut out, &token, || {
            panic!("non-Ethernet DUIDs need no adapter list")
        });
        append_duid(&mut out, &[0x00, 0x04, 0x11], || {
            panic!("unknown types need no adapter list")
        });
        let section = out.finish();
        assert_eq!(
            section.body,
            "DHCPv6 DUID: 00-01-00-01-2E-8B-41-5C-00-E0-4C-68-1A-F3\r\n\
             ├── Embedded MAC: 00:E0:4C:68:1A:F3\r\n\
             ├── On This PC: No\r\n\
             └── Created: 2024-09-28\r\n\
             DHCPv6 DUID: 00-01-00-01-2E-8B-41-5C-00-E0-4C-68-1A-F3\r\n\
             ├── Embedded MAC: 00:E0:4C:68:1A:F3\r\n\
             ├── On This PC: Yes (Realtek PCIe GbE Family Controller)\r\n\
             └── Created: 2024-09-28\r\n\
             DHCPv6 DUID: 00-03-00-01-00-E0-4C-68-1A-F3\r\n\
             ├── Embedded MAC: 00:E0:4C:68:1A:F3\r\n\
             └── On This PC: Unavailable (GetIfTable2 failed: 0x00000000 fabricated failure)\r\n\
             DHCPv6 DUID: 00-01-00-06-FF-FF-FF-FF-00-E0-4C-68\r\n\
             └── Created: 2136-02-07\r\n\
             DHCPv6 DUID: 00-04-11\r\n"
        );
        assert!(section.ids.iter().any(|id| id == "00:E0:4C:68:1A:F3"));
        assert_eq!(utc_date(1_709_164_800), "2024-02-29");
        assert_eq!(utc_date(DUID_EPOCH), "2000-01-01");
    }

    #[test]
    fn product_key_text_reports_firmware_presence_and_untrimmed_ids() {
        let mut out = Out::new();
        for key in [None, Some(""), Some(" 7KQ2D-9MX4W-V6R8T-P3Y5H-BNFCJ ")] {
            write_product_key(&mut out, key);
        }
        let section = out.finish();
        assert_eq!(
            section.body,
            "OEM Key in Firmware: No\r\n\
             OEM Key in Firmware: No\r\n\
             OEM Key in Firmware: Yes\r\n\
             Windows Product Key:  7KQ2D-9MX4W-V6R8T-P3Y5H-BNFCJ \r\n"
        );
        assert_eq!(section.ids, [" 7KQ2D-9MX4W-V6R8T-P3Y5H-BNFCJ "]);
    }

    #[test]
    #[ignore = "reads live identifiers; output belongs only in the private golden/wp-03 folder"]
    fn wp03_capture_system() {
        if win::security::is_admin() {
            return;
        }
        let root = Path::new(r"D:\GIT\HWID-Privacy\app\rust\golden\wp-03");
        fs::create_dir_all(root).expect("private capture directory");
        let sections = crate::hw::collect_all(Some("SYSTEM INFORMATION"), &|_, _| {});
        let section = sections.first().expect("system provider exists");
        fs::write(root.join("rust-system.txt"), &section.body).expect("private report");
        fs::write(
            root.join("rust-system.diag.txt"),
            format!(
                "ElapsedMs: {}\r\nSource: {}\r\n{}\r\n",
                section.elapsed_ms,
                section.source,
                section.failures.join("\r\n")
            ),
        )
        .expect("private diagnostics");
        print!("{}", section.body);
        println!("ElapsedMs: {}", section.elapsed_ms);

        // Reference only the two changed sources against the exact C# WQL, with a deadline.
        fn reference(_ctx: &Ctx, out: &mut Out) -> win::Result<()> {
            for key in wmi_product_keys()? {
                write_product_key(out, key.as_deref());
            }
            for id in wmi_product_ids()? {
                out.id("Serial Number (Product ID)", &id);
            }
            Ok(())
        }
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let reference = crate::hw::collect_provider(
                &crate::hw::Provider {
                    title: "SYSTEM INFORMATION",
                    collect: reference,
                },
                &Ctx::new(),
            );
            sender
                .send(reference)
                .expect("reference receiver remains alive until its deadline");
        });
        let reference = receiver
            .recv_timeout(Duration::from_secs(60))
            .expect("reference deadline");
        fs::write(root.join("csharp-wql-reference.txt"), &reference.body)
            .expect("private WMI reference");
        let mut comparison = format!(
            "# WP-03 source comparison (private)\n\n\
             These historical reference values use the original C# WQL in a Rust harness.\n\
             No retired executable or comparison harness is required.\n\n\
             Changed-source prefix byte-identical: {}\n\n\
             | Old C# WQL line | New Rust line | Source | Reason / approval |\n\
             |---|---|---|---|\n",
            section.body.starts_with(&reference.body)
        );
        for old in reference.body.lines() {
            let (label, _) = old.split_once(": ").expect("reference labeled line");
            let prefix = format!("{label}: ");
            let new = section.body.lines().find(|line| line.starts_with(&prefix));
            let source = if label == "Serial Number (Product ID)" {
                "ProductId registry, WMI fallback"
            } else {
                "ACPI MSDM, WMI only when absent"
            };
            comparison.push_str(&format!(
                "| {old} | {} | {source} | {} |\n",
                new.unwrap_or("<missing>"),
                if new == Some(old) {
                    "Identical; no output-difference row"
                } else {
                    "Unapproved; owner review required"
                }
            ));
        }
        fs::write(root.join("source-comparison.md"), comparison).expect("private value comparison");
        fs::write(
            root.join("csharp-wql-reference.diag.txt"),
            format!(
                "ElapsedMs: {}\r\n{}\r\n",
                reference.elapsed_ms,
                reference.failures.join("\r\n")
            ),
        )
        .expect("private WMI diagnostics");
        match firmware::raw_table(ACPI, MSDM) {
            Ok(raw) => fs::write(root.join("msdm.bin"), raw).expect("private raw firmware table"),
            Err(error) => fs::write(root.join("msdm-unavailable.txt"), error.to_string())
                .expect("private firmware error"),
        }
    }
}
