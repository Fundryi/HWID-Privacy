use super::{Error, Result, security, wide};
use std::sync::OnceLock;
use windows::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS},
    Win32::System::{
        SystemInformation::{FIRMWARE_TYPE, FirmwareTypeBios, FirmwareTypeUefi, GetFirmwareType},
        WindowsProgramming::GetFirmwareEnvironmentVariableExW,
    },
    core::{GUID, PCWSTR},
};

pub const EFI_GLOBAL_VARIABLE: &str = "{8BE4DF61-93CA-11D2-AA0D-00E098032B8C}";
pub const MICROSOFT_TPM_OFFLINE_ID: &str = "{EAEC226F-C9A3-477A-A826-DDC716CDC0E3}";

const SYSTEM_BOOT_ENVIRONMENT_INFORMATION: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(90);
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_ENVVAR_NOT_FOUND: u32 = 203;
const MAX_VARIABLE: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firmware {
    Uefi,
    Bios,
    Other(i32),
}

#[derive(Debug)]
pub struct LoadOption {
    pub description: String,
    pub partition_guid: Option<GUID>,
    pub path_error: Option<Error>,
}

pub fn boot_identifier() -> Result<GUID> {
    const OP: &str = "NtQuerySystemInformation(SystemBootEnvironmentInformation)";
    let mut info = [0_u64; 4];
    let mut returned = 0;
    // SAFETY: info is writable for its full size; returned is a writable output.
    unsafe {
        NtQuerySystemInformation(
            SYSTEM_BOOT_ENVIRONMENT_INFORMATION,
            info.as_mut_ptr().cast(),
            size_of_val(&info) as u32,
            &mut returned,
        )
    }
    .ok()
    .map_err(|e| Error::from_win(OP, e))?;
    if (returned as usize) < size_of::<GUID>() {
        return Err(Error::msg(
            OP,
            "returned data shorter than the boot identifier",
        ));
    }
    Ok(guid_from_memory(
        &[info[0].to_ne_bytes(), info[1].to_ne_bytes()].concat(),
    ))
}

pub fn firmware_type() -> Result<Firmware> {
    let mut kind = FIRMWARE_TYPE::default();
    // SAFETY: kind is a writable FIRMWARE_TYPE output.
    unsafe { GetFirmwareType(&mut kind) }.map_err(|e| Error::from_win("GetFirmwareType", e))?;
    Ok(if kind == FirmwareTypeUefi {
        Firmware::Uefi
    } else if kind == FirmwareTypeBios {
        Firmware::Bios
    } else {
        Firmware::Other(kind.0)
    })
}

pub fn read_variable(name: &str, vendor: &str) -> Result<Option<Vec<u8>>> {
    static PRIVILEGE: OnceLock<bool> = OnceLock::new();
    PRIVILEGE.get_or_init(|| security::enable_privilege("SeSystemEnvironmentPrivilege"));
    let name_w = wide::to_wide(name);
    let vendor_w = wide::to_wide(vendor);
    let mut size = 4096;
    while size <= MAX_VARIABLE {
        let mut buffer = vec![0_u8; size];
        // SAFETY: Both strings are NUL-terminated and live; buffer is writable for size bytes.
        let count = unsafe {
            GetFirmwareEnvironmentVariableExW(
                PCWSTR(name_w.as_ptr()),
                PCWSTR(vendor_w.as_ptr()),
                Some(buffer.as_mut_ptr().cast()),
                size as u32,
                None,
            )
        };
        if count != 0 {
            buffer.truncate(count as usize);
            return Ok(Some(buffer));
        }
        let error = Error::last("GetFirmwareEnvironmentVariableExW");
        match error.code {
            ERROR_ENVVAR_NOT_FOUND => return Ok(None),
            ERROR_INSUFFICIENT_BUFFER => size *= 4,
            _ => return Err(error),
        }
    }
    Err(Error::msg(
        "GetFirmwareEnvironmentVariableExW",
        "variable larger than 64 KiB",
    ))
}

pub fn parse_u16_list(data: &[u8]) -> Result<Vec<u16>> {
    let (pairs, rest) = data.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(Error::msg("UEFI UINT16 list", "odd byte length"));
    }
    Ok(pairs.iter().map(|p| u16::from_le_bytes(*p)).collect())
}

pub fn parse_load_option(data: &[u8]) -> Result<LoadOption> {
    let malformed = |detail: &str| Error::msg("EFI_LOAD_OPTION", detail.to_owned());
    if data.len() < 6 {
        return Err(malformed("shorter than the fixed header"));
    }
    let path_length = usize::from(u16::from_le_bytes([data[4], data[5]]));
    let units: Vec<u16> = data[6..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .take_while(|&unit| unit != 0)
        .collect();
    let path_start = 6 + (units.len() + 1) * 2;
    let path_end = path_start
        .checked_add(path_length)
        .filter(|&end| end <= data.len())
        .ok_or_else(|| malformed("description or device path exceeds the variable"))?;
    let (partition_guid, path_error) = match device_path_partition(&data[path_start..path_end]) {
        Ok(guid) => (guid, None),
        Err(error) => (None, Some(error)),
    };
    Ok(LoadOption {
        description: String::from_utf16_lossy(&units),
        partition_guid,
        path_error,
    })
}

fn device_path_partition(path: &[u8]) -> Result<Option<GUID>> {
    let malformed = |detail: &str| Error::msg("EFI device path", detail.to_owned());
    let mut partition_guid = None;
    let mut offset = 0;
    while offset < path.len() {
        let node = &path[offset..];
        if node.len() < 4 {
            return Err(malformed("truncated device path node"));
        }
        let length = usize::from(u16::from_le_bytes([node[2], node[3]]));
        if length < 4 || length > node.len() {
            return Err(malformed("device path node length out of range"));
        }
        match (node[0], node[1]) {
            (0x7F, 0xFF) if length == 4 && node.len() == 4 => return Ok(partition_guid),
            (0x7F, 0xFF) => return Err(malformed("bytes after the End Entire node")),
            (0x04, 0x01) if length >= 42 && node[41] == 2 && partition_guid.is_none() => {
                partition_guid = Some(guid_from_memory(&node[24..40]));
            }
            _ => {}
        }
        offset += length;
    }
    Err(malformed("missing End Entire node"))
}

fn guid_from_memory(g: &[u8]) -> GUID {
    GUID::from_values(
        u32::from_le_bytes([g[0], g[1], g[2], g[3]]),
        u16::from_le_bytes([g[4], g[5]]),
        u16::from_le_bytes([g[6], g[7]]),
        [g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15]],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_option(description: &str, nodes: &[&[u8]]) -> Vec<u8> {
        let path: Vec<u8> = nodes.concat();
        let mut data = 1_u32.to_le_bytes().to_vec();
        data.extend((path.len() as u16).to_le_bytes());
        for unit in description.encode_utf16().chain([0]) {
            data.extend(unit.to_le_bytes());
        }
        data.extend(path);
        data.extend(b"WINDOWS\0");
        data
    }

    fn hard_drive(signature_type: u8) -> Vec<u8> {
        let mut node = vec![0x04, 0x01, 42, 0];
        node.extend(1_u32.to_le_bytes());
        node.extend(2048_u64.to_le_bytes());
        node.extend(204_800_u64.to_le_bytes());
        node.extend([
            0x74, 0x1b, 0x9e, 0x5c, 0x28, 0x3a, 0x6f, 0x4d, 0x9b, 0x10, 0x8e, 0x7c, 0x2a, 0x4f,
            0x6d, 0x35,
        ]);
        node.extend([2, signature_type]);
        node
    }

    #[test]
    fn load_option_reads_description_and_gpt_partition_signature() {
        let file: &[u8] = &[0x04, 0x04, 8, 0, b'\\', 0, 0, 0];
        let end: &[u8] = &[0x7F, 0xFF, 4, 0];
        let pci: &[u8] = &[0x01, 0x01, 6, 0, 0, 0x1D];
        let option = parse_load_option(&load_option(
            "Windows Boot Manager",
            &[pci, &hard_drive(2), file, end],
        ))
        .expect("valid option");
        assert_eq!(option.description, "Windows Boot Manager");
        assert_eq!(
            option.partition_guid.map(|g| crate::hw::uuid::braced(&g)),
            Some("{5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}".into())
        );
        let mbr = parse_load_option(&load_option("Legacy", &[&hard_drive(1), end]))
            .expect("valid option");
        assert_eq!(mbr.partition_guid, None);
        let network =
            parse_load_option(&load_option("UEFI PXEv4", &[pci, end])).expect("valid option");
        assert_eq!(
            (network.description.as_str(), network.partition_guid),
            ("UEFI PXEv4", None)
        );
    }

    #[test]
    fn load_option_rejects_bad_lengths_and_u16_lists_need_even_bytes() {
        let end: &[u8] = &[0x7F, 0xFF, 4, 0];
        let mut overlong = load_option("Boot", &[end]);
        overlong[4] = 0xFF;
        assert!(parse_load_option(&overlong).is_err());
        let zero_node: &[u8] = &[0x04, 0x01, 0, 0];
        let pci: &[u8] = &[0x01, 0x01, 6, 0, 0, 0x1D];
        let wide_end: &[u8] = &[0x7F, 0xFF, 6, 0, 0, 0];
        for nodes in [
            &[zero_node, end][..],
            &[hard_drive(2).as_slice(), pci][..],
            &[hard_drive(2).as_slice(), end, pci][..],
            &[hard_drive(2).as_slice(), wide_end][..],
            &[][..],
        ] {
            let option = parse_load_option(&load_option("Boot", nodes)).expect("description kept");
            assert_eq!(option.description, "Boot");
            assert_eq!(option.partition_guid, None);
            assert!(option.path_error.is_some());
        }
        assert!(parse_load_option(&[1, 0, 0]).is_err());
        assert!(parse_load_option(&[1, 0, 0, 0, 0, 0, b'B', 0]).is_err());
        assert_eq!(
            parse_u16_list(&[3, 0, 1, 0, 0x10, 0x20]).expect("even"),
            [3, 1, 0x2010]
        );
        assert!(parse_u16_list(&[3, 0, 1]).is_err());
    }
}
