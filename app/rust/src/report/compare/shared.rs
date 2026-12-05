use serde::Deserialize;
use std::collections::HashSet;

#[allow(dead_code)]
pub const SOURCE_PATH: &str = "assets/shared-ids.json";
pub const EMBEDDED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/shared-ids.json"
));

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsbEntry {
    pub vid: String,
    pub pid: String,
    #[serde(default)]
    pub rev: Option<String>,
    pub serial: String,
    pub device: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiskValue {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiskEntry {
    pub device: String,
    pub values: Vec<DiskValue>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    #[allow(dead_code)]
    pub version: u32,
    pub updated: String,
    pub usb: Vec<UsbEntry>,
    pub disk: Vec<DiskEntry>,
}

impl List {
    pub fn parse(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let version: Version = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if version.version != 1 {
            return Err(format!(
                "unsupported shared ID list version {}",
                version.version
            ));
        }
        let list: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if !date(&list.updated) {
            return Err(format!(
                "updated must be YYYY-MM-DD, got {:?}",
                list.updated
            ));
        }
        for (index, entry) in list.usb.iter().enumerate() {
            let name = format!("{}:{} {}", entry.vid, entry.pid, entry.serial);
            if !hex4(&entry.vid)
                || !hex4(&entry.pid)
                || entry.rev.as_deref().is_some_and(|r| !hex4(r))
            {
                return Err(format!(
                    "{name}: VID, PID and REV must be 4 uppercase hex digits"
                ));
            }
            text(&name, "serial", &entry.serial)?;
            check_entry(&name, &entry.device, &entry.sources, &entry.notes)?;
            if list.usb[..index].iter().any(|other| {
                (&other.vid, &other.pid, &other.serial) == (&entry.vid, &entry.pid, &entry.serial)
                    && (other.rev.is_none() || entry.rev.is_none() || other.rev == entry.rev)
            }) {
                return Err(format!("{name}: duplicate or conflicting USB entry"));
            }
        }
        let mut disk = HashSet::new();
        for entry in &list.disk {
            check_entry(&entry.device, &entry.device, &entry.sources, &entry.notes)?;
            if entry.values.is_empty() {
                return Err(format!("{}: no values", entry.device));
            }
            for value in &entry.values {
                if !DISK_LABELS.contains(&value.label.as_str()) {
                    return Err(format!(
                        "{}: unsupported disk label {:?}",
                        entry.device, value.label
                    ));
                }
                text(&entry.device, "disk value", &value.value)?;
                if !disk.insert((&value.label, &value.value)) {
                    return Err(format!(
                        "{}: duplicate disk value {}: {}",
                        entry.device, value.label, value.value
                    ));
                }
                if matches!(value.label.as_str(), "UniqueId (IOCTL)" | "UniqueId (WMI)") {
                    let decoded = format!("{} decoded", value.label);
                    if !entry.values.iter().any(|other| {
                        other.label == decoded
                            && unique_id_hex(&other.value).as_deref() == Some(value.value.as_str())
                    }) {
                        return Err(format!(
                            "{}: {} must be the formatted bytes of a listed {decoded}",
                            entry.device, value.label
                        ));
                    }
                }
            }
        }
        Ok(list)
    }
}

const DISK_LABELS: &[&str] = &[
    "Serial",
    "NVMe Namespace EUI-64",
    "UniqueId (IOCTL)",
    "UniqueId (IOCTL) decoded",
    "UniqueId (WMI)",
    "UniqueId (WMI) decoded",
];

fn hex4(value: &str) -> bool {
    value.len() == 4
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

fn date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 4 | 7) || b.is_ascii_digit())
    {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        value[..4].parse::<u32>(),
        value[5..7].parse::<u32>(),
        value[8..10].parse::<u32>(),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

fn unique_id_hex(decoded: &str) -> Option<String> {
    (decoded.is_ascii() && decoded.len() < 32).then(|| {
        decoded
            .bytes()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    })
}

fn https_url(source: &str) -> bool {
    let Some(rest) = source.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        Some(_) => return false,
        None => authority,
    };
    let labels: Vec<_> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && !source.chars().any(char::is_whitespace)
}

fn text(name: &str, field: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.trim() != value {
        return Err(format!(
            "{name}: {field} must be nonempty without surrounding whitespace"
        ));
    }
    Ok(())
}

fn check_entry(name: &str, device: &str, sources: &[String], notes: &str) -> Result<(), String> {
    text(name, "device", device)?;
    if notes.trim() != notes {
        return Err(format!(
            "{name}: notes must not have surrounding whitespace"
        ));
    }
    if sources.is_empty() {
        return Err(format!("{name}: needs at least one https source URL"));
    }
    for source in sources {
        text(name, "source", source)?;
        if !https_url(source) {
            return Err(format!("{name}: every source must be an https URL"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_list_and_invalid_entries_are_checked() {
        let list = List::parse(EMBEDDED).unwrap();
        assert!(!list.usb.is_empty() && !list.disk.is_empty());
        let original: serde_json::Value = serde_json::from_str(EMBEDDED).unwrap();
        for (path, value, expected) in [
            ("/version", serde_json::json!(2), "unsupported"),
            ("/usb/0/vid", serde_json::json!("1a2b"), "uppercase hex"),
            ("/usb/0/rev", serde_json::json!("01"), "uppercase hex"),
            ("/updated", serde_json::json!("2026-13-05"), "YYYY-MM-DD"),
            ("/updated", serde_json::json!("2026-02-31"), "YYYY-MM-DD"),
            (
                "/disk/0/values/4/value",
                serde_json::json!("41:42:43"),
                "formatted bytes",
            ),
            (
                "/disk/0/values/2/value",
                serde_json::json!("eui.0000000000000002"),
                "formatted bytes",
            ),
            (
                "/disk/0/values/2/label",
                serde_json::json!("UniqueId (WMI) decoded"),
                "duplicate",
            ),
            ("/updated", serde_json::json!("2025-02-29"), "YYYY-MM-DD"),
            ("/usb/0/sources/0", serde_json::json!("https://?x"), "https"),
            (
                "/usb/0/sources/0",
                serde_json::json!("https://localhost/x"),
                "https",
            ),
            (
                "/usb/0/sources/0",
                serde_json::json!("https://a..b/x"),
                "https",
            ),
            (
                "/usb/0/sources/0",
                serde_json::json!("https://user@a.example/x"),
                "https",
            ),
            ("/updated", serde_json::json!("05.12.2026"), "YYYY-MM-DD"),
            ("/usb/0/serial", serde_json::json!(" 7D86 "), "whitespace"),
            ("/usb/0/sources", serde_json::json!(["pastebin"]), "https"),
            ("/usb/0/sources", serde_json::json!(["https://"]), "https"),
            (
                "/usb/0/sources/0",
                serde_json::json!("https://a.example/ x"),
                "https",
            ),
            ("/usb/0/device", serde_json::json!(""), "device"),
            ("/usb/0/device", serde_json::json!("MSI "), "whitespace"),
            ("/usb/3/notes", serde_json::json!(" note"), "whitespace"),
            (
                "/disk/0/sources/0",
                serde_json::json!(" https://a.example"),
                "whitespace",
            ),
            (
                "/disk/0/values/0/value",
                serde_json::json!(""),
                "whitespace",
            ),
            (
                "/disk/0/values/0/value",
                serde_json::json!("0001 "),
                "whitespace",
            ),
            (
                "/disk/0/values/0/label",
                serde_json::json!("Model"),
                "unsupported",
            ),
            (
                "/disk/0/values/0/label",
                serde_json::json!("Serial "),
                "unsupported",
            ),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(
                List::parse(&changed.to_string())
                    .unwrap_err()
                    .contains(expected),
                "{path}"
            );
        }
        let mut leap = original.clone();
        leap["updated"] = serde_json::json!("2024-02-29");
        List::parse(&leap.to_string()).unwrap();
        let mut unsourced = original.clone();
        unsourced["usb"][0]["sources"] = serde_json::json!([]);
        unsourced["usb"][0]["notes"] = serde_json::json!("A vendor default.");
        assert!(
            List::parse(&unsourced.to_string())
                .unwrap_err()
                .contains("source")
        );
        let mut duplicate = original.clone();
        let mut copy = duplicate["usb"][0].clone();
        copy["rev"] = serde_json::Value::Null;
        duplicate["usb"].as_array_mut().unwrap().push(copy);
        assert!(
            List::parse(&duplicate.to_string())
                .unwrap_err()
                .contains("duplicate")
        );
        let mut duplicate = original.clone();
        let copy = duplicate["disk"][0]["values"][0].clone();
        duplicate["disk"][0]["values"]
            .as_array_mut()
            .unwrap()
            .push(copy);
        assert!(
            List::parse(&duplicate.to_string())
                .unwrap_err()
                .contains("duplicate")
        );
        let mut unknown = original.clone();
        unknown["usb"][0]["pattern"] = serde_json::json!("7D86*");
        assert!(List::parse(&unknown.to_string()).is_err());
    }
}
