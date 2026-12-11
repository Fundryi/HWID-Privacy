use super::*;

#[test]
fn spd_records_are_separate_from_firmware_rows_and_optional_presence_is_not_a_changed_serial() {
    let baseline = "DeviceLocator   Manufacturer PartNumber     Capacity SerialNumber\r\n-------------------------------------------------------------------\r\nDIMM_A2         Kingston     KF432C16BB1/16 16 GB    FW7D9A2C8\r\n";
    let deep = format!(
        "{baseline}SPD (driver-read, PawnIO)\r\nSPD Module #1 (driver-read, PawnIO)\r\nSPD Controller/Address (PawnIO): i801 / 0x50 (SMBIOS association unproven)\r\nSPD Manufacturer (driver-read, PawnIO): Kingston\r\nSPD Part Number (driver-read, PawnIO): KF432C16BB1/16\r\nSPD Serial (driver-read, PawnIO): 8C31D7A2\r\nDeep hardware data read from PawnIO.\r\n"
    );
    let diff = difference("RAM MODULES", baseline, &deep);
    let fields: Vec<_> = diff
        .entities
        .iter()
        .flat_map(|entity| &entity.fields)
        .collect();
    assert!(
        fields
            .iter()
            .any(|field| field.label == "SerialNumber" && field.kind == Kind::Same)
    );
    assert!(
        fields
            .iter()
            .any(|field| field.label == "SPD Serial (driver-read, PawnIO)"
                && !field.identifier // Existing comparison contract: unpaired additions have no ID verdict.
                && field.kind == Kind::Added)
    );
    assert!(!fields.iter().any(|field| field.kind == Kind::Changed));
    let parsed = split_section(
        "RAM MODULES",
        &deep,
        &["FW7D9A2C8".into(), "8C31D7A2".into()],
        &SharedList::built_in(),
    );
    assert_eq!(parsed.entities.len(), 2);
    assert_eq!(parsed.entities[1].family, "SPD (PawnIO)");
    assert_eq!(parsed.entities[1].ids, ["8C31D7A2"]);
    assert!(identifier_label("SPD Serial (driver-read, PawnIO)"));
    // Changing an unassociated SPD source leaves two unpaired records, not a DIMM change.
    let changed = deep.replace("8C31D7A2", "8C31D7B9");
    let diff = difference("RAM MODULES", &deep, &changed);
    assert!(
        !diff
            .entities
            .iter()
            .flat_map(|e| &e.fields)
            .any(|field| field.label == "SPD Serial (driver-read, PawnIO)"
                && field.kind == Kind::Changed)
    );
    let text = format!("===== RAM MODULES =====\r\n{deep}");
    let export = parse(&text, false).unwrap();
    assert_eq!(export.sections[0].entities[1].family, "SPD (PawnIO)");
    let same = difference("RAM MODULES", &deep, &deep);
    assert!(same.entities.iter().flat_map(|e| &e.fields).any(|field| {
        field.label == "SPD Serial (driver-read, PawnIO)"
            && field.identifier
            && field.kind == Kind::Same
    }));
    let live = from_sections(
        &[super::super::Section {
            title: "RAM MODULES",
            body: deep,
            ids: vec!["8C31D7A2".into()],
            ..Default::default()
        }],
        false,
    );
    assert!(live.ids().contains(&"8C31D7A2".into()));
}

#[test]
#[ignore = "read-only owner exports; set HWID_TRIM_BEFORE and HWID_TRIM_DUMP"]
fn owner_id_trim_export_comparison() {
    let before_path = std::env::var_os("HWID_TRIM_BEFORE").expect("old export path");
    let dump_path = std::env::var_os("HWID_TRIM_DUMP").expect("new dump path");
    let before_path = Path::new(&before_path);
    let dump_path = Path::new(&dump_path);
    let old_text = std::fs::read_to_string(before_path).expect("old export");
    assert!(old_text.contains("===== AUDIO DEVICES ====="));
    let before = read(before_path).expect("parse old owner export");
    let dump = std::fs::read_to_string(dump_path).expect("new dump");
    assert!(!dump.contains("AUDIO DEVICES"));
    // --dump uses centered headings. Feed those exact captured bodies through
    // the same live-section parser used by Compare Now, without recollecting.
    let chunks: Vec<_> = dump.split(&"=".repeat(93)).collect();
    let sections: Vec<_> = crate::hw::PROVIDERS
        .iter()
        .map(|provider| {
            let body = chunks
                .windows(2)
                .find(|pair| pair[0].trim() == provider.title)
                .expect("every current provider is in the dump")[1];
            super::super::Section {
                title: provider.title,
                body: body.to_owned(),
                ..Default::default()
            }
        })
        .collect();
    assert_eq!(sections.len(), 15);
    let after = from_sections(&sections, false);
    let diff = compare(&before, &after, before_path, dump_path);
    assert!(diff.warning.is_none());
    assert!(!diff.entities.iter().any(|e| e.section == "AUDIO DEVICES"));
    for (section, label) in [
        ("SYSTEM INFORMATION", "Product ID"),
        ("(SM)BIOS", "BIOS Version"),
    ] {
        let fields: Vec<_> = diff
            .entities
            .iter()
            .filter(|e| e.section == section)
            .flat_map(|e| &e.fields)
            .filter(|f| f.label == label)
            .collect();
        assert_eq!(fields.len(), 1, "{section}: {label}");
        assert_eq!(fields[0].kind, Kind::Same, "{section}: {label}");
    }
    let mut placeholders = 0;
    for entity in &diff.entities {
        for field in &entity.fields {
            if field.kind != Kind::Same {
                println!(
                    "{}: {:?}: {} [values omitted]",
                    entity.section, field.kind, field.label
                );
            }
            if field
                .before
                .as_deref()
                .is_some_and(|v| !v.is_empty() && generic_value(v))
                && field.after.as_deref().is_some_and(generic_value)
            {
                assert_eq!(
                    field.kind,
                    Kind::Same,
                    "{}: {}",
                    entity.section,
                    field.label
                );
                placeholders += 1;
            }
        }
    }
    assert!(placeholders > 0, "owner capture exercises placeholders");
    println!(
        "{}; paired placeholder fields: {placeholders}; label aliases: same; retired audio: absent",
        diff.summary
    );
}

#[test]
fn new_identity_labels_and_placeholders_have_text_export_verdicts() {
    for label in [
        "NVMe Namespace UUID",
        "NVMe Namespace NGUID",
        "Storage ID (port, vendor ID, ASCII)",
        "Serial Number",
        "PDI",
        "Battery Serial",
        "Battery Unique ID",
        "Battery Serial (SMBIOS)",
        "Serial (SMBIOS)",
        "Asset Tag (SMBIOS)",
        "Socket Asset Tag (SMBIOS)",
    ] {
        let diff = difference(
            "IDENTITY",
            &format!("{label}: ID-4A37"),
            &format!("{label}: ID-4A38"),
        );
        let field = &diff.entities[0].fields[0];
        assert!(field.identifier && field.kind == Kind::Changed, "{label}");
        for placeholder in [
            "NA",
            "To be filled by OEM",
            "Unavailable (probe failed)",
            "11111111",
            "GPU-00000000-0000-0000-0000-000000000000",
        ] {
            let body = format!("{label}: {placeholder}");
            let diff = difference("IDENTITY", &body, &body);
            assert!(
                diff.entities[0].fields[0].not_unique(),
                "{label}: {placeholder}"
            );
        }
    }
    for label in [
        "Hardware IDs",
        "Instance ID",
        "SKU",
        "System SKU",
        "SKU (SMBIOS)",
        "System SKU (SMBIOS)",
        "Component ID (SMBIOS)",
        "Socket Part Number (SMBIOS)",
        "TPM Firmware Version (SMBIOS)",
        "VBIOS Version",
        "Hardware ID",
        "IP",
        "IPv6",
        "Device ID",
        "Board Part Number",
        "Storage ID (port, relative port, binary)",
        "Storage ID (port, port group, binary)",
        "Storage ID (device / logical unit, logical unit group, binary)",
    ] {
        assert!(
            !identifier_label(label),
            "context, not unit identity: {label}"
        );
    }
    assert!(!generic_value("0000_0000_0000_0001."));
}

#[test]
fn battery_sources_stay_separate_and_numbered_positions_are_not_identity() {
    let pack = |n, serial| {
        format!(
            "Battery: #{n}\nBattery Name: L18M3P73\nBattery Manufacturer: SMP\nBattery Serial: {serial}\nBattery Unique ID: SMP-{serial}\n"
        )
    };
    let firmware =
        "SMBIOS Battery: #1\nBattery Name (SMBIOS): L18M3P73\nBattery Serial (SMBIOS): 4A37\n";
    let before = format!(
        "{}----------------------------------------\n{}----------------------------------------\n{firmware}",
        pack(1, "BAT2402A7381"),
        pack(2, "BAT2402A7382")
    );
    let after = format!(
        "{}----------------------------------------\n{}----------------------------------------\n{firmware}",
        pack(1, "BAT2402A7382"),
        pack(2, "BAT2402A7381")
    );
    let diff = difference("BATTERY", &before, &after);
    assert_eq!(diff.entities.len(), 3);
    assert!(
        diff.entities[..2]
            .iter()
            .all(|e| e.kind == Kind::Moved && e.fields.iter().all(|f| f.kind == Kind::Same))
    );
    assert_eq!(diff.entities[2].kind, Kind::Same);
    let diff = difference(
        "BATTERY",
        &pack(1, "BAT2402A7381"),
        &pack(1, "BAT2402A8391"),
    );
    assert_eq!(diff.entities.len(), 1);
    assert_eq!(diff.entities[0].kind, Kind::Changed);
    let twins = format!(
        "{}----------------------------------------\n{}",
        pack(1, "0000"),
        pack(2, "0000")
    );
    let diff = difference("BATTERY", &twins, &twins);
    assert!(diff.entities.iter().all(|e| e.kind == Kind::Same));
    let diff = difference("BATTERY", &pack(1, "BAT2402A7381"), firmware);
    assert_eq!(
        diff.entities.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [Kind::Removed, Kind::Added]
    );
}

#[test]
fn firmware_lists_keep_legacy_headers_and_pair_singletons_twins_and_moves() {
    for (section, prefix, model, unit) in [
        ("CHASSIS", "Power Supply", "Model/Part", "Serial"),
        (
            "(SM)BIOS",
            "Firmware Component",
            "Component Name",
            "Component ID",
        ),
        (
            "CPU",
            "CPU Socket",
            "Socket Part Number",
            "Socket Asset Tag",
        ),
        (
            "TPM MODULES",
            "TPM Firmware",
            "TPM Description",
            "TPM Firmware Version",
        ),
    ] {
        let base = "Legacy: unchanged\n";
        let fields = |name, id| format!("{model} (SMBIOS): {name}\n{unit} (SMBIOS): {id}\n");
        let one = fields("Model A", "UNIT-4A37");
        let two = fields("Model B", "UNIT-5B48");
        let before = format!("{base}{prefix} #1 (SMBIOS)\n{one}{prefix} #2 (SMBIOS)\n{two}");
        let after = format!("{base}{prefix} #1 (SMBIOS)\n{two}{prefix} #2 (SMBIOS)\n{one}");
        let diff = difference(section, &before, &after);
        assert_eq!(diff.entities.len(), 3, "{section}");
        assert!(diff.entities[0].is_header);
        assert!(
            diff.entities[1..].iter().all(|e| e.kind == Kind::Moved),
            "{section}"
        );
        let diff = difference(section, &format!("{base}{one}"), &before);
        assert_eq!(diff.entities[0].kind, Kind::Same);
        assert_eq!(
            diff.entities[1].kind,
            Kind::Same,
            "singleton gained heading: {section}"
        );
        assert_eq!(diff.entities[2].kind, Kind::Added);
        let diff = difference(
            section,
            &format!("{base}{one}"),
            &format!("{base}{}", one.replace("UNIT-4A37", "UNIT-6C59")),
        );
        assert_eq!(
            diff.entities[1].kind,
            Kind::Changed,
            "unique model: {section}"
        );
        let twins = before.replace(&two, &one);
        let diff = difference(section, &twins, &twins);
        assert!(
            diff.entities.iter().all(|e| e.kind == Kind::Same),
            "twins: {section}"
        );
        let diff = difference(section, base, &format!("{base}{one}"));
        assert_eq!(
            diff.entities[0].kind,
            Kind::Same,
            "old header preserved: {section}"
        );
        assert_eq!(diff.entities[1].kind, Kind::Added);
    }
}

#[test]
fn new_gpu_details_and_storage_ids_remain_with_their_device() {
    let gpu = "GPU 0\n└── NVIDIA GeForce RTX 3070\n    └── UUID: GPU-9e521d74-03ba-4c68-a27f-81d639b504c0\n\nSerial Number: 032482719630\nPDI: 08F47A2196BC3D50\nBoard Part Number: 900-1G141-2530-000\nVBIOS Version: 94.04.3A.00.71\nGPU 1\n└── Intel UHD Graphics 770\n";
    let parsed = parse(&format!("===== GPU INFO =====\n{gpu}"), false).unwrap();
    assert_eq!(parsed.sections[0].entities[0].rows.len(), 6);
    assert_eq!(parsed.sections[0].entities[1].rows.len(), 1);
    let qualified = gpu
        .replace("\nPDI:", "\nGPU 0 PDI:")
        .replace("\nSerial Number:", "\nGPU 0 Serial Number:");
    assert!(
        difference("GPU INFO", gpu, &qualified)
            .entities
            .iter()
            .all(|e| e.kind == Kind::Same)
    );
    let disk = |n, uuid| {
        format!(
            "└── PHYSICALDRIVE{n}\n    ├── Model: Samsung SSD 980\n    ├── NVMe Namespace UUID: {uuid}\n    └── Storage ID (port, vendor ID, ASCII): Port_4A729C1E\n"
        )
    };
    let diff = difference(
        "DISK DRIVES",
        &disk(0, "71A25E94-D6B8-4C02-9F31-826C50A7B493"),
        &disk(2, "71A25E94-D6B8-4C02-9F31-826C50A7B494"),
    );
    assert_eq!(diff.entities.len(), 1);
    assert!(
        diff.entities[0]
            .fields
            .iter()
            .any(|f| f.label == "NVMe Namespace UUID" && f.identifier && f.kind == Kind::Changed)
    );
}

#[test]
fn diagnostics_are_rejected_even_if_a_helper_contains_export_like_text() {
    let sections = [super::super::Section {
        title: "BATTERY",
        source: "Battery IOCTL".into(),
        elapsed_ms: 3,
        ..Default::default()
    }];
    let text = super::super::diagnostics(&sections, &[], false);
    assert!(parse(&text, false).unwrap().is_empty());
    let injected = format!("{text}===== BATTERY =====\nBattery Serial: BAT2402A7381\n");
    assert!(parse(&injected, false).unwrap().is_empty());
    // Extension rejection precedes file IO and also covers masked/case variants.
    for path in ["not-present.diag.txt", "HWID-EXPORT-MASKED.DIAG.TXT"] {
        assert!(matches!(read(Path::new(path)), Err(ReadError::Empty(_))));
    }
}

#[test]
fn vanished_virtual_nic_does_not_change_survivors() {
    let before = parse("===== NETWORK ADAPTERS (NIC's) =====\nName: Virtual\nMAC Address: 02:41:67:93:A8:2C\n----------------------------------------\nName: Ethernet\nMAC Address: 3C:FD:FE:72:19:A6\n----------------------------------------\nName: Wi-Fi\nMAC Address: 00:1B:21:73:95:C4", false).unwrap();
    let after = parse("===== NETWORK ADAPTERS (NIC's) =====\nName: Ethernet\nMAC Address: 3C:FD:FE:72:19:A6\n----------------------------------------\nName: Wi-Fi\nMAC Address: 00:1B:21:73:95:C4", false).unwrap();
    let diff = compare(&before, &after, Path::new("a"), Path::new("b"));
    assert!(
        diff.summary
            .starts_with("Changed 0 · Added 0 · Removed 2 · Same 4"),
        "{}",
        diff.summary
    );
    assert_eq!(
        diff.entities.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [Kind::Removed, Kind::Moved, Kind::Moved]
    );
    assert!(
        diff.entities[1..]
            .iter()
            .flat_map(|e| &e.fields)
            .all(|f| f.kind == Kind::Same)
    );
    assert!(diff.entities[0].fields.iter().all(|f| !f.identifier));
    assert!(
        diff.entities[1..]
            .iter()
            .flat_map(|e| &e.fields)
            .filter(|f| f.label == "MAC Address")
            .all(|f| f.identifier)
    );
}

#[test]
fn identifier_verdicts_distinguish_generic_pairs_and_real_changes() {
    let values = [
        ("Serial", "S6B2NJ0R414C7E", "S6B2NJ0R409Q3M", true),
        (
            "MAC Address",
            "3C:FD:FE:72:19:A6",
            "3C:FD:FE:72:19:A6",
            true,
        ),
        ("EUI-64", "002538B731804A29", "002538B731804A38", true),
        ("WWN", "5002538B731804A2", "5002538B731804A2", true),
        ("PDI", "0000000000004817", "0000000000004918", true),
        (
            "UUID",
            "80D942C7-651B-4D30-AE82-17C9B6435F28",
            "80D942C7-651B-4D30-AE82-17C9B6435F29",
            true,
        ),
        (
            "Partition GUID",
            "4E67A291-AB36-4F82-976D-C51840B79E23",
            "4E67A291-AB36-4F82-976D-C51840B79E23",
            true,
        ),
        ("UniqueId", "5002538B731804A2", "5002538B731804B3", true),
        ("Storage ID", "5002538B731804A2", "5002538B731804B3", true),
        (
            "Hardware ID",
            "PCI\\VEN_8086&DEV_15F3",
            "PCI\\VEN_8086&DEV_15F3",
            false,
        ),
        (
            "Device ID",
            "PCI\\VEN_8086&DEV_15F3",
            "PCI\\VEN_8086&DEV_15F3",
            false,
        ),
        ("Firmware", "5B2QGXA7", "5B2QGXA8", false),
        ("Serial", "To be filled by O.E.M.", "S6B2NJ0R409Q3M", true),
        (
            "Serial",
            "S6B2NJ0R409Q3M",
            "Unavailable (read failed)",
            true,
        ),
        ("Serial", "0000-0000", "S6B2NJ0R409Q3M", true),
        ("Serial", "", "S6B2NJ0R409Q3M", true),
        ("Serial", "XXXXXXXX", "XXXXXXXX", true),
    ];
    for (label, old, new, expected) in values {
        let left = Entity {
            rows: vec![(label.into(), old.into())],
            ..Default::default()
        };
        let right = Entity {
            rows: vec![(label.into(), new.into())],
            ..Default::default()
        };
        let paired = fields(Some(&left), Some(&right));
        assert_eq!(paired[0].identifier, expected, "{label}: {old} -> {new}");
        assert_eq!(
            paired[0].kind,
            if old == new {
                Kind::Same
            } else {
                Kind::Changed
            }
        );
        assert!(!fields(Some(&left), None)[0].identifier);
        assert!(!fields(None, Some(&right))[0].identifier);
    }
    let mut left = Entity {
        rows: vec![("Opaque token".into(), "02A791B8".into())],
        ..Default::default()
    };
    let mut right = Entity {
        rows: vec![("Opaque token".into(), "02A791C9".into())],
        ..Default::default()
    };
    left.ids.push("02A791B8".into());
    right.ids.push("02A791C9".into());
    assert!(!fields(Some(&left), Some(&right))[0].identifier);
    assert!(!fields(Some(&left), Some(&right))[0].not_unique());

    for generic in [
        "",
        "  ",
        "null",
        "None",
        "N/A",
        "Not Available",
        "Unknown",
        "<empty>",
        "00000000",
        "0000000000000",
        "0000_0000_0000_0000.",
        "0x00000000",
        "00000000-0000-0000-0000-000000000000",
        "00:00:00:00:00:00",
        "FFFFFFFF",
        "FF:FF:FF:FF:FF:FF",
        "XXXXXXXX",
        "xx-xx",
        "7777",
        "1111",
        "22:22:22:22:22:22",
        "AAAA",
        "GPU-7777",
        "0xFFFFFFFF",
        "Default string",
        "To Be Filled By O.E.M.",
        "To be filled by OEM",
        "System Serial Number",
        "System Product Name",
        "Not Specified",
        "Not Applicable",
        "OEM",
        "0123456789",
        "1234567890",
        "Chassis Serial Number",
        "Base Board Serial Number",
        "Baseboard Serial Number",
    ] {
        let variant = format!("  {}  ", generic.to_uppercase());
        assert!(generic_value(&variant), "{generic}");
        for (old, new, neutral) in [
            (generic, generic, true),
            (generic, "Default string", true),
            (generic, "S6B2NJ0R409Q3M", false),
            ("S6B2NJ0R409Q3M", generic, false),
        ] {
            let diff = difference("CPU", &format!("Serial: {old}"), &format!("Serial: {new}"));
            assert!(
                diff.warning.is_none(),
                "X placeholders are not mask metadata"
            );
            let field = &diff.entities[0].fields[0];
            assert!(field.identifier, "{old} -> {new}");
            assert_eq!(field.not_unique(), neutral, "{old} -> {new}");
            assert_eq!(
                field.kind,
                if old == new {
                    Kind::Same
                } else {
                    Kind::Changed
                }
            );
        }
        let entity = Entity {
            rows: vec![("Serial".into(), variant)],
            ..Default::default()
        };
        assert_eq!(
            score(&entity, &entity),
            0,
            "{generic} must not match devices"
        );
        assert!(fields(Some(&entity), None)[0].not_unique());
        assert!(fields(None, Some(&entity))[0].not_unique());
    }
    for real in [
        "0000_0000_0000_0001.",
        "00000001",
        "00:00:00:00:00:01",
        "FFFF01",
        "XXX1",
    ] {
        assert!(!generic_value(real), "{real}");
        let diff = difference(
            "CPU",
            &format!("Serial: {real}"),
            &format!("Serial: {real}"),
        );
        assert!(diff.entities[0].fields[0].identifier);
        assert!(!diff.entities[0].fields[0].not_unique());
    }

    // Export trims a final empty value's trailing space; retain that identifier row.
    let empty = super::super::export_text(&[super::super::Section {
        title: "CPU",
        body: "Serial: \r\n".into(),
        ..Default::default()
    }]);
    let empty = parse(&empty, false).unwrap();
    let diff = compare(&empty, &empty, Path::new("a"), Path::new("b"));
    assert!(diff.entities[0].fields[0].not_unique());

    // TXT has no provider ID metadata: every collected identity label must stand alone.
    for label in [
        "Adapter Serial",
        "ATA Serial (Identify)",
        "Permanent MAC (OID)",
        "Thumbprint",
        "Sha256 Hash",
        "Serial Number (Product ID)",
        "Machine GUID",
        "Hardware Profile GUID",
        "Volume-SN",
        "Disk GUID",
        "Partition GUID",
        "Disk Signature",
        "UniqueId (IOCTL)",
        "UniqueId (IOCTL) decoded",
        "UniqueId (WMI)",
        "UniqueId (WMI) decoded",
        "NVMe Controller Serial",
        "NVMe Namespace EUI-64",
        "NVMe Namespace NGUID",
        "NVMe Namespace UUID",
        "UUID",
        "Product ID",
        "Serial",
        "SerialNumber",
        "IdentifyingNumber",
        "Asset Tag",
        "System Serial",
        "OEM String (0x0011, 1)",
        "Windows Product Key",
        "CPUID Serial Number",
        "Serial (device)",
        "Board Serial Number",
        "EDID Serial (numeric)",
        "EDID Serial (text, registry)",
        "EDID Serial (block 2, DisplayID)",
        "MAC Address",
        "MAC Address (Overridden)",
        "Permanent MAC",
        "MAC",
        "ATA WWN",
        "PDI",
        "Storage ID (device / logical unit, EUI-64, binary)",
        "Battery Serial",
        "Battery Unique ID",
        "Battery Serial (SMBIOS)",
        "Serial (SMBIOS)",
        "Socket Asset Tag (SMBIOS)",
        "Storage ID (port, vendor ID, ASCII)",
        "Computer Name",
        "Machine SID",
        "Profile SID",
        "SQM Machine ID",
        "Windows Update Client ID",
        "DHCPv6 DUID",
        "EK Copy Sha256 (NVRAM)",
        "Random Seed Sha256 (NVRAM)",
        "Boot GUID",
        "BCD Object GUID",
        "Interface GUID",
        "Profile GUID",
        "Embedded MAC",
        "Gateway MAC",
        "NTFS Serial",
    ] {
        for (new, kind) in [("7D29A4B8", Kind::Same), ("7D29A4B9", Kind::Changed)] {
            let diff = difference(
                "FIXTURE",
                &format!("{label}: 7D29A4B8"),
                &format!("{label}: {new}"),
            );
            let field = &diff.entities[0].fields[0];
            assert!(field.identifier, "{label}");
            assert!(!field.not_unique(), "{label}");
            assert_eq!(field.kind, kind, "{label}");
        }
    }
}

#[test]
fn known_shared_values_need_the_exact_listed_device_context() {
    let verdicts = |title: &str, before: &str, after: &str| -> Vec<(String, bool, bool)> {
        difference(title, before, after)
            .entities
            .iter()
            .flat_map(|e| &e.fields)
            .map(|f| (f.label.clone(), f.identifier, f.not_unique()))
            .collect()
    };
    let usb = |serial: &str, hardware: Option<&str>| {
        let hardware = hardware.map_or(String::new(), |id| format!("Hardware ID: {id}\n"));
        format!("Device: USB Composite Device\nSerial: {serial}\n{hardware}")
    };
    let serial = |body: &str| {
        verdicts("USB DEVICES", body, body)
            .into_iter()
            .find(|(label, ..)| label == "Serial")
            .unwrap()
    };
    for (body, shared) in [
        (
            usb("000000000001", Some("USB\\VID_0951&PID_1718&REV_4100")),
            true,
        ),
        (usb("000000000001", None), true),
        (
            usb("000000000001", Some("USB\\VID_0951&PID_1718&REV_4101")),
            false,
        ),
        (
            usb("000000000001", Some("USB\\VID_0951&PID_16ED&REV_4100")),
            false,
        ),
        (
            usb("7d8622120205", Some("USB\\VID_1462&PID_7D86&REV_0001")),
            false,
        ),
        (
            usb("7E0624101707", Some("USB\\VID_1462&PID_7E06&REV_0001")),
            true,
        ),
    ] {
        assert_eq!(serial(&body), ("Serial".into(), true, shared), "{body}");
    }
    let mixed = verdicts(
        "USB DEVICES",
        &usb("000000000001", None),
        &usb("4B72C9D1", None),
    );
    assert_eq!(mixed[1], ("Serial".into(), true, false));
    assert_eq!(mixed.len(), 2);

    let headset = parse(
        &format!(
            "===== USB DEVICES =====\n{}",
            usb("000000000001", Some("USB\\VID_0951&PID_1718&REV_4100"))
        ),
        false,
    )
    .unwrap();
    let entity = &headset.sections[0].entities[0];
    assert!(entity.rows.iter().all(|(label, _)| label != "Hardware ID"));
    assert_eq!(score(entity, entity), 12);

    let fanxiang = "Serial: 0000_0000_0000_0001.\nNVMe Namespace EUI-64: 0000000000000001\nUniqueId (WMI): 65:75:69:2E:30:30:30:30:30:30:30:30:30:30:30:30:30:30:30:31\nUniqueId (WMI) decoded: eui.0000000000000001\nNVMe Controller Serial: FXS500PRO231187402\n";
    for (label, _, not_unique) in verdicts("DISK DRIVES", fanxiang, fanxiang) {
        assert_eq!(not_unique, label != "NVMe Controller Serial", "{label}");
    }
    for body in [
        "Serial: 0000_0000_0000_0001_00A0_7521_2F9E_C1C7.\n",
        "NVMe Namespace EUI-64: 0000000000000002\n",
        "UniqueId (WMI): eui.0000000000000001\n",
    ] {
        assert!(!verdicts("DISK DRIVES", body, body)[0].2, "{body}");
    }
    assert!(!verdicts("CPU", fanxiang, fanxiang)[0].2);

    let arp = |mac: &str| {
        verdicts(
            "ARP INFO/CACHE",
            &format!("MAC: {mac} | IP: 10.0.0.1\n"),
            &format!("MAC: {mac} | IP: 10.0.0.2\n"),
        )
    };
    for (mac, group) in [
        ("01:00:5E:00:00:FB", true),
        ("33:33:00:00:00:01", true),
        ("01:00:5E:80:00:01", false),
        ("A8:5E:45:72:1D:B6", false),
    ] {
        let rows = arp(mac);
        assert_eq!(rows[0], ("MAC".into(), true, group), "{mac}");
        assert_eq!(rows[1], ("IP".into(), false, false));
    }

    let gpu = |instance: &str, hardware: &str| {
        format!(
            "GPU 0\n└── Acme GPU\n{instance}    └── Hardware ID: PCI\\VEN_10DE&DEV_2C02&SUBSYS_51111458&REV_A1\n{hardware}"
        )
    };
    let old_gpu = gpu("    ├── PCI\\VEN_10DE&DEV_2C02\\4&1987ABCD&0&0008\n", "");
    let new_gpu = gpu("", "");
    let moved_gpu = gpu("    ├── PCI\\VEN_10DE&DEV_2C02\\4&1987ABCD&0&0010\n", "");
    let disk = |hardware: &str| {
        format!(
            "Device ID\n----------------------------------------\n└── PHYSICALDRIVE0\n    ├── Model: Acme NVMe 1TB\n    ├── Serial: S6P8NX0W418725\n{hardware}    └── Firmware: 1B2QEXM7\n"
        )
    };
    let nic = |hardware: &str| {
        format!(
            "Name: Acme Ethernet\nProduct Name: Acme Ethernet\nDevice ID: 1\n{hardware}MAC Address: 3C:FD:FE:64:19:82\n"
        )
    };
    for (title, old, new) in [
        ("GPU INFO", old_gpu.clone(), new_gpu.clone()),
        ("GPU INFO", old_gpu, moved_gpu),
        (
            "DISK DRIVES",
            disk("    ├── Hardware ID: SCSI\\DiskNVMe_Acme_NVMe_1TB\n"),
            disk(""),
        ),
        (
            "NETWORK ADAPTERS (NIC'S)",
            nic("Hardware ID: PCI\\VEN_8086&DEV_15F3&SUBSYS_87D21043&REV_03\n"),
            nic(""),
        ),
    ] {
        let rows = verdicts(title, &old, &new);
        assert_eq!(rows, verdicts(title, &new, &new), "{title}");
        assert!(
            rows.iter().all(
                |(label, ..)| !matches!(label.as_str(), "Instance ID" | "Hardware ID")
                    || title == "GPU INFO" && label == "Hardware ID"
            ),
            "{title}: {rows:?}"
        );
        let diff = difference(title, &old, &new);
        assert!(
            diff.entities
                .iter()
                .all(|e| e.kind == Kind::Same && e.fields.iter().all(|f| f.kind == Kind::Same)),
            "{title}"
        );
    }
}

#[test]
fn shared_proof_stays_with_its_own_side_and_exact_syntax() {
    let fields = |title: &str, before: &str, after: &str| -> Vec<(String, Kind, [bool; 2], bool)> {
        difference(title, before, after)
            .entities
            .iter()
            .flat_map(|e| &e.fields)
            .map(|f| (f.label.clone(), f.kind, f.known_shared, f.not_unique()))
            .collect()
    };
    let row = |rows: &[(String, Kind, [bool; 2], bool)], label: &str| {
        rows.iter()
            .find(|(l, ..)| l == label)
            .cloned()
            .unwrap_or_else(|| panic!("{label}"))
    };
    let usb = |lines: &[&str]| format!("Device: USB Input Device\n{}\n", lines.join("\n"));
    let proven = usb(&[
        "Serial: 7D8622120205",
        "Hardware ID: USB\\VID_1462&PID_7D86&REV_0001",
    ]);
    for other in [
        usb(&[
            "Serial: 7D8622120205",
            "Hardware ID: USB\\VID_1462&PID_7D86&REV_0002",
        ]),
        usb(&[
            "Serial: 7D8622120205",
            "Hardware ID: USB\\VID_1462&PID_7D87&REV_0001",
        ]),
        usb(&[
            "Serial: 7D8622120205",
            "Hardware ID: USB\\VID_1462&PID_7D86&REV_0001&MI_00",
        ]),
        usb(&[
            "Serial: 7D8622120205",
            "Hardware ID: usb\\vid_1462&pid_7d86&rev_0001",
        ]),
        usb(&[
            "Serial: 7D8622120205",
            "Hardware ID: USB\\VID_1462&PID_7D86",
        ]),
    ] {
        for (before, after, side) in [(&proven, &other, 1), (&other, &proven, 0)] {
            let rows = fields("USB DEVICES", before, after);
            let serial = row(&rows, "Serial");
            assert_eq!(serial.1, Kind::Same, "{other}");
            assert!(
                serial.2[1 - side] && !serial.2[side] && !serial.3,
                "{other}"
            );
        }
    }
    let bare = usb(&["Serial: 7D8622120205"]);
    for (before, after) in [(&proven, &bare), (&bare, &proven), (&bare, &bare)] {
        let rows = fields("USB DEVICES", before, after);
        assert!(rows.iter().all(|(label, ..)| label != "Hardware ID"));
        let serial = row(&rows, "Serial");
        assert_eq!(
            (serial.1, serial.2, serial.3),
            (Kind::Same, [true, true], true)
        );
    }
    let hardware_0001 = "Hardware ID: USB\\VID_1462&PID_7D86&REV_0001";
    let hardware_0002 = "Hardware ID: USB\\VID_1462&PID_7D86&REV_0002";
    for (lines, shared) in [
        (
            vec!["Serial: 7D8622120205", hardware_0001, hardware_0002],
            false,
        ),
        (
            vec!["Serial: 7D8622120205", hardware_0002, hardware_0001],
            false,
        ),
        (
            vec![
                "Serial: 7D8622120205",
                "Serial: 7D8622120206",
                hardware_0001,
            ],
            false,
        ),
        (
            vec!["Serial: 7D8622120205", hardware_0001, hardware_0001],
            true,
        ),
        (
            vec![
                "Serial: 7D8622120205",
                "Serial: 7D8622120205",
                hardware_0001,
            ],
            true,
        ),
    ] {
        let body = usb(&lines);
        let rows = fields("USB DEVICES", &body, &body);
        assert!(
            rows.iter()
                .filter(|(l, ..)| l == "Serial")
                .all(|(.., not_unique)| *not_unique == shared),
            "{lines:?}"
        );
    }
    for hardware in [
        "USB\\VID_1462&PID_7E06&REV_0001",
        "USB\\VID_1462&PID_7E07&REV_0001",
    ] {
        let body = usb(&["Serial: 7E0624101707", &format!("Hardware ID: {hardware}")]);
        let rows = fields("USB DEVICES", &body, &body);
        assert_eq!(
            row(&rows, "Serial").3,
            hardware.contains("7E06"),
            "{hardware}"
        );
    }

    let device = |name: &str, serial: &str, hardware: &str, container: &str, old: bool| {
        let extra = if old {
            format!("Hardware ID: {hardware}\nContainer ID: {container}\n")
        } else {
            String::new()
        };
        format!(
            "Device: {name}\n{serial}\nDevice Manufacturer: Acme\nDevice Product: {name}\n{extra}"
        )
    };
    let export = |old: bool| {
        [
            device(
                "USB Input Device",
                "Serial: 7D8622120205",
                "USB\\VID_1462&PID_7D86&REV_0001",
                "{16680006-54AF-5C53-9C5F-FA63520F6603}",
                old,
            ),
            device(
                "USB Keyboard",
                "Serial: 4B72C9D1A0",
                "USB\\VID_046D&PID_C33F&REV_0101",
                "{6F2B91D4-3C7A-4E05-8B16-A9D2E47C3F58}",
                old,
            ),
            device(
                "USB Receiver",
                "Serial (device): 83917A5E",
                "USB\\VID_046D&PID_C52B&REV_1211",
                "{4A8BC390-2586-4E71-B642-C37D90E51A28}",
                old,
            ),
        ]
        .join("----------------------------------------\n")
    };
    let verdicts = |before: &str, after: &str| {
        difference("USB DEVICES", before, after)
            .entities
            .iter()
            .flat_map(|e| {
                e.fields.iter().map(|f| {
                    (
                        e.kind,
                        f.label.clone(),
                        f.kind,
                        f.identifier,
                        f.not_unique(),
                    )
                })
            })
            .collect::<Vec<_>>()
    };
    let (old, new) = (export(true), export(false));
    let rows = verdicts(&old, &new);
    assert_eq!(rows, verdicts(&new, &new));
    assert_eq!(rows, verdicts(&old, &old));
    assert!(
        rows.iter()
            .all(|(entity, label, kind, ..)| *entity == Kind::Same
                && *kind == Kind::Same
                && !matches!(label.as_str(), "Hardware ID" | "Container ID"))
    );
    assert_eq!(rows.len(), 12);
    assert_eq!(
        rows.iter()
            .filter(|(.., identifier, not_unique)| *identifier && !not_unique)
            .count(),
        2
    );

    let raw = "65:75:69:2E:30:30:30:30:30:30:30:30:30:30:30:30:30:30:30:31";
    for (siblings, shared) in [
        ("UniqueId (IOCTL) decoded: eui.0000000000000001\n", true),
        ("", false),
        ("UniqueId (IOCTL) decoded: eui.0011223344556677\n", false),
        ("UniqueId (WMI) decoded: eui.0000000000000001\n", false),
        (
            "UniqueId (IOCTL) decoded: eui.0000000000000001\nUniqueId (IOCTL) decoded: eui.0011223344556677\n",
            false,
        ),
    ] {
        let body = format!("UniqueId (IOCTL): {raw}\n{siblings}");
        let rows = fields("DISK DRIVES", &body, &body);
        assert_eq!(row(&rows, "UniqueId (IOCTL)").3, shared, "{siblings}");
    }
    let with = format!(
        "Model: Acme NVMe\nUniqueId (WMI): {raw}\nUniqueId (WMI) decoded: eui.0000000000000001\n"
    );
    let without = format!("Model: Acme NVMe\nUniqueId (WMI): {raw}\n");
    for (before, after) in [(&with, &without), (&without, &with)] {
        let rows = fields("DISK DRIVES", before, after);
        let raw_row = row(&rows, "UniqueId (WMI)");
        assert!(raw_row.1 == Kind::Same && !raw_row.3);
    }

    for (mac, group) in [
        ("01-00-5E-00-00-FB", true),
        ("01:00:5e:00:00:fb", true),
        ("FF:FF:FF:FF:FF:FF", true),
        ("01:00-5E:00:00:FB", false),
        ("01:00:5E:+0:00:01", false),
        ("01:00:5E:00:00:FB:00", false),
        ("0100.5E00.00FB", false),
        ("33:33:00:00:00", false),
    ] {
        let body = format!("MAC: {mac}\n");
        let rows = fields("ARP INFO/CACHE", &body, &body);
        assert_eq!(row(&rows, "MAC").2, [group, group], "{mac}");
    }

    for path in [
        "ROOT\\DISPLAY\\0007",
        "vmbus\\{11112222-3333-4444-8555-666677778888}\\3&AB12&0&01",
        "pci\\ven_10de&dev_2c02\\4&1987abcd&0&0008",
    ] {
        for layout in [
            format!("GPU 0\n└── Acme GPU\n    └── {path}\n"),
            format!("GPU 0\n└── Acme GPU\n└── {path}\n"),
        ] {
            let parsed = parse(&format!("===== GPU INFO =====\n{layout}"), false).unwrap();
            let rows = &parsed.sections[0].entities[0].rows;
            assert_eq!(
                rows,
                &[("Model".to_owned(), "Acme GPU".to_owned())],
                "{layout}"
            );
        }
    }

    for (label, weight) in [
        ("Storage ID (port, relative port, binary)", 0),
        ("Storage ID (target device, port group, binary)", 0),
        (
            "Storage ID (device / logical unit, logical unit group, binary)",
            0,
        ),
        ("Opaque token", 30),
    ] {
        let entity = Entity {
            rows: vec![(label.into(), "00:00:00:02".into())],
            ids: vec!["00:00:00:02".into()],
            ..Default::default()
        };
        assert_eq!(score(&entity, &entity), weight, "{label}");
    }
}

#[test]
fn install_and_boot_identifiers_get_verdicts_and_their_context_stays_neutral() {
    const EXPORT: &str = r"===== SYSTEM INFORMATION =====
Install Date: 9/14/2024
Computer Name: DESKTOP-7Q3M2KD
Machine SID: S-1-5-21-{SID}
Profile SID: S-1-5-21-{SID}-1001
├── Path: C:\Users\{USER}
└── Matches Machine SID: {MATCH}
Profile SID: S-1-12-1-3920175548-1457083921-2844193570-1093847562
├── Path: C:\Users\Alex.OLD
└── Matches Machine SID: No (Microsoft Entra account)
SQM Machine ID: {6F1E2D3C-8A4B-4C7D-9E21-5B3A7C9D0E14} | Copies: {COPIES} match
Windows Update Client ID: 8c2e4b1a-73d5-4f09-b6a2-1e9c5d7f3a28
DHCPv6 DUID: 00-01-00-01-2E-8B-41-5C-00-E0-4C-68-1A-F3
├── Embedded MAC: 00:E0:4C:68:1A:F3
├── On This PC: {ON}
└── Created: {DATE}

===== BOOT CONFIGURATION =====
Boot GUID: {3f2a91c4-7e10-11ef-b2d7-00e04c681af3}
├── Type: {TYPE}
├── Description: {DESCRIPTION}
├── Embedded MAC: 00:E0:4C:68:1A:F3
├── On This PC: {ON}
└── Created: {DATE}

BCD Object GUID: {8b0e5c27-7e10-11ef-b2d7-806e6f6e6963}
├── Type: Resume from Hibernate
├── Description: Windows Resume Application
├── Node: no network card
└── Created: {DATE}

BCD Object GUID: {d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62}
├── Type: Windows Boot Loader
└── Description: Windows Recovery Environment

WinRE BCD: {d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62} | In BCD: {IN}

BootCurrent: {CURRENT}
BootOrder: {CURRENT}, Boot0001
Boot0003: Windows Boot Manager
├── ESP Partition: {5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}
└── Disk: Disk {DISK}, partition 1
Boot0001: UEFI OS
├── ESP Partition: {5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}
└── Disk: Disk {DISK}, partition 1

===== TPM MODULES =====
Windows AIK Hash: 3F8A2C914D7B0E65A1C3F2B8D94E7061
EK Copy Sha256 (NVRAM): 9C41E7B28A5D03F6C1E94B7A2D8F0563E1B94C7A2F8D3065B1E7C49A2D5F8B30
└── Matches Current EK: {EK}
Random Seed Sha256 (NVRAM): Not present

===== ARP INFO/CACHE =====
[Ethernet]
MAC: 2C:3A:FD:51:7E:02 | IP: 10.0.0.1
[Saved networks]
Network: {NETWORK}
├── Profile GUID: {A71C3E52-90B4-4F6D-8C2A-3D5E7B1F9046}
└── Gateway MAC: 2C:3A:FD:51:7E:02
";
    let fill = |values: [&str; 13]| {
        [
            "{SID}",
            "{USER}",
            "{MATCH}",
            "{COPIES}",
            "{ON}",
            "{DATE}",
            "{TYPE}",
            "{DESCRIPTION}",
            "{IN}",
            "{CURRENT}",
            "{DISK}",
            "{EK}",
            "{NETWORK}",
        ]
        .into_iter()
        .zip(values)
        .fold(EXPORT.to_owned(), |text, (key, value)| {
            text.replace(key, value)
        })
    };
    let before = fill([
        "2844193570-1457083921-3920175548",
        "Alex",
        "Yes",
        "2 of 2",
        "No",
        "2024-09-14",
        "Windows Boot Loader",
        "Windows 11",
        "Yes",
        "Boot0003",
        "0",
        "Yes",
        "Home-5G",
    ]);
    let after = fill([
        "1093847562-3381920475-2210984736",
        "Sam",
        "No",
        "1 of 2",
        "Yes (Realtek PCIe GbE Family Controller)",
        "2025-02-03",
        "Resume from Hibernate",
        "Windows 10",
        "No",
        "Boot0004",
        "1",
        "No",
        "Office",
    ]);
    let rows = |before: &str, after: &str| {
        let before = parse(before, false).unwrap();
        let after = parse(after, false).unwrap();
        compare(&before, &after, Path::new("before"), Path::new("after"))
            .entities
            .iter()
            .flat_map(|e| {
                e.fields.iter().map(|f| {
                    (
                        e.section.clone(),
                        f.label.clone(),
                        f.before.clone(),
                        f.after.clone(),
                        f.kind,
                        f.identifier,
                        f.not_unique(),
                    )
                })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows(&before, &after),
        rows(&combined_shape(&before), &combined_shape(&after))
    );
    let before = parse(&before, false).unwrap();
    let after = parse(&after, false).unwrap();
    let diff = compare(&before, &after, Path::new("before"), Path::new("after"));
    let fields: Vec<_> = diff
        .entities
        .iter()
        .flat_map(|e| e.fields.iter().map(move |f| (e.section.as_str(), f)))
        .collect();
    assert!(
        fields
            .iter()
            .any(|(section, _)| *section == "BOOT CONFIGURATION")
    );
    assert!(fields.iter().all(|(_, f)| !f.label.contains('[')));
    let neutral = [
        "Install Date",
        "Path",
        "Matches Machine SID",
        "On This PC",
        "Created",
        "Type",
        "Description",
        "Node",
        "In BCD",
        "Disk",
        "Network",
        "Copies",
        "Matches Current EK",
        "BootCurrent",
        "BootOrder",
        "Boot0003",
        "Boot0001",
        "IP",
        "WinRE BCD",
        "ESP Partition",
        "Windows AIK Hash",
    ];
    for (section, field) in &fields {
        let neutral = neutral.contains(&field.label.as_str());
        assert_eq!(field.identifier, !neutral, "{section} / {}", field.label);
        if neutral {
            assert!(!field.not_unique(), "{}", field.label);
        }
    }
    for label in [
        "Path",
        "Matches Machine SID",
        "On This PC",
        "Created",
        "Type",
        "Description",
        "In BCD",
        "Disk",
        "Network",
        "Copies",
        "Matches Current EK",
        "BootCurrent",
        "BootOrder",
    ] {
        assert!(
            fields
                .iter()
                .any(|(_, f)| f.label == label && f.kind == Kind::Changed),
            "{label}"
        );
    }
    let verdict = |section: &str, label: &str| {
        let rows: Vec<_> = fields
            .iter()
            .filter(|(s, f)| *s == section && f.label == label)
            .map(|(_, f)| (f.kind, f.not_unique()))
            .collect();
        assert!(!rows.is_empty(), "{label}");
        rows
    };
    assert_eq!(
        verdict("SYSTEM INFORMATION", "Machine SID"),
        [(Kind::Changed, false)]
    );
    assert_eq!(
        verdict("SYSTEM INFORMATION", "Profile SID"),
        [(Kind::Changed, false), (Kind::Same, false)]
    );
    for (section, label) in [
        ("SYSTEM INFORMATION", "Computer Name"),
        ("SYSTEM INFORMATION", "SQM Machine ID"),
        ("SYSTEM INFORMATION", "Windows Update Client ID"),
        ("SYSTEM INFORMATION", "DHCPv6 DUID"),
        ("BOOT CONFIGURATION", "Boot GUID"),
        ("BOOT CONFIGURATION", "BCD Object GUID"),
        ("BOOT CONFIGURATION", "Embedded MAC"),
        ("TPM MODULES", "EK Copy Sha256 (NVRAM)"),
        ("ARP INFO/CACHE", "Profile GUID"),
        ("ARP INFO/CACHE", "Gateway MAC"),
    ] {
        assert!(
            verdict(section, label)
                .iter()
                .all(|row| *row == (Kind::Same, false)),
            "{label}"
        );
    }
    assert_eq!(
        verdict("TPM MODULES", "Random Seed Sha256 (NVRAM)"),
        [(Kind::Same, true)]
    );

    assert!(weak::reason("SYSTEM INFORMATION", "Computer Name").is_some());
    assert!(weak::reason("System Information", "Computer Name").is_some());
    assert!(weak::reason("SYSTEM INFORMATION", "Product ID").is_some());
    assert!(weak::reason("SYSTEM INFORMATION", "Machine SID").is_none());
    assert!(weak::reason("NETWORK ADAPTERS (NIC'S)", "Computer Name").is_none());
}

fn difference(title: &str, before: &str, after: &str) -> Comparison {
    let before = parse(&format!("===== {title} =====\n{before}"), false).unwrap();
    let after = parse(&format!("===== {title} =====\n{after}"), false).unwrap();
    compare(&before, &after, Path::new("before"), Path::new("after"))
}

fn monitor(serial: &str) -> String {
    format!("Manufacturer: DEL\nModel: DELL U2723QE\nSerial Number: {serial}\n")
}

#[test]
fn monitor_moves_from_first_to_third_without_field_changes() {
    let a = monitor("8VJ6M42");
    let b = monitor("8VJ6M43");
    let c = monitor("8VJ6M44");
    let diff = difference(
        "MONITOR INFORMATION",
        &format!("Count: 3 monitor(s) found:\n{a}----\n{b}----\n{c}"),
        &format!("Count: 3 monitor(s) found:\n{b}----\n{c}----\n{a}"),
    );
    assert!(diff.entities[0].is_header);
    assert_eq!(diff.entities[0].kind, Kind::Same);
    assert_eq!(diff.entities[1].after_position, Some(2));
    assert!(
        diff.entities[1..]
            .iter()
            .all(|e| e.kind == Kind::Moved && e.fields.iter().all(|f| f.kind == Kind::Same))
    );
}

#[test]
fn disk_indices_never_match_identity_and_partition_guids_are_a_multiset() {
    let a = "Model: Samsung SSD 980 PRO\nSerial: S5GXNF0R913742K\nPartition GUID: 80D942C7-651B-4D30-AE82-17C9B6435F28\nPartition GUID: 4E67A291-AB36-4F82-976D-C51840B79E23\n";
    let reordered = "Model: Samsung SSD 980 PRO\nSerial: S5GXNF0R913742K\nPartition GUID: 4E67A291-AB36-4F82-976D-C51840B79E23\nPartition GUID: 80D942C7-651B-4D30-AE82-17C9B6435F28\n";
    let b = "Model: WDC Blue\nSerial: WD-WX21A7391842\n";
    let diff = difference(
        "DISK DRIVES",
        &format!("└── PHYSICALDRIVE0\n{a}└── PHYSICALDRIVE1\n{b}"),
        &format!("└── PHYSICALDRIVE0\n{b}└── PHYSICALDRIVE1\n{reordered}"),
    );
    assert_eq!(diff.entities.len(), 2);
    assert!(
        diff.entities
            .iter()
            .all(|e| e.kind == Kind::Moved && e.fields.iter().all(|f| f.kind == Kind::Same))
    );
    let diff = difference(
        "DISK DRIVES",
        &format!("└── PHYSICALDRIVE0\n{a}"),
        &format!(
            "└── PHYSICALDRIVE0\n{reordered}Partition GUID: 80D942C7-651B-4D30-AE82-17C9B6435F28\n"
        ),
    );
    assert_eq!(
        diff.entities[0]
            .fields
            .iter()
            .filter(|f| f.kind == Kind::Added)
            .count(),
        1
    );
}

#[test]
fn serial_changes_with_corroboration_and_moves_can_also_have_changed_fields() {
    let a = monitor("8VJ6M42");
    let changed = monitor("8VJ6M49");
    let diff = difference("MONITOR INFORMATION", &a, &changed);
    assert_eq!(diff.entities.len(), 1);
    assert_eq!(diff.entities[0].kind, Kind::Changed);
    let serial = diff.entities[0]
        .fields
        .iter()
        .find(|f| f.label == "Serial Number")
        .unwrap();
    assert_eq!(serial.kind, Kind::Changed);
    assert_eq!(serial.before.as_deref(), Some("8VJ6M42"));
    assert_eq!(serial.after.as_deref(), Some("8VJ6M49"));
    let other = monitor("8VJ6M43");
    let diff = difference(
        "MONITOR INFORMATION",
        &format!("{a}----\n{other}"),
        &format!("{other}----\n{changed}"),
    );
    assert_eq!(diff.entities[0].kind, Kind::Moved);
    assert!(
        diff.entities[0]
            .fields
            .iter()
            .any(|f| f.kind == Kind::Changed)
    );
}

#[test]
fn unrelated_devices_are_removed_and_added_even_at_the_same_index() {
    let diff = difference(
        "DISK DRIVES",
        "└── PHYSICALDRIVE0\nModel: Samsung SSD 980 PRO\nSerial: S5GXNF0R913742K",
        "└── PHYSICALDRIVE0\nModel: WDC Blue\nSerial: WD-WX21A7391842",
    );
    assert_eq!(
        diff.entities.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [Kind::Removed, Kind::Added]
    );
    assert!(
        diff.entities[0]
            .fields
            .iter()
            .all(|f| f.kind == Kind::Removed)
    );
    assert!(
        diff.entities[1]
            .fields
            .iter()
            .all(|f| f.kind == Kind::Added)
    );
}

#[test]
fn identical_models_use_serials_and_unresolved_ties_do_not_use_position() {
    let a = monitor("8VJ6M42");
    let b = monitor("8VJ6M43");
    let diff = difference(
        "MONITOR INFORMATION",
        &format!("{a}----\n{b}"),
        &format!("{b}----\n{a}"),
    );
    assert_eq!(diff.entities[0].after_position, Some(1));
    assert_eq!(diff.entities[1].after_position, Some(0));
    assert!(diff.entities.iter().all(|e| e.kind == Kind::Moved));
    let unknown = monitor("Unavailable");
    let diff = difference(
        "MONITOR INFORMATION",
        &format!("{a}----\n{b}"),
        &format!("{unknown}----\n{unknown}"),
    );
    assert_eq!(
        diff.entities.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [Kind::Removed, Kind::Removed, Kind::Added, Kind::Added]
    );
    let diff = difference(
        "DISK DRIVES",
        "└── PHYSICALDRIVE0\nModel: Samsung SSD 980 PRO\nSerial: Unavailable",
        "└── PHYSICALDRIVE0\nModel: Samsung SSD 980 PRO\nSerial: Unavailable",
    );
    assert_eq!(
        diff.entities.len(),
        1,
        "Identical complete content pairs without scoring placeholders"
    );
    assert_eq!(diff.entities[0].kind, Kind::Same);
}

#[test]
fn gpu_roots_and_detached_details_follow_the_device() {
    let before = "GPU 0\n└── NVIDIA Model A\n    └── UUID: GPU-9e521d74-03ba-4c68-a27f-81d639b504ce\nGPU 1\n└── NVIDIA Model B\n    └── UUID: GPU-2d415b68-812e-49ab-b372-67e9ca312406\nGPU 0 Board Serial Number: 032482719635\nGPU 1 Board Serial Number: 032482719636";
    let after = "GPU 0\n└── NVIDIA Model B\n    └── UUID: GPU-2d415b68-812e-49ab-b372-67e9ca312406\nGPU 1\n└── NVIDIA Model A\n    └── UUID: GPU-9e521d74-03ba-4c68-a27f-81d639b504ce\nGPU 0 Board Serial Number: 032482719636\nGPU 1 Board Serial Number: 032482719635";
    let diff = difference("GPU INFO", before, after);
    assert_eq!(diff.entities.len(), 2);
    assert!(diff.entities.iter().all(|e| e.kind == Kind::Moved
        && e.fields.len() == 3
        && e.fields.iter().all(|f| f.kind == Kind::Same)));
    let legacy = parse(
        &format!("===== GPU INFO =====\n{before}\nBoard Serial Number: 032482719637"),
        false,
    )
    .unwrap();
    assert!(
        legacy.sections[0].entities[0]
            .rows
            .contains(&("Board Serial Number".into(), "032482719637".into()))
    );
}

#[test]
fn live_sections_and_json_share_model_and_mask_mismatch_is_visible() {
    let section = super::super::Section {
        title: "MONITOR INFORMATION",
        body: monitor("8VJ6M42").replace('\n', "\r\n"),
        ids: vec!["8VJ6M42".into()],
        ..Default::default()
    };
    let live = from_sections(std::slice::from_ref(&section), false);
    let json = r#"{"app":"HWIDChecker","version":"2.0.0","exported":"2026-10-04","masked":false,"sections":[{"title":"MONITOR INFORMATION","lines":["Manufacturer: DEL","Model: DELL U2723QE","Serial Number: 8VJ6M42"],"ids":["8VJ6M42"]}]}"#;
    assert_eq!(live, parse(json, true).unwrap());
    // Exercise the public file path too: BOM, JSON detection and text mask naming.
    let dir = std::env::temp_dir().join(format!(
        "hwid-compare-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("fixture.json");
    std::fs::write(&file, format!("\u{feff}{json}")).unwrap();
    assert_eq!(live, read(&file).unwrap());
    let text_file = dir.join("fixture-MASKED.txt");
    std::fs::write(&text_file, "===== CPU =====\r\nName: Fabricated CPU\r\n").unwrap();
    assert!(read(&text_file).unwrap().masked);
    std::fs::write(&file, "{bad json").unwrap();
    assert!(matches!(read(&file), Err(ReadError::Read(_))));
    std::fs::write(&text_file, "===== CPU =====\r\nNo data available").unwrap();
    assert!(matches!(read(&text_file), Err(ReadError::Empty(_))));
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(text_file).unwrap();
    std::fs::remove_dir(dir).unwrap();
    let hidden = from_sections(std::slice::from_ref(&section), true);
    let hidden_json = json
        .replace("8VJ6M42", "XXXXXXX")
        .replace("\"masked\":false", "\"masked\":true");
    assert_eq!(hidden, parse(&hidden_json, true).unwrap());
    let diff = compare(&live, &hidden, Path::new("export"), Path::new("current"));
    assert!(diff.entities.is_empty());
    assert!(diff.text.contains("Cannot compare masked and unmasked"));
    assert!(diff.warning.is_some());
    let diff = compare(&hidden, &hidden, Path::new("a"), Path::new("b"));
    assert!(diff.warning.is_some());
    let text_hidden = parse("===== USB DEVICES =====\nSerial: XXXX-XXXX", false).unwrap();
    assert!(!text_hidden.masked);
    let diff = compare(&text_hidden, &text_hidden, Path::new("a"), Path::new("b"));
    assert_eq!(
        diff.entities.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [Kind::Same]
    );
    assert!(diff.entities[0].fields[0].not_unique());
}

#[test]
fn exact_twins_pair_in_order_before_unique_model_fallback() {
    let twin = monitor("0000000000000");
    let other = "Manufacturer: ACR\nModel: Acer XV272U\nSerial Number: 0000000000000\n";
    for (left_count, right_count) in [(2, 2), (3, 2), (2, 3)] {
        let before = format!(
            "{other}----\n{}",
            vec![twin.as_str(); left_count].join("----\n")
        );
        let after = format!(
            "{}----\n{other}",
            vec![twin.as_str(); right_count].join("----\n")
        );
        let diff = difference("MONITOR INFORMATION", &before, &after);
        assert_eq!(diff.entities[0].after_position, Some(right_count));
        for i in 0..left_count.min(right_count) {
            let entity = &diff.entities[i + 1];
            assert_eq!(entity.after_position, Some(i));
            assert!(entity.fields.iter().all(|f| f.kind == Kind::Same));
            assert!(
                entity
                    .fields
                    .iter()
                    .find(|f| f.label == "Serial Number")
                    .unwrap()
                    .not_unique()
            );
        }
        assert_eq!(
            diff.entities
                .iter()
                .filter(|e| e.kind == Kind::Removed)
                .count(),
            left_count.saturating_sub(right_count)
        );
        assert_eq!(
            diff.entities
                .iter()
                .filter(|e| e.kind == Kind::Added)
                .count(),
            right_count.saturating_sub(left_count)
        );
    }
    // Field ordering is immaterial, but duplicate occurrences and extra fields matter.
    let before = "Model: Display\nSerial: 0000\nPort: HDMI\nPort: HDMI\n";
    let reordered = "Port: HDMI\nSerial: 0000\nPort: HDMI\nModel: Display\n";
    let other = "Model: Display\nSerial: 0000\nPort: DP\n";
    let diff = difference(
        "MONITOR INFORMATION",
        &format!("{before}----\n{other}"),
        &format!("{other}----\n{reordered}"),
    );
    assert_eq!(diff.entities[0].after_position, Some(1));
    assert!(
        diff.entities
            .iter()
            .all(|e| e.fields.iter().all(|f| f.kind == Kind::Same))
    );
    let diff = difference(
        "MONITOR INFORMATION",
        &format!("{before}----\n{before}"),
        &format!(
            "{reordered}----\n{}",
            reordered.replacen("Port: HDMI\n", "", 1)
        ),
    );
    assert_eq!(diff.entities[0].after_position, Some(0));
    assert_eq!(diff.entities[1].kind, Kind::Changed);
}

#[test]
fn unique_models_pair_changed_ids_but_ambiguous_models_stay_unmatched() {
    let before =
        "GPU 0\n└── NVIDIA GeForce RTX 5080\nUUID: GPU-9e521d74-03ba-4c68-a27f-81d639b504ce\n";
    let after = before.replace(
        "9e521d74-03ba-4c68-a27f-81d639b504ce",
        "2d415b68-812e-49ab-b372-67e9ca312406",
    );
    let diff = difference("GPU INFO", before, &after);
    assert_eq!(diff.entities.len(), 1);
    assert_eq!(diff.entities[0].kind, Kind::Changed);
    let uuid = &diff.entities[0].fields[1];
    assert!(uuid.identifier && !uuid.not_unique());
    assert_eq!(uuid.kind, Kind::Changed);
    // Name is the model-level field when there is no explicit Model label.
    let diff = difference(
        "USB DEVICES",
        "Name: USB DAC\nManufacturer: N/A\nSerial: DAC-4A37",
        "Name: USB DAC\nManufacturer: N/A\nSerial: DAC-4A38",
    );
    assert_eq!(diff.entities.len(), 1);
    assert_eq!(diff.entities[0].kind, Kind::Changed);
    for (left_count, right_count) in [(2, 2), (1, 2), (2, 1)] {
        let disks = |count, serial| {
            (0..count).map(|i| format!("└── PHYSICALDRIVE{i}\nModel: Samsung SSD 980 PRO\nManufacturer: Samsung\nSerial: S5GXNF0R{serial}{i}\nDisk GUID: {serial}-{i}\n")).collect::<String>()
        };
        let diff = difference(
            "DISK DRIVES",
            &disks(left_count, "913742"),
            &disks(right_count, "924853"),
        );
        assert_eq!(
            diff.entities
                .iter()
                .filter(|e| e.kind == Kind::Removed)
                .count(),
            left_count
        );
        assert_eq!(
            diff.entities
                .iter()
                .filter(|e| e.kind == Kind::Added)
                .count(),
            right_count
        );
    }
    let diff = difference(
        "USB DEVICES",
        "Product: Audio DAC\nManufacturer: Vendor A\nSerial: 8C31D7A2",
        "Product: Audio DAC\nManufacturer: Vendor B\nSerial: 8C31D7B9",
    );
    assert_eq!(diff.entities.len(), 2);
}

#[test]
fn ram_table_keeps_cells_and_tracks_serials_across_slots() {
    let row = |values: [&str; 5]| {
        values
            .into_iter()
            .zip([15, 12, 16, 8, 12])
            .map(|(v, w)| pad_right_utf16(v, w))
            .collect::<Vec<_>>()
            .join(" ")
            + "\n"
    };
    let header = row([
        "DeviceLocator",
        "Manufacturer",
        "PartNumber",
        "Capacity",
        "SerialNumber",
    ]);
    let before = format!(
        "{header}-------------------------------------------------------------------\n{}{}",
        row(["DIMM_A2", "Kingston", "KF432C16BB1/16", "16 GB", "8C31D7A2"]),
        row(["DIMM_B2", "Kingston", "KF432C16BB1/16", "16 GB", "8C31D7B9"])
    );
    let after = format!(
        "{header}-------------------------------------------------------------------\n{}{}",
        row(["DIMM_A2", "Kingston", "KF432C16BB1/16", "16 GB", "8C31D7B9"]),
        row(["DIMM_B2", "Kingston", "KF432C16BB1/16", "16 GB", "8C31D7A2"])
    );
    let diff = difference("RAM MODULES", &before, &after);
    assert_eq!(diff.entities.len(), 2);
    assert!(
        diff.entities
            .iter()
            .all(|e| e.kind == Kind::Moved && e.fields.len() == 5)
    );
    assert!(
        diff.entities
            .iter()
            .flat_map(|e| &e.fields)
            .filter(|f| f.kind == Kind::Changed)
            .all(|f| f.label == "DeviceLocator")
    );
    assert!(
        diff.entities
            .iter()
            .flat_map(|e| &e.fields)
            .any(|f| f.after.as_deref() == Some("16 GB"))
    );
    let generic = before
        .replace("8C31D7A2", "00000000")
        .replace("8C31D7B9", "00000000");
    let diff = difference("RAM MODULES", &generic, &generic);
    assert_eq!(diff.entities.len(), 2);
    assert!(diff.entities.iter().all(|e| e.kind == Kind::Same));
    assert!(
        diff.entities
            .iter()
            .flat_map(|e| &e.fields)
            .filter(|f| f.label == "SerialNumber")
            .all(|f| f.not_unique())
    );
}

#[test]
fn external_formats_and_multiset_matching() {
    let before = parse(
        "ignored: value\r\n===== DISK DRIVES =====\r\n  ├─ Serial: S1 | Model: Drive\r\n│ └─ Serial: S2\r\nSize: 2: 4\r\nGone: old\r\n123: ignored\r\n===== BOARD =====\r\nVendor: Acme\r\n",
        false,
    ).unwrap();
    let after = parse(
        r#"{"app":"HWIDChecker","version":"2.0.0","exported":"2026-10-04T09:30:00","masked":false,"sections":[{"title":"disk drives","lines":["Serial: S2 | Model: Drive","Serial: S1","Size: 2: 4","New: XXXX"],"ids":["S2","S1"]},{"title":"BOARD","lines":["Vendor: Acme"],"ids":[]},{"title":"USB","lines":["Name: Device"],"ids":[]}] }"#,
        true,
    ).unwrap();
    let diff = compare(
        &before,
        &after,
        Path::new("before.txt"),
        Path::new("after.json"),
    );
    assert_eq!(diff.summary, "Changed 0 · Added 2 · Removed 1 · Same 5");
    assert_eq!(
        diff.text,
        concat!(
            "Before: before.txt\r\nAfter:  after.json\r\n\r\n",
            "DISK DRIVES\r\n",
            "  removed Gone    old\r\n  added   New     XXXX\r\n",
            "  same    Serial  S1\r\n  same    Model   Drive\r\n  same    Serial  S2\r\n  same    Size    2: 4\r\n\r\n",
            "BOARD\r\n  same     1 values, none changed\r\n\r\n",
            "USB\r\n  added   Name  Device\r\n\r\n"
        )
    );
    let same = compare(&before, &before, Path::new("a"), Path::new("a"));
    assert_eq!(same.summary, "Changed 0 · Added 0 · Removed 0 · Same 6");
    let removed = compare(&after, &before, Path::new("a"), Path::new("b"));
    assert!(removed.text.contains("USB\r\n  removed Name  Device"));
}

#[test]
fn rejects_raw_report_and_malformed_json_and_preserves_exact_labels() {
    let raw = super::super::format_section("DISK DRIVES", "Serial: S1\r\n");
    assert!(parse(&raw, false).unwrap().sections.is_empty());
    assert!(
        parse(
            " ===== DISK =====\nSerial: S1\n===== DISK ===== \nSerial: S2",
            false
        )
        .unwrap()
        .sections
        .is_empty()
    );
    for invalid in [
        "{",
        "{}",
        r#"{"sections":[{"title":"CPU","lines":"Serial: x"}]}"#,
    ] {
        assert!(parse(invalid, true).is_err());
    }
    let empty = parse("===== Empty =====\r\nNo data available\r\n123: x", false).unwrap();
    assert!(empty.sections[0].entities.is_empty());
    let left = parse("===== CPU =====\nSerial: AbC\nLabel: \n", false).unwrap();
    let right = parse("===== cpu =====\nserial: AbC\nLabel: X\n", false).unwrap();
    assert_eq!(
        compare(&left, &right, Path::new("a"), Path::new("b")).summary,
        "Changed 1 · Added 1 · Removed 1 · Same 0"
    );
    let right = parse("===== cpu =====\nSerial: abc\nLabel: \n", false).unwrap();
    assert_eq!(
        compare(&left, &right, Path::new("a"), Path::new("b")).summary,
        "Changed 1 · Added 0 · Removed 0 · Same 1"
    );
}

#[test]
fn retired_sections_and_legacy_labels_compare_without_false_changes() {
    let old = parse(
        "===== AUDIO DEVICES =====\nEndpoint ID: endpoint-a\n===== SYSTEM INFORMATION =====\nSerial Number (Product ID): 00330-80000-00000-AB719\n===== (SM)BIOS =====\nSMBIOS Version: 2802\n",
        false,
    ).unwrap();
    let new = parse(
        "===== SYSTEM INFORMATION =====\nProduct ID: 00330-80000-00000-AB719\n===== (SM)BIOS =====\nBIOS Version: 2802\n",
        false,
    ).unwrap();
    for (before, after) in [(&old, &new), (&new, &old)] {
        let diff = compare(before, after, Path::new("old"), Path::new("new"));
        assert!(!diff.text.contains("AUDIO"));
        let fields: Vec<_> = diff.entities.iter().flat_map(|e| &e.fields).collect();
        assert_eq!(fields.len(), 2);
        assert!(fields.iter().all(|f| f.kind == Kind::Same));
        assert_eq!(fields[0].label, "Product ID");
        assert_eq!(fields[1].label, "BIOS Version");
    }
    let old_json = parse(r#"{"sections":[{"title":"audio devices","lines":["Endpoint ID: endpoint-a"],"ids":["endpoint-a"]},{"title":"CPU","lines":["ProcessorId: BFEBFBFF00090672"],"ids":["BFEBFBFF00090672"]}]}"#, true).unwrap();
    let new_cpu = parse("===== CPU =====\nProcessorId: BFEBFBFF00090672\n", false).unwrap();
    let diff = compare(&old_json, &new_cpu, Path::new("old"), Path::new("new"));
    assert_eq!(diff.entities.len(), 1);
    assert_eq!(diff.entities[0].fields[0].kind, Kind::Same);
    assert!(!diff.entities[0].fields[0].identifier);
    assert!(!old_json.ids().iter().any(|id| id == "endpoint-a"));
}
