
use super::Section;
use super::compare::{self, Export, FieldChange, Kind};
use crate::win::regscan::{self, Item, Stop, Walk};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, PoisonError};

const MIN_CHARS: usize = 8;
const LISTED: usize = 50;
const MIN_NEEDLE_BYTES: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    KeyName,
    ValueName,
    ValueData,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Location {
    pub path: String,
    pub place: Place,
    pub value: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OldValue {
    pub section: String,
    pub label: String,
    pub value: String,
    pub copies: Vec<Location>,
}

#[derive(Debug, Clone)]
pub struct OldCopies {
    pub before_path: PathBuf,
    pub values: Vec<OldValue>,
    pub walk: Option<Walk>,
}

pub fn find(
    before: &Export,
    before_path: &Path,
    current: &[Section],
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64) + Sync),
) -> Result<OldCopies, String> {
    if before.masked {
        return Err(
            "The Before export is masked. Export it with Mask IDs off to search for old copies."
                .to_owned(),
        );
    }
    let mut values = old_values(before, before_path, current);
    if values.is_empty() {
        return Ok(OldCopies {
            before_path: before_path.to_owned(),
            values,
            walk: None,
        });
    }
    let matcher = Matcher::new(values.iter().map(|value| needles(&value.value)));
    let found = Mutex::new(Vec::<(usize, Location)>::new());
    let visit = |item: &Item<'_>| {
        let mut hits = Vec::new();
        match *item {
            Item::Key { path, name } => {
                let mut owners = Vec::new();
                matcher.text_hits(name, &mut owners);
                for owner in dedup(owners) {
                    hits.push((
                        owner,
                        Location {
                            path: format!("{path}\\{name}"),
                            place: Place::KeyName,
                            value: None,
                        },
                    ));
                }
            }
            Item::Value {
                path,
                name,
                kind,
                data,
            } => {
                let mut owners = Vec::new();
                matcher.text_hits(name, &mut owners);
                for owner in dedup(owners) {
                    hits.push((owner, value_location(path, name, Place::ValueName)));
                }
                let mut owners = Vec::new();
                if matches!(kind, 1 | 2 | 6 | 7) {
                    let units: Vec<u16> = data
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| u16::from_le_bytes(*pair))
                        .collect();
                    for piece in String::from_utf16_lossy(&units).split('\0') {
                        if !piece.is_empty() {
                            matcher.text_hits(piece, &mut owners);
                        }
                    }
                } else {
                    matcher.byte_hits(data, &mut owners);
                }
                for owner in dedup(owners) {
                    hits.push((owner, value_location(path, name, Place::ValueData)));
                }
            }
        }
        if !hits.is_empty() {
            found
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(hits);
        }
    };
    let walk = regscan::walk(cancel, progress, &visit);
    for (owner, location) in found.into_inner().unwrap_or_else(PoisonError::into_inner) {
        values[owner].copies.push(location);
    }
    for value in &mut values {
        value.copies.sort();
        value.copies.dedup();
    }
    Ok(OldCopies {
        before_path: before_path.to_owned(),
        values,
        walk: Some(walk),
    })
}

impl OldCopies {
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "Old copies of changed IDs\r\nBefore: {}\r\n",
            self.before_path.display()
        );
        let Some(walk) = &self.walk else {
            text.push_str(
                "No changed IDs: every identifier in the Before export is still current.\r\n",
            );
            return text;
        };
        text.push_str(&format!(
            "Searched: {} keys, {} values in {:.1} s\r\n",
            walk.keys,
            walk.values,
            walk.elapsed.as_secs_f64()
        ));
        text.push_str(&format!(
            "Roots: {}, HKU ({} hives)\r\n",
            regscan::MACHINE_ROOTS
                .iter()
                .map(|root| format!("HKLM\\{root}"))
                .collect::<Vec<_>>()
                .join(", "),
            walk.hives
        ));
        text.push_str(&format!(
            "Not searched: {} keys (access denied)\r\n",
            walk.denied
        ));
        if walk.failed > 0 {
            text.push_str(&format!(
                "Not read: {} keys or values (read error)\r\n",
                walk.failed
            ));
        }
        match walk.stopped {
            Some(Stop::Cancelled) => text.push_str("Stopped: cancelled, results are partial\r\n"),
            Some(Stop::Deadline) => text.push_str(&format!(
                "Stopped: {} s limit reached, results are partial\r\n",
                regscan::DEADLINE.as_secs()
            )),
            None => {}
        }
        let mut missing = Vec::new();
        for value in &self.values {
            if value.copies.is_empty() {
                missing.push(format!("{} | {}", value.section, value.label));
                continue;
            }
            let count = value.copies.len();
            text.push_str(&format!(
                "\r\n{} | {}: {}\r\n  {count} {}\r\n",
                value.section,
                value.label,
                value.value,
                if count == 1 { "copy" } else { "copies" }
            ));
            for copy in value.copies.iter().take(LISTED) {
                let place = match copy.place {
                    Place::KeyName => "[key name]",
                    Place::ValueName => "[value name]",
                    Place::ValueData => "[value data]",
                };
                text.push_str(&format!("  {}  {place}", copy.path));
                match copy.value.as_deref() {
                    Some("") => text.push_str(" (Default)"),
                    Some(name) => text.push_str(&format!(" \"{name}\"")),
                    None => {}
                }
                text.push_str("\r\n");
            }
            if count > LISTED {
                text.push_str(&format!("  +{} more\r\n", count - LISTED));
            }
        }
        if !missing.is_empty() {
            text.push_str(&format!("\r\nNo copies found: {}\r\n", missing.join(", ")));
        }
        text
    }
}

fn value_location(path: &str, name: &str, place: Place) -> Location {
    Location {
        path: path.to_owned(),
        place,
        value: Some(name.to_owned()),
    }
}

fn dedup(mut owners: Vec<usize>) -> Vec<usize> {
    owners.sort_unstable();
    owners.dedup();
    owners
}

fn identity_key(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn identifier_label(label: &str) -> bool {
    FieldChange {
        label: label.to_owned(),
        before: Some(String::new()),
        after: None,
        kind: Kind::Removed,
        identifier: false,
        known_shared: [true, true],
    }
    .not_unique()
}

fn old_values(before: &Export, before_path: &Path, current: &[Section]) -> Vec<OldValue> {
    let after = compare::from_sections(current, false);
    let comparison = compare::compare(before, &after, before_path, Path::new(""));
    let mut current_values: HashSet<String> = comparison
        .entities
        .iter()
        .flat_map(|entity| &entity.fields)
        .filter_map(|field| field.after.as_deref())
        .map(identity_key)
        .collect();
    current_values.extend(
        current
            .iter()
            .flat_map(|section| &section.ids)
            .map(|id| identity_key(id)),
    );
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    for entity in &comparison.entities {
        for field in &entity.fields {
            let Some(value) = field.before.as_deref().map(str::trim) else {
                continue;
            };
            let key = identity_key(value);
            if !(field.identifier || identifier_label(&field.label))
                || field.known_shared[0]
                || compare::generic_value(value)
                || value.chars().count() < MIN_CHARS
                || current_values.contains(&key)
                || !seen.insert(key)
            {
                continue;
            }
            values.push(OldValue {
                section: entity.section.clone(),
                label: field.label.clone(),
                value: value.to_owned(),
                copies: Vec::new(),
            });
        }
    }
    values
}

#[derive(Debug, Default, PartialEq)]
struct Needles {
    text: Vec<String>,
    bytes: Vec<Vec<u8>>,
}

fn needles(value: &str) -> Needles {
    let value = value.trim();
    let mut forms = vec![value.to_owned()];
    let mut bytes = Vec::new();
    if let Some(guid) = guid_bytes(value) {
        forms.push(value.trim_matches(['{', '}']).to_owned());
        bytes.push(guid.to_vec());
    }
    if let Some(mac) = mac_bytes(value) {
        let pairs: Vec<String> = mac.iter().map(|b| format!("{b:02X}")).collect();
        forms.extend([pairs.join(":"), pairs.join("-"), pairs.concat()]);
        bytes.push(mac.to_vec());
    }
    if let Some(sid) = sid_bytes(value) {
        bytes.push(sid);
    }
    if let Some(raw) = hex_bytes(value) {
        if matches!(raw.len(), 4 | 8) {
            bytes.push(raw.iter().rev().copied().collect());
        }
        bytes.push(raw);
    }
    for form in &forms {
        for variant in [form.clone(), form.to_uppercase(), form.to_lowercase()] {
            if variant.is_ascii() {
                bytes.push(variant.as_bytes().to_vec());
            }
            bytes.push(utf16le(&variant));
        }
    }
    let mut text: Vec<String> = forms.iter().map(|form| form.to_lowercase()).collect();
    text.sort();
    text.dedup();
    bytes.retain(|needle| needle.len() >= MIN_NEEDLE_BYTES);
    bytes.sort();
    bytes.dedup();
    Needles { text, bytes }
}

fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn hex_pairs(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect()
}

fn guid_bytes(value: &str) -> Option<[u8; 16]> {
    let inner = value
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .unwrap_or(value);
    let parts: Vec<&str> = inner.split('-').collect();
    if parts.iter().map(|p| p.len()).collect::<Vec<_>>() != [8, 4, 4, 4, 12] {
        return None;
    }
    let raw = hex_pairs(&parts.concat())?;
    let mut guid = [0u8; 16];
    guid[..4].copy_from_slice(&[raw[3], raw[2], raw[1], raw[0]]);
    guid[4..6].copy_from_slice(&[raw[5], raw[4]]);
    guid[6..8].copy_from_slice(&[raw[7], raw[6]]);
    guid[8..].copy_from_slice(&raw[8..]);
    Some(guid)
}

fn mac_bytes(value: &str) -> Option<[u8; 6]> {
    let bytes = value.as_bytes();
    let separator = *bytes.get(2)?;
    if bytes.len() != 17
        || !matches!(separator, b':' | b'-')
        || (2..17).step_by(3).any(|i| bytes[i] != separator)
    {
        return None;
    }
    hex_pairs(&value.replace(separator as char, ""))?
        .try_into()
        .ok()
}

fn sid_bytes(value: &str) -> Option<Vec<u8>> {
    let mut parts = value.split('-');
    if !parts.next()?.eq_ignore_ascii_case("s") {
        return None;
    }
    let revision: u8 = parts.next()?.parse().ok()?;
    let authority: u64 = parts.next()?.parse().ok()?;
    let subs: Vec<u32> = parts.map(|p| p.parse().ok()).collect::<Option<_>>()?;
    if authority >= 1 << 48 || subs.is_empty() || subs.len() > 15 {
        return None;
    }
    let mut sid = vec![revision, subs.len() as u8];
    sid.extend_from_slice(&authority.to_be_bytes()[2..]);
    for sub in subs {
        sid.extend_from_slice(&sub.to_le_bytes());
    }
    Some(sid)
}

fn hex_bytes(value: &str) -> Option<Vec<u8>> {
    let compact = match value.as_bytes() {
        [head @ .., b'-', _, _, _, _] if head.len() == 4 => value.replacen('-', "", 1),
        _ => value.to_owned(),
    };
    (compact.len() >= 8).then(|| hex_pairs(&compact)).flatten()
}

struct Matcher {
    text: Vec<(String, usize)>,
    bytes: Vec<(Vec<u8>, usize)>,
    index: Vec<Vec<u32>>,
}

impl Matcher {
    fn new(sets: impl Iterator<Item = Needles>) -> Self {
        let mut matcher = Self {
            text: Vec::new(),
            bytes: Vec::new(),
            index: vec![Vec::new(); 1 << 16],
        };
        for (owner, set) in sets.enumerate() {
            matcher
                .text
                .extend(set.text.into_iter().map(|needle| (needle, owner)));
            for needle in set.bytes {
                let slot = usize::from(needle[0]) | usize::from(needle[1]) << 8;
                matcher.index[slot].push(matcher.bytes.len() as u32);
                matcher.bytes.push((needle, owner));
            }
        }
        matcher
    }

    fn text_hits(&self, haystack: &str, owners: &mut Vec<usize>) {
        if haystack.len() < MIN_CHARS {
            return;
        }
        let lower = haystack.to_lowercase();
        owners.extend(
            self.text
                .iter()
                .filter(|(needle, _)| lower.contains(needle.as_str()))
                .map(|(_, owner)| *owner),
        );
    }

    fn byte_hits(&self, data: &[u8], owners: &mut Vec<usize>) {
        for (i, pair) in data.windows(2).enumerate() {
            let slot = &self.index[usize::from(pair[0]) | usize::from(pair[1]) << 8];
            for &n in slot {
                let (needle, owner) = &self.bytes[n as usize];
                if data[i..].starts_with(needle) {
                    owners.push(*owner);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_needles_use_the_windows_binary_layout() {
        let set = needles("{7B2E4C19-5A3D-4F80-9C61-2E8D4A7B1F03}");
        assert!(
            set.text
                .contains(&"7b2e4c19-5a3d-4f80-9c61-2e8d4a7b1f03".to_owned())
        );
        assert!(set.bytes.contains(&vec![
            0x19, 0x4C, 0x2E, 0x7B, 0x3D, 0x5A, 0x80, 0x4F, 0x9C, 0x61, 0x2E, 0x8D, 0x4A, 0x7B,
            0x1F, 0x03
        ]));
        assert!(
            set.bytes
                .contains(&utf16le("7B2E4C19-5A3D-4F80-9C61-2E8D4A7B1F03"))
        );
    }

    #[test]
    fn mac_needles_cover_every_spelling_and_raw_bytes() {
        let set = needles("00-E0-4C-68-1A-F3");
        for form in ["00:e0:4c:68:1a:f3", "00-e0-4c-68-1a-f3", "00e04c681af3"] {
            assert!(set.text.contains(&form.to_owned()), "{form}");
        }
        assert!(
            set.bytes
                .contains(&vec![0x00, 0xE0, 0x4C, 0x68, 0x1A, 0xF3])
        );
        assert!(set.bytes.contains(&b"00E04C681AF3".to_vec()));
    }

    #[test]
    fn sid_needle_is_the_binary_sid() {
        let set = needles("S-1-5-21-2844193570-1457083921-3920175548-1001");
        let mut expected = vec![1, 5, 0, 0, 0, 0, 0, 5];
        for sub in [21_u32, 2844193570, 1457083921, 3920175548, 1001] {
            expected.extend_from_slice(&sub.to_le_bytes());
        }
        assert!(set.bytes.contains(&expected));
        assert_eq!(sid_bytes("S-1-5"), None);
    }

    #[test]
    fn hex_and_text_needles_add_raw_le_and_utf16_bytes() {
        let set = needles("5E6F-7A8B");
        assert!(set.bytes.contains(&vec![0x5E, 0x6F, 0x7A, 0x8B]));
        assert!(set.bytes.contains(&vec![0x8B, 0x7A, 0x6F, 0x5E]));
        let set = needles("WD-WX41A93F7K2N");
        assert!(set.bytes.contains(&utf16le("wd-wx41a93f7k2n")));
        assert!(set.bytes.contains(&b"WD-WX41A93F7K2N".to_vec()));
        assert_eq!(utf16le("Ab"), [0x41, 0, 0x62, 0]);
    }
}
