use crate::{
    hw::{
        Ctx,
        uuid::{self, Node},
    },
    report::Out,
    win::{self, Error, iphlp, process, registry, storage, uefi, wmi},
};
use std::{cell::OnceCell, collections::HashMap, io::ErrorKind};

const OBJECTS: &str = r"BCD00000000\Objects";

const WELL_KNOWN: [&str; 24] = [
    "0c334284-9a41-4de1-99b3-a7e87e8ff07e",
    "0ce4991b-e6b3-4b16-b23c-5e0d9250e5d9",
    "1afa9c49-16ab-4a5c-901b-212802da9460",
    "1cae1eb7-a0df-4d4d-9851-4860e34ef535",
    "313e8eed-7098-4586-a9bf-309c61f8d449",
    "4636856e-540f-4170-a130-a84776f4c654",
    "466f5a88-0af2-4f76-9038-095b170dc21c",
    "5189b25c-5558-4bf2-bca4-289b11bd29e2",
    "6efb52bf-1766-41db-a6b3-0ee5eff72bd7",
    "7254a080-1510-4e85-ac0f-e7fb3d444736",
    "7619dcc9-fafe-11d9-b411-000476eba25f",
    "7ea2e1ac-2e61-4728-aaa3-896d9d0a9f0e",
    "7ff607e0-4395-11db-b0de-0800200c9a66",
    "98b02a23-0674-4ce7-bdad-e0a15a8ff97b",
    "9dea862c-5cdd-4e70-acc1-f32b344d4795",
    "a1943bbc-ea85-487c-97c7-c9ede908a38a",
    "a5a30fa2-3d06-4e9f-b5f4-a01df9d1fcba",
    "a62c8016-ca4e-4687-8032-d666c51a280c",
    "ae5534e0-a924-466c-b836-758539a3ee3a",
    "b012b84d-c47c-4ed5-b722-c0c42163e569",
    "b2721d73-1db4-4c62-bf78-c548a880142d",
    "c63c9bdf-5fa5-4208-b03f-6b458b365592",
    "cbd971bf-b7b8-4885-951a-fa03044f5d71",
    "fa926493-6f1c-4193-a414-58f0b2456d1e",
];

type Items = Vec<(&'static str, String, bool)>;

pub fn collect(_ctx: &Ctx, out: &mut Out) -> Result<(), win::Error> {
    out.source("NtQuerySystemInformation; BCD registry; ReAgent.xml; UEFI variables");
    let macs = OnceCell::new();
    let adapters = || macs.get_or_init(adapter_macs);
    let boot = match uefi::boot_identifier() {
        Ok(guid) if guid != windows::core::GUID::zeroed() => {
            let text = uuid::braced(&guid);
            let mut items = vec![("Boot GUID", text.clone(), true)];
            if registry::subkeys(&format!(r"{OBJECTS}\{text}")).is_ok() {
                items.extend(object_items(&text));
            }
            items.extend(v1_items(&text, adapters));
            write(out, &items);
            Some(text)
        }
        Ok(_) => {
            out.info("Boot GUID", "Unavailable (not present)");
            None
        }
        Err(error) => {
            out.fallback_failed("Boot GUID", &error);
            out.info("Boot GUID", &unavailable(&error));
            None
        }
    };
    let objects = bcd_objects(out, boot.as_deref(), adapters);
    out.blank();
    append_winre(out, objects.as_deref());
    out.blank();
    append_firmware(out);
    Ok(())
}

pub fn unavailable(error: &Error) -> String {
    let reason = match error.code {
        5 | 1300 | 1314 => "access denied".to_owned(),
        2 | 3 | 203 | 1168 => "not present".to_owned(),
        1 | 50 | 120 => "unsupported".to_owned(),
        0 => "malformed".to_owned(),
        code => format!("error 0x{code:08X}"),
    };
    format!("Unavailable ({reason})")
}

fn write(out: &mut Out, items: &[(&str, String, bool)]) {
    let refs: Vec<_> = items
        .iter()
        .map(|(label, value, id)| (*label, value.as_str(), *id))
        .collect();
    write_fitting(out, &refs);
}

pub const LINE_WIDTH: usize = 96;

/// Writes one combined line when it fits, otherwise the first field with tree children.
pub fn write_fitting(out: &mut Out, items: &[(&str, &str, bool)]) {
    let width = items
        .iter()
        .map(|(label, value, _)| label.chars().count() + value.chars().count() + 2)
        .sum::<usize>()
        + items.len().saturating_sub(1) * 3;
    let Some(((label, value, id), children)) = items.split_first() else {
        return;
    };
    if width <= LINE_WIDTH || children.is_empty() {
        out.combined(items);
        return;
    }
    out.text(&format!("{label}: {value}"));
    if *id {
        out.id_value(value);
    }
    for (index, (label, value, id)) in children.iter().enumerate() {
        let branch = if index + 1 == children.len() {
            "\u{2514}\u{2500}\u{2500}"
        } else {
            "\u{251C}\u{2500}\u{2500}"
        };
        out.text(&format!("{branch} {label}: {value}"));
        if *id {
            out.id_value(value);
        }
    }
}

fn v1_items<'a>(
    guid: &str,
    adapters: impl Fn() -> &'a Result<Vec<(String, String)>, Error>,
) -> Items {
    let Some(v1) = uuid::decode_v1(guid) else {
        return Vec::new();
    };
    let mut items = match v1.node {
        Node::Mac(mac) => {
            let on_this_pc = match adapters() {
                Ok(list) => list
                    .iter()
                    .find(|(address, _)| address.eq_ignore_ascii_case(&mac))
                    .map_or("No".to_owned(), |(_, name)| format!("Yes ({name})")),
                Err(error) => unavailable(error),
            };
            vec![
                ("Embedded MAC", mac, true),
                ("On This PC", on_this_pc, false),
            ]
        }
        Node::NoNetworkCard => vec![("Node", "no network card".to_owned(), false)],
        Node::Random => vec![("Node", "random".to_owned(), false)],
    };
    items.push(("Created", v1.created, false));
    items
}

fn adapter_macs() -> Result<Vec<(String, String)>, Error> {
    let rows = wmi::query(
        wmi::Namespace::Cimv2,
        "SELECT Description, MACAddress, GUID FROM Win32_NetworkAdapter",
    )?;
    let permanent: HashMap<String, String> = iphlp::interface_table()
        .unwrap_or_else(|error| {
            win::record(error);
            Vec::new()
        })
        .into_iter()
        .filter(|row| row.physical_address_length == 6)
        .map(|row| {
            (
                uuid::braced(&row.guid),
                row.permanent_physical_address[..6]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(":"),
            )
        })
        .collect();
    let mut macs = Vec::new();
    for row in rows {
        let name = row.str("Description").unwrap_or_default();
        if let Some(current) = row.str("MACAddress") {
            macs.push((current, name.clone()));
        }
        if let Some(address) = row
            .str("GUID")
            .and_then(|guid| permanent.get(&guid.to_ascii_lowercase()))
        {
            macs.push((address.clone(), name));
        }
    }
    Ok(macs)
}

fn object_type(code: u32) -> String {
    match code {
        0x1010_0001 => "Firmware Boot Manager",
        0x1010_0002 => "Windows Boot Manager",
        0x1020_0003 => "Windows Boot Loader",
        0x1020_0004 => "Resume from Hibernate",
        0x1020_0005 => "Windows Memory Tester",
        0x1030_0006 => "Windows Legacy OS Loader",
        0x1040_0008 => "Real-mode Boot Sector",
        0x1020_000A => "Boot Application",
        0x101F_FFFF => "Firmware Application",
        0x3000_0000 => "Device options",
        _ => return format!("0x{code:08X}"),
    }
    .to_owned()
}

fn object_items(key: &str) -> Items {
    let kind = match registry::read_dword(&format!(r"{OBJECTS}\{key}\Description"), "Type") {
        Ok(code) => object_type(code),
        Err(error) => unavailable(&error),
    };
    let mut items = vec![("Type", kind, false)];
    if let Ok(description) =
        registry::read_string(&format!(r"{OBJECTS}\{key}\Elements\12000004"), "Element")
    {
        items.push(("Description", description, false));
    }
    items
}

fn bcd_objects<'a>(
    out: &mut Out,
    boot: Option<&str>,
    adapters: impl Fn() -> &'a Result<Vec<(String, String)>, Error> + Copy,
) -> Option<Vec<String>> {
    let keys = match registry::subkeys(OBJECTS) {
        Ok(keys) => keys,
        Err(error) => {
            out.fallback_failed("BCD objects", &error);
            out.blank().info("BCD Object GUID", &unavailable(&error));
            return None;
        }
    };
    let keys: Vec<String> = keys.iter().map(|key| key.to_ascii_lowercase()).collect();
    let mut listed = 0;
    for key in &keys {
        if WELL_KNOWN.contains(&key.trim_start_matches('{').trim_end_matches('}'))
            || boot.is_some_and(|boot| boot.eq_ignore_ascii_case(key))
        {
            continue;
        }
        let mut items = vec![("BCD Object GUID", key.clone(), true)];
        items.extend(object_items(key));
        items.extend(v1_items(key, adapters));
        out.blank();
        write(out, &items);
        listed += 1;
    }
    if listed == 0 {
        out.blank()
            .info("BCD Object GUID", "Unavailable (not present)");
    }
    Some(keys)
}

fn append_winre(out: &mut Out, objects: Option<&[String]>) {
    const LABEL: &str = "WinRE BCD";
    let bytes = match std::fs::read(process::system32(r"Recovery\ReAgent.xml")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            out.info(LABEL, "Unavailable (ReAgent.xml not present)");
            return;
        }
        Err(error) => {
            let error = win::hash::io_error("Read ReAgent.xml", error);
            out.fallback_failed("ReAgent.xml", &error);
            out.info(LABEL, &unavailable(&error));
            return;
        }
    };
    let Some(id) = winre_id(&decode_text(&bytes)) else {
        out.info(LABEL, "Unavailable (not set)");
        return;
    };
    let in_bcd = match objects {
        Some(keys) if keys.iter().any(|key| key.eq_ignore_ascii_case(&id)) => "Yes",
        Some(_) => "No",
        None => "Unknown",
    };
    write(
        out,
        &[(LABEL, id, true), ("In BCD", in_bcd.to_owned(), false)],
    );
}

fn decode_text(bytes: &[u8]) -> String {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(
            &rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes(*p))
                .collect::<Vec<_>>(),
        ),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn winre_id(xml: &str) -> Option<String> {
    let tag = &xml[xml.find("<WinreBCD")?..];
    let tag = &tag[..tag.find('>')?];
    let rest = &tag[tag.find("id=")? + 3..];
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let value = &rest[1..];
    let value = value[..value.find(quote)?].trim();
    (!value.is_empty()).then(|| value.to_ascii_lowercase())
}

fn append_firmware(out: &mut Out) {
    const LABEL: &str = "Firmware boot entries";
    match uefi::firmware_type() {
        Ok(uefi::Firmware::Uefi) => {}
        Ok(uefi::Firmware::Bios) => {
            out.info(LABEL, "Unavailable (legacy BIOS boot)");
            return;
        }
        Ok(uefi::Firmware::Other(code)) => {
            out.info(LABEL, &format!("Unavailable (firmware type {code})"));
            return;
        }
        Err(error) => {
            out.fallback_failed("GetFirmwareType", &error);
            out.info(LABEL, &unavailable(&error));
            return;
        }
    }
    let read_list = |name| {
        uefi::read_variable(name, uefi::EFI_GLOBAL_VARIABLE)
            .and_then(|value| value.map(|bytes| uefi::parse_u16_list(&bytes)).transpose())
    };
    let (current, order) = match (read_list("BootCurrent"), read_list("BootOrder")) {
        (Ok(current), Ok(order)) => (
            current.and_then(|list| list.first().copied()),
            order.unwrap_or_default(),
        ),
        (Err(error), _) | (_, Err(error)) => {
            out.fallback_failed("UEFI boot variables", &error);
            out.info(LABEL, &unavailable(&error));
            return;
        }
    };
    let name = |number: u16| format!("Boot{number:04X}");
    out.info(
        "BootCurrent",
        &current.map_or("Unavailable (not present)".to_owned(), name),
    );
    out.info(
        "BootOrder",
        &if order.is_empty() {
            "Unavailable (not present)".to_owned()
        } else {
            order
                .iter()
                .map(|&n| name(n))
                .collect::<Vec<_>>()
                .join(", ")
        },
    );
    let mut entries = order;
    if let Some(current) = current.filter(|c| !entries.contains(c)) {
        entries.push(current);
    }
    let partitions = OnceCell::new();
    for number in entries {
        let label = name(number);
        let option = uefi::read_variable(&label, uefi::EFI_GLOBAL_VARIABLE).and_then(|value| {
            value
                .map(|bytes| uefi::parse_load_option(&bytes))
                .transpose()
        });
        let option = match option {
            Ok(Some(option)) => option,
            Ok(None) => {
                out.text(&format!("{label}: Unavailable (not present)"));
                continue;
            }
            Err(error) => {
                out.fallback_failed(&label, &error);
                out.text(&format!("{label}: {}", unavailable(&error)));
                continue;
            }
        };
        if let Some(error) = &option.path_error {
            out.fallback_failed(&label, error);
        }
        let mut items: Vec<(&str, String, bool)> = vec![(&label, option.description, false)];
        if let Some(guid) = option.partition_guid {
            let text = uuid::braced(&guid);
            let location = match partitions.get_or_init(partition_locations) {
                Ok(map) => map
                    .get(&text.trim_matches(['{', '}']).to_ascii_uppercase())
                    .cloned()
                    .unwrap_or_else(|| "Not found".to_owned()),
                Err(error) => unavailable(error),
            };
            items.push(("ESP Partition", text, true));
            items.push(("Disk", location, false));
        }
        write(out, &items);
    }
}

fn partition_locations() -> Result<HashMap<String, String>, Error> {
    let rows = wmi::query(wmi::Namespace::Cimv2, "SELECT Index FROM Win32_DiskDrive")?;
    let mut map = HashMap::new();
    for index in rows.iter().filter_map(|row| row.u32("Index")) {
        match storage::physical_layout(index) {
            Ok(Some(layout)) => {
                for (guid, number) in layout.partition_guids.iter().zip(&layout.partition_numbers) {
                    map.insert(guid.clone(), format!("Disk {index}, partition {number}"));
                }
            }
            Ok(None) => {}
            Err(error) => win::record(error),
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_combined_lines_become_tree_blocks_with_the_same_ids() {
        let mut out = Out::new();
        write_fitting(
            &mut out,
            &[
                ("WinRE BCD", "{d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62}", true),
                ("In BCD", "Yes", false),
            ],
        );
        write_fitting(
            &mut out,
            &[
                ("Boot0001", "Windows Boot Manager", false),
                (
                    "ESP Partition",
                    "{5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}",
                    true,
                ),
                ("Disk", "Disk 0, partition 1", false),
            ],
        );
        let section = out.finish();
        assert_eq!(
            section.body,
            "WinRE BCD: {d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62} | In BCD: Yes\r\n\
             Boot0001: Windows Boot Manager\r\n\
             \u{251C}\u{2500}\u{2500} ESP Partition: {5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}\r\n\
             \u{2514}\u{2500}\u{2500} Disk: Disk 0, partition 1\r\n"
        );
        assert_eq!(
            section.ids,
            [
                "{d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62}",
                "{5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}"
            ]
        );
    }

    #[test]
    fn reagent_winre_id_and_text_encodings() {
        let xml = "<?xml version='1.0' encoding='utf-8'?>\r\n<WindowsRE version=\"2.0\">\r\n  \
                   <WinreBCD id=\"{D81E6A37-2B5C-4E91-A0F4-7C3B9E5D1A62}\"/>\r\n  <WinreLocation path=\"\\Recovery\\WindowsRE\" id=\"0\"/>\r\n</WindowsRE>";
        assert_eq!(
            winre_id(xml).as_deref(),
            Some("{d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62}")
        );
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(xml.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode_text(&utf16), xml);
        assert_eq!(winre_id("<WinreBCD id=\"\"/>"), None);
        assert_eq!(winre_id("<WinreLocation id=\"0\"/>"), None);
        assert_eq!(winre_id("<WinreBCD/><X id=\"{a}\"/>"), None);
    }
}
