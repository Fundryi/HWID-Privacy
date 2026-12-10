use super::Section;
use super::compare::{self, Export};
use crate::win::regscan::{self, Item, Stop, Walk};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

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
    pub unchecked: Vec<String>,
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
    let unchecked = unavailable_sections(current);
    let mut values = old_values(before, before_path, current, &unchecked);
    if values.is_empty() {
        return Ok(OldCopies {
            before_path: before_path.to_owned(),
            values,
            unchecked,
            walk: None,
        });
    }
    let matcher = Arc::new(Matcher::new(
        values.iter().map(|value| needles(&value.value)),
    ));
    let found = Arc::new(Mutex::new(Vec::<(usize, Location)>::new()));
    let sink = found.clone();
    let visit = move |item: &Item<'_>| {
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
                    let short = matches!(kind, 4 | 5 | 11) || kind == 3 && data.len() == 4;
                    matcher.byte_hits(data, short, &mut owners);
                }
                for owner in dedup(owners) {
                    hits.push((owner, value_location(path, name, Place::ValueData)));
                }
            }
        }
        if !hits.is_empty() {
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(hits);
        }
    };
    let walk = regscan::walk(cancel, progress, Arc::new(visit));
    let found = std::mem::take(&mut *found.lock().unwrap_or_else(PoisonError::into_inner));
    for (owner, location) in found {
        values[owner].copies.push(location);
    }
    for value in &mut values {
        value.copies.sort();
        value.copies.dedup();
    }
    Ok(OldCopies {
        before_path: before_path.to_owned(),
        values,
        unchecked,
        walk: Some(walk),
    })
}

fn unavailable_sections(current: &[Section]) -> Vec<String> {
    current
        .iter()
        .filter(|section| {
            section.body.trim() == "Loading..."
                || section
                    .body
                    .lines()
                    .any(|line| line.trim_start().starts_with("Error retrieving "))
        })
        .map(|section| section.title.to_owned())
        .collect()
}

impl OldCopies {
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "Old copies of changed IDs\r\nBefore: {}\r\n",
            self.before_path.display()
        );
        let unchecked: String = self
            .unchecked
            .iter()
            .map(|title| format!("Not checked: {title} (current values unavailable)\r\n"))
            .collect();
        let Some(walk) = &self.walk else {
            text.push_str(
                "No changed IDs: every identifier in the Before export is still current.\r\n",
            );
            text.push_str(&unchecked);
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
        text.push_str(&unchecked);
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

    pub fn mask_values(&self) -> Vec<String> {
        let mut forms: Vec<String> = self
            .values
            .iter()
            .flat_map(|value| spellings(&value.value))
            .flat_map(|form| [form.to_uppercase(), form.to_lowercase(), form])
            .collect();
        forms.sort();
        forms.dedup();
        forms
    }

    pub fn to_masked_text(&self, ids: &[String]) -> String {
        let text = self.to_text();
        let mut hidden = vec![false; text.len()];
        let provider: Vec<String> = ids.iter().flat_map(|id| spellings(id)).collect();
        let provider: Vec<&str> = provider.iter().map(String::as_str).collect();
        for span in super::token_spans(&text, &provider, true) {
            hidden[span].fill(true);
        }
        mark_anywhere(&text, &self.mask_values(), &mut hidden);
        mark_identifier_tokens(&text, &mut hidden);
        apply_hidden(&text, &hidden)
    }
}

fn spellings(value: &str) -> Vec<String> {
    let mut forms = text_forms(value);
    let bare = value.trim().trim_matches(['{', '}']);
    if guid_bytes(bare).is_some() {
        forms.push(bare.replace('-', ""));
    } else if bare.len() == 32 && bare.bytes().all(|b| b.is_ascii_hexdigit()) {
        let dashed = format!(
            "{}-{}-{}-{}-{}",
            &bare[..8],
            &bare[8..12],
            &bare[12..16],
            &bare[16..20],
            &bare[20..]
        );
        forms.extend([format!("{{{dashed}}}"), dashed]);
    }
    forms
}

fn mark_identifier_tokens(text: &str, hidden: &mut [bool]) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let after = |test: fn(&u8) -> bool| i == 0 || !test(&bytes[i - 1]);
        let token = guid_len(&bytes[i..])
            .or_else(|| {
                after(u8::is_ascii_hexdigit)
                    .then(|| compact_guid_len(&bytes[i..]))
                    .flatten()
            })
            .or_else(|| {
                after(u8::is_ascii_alphanumeric)
                    .then(|| sid_len(&bytes[i..]))
                    .flatten()
            });
        match token {
            Some(len) => {
                hidden[i..i + len].fill(true);
                i += len;
            }
            None => i += 1,
        }
    }
}

fn compact_guid_len(bytes: &[u8]) -> Option<usize> {
    const LEN: usize = 32;
    let shaped = bytes.get(..LEN)?.iter().all(u8::is_ascii_hexdigit);
    let ends = !bytes.get(LEN).is_some_and(u8::is_ascii_hexdigit);
    (shaped && ends).then_some(LEN)
}

fn guid_len(bytes: &[u8]) -> Option<usize> {
    const LEN: usize = 36;
    let token = bytes.get(..LEN)?;
    let shaped = token.iter().enumerate().all(|(i, b)| {
        if matches!(i, 8 | 13 | 18 | 23) {
            *b == b'-'
        } else {
            b.is_ascii_hexdigit()
        }
    });
    shaped.then_some(LEN)
}

fn sid_len(bytes: &[u8]) -> Option<usize> {
    const PREFIX: &[u8] = b"S-1-5-21-";
    if !bytes.get(..PREFIX.len())?.eq_ignore_ascii_case(PREFIX) {
        return None;
    }
    let mut end = PREFIX.len();
    for part in 0..3 {
        if part > 0 {
            if bytes.get(end) != Some(&b'-') {
                return None;
            }
            end += 1;
        }
        let digits = bytes[end..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        end += digits;
    }
    (!bytes.get(end).is_some_and(u8::is_ascii_alphanumeric)).then_some(end)
}

fn mark_anywhere(text: &str, forms: &[String], hidden: &mut [bool]) {
    let lower = text.to_ascii_lowercase();
    for form in forms {
        let form = form.to_ascii_lowercase();
        if form.is_empty() {
            continue;
        }
        let mut from = 0;
        while let Some(at) = lower[from..].find(&form) {
            let start = from + at;
            hidden[start..start + form.len()].fill(true);
            from = start + 1;
            while !lower.is_char_boundary(from) {
                from += 1;
            }
        }
    }
}

fn apply_hidden(text: &str, hidden: &[bool]) -> String {
    text.char_indices()
        .map(|(i, c)| {
            if hidden[i] && c.is_ascii_alphanumeric() {
                'X'
            } else {
                c
            }
        })
        .collect()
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

fn old_values(
    before: &Export,
    before_path: &Path,
    current: &[Section],
    unchecked: &[String],
) -> Vec<OldValue> {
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
        if unchecked
            .iter()
            .any(|title| super::eq_ignore_case(title, &entity.section))
        {
            continue;
        }
        for field in &entity.fields {
            let Some(value) = field.before.as_deref().map(str::trim) else {
                continue;
            };
            let key = identity_key(value);
            if !(field.identifier || compare::identifier_label(&field.label))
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

fn text_forms(value: &str) -> Vec<String> {
    let value = value.trim();
    let mut forms = vec![value.to_owned()];
    if guid_bytes(value).is_some() {
        let bare = value.trim_matches(['{', '}']);
        forms.extend([bare.to_owned(), format!("{{{bare}}}")]);
    }
    if let Some(mac) = mac_bytes(value) {
        let pairs: Vec<String> = mac.iter().map(|b| format!("{b:02X}")).collect();
        forms.extend([pairs.join(":"), pairs.join("-"), pairs.concat()]);
    }
    forms
}

fn needles(value: &str) -> Needles {
    let value = value.trim();
    let forms = text_forms(value);
    let mut bytes = Vec::new();
    if let Some(guid) = guid_bytes(value) {
        bytes.push(guid.to_vec());
    }
    if let Some(mac) = mac_bytes(value) {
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
    for separator in ['-', ':'] {
        let parts: Vec<&str> = value.split(separator).collect();
        if parts.len() >= 8 && parts.iter().all(|part| part.len() == 2) {
            return hex_pairs(&parts.concat());
        }
    }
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

    fn byte_hits(&self, data: &[u8], short: bool, owners: &mut Vec<usize>) {
        for (i, pair) in data.windows(2).enumerate() {
            let slot = &self.index[usize::from(pair[0]) | usize::from(pair[1]) << 8];
            for &n in slot {
                let (needle, owner) = &self.bytes[n as usize];
                if (short || needle.len() > MIN_NEEDLE_BYTES) && data[i..].starts_with(needle) {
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
        let set = needles("00-01-00-01-2E-8B-41-5C-00-E0-4C-68-1A-F3");
        assert!(set.bytes.contains(&vec![
            0x00, 0x01, 0x00, 0x01, 0x2E, 0x8B, 0x41, 0x5C, 0x00, 0xE0, 0x4C, 0x68, 0x1A, 0xF3
        ]));
        let matcher = Matcher::new([needles("5E6F-7A8B")].into_iter());
        let data = [0x01, 0x8B, 0x7A, 0x6F, 0x5E, 0x02];
        let mut owners = Vec::new();
        matcher.byte_hits(&data, false, &mut owners);
        assert!(owners.is_empty());
        matcher.byte_hits(&data[1..5], true, &mut owners);
        assert_eq!(owners, [0]);
    }

    #[test]
    fn masked_text_hides_every_searched_spelling() {
        let copy = |path: &str| Location {
            path: path.to_owned(),
            place: Place::KeyName,
            value: None,
        };
        let found = OldCopies {
            before_path: PathBuf::from(r"C:\Exports\before.txt"),
            values: vec![
                OldValue {
                    section: "SYSTEM INFORMATION".to_owned(),
                    label: "Machine GUID".to_owned(),
                    value: "7b2e4c19-5a3d-4f80-9c61-2e8d4a7b1f03".to_owned(),
                    copies: vec![
                        copy(r"HKLM\X\{7B2E4C19-5A3D-4F80-9C61-2E8D4A7B1F03}"),
                        copy(
                            r"HKLM\Meta\{7B2E4C19-5A3D-4F80-9C61-2E8D4A7B1F03}#{3E91D6A2-84C7-4B5F-A0D3-6F2C8E14B957}",
                        ),
                        Location {
                            path: r"HKLM\SPP\Clients".to_owned(),
                            place: Place::ValueData,
                            value: Some("{5C1A7E39-D204-4E86-B9F3-71A0C5D2E864}".to_owned()),
                        },
                        copy(r"HKU\S-1-5-21-1938465027-2750194836-604918375-1002\X"),
                        Location {
                            path: r"HKLM\Y".to_owned(),
                            place: Place::ValueData,
                            value: Some("{7B2e4C195A3D4f809C612e8D4A7B1F03}".to_owned()),
                        },
                        copy(r"HKLM\Z\8a41C07e93D24b6Fa15e0C7d2B9f6E31\Sub"),
                        Location {
                            path: r"HKLM\Cache9D4F2A61-3B7E-4C08-A5D2-E61B8F07C3A4State".to_owned(),
                            place: Place::ValueData,
                            value: Some("Pre1f5c8e30-6a2d-4b97-8e41-c3d7a90b2f65Post".to_owned()),
                        },
                        Location {
                            path: r"HKLM\Adapters\0C-9D-92-5A-71-E8".to_owned(),
                            place: Place::ValueName,
                            value: Some("x".to_owned()),
                        },
                    ],
                },
                OldValue {
                    section: "DISK DRIVES".to_owned(),
                    label: "Volume-SN".to_owned(),
                    value: "DEADBEEF".to_owned(),
                    copies: vec![copy(r"HKLM\X\{DEADBEEF-1234-4a56-8bcd-0123456789ab}")],
                },
                OldValue {
                    section: "NETWORK ADAPTERS (NIC's)".to_owned(),
                    label: "MAC Address".to_owned(),
                    value: "00:E0:4C:68:1A:F3".to_owned(),
                    copies: vec![
                        copy(r"HKLM\X\00-e0-4c-68-1a-f3"),
                        copy(r"HKLM\X\Mac00E04C681aF3x"),
                    ],
                },
                OldValue {
                    section: "SYSTEM INFORMATION".to_owned(),
                    label: "Machine SID".to_owned(),
                    value: "S-1-5-21-2844193570-1457083921-3920175548".to_owned(),
                    copies: vec![copy(r"HKU\s-1-5-21-2844193570-1457083921-3920175548-1001")],
                },
            ],
            unchecked: Vec::new(),
            walk: Some(Walk::default()),
        };
        let text = found
            .to_masked_text(&["0c:9d:92:5a:71:e8".to_owned()])
            .to_ascii_lowercase();
        for leak in [
            "7b2e4c19",
            "2e8d4a7b1f03",
            "00e04c681af3",
            "68-1a-f3",
            "68:1a:f3",
            "2844193570",
            "3e91d6a2",
            "6f2c8e14b957",
            "5c1a7e39",
            "71a0c5d2e864",
            "1938465027",
            "604918375",
            "5a3d4f80",
            "8a41c07e",
            "0c7d2b9f6e31",
            "0123456789ab",
            "4a56",
            "5a-71-e8",
            "9d4f2a61",
            "e61b8f07c3a4",
            "1f5c8e30",
            "c3d7a90b2f65",
        ] {
            assert!(!text.contains(leak), "{leak} in {text}");
        }
        assert!(text.contains(r"hklm\x\{xxxxxxxx-"));
        assert!(text.contains("-1001"));
        assert!(text.contains(r"hklm\spp\clients"));
        assert!(text.contains(r"hklm\cachexxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxxstate"));
        assert!(text.contains("\"prexxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxxpost\""));
    }
}
