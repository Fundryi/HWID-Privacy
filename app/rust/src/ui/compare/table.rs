//! C2c presentation state. Native controls own painting and input; matching stays in report.

use super::text;
use crate::report::compare::{Comparison, Export, Kind};
use crate::report::{self, Section};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowId {
    Notice,
    Empty,
    Section(usize),
    Device(usize),
    Field(usize, usize),
    More(usize),
}

impl RowId {
    pub(crate) fn selectable(self) -> bool {
        !matches!(self, Self::Notice | Self::Empty)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub id: RowId,
    pub line: String,
    pub label: String,
    pub position: String,
    pub before: String,
    pub after: String,
    pub kind: Kind,
    pub identifier: bool,
    pub not_unique: bool,
    pub weak: bool,
    pub generic: [bool; 2],
    pub flat: bool,
    pub expanded: bool,
    pub counts: [usize; 2],
    pub extras: [usize; 5],
    pub unchanged: Option<usize>,
}

impl Row {
    fn new(id: RowId, label: String) -> Self {
        Self {
            id,
            line: label.clone(),
            label,
            position: String::new(),
            before: String::new(),
            after: String::new(),
            kind: Kind::Same,
            identifier: false,
            not_unique: false,
            weak: false,
            generic: [false; 2],
            flat: false,
            expanded: false,
            counts: [0; 2],
            extras: [0; 5],
            unchanged: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Group {
    row: Row,
    // None follows the current filter's defaults; explicit choices survive switches.
    open: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
struct Device {
    group: Group,
    section: usize,
    heading: String,
    fields: Vec<Row>,
    show_all: bool,
}

pub(super) struct Selected<'a> {
    pub section: &'a str,
    pub devices: Vec<(&'a Row, &'a str, Vec<&'a Row>)>,
}

/// Shared form/list state for the compare table, including stable row identities.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub(crate) rows: Vec<Row>,
    sections: Vec<Group>,
    devices: Vec<Device>,
    notice: Option<String>,
    pub(crate) all: bool,
    pub(crate) counts: [usize; 2],
    pub(crate) extras: [usize; 5],
    pub(crate) filters: [bool; 4],
    pub(crate) shared_list: String,
}

impl Table {
    /// Every value pair, including collapsed rows and fields hidden by the current filter.
    pub(crate) fn values(&self) -> impl Iterator<Item = [&str; 2]> {
        self.devices
            .iter()
            .flat_map(|device| &device.fields)
            .map(|row| [row.before.as_str(), row.after.as_str()])
    }

    pub(crate) fn has_lost_ids(&self) -> bool {
        self.devices.iter().flat_map(|d| &d.fields).any(|f| {
            matches!(f.kind, Kind::Changed | Kind::Removed)
                && !f.not_unique
                && (f.identifier || crate::report::compare::identifier_label(&f.label))
        })
    }

    pub(crate) fn verdicts(&self) -> bool {
        self.notice.is_none()
    }

    pub(crate) fn has_rows(&self) -> bool {
        self.devices.iter().any(|d| !d.fields.is_empty())
    }

    pub(crate) fn text_changes(&self) -> usize {
        self.devices
            .iter()
            .flat_map(|d| &d.fields)
            .filter(|f| f.kind == Kind::Changed)
            .count()
    }

    pub(crate) fn set_all(&mut self, on: bool) {
        let verdicts = self.verdicts();
        self.all = on;
        self.filters = [on, on && verdicts, on && verdicts, on];
    }

    pub(crate) fn set_filter(&mut self, index: usize, on: bool) {
        self.filters[index] = on && (self.verdicts() || matches!(index, 0 | 3));
        if !on {
            self.all = false;
        }
    }

    pub(super) fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub(super) fn new(result: &Comparison, before: &Export, after: &Export) -> Self {
        let mut table = Self {
            rows: Vec::new(),
            sections: Vec::new(),
            devices: Vec::new(),
            notice: result.warning.clone(),
            all: false,
            counts: [0; 2],
            extras: [0; 5],
            filters: [true, true, false, false],
            shared_list: result.shared_list.clone(),
        };
        let verdicts = table.verdicts();
        if !verdicts {
            table.set_all(true);
        }
        for entity in &result.entities {
            if table
                .sections
                .last()
                .is_none_or(|s| s.row.label != entity.section)
            {
                let id = table.sections.len();
                table.sections.push(Group {
                    row: Row::new(RowId::Section(id), entity.section.clone()),
                    open: None,
                });
            }
            let section = table.sections.len() - 1;
            let index = table.devices.len();
            let left = before.device(&entity.section, entity.before_position);
            let right = after.device(&entity.section, entity.after_position);
            let (old, old_name) = left.unwrap_or_default();
            let (new, new_name) = right.unwrap_or_default();
            let mut row = Row::new(
                RowId::Device(index),
                if right.is_some() { new_name } else { old_name }.to_owned(),
            );
            let heading = text::position(old, new, entity.kind);
            row.position = heading.clone();
            row.kind = entity.kind;
            row.flat = entity.is_header || (left.is_none() && right.is_none());
            row.line = format!("{}  {}  {}", text::kind_text(row.kind), heading, row.label);
            let fields: Vec<_> = entity
                .fields
                .iter()
                .enumerate()
                .map(|(field_index, f)| {
                    let mut field = Row::new(RowId::Field(index, field_index), f.label.clone());
                    field.before = f.before.clone().unwrap_or_default();
                    field.after = f.after.clone().unwrap_or_default();
                    field.kind = f.kind;
                    field.identifier = f.identifier;
                    field.not_unique = verdicts && f.not_unique();
                    field.weak = f.identifier
                        && !field.not_unique
                        && crate::report::compare::weak::reason(&entity.section, &f.label)
                            .is_some();
                    if verdicts {
                        field.generic = [
                            f.known_shared[0]
                                || f.before
                                    .as_deref()
                                    .is_some_and(crate::report::compare::generic_value),
                            f.known_shared[1]
                                || f.after
                                    .as_deref()
                                    .is_some_and(crate::report::compare::generic_value),
                        ];
                    }
                    field.flat = row.flat;
                    field.line = format!(
                        "{}  {}  {}",
                        text::status(&field, verdicts),
                        f.label,
                        if f.kind == Kind::Changed {
                            format!("{}  ->  {}", field.before, field.after)
                        } else if f.after.is_some() {
                            field.after.clone()
                        } else {
                            field.before.clone()
                        }
                    );
                    field
                })
                .collect();
            if table.notice.is_none() {
                row.counts = tally(&fields);
                for field in &fields {
                    if field.not_unique {
                        row.extras[0] += 1;
                    }
                    if field.weak && field.kind == Kind::Same {
                        row.extras[4] += 1;
                    }
                }
            }
            let mut extras = row.extras;
            match row.kind {
                _ if row.flat => {}
                Kind::Added => extras[1] = 1,
                Kind::Removed => extras[2] = 1,
                Kind::Moved => extras[3] = 1,
                _ => {}
            }
            for (i, count) in extras.iter().enumerate() {
                table.extras[i] += count;
                table.sections[section].row.extras[i] += count;
            }
            table.devices.push(Device {
                group: Group { row, open: None },
                section,
                heading,
                fields,
                show_all: false,
            });
        }
        for (i, section) in table.sections.iter_mut().enumerate() {
            let devices: Vec<_> = table.devices.iter().filter(|d| d.section == i).collect();
            if table.notice.is_none() {
                let fields: Vec<_> = devices.iter().flat_map(|d| d.fields.clone()).collect();
                section.row.counts = tally(&fields);
                for (total, count) in table.counts.iter_mut().zip(section.row.counts) {
                    *total += count;
                }
            }
            if devices.iter().all(|d| d.group.row.kind == Kind::Same) {
                section.row.unchanged = Some(devices.iter().map(|d| d.fields.len()).sum());
            }
        }
        table.rebuild();
        table
    }

    pub(super) fn mask(&mut self, ids: &[String]) {
        let mask = |value: &str| {
            report::masked(&Section {
                body: value.to_owned(),
                ids: ids.to_vec(),
                ..Section::default()
            })
            .body
        };
        for device in &mut self.devices {
            device.group.row.label = mask(&device.group.row.label);
            device.group.row.line = mask(&device.group.row.line);
            device.group.row.position = mask(&device.group.row.position);
            device.heading = mask(&device.heading);
            for field in &mut device.fields {
                field.before = mask(&field.before);
                field.after = mask(&field.after);
                field.label = mask(&field.label);
                field.line = mask(&field.line);
            }
        }
        self.rebuild();
    }

    pub(crate) fn rebuild(&mut self) {
        self.rows.clear();
        if let Some(notice) = &self.notice {
            self.rows.push(Row::new(RowId::Notice, notice.clone()));
        }
        for (section_index, section) in self.sections.iter().enumerate() {
            let mut row = section.row.clone();
            let visible = self
                .devices
                .iter()
                .filter(|d| d.section == section_index)
                .any(|d| d.fields.iter().any(|f| self.includes(d, f)));
            if !visible {
                continue;
            }
            row.expanded = section.open.unwrap_or(section.row.unchanged.is_none());
            self.rows.push(row.clone());
            if !row.expanded {
                continue;
            }
            // Flat/header fields precede devices, preserving engine order within each group.
            for flat in [true, false] {
                for (device_index, device) in self
                    .devices
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.section == section_index && d.group.row.flat == flat)
                {
                    if !device.fields.iter().any(|f| self.includes(device, f)) {
                        continue;
                    }
                    let mut row = device.group.row.clone();
                    row.expanded = device.group.open.unwrap_or(true);
                    if !flat {
                        self.rows.push(row.clone());
                        if !row.expanded {
                            continue;
                        }
                    }
                    let mut fields: Vec<_> = device.fields.iter().collect();
                    fields.sort_by_key(|f| {
                        if f.identifier {
                            0
                        } else {
                            match f.kind {
                                Kind::Changed => 1,
                                Kind::Removed => 2,
                                Kind::Added => 3,
                                _ => 4,
                            }
                        }
                    });
                    let mut hidden = 0;
                    for field in fields {
                        if !self.includes(device, field) {
                            continue;
                        }
                        if !device.show_all && self.folded(device, field) {
                            hidden += 1;
                        } else {
                            self.rows.push(field.clone());
                        }
                    }
                    if hidden > 0 {
                        let mut more = Row::new(
                            RowId::More(device_index),
                            format!("{hidden} more values, unchanged"),
                        );
                        more.flat = flat;
                        self.rows.push(more);
                    }
                }
            }
        }
        if self.rows.iter().all(|r| !r.id.selectable()) {
            let none = !self.all && !self.filters.contains(&true);
            self.rows.push(Row::new(
                RowId::Empty,
                if none {
                    text::NO_FILTER
                } else {
                    text::NO_MATCH
                }
                .to_owned(),
            ));
        }
    }

    fn folded(&self, device: &Device, field: &Row) -> bool {
        !self.all
            && !(self.filters[3] && device_status(device))
            && !field.not_unique
            && !field.identifier
            && field.kind == Kind::Same
    }

    pub(super) fn selected(&self) -> Vec<Selected<'_>> {
        let mut selected = Vec::new();
        for (section_index, section) in self.sections.iter().enumerate() {
            let mut devices = Vec::new();
            for flat in [true, false] {
                for device in self
                    .devices
                    .iter()
                    .filter(|d| d.section == section_index && d.group.row.flat == flat)
                {
                    let fields: Vec<_> = device
                        .fields
                        .iter()
                        .filter(|f| self.includes(device, f) && !self.folded(device, f))
                        .collect();
                    if !fields.is_empty() {
                        devices.push((&device.group.row, device.heading.as_str(), fields));
                    }
                }
            }
            if !devices.is_empty() {
                selected.push(Selected {
                    section: &section.row.label,
                    devices,
                });
            }
        }
        selected
    }

    fn includes(&self, device: &Device, field: &Row) -> bool {
        self.all
            || (self.filters[3] && device_status(device))
            || (self.filters[0] && !self.verdicts() && field.kind == Kind::Changed)
            || (self.filters[2] && field.not_unique)
            || (!field.not_unique && field.identifier && match field.kind {
                Kind::Changed => self.filters[0],
                Kind::Same => self.filters[1],
                _ => false,
            })
            // Neutral facts stay behind the explicit More affordance for a visible group.
            || (field.kind == Kind::Same && !field.identifier && device.fields.iter().any(|f|
                !f.not_unique && f.identifier && ((f.kind == Kind::Changed && self.filters[0])
                    || (f.kind == Kind::Same && self.filters[1]))))
    }

    pub(crate) fn labels(&self) -> impl Iterator<Item = &str> {
        self.devices
            .iter()
            .flat_map(|d| &d.fields)
            .map(|r| r.label.as_str())
    }

    /// Updates collapse state and returns the logical row that should remain selected.
    pub(crate) fn activate(&mut self, id: RowId, expand: Option<bool>) -> RowId {
        match id {
            RowId::Section(i) => {
                let group = &mut self.sections[i];
                group.open =
                    Some(expand.unwrap_or(!group.open.unwrap_or(group.row.unchanged.is_none())));
            }
            RowId::Device(i) => {
                let group = &mut self.devices[i].group;
                group.open = Some(expand.unwrap_or(!group.open.unwrap_or(true)));
            }
            RowId::More(i) if expand != Some(false) => self.devices[i].show_all = true,
            RowId::Field(i, _) | RowId::More(i) if expand == Some(false) => {
                return if self.devices[i].group.row.flat {
                    RowId::Section(self.devices[i].section)
                } else {
                    RowId::Device(i)
                };
            }
            _ => {}
        }
        self.rebuild();
        if let RowId::More(i) = id {
            self.rows
                .iter()
                .find(|r| {
                    matches!(r.id, RowId::Field(d, _) if d == i)
                        && !r.identifier
                        && r.kind == Kind::Same
                })
                .map_or(RowId::Device(i), |r| r.id)
        } else {
            id
        }
    }

    pub(crate) fn parent(&self, id: RowId) -> Option<RowId> {
        match id {
            RowId::Field(i, _) | RowId::More(i) if !self.devices[i].group.row.flat => {
                Some(RowId::Device(i))
            }
            RowId::Field(i, _) | RowId::More(i) | RowId::Device(i) => {
                Some(RowId::Section(self.devices[i].section))
            }
            _ => None,
        }
    }
}

fn device_status(device: &Device) -> bool {
    !device.group.row.flat
        && matches!(
            device.group.row.kind,
            Kind::Added | Kind::Removed | Kind::Moved
        )
}

fn tally(fields: &[Row]) -> [usize; 2] {
    let compact = |value: &str| -> String {
        value
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let counted: Vec<_> = fields
        .iter()
        .filter(|field| {
            !field.weak
                && field.identifier
                && !field.not_unique
                && matches!(field.kind, Kind::Same | Kind::Changed)
        })
        .collect();
    let ntfs: Vec<[String; 2]> = counted
        .iter()
        .filter(|field| field.label == "NTFS Serial")
        .map(|field| [compact(&field.before), compact(&field.after)])
        .collect();
    let mut values = std::collections::HashMap::new();
    for field in counted {
        let volume = [compact(&field.before), compact(&field.after)];
        if field.label == "Volume-SN"
            && ntfs.iter().any(|serial| {
                (0..2).any(|side| !volume[side].is_empty() && serial[side].ends_with(&volume[side]))
            })
        {
            continue;
        }
        let key = volume[usize::from(field.generic[0])].clone();
        *values.entry(key).or_insert(false) |= field.kind == Kind::Same;
    }
    let unchanged = values.values().filter(|same| **same).count();
    [unchanged, values.len() - unchanged]
}

pub(crate) fn legend(counts: [usize; 2]) -> [String; 3] {
    [
        format!("{} unchanged", counts[0]),
        " · ".to_owned(),
        format!("{} changed", counts[1]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::compare::{compare, from_sections};
    use std::path::Path;

    #[test]
    fn weak_rows_have_their_own_status_and_stay_out_of_the_spoof_counts() {
        let table = |before: &str, after: &str| {
            let side = |name: &str, product: &str| {
                from_sections(
                    &[Section {
                        title: "SYSTEM INFORMATION",
                        body: format!(
                            "Computer Name: {name}\nMachine SID: S-1-5-21-2844193570-1457083921-3920175548\n{product}: 00330-80000-00000-AB719\n"
                        ),
                        ..Section::default()
                    }],
                    false,
                )
            };
            let (before, after) = (
                side(before, "Serial Number (Product ID)"),
                side(after, "Product ID"),
            );
            let result = compare(&before, &after, Path::new("a"), Path::new("b"));
            Table::new(&result, &before, &after)
        };
        let row = |table: &Table| {
            let field = table.devices[0]
                .fields
                .iter()
                .find(|f| f.label == "Computer Name")
                .unwrap()
                .clone();
            let words = text::export(table, Path::new("a"), Path::new("b"), &|s| s);
            (field, words)
        };

        let same = table("DESKTOP-7Q3M2KD", "DESKTOP-7Q3M2KD");
        let (field, words) = row(&same);
        assert!(field.weak && field.identifier && !field.not_unique);
        assert_eq!(same.counts, [1, 0]);
        assert_eq!(same.devices[0].group.row.extras[4], 2);
        assert!(words.contains("  weak      Computer Name"), "{words}");
        assert!(words.contains("  weak      Product ID"), "{words}");
        assert!(words.contains("  unchanged Machine SID"), "{words}");
        assert!(same.includes(&same.devices[0], &field));
        let line = |table: &Table, label: &str| {
            table.devices[0]
                .fields
                .iter()
                .find(|f| f.label == label)
                .unwrap()
                .line
                .clone()
        };
        assert!(field.line.starts_with("weak  "), "{}", field.line);
        assert!(line(&same, "Machine SID").starts_with("unchanged  "));

        let changed = table("DESKTOP-7Q3M2KD", "DESKTOP-4HN8TQ1");
        let (field, words) = row(&changed);
        assert!(field.weak && field.kind == Kind::Changed);
        assert!(field.line.starts_with("changed  "), "{}", field.line);
        assert_eq!(changed.counts, [1, 0]);
        assert_eq!(changed.devices[0].group.row.counts, [1, 0]);
        assert_eq!(changed.sections[0].row.counts, [1, 0]);
        assert_eq!(changed.devices[0].group.row.extras[4], 1);
        assert!(words.contains("  changed   Computer Name"), "{words}");
    }

    fn live(sections: &[(&'static str, String)]) -> Export {
        from_sections(
            &sections
                .iter()
                .map(|(title, body)| Section {
                    title,
                    body: body.clone(),
                    ..Section::default()
                })
                .collect::<Vec<_>>(),
            false,
        )
    }

    #[test]
    fn repeated_identifier_values_count_once_per_section_and_unchanged_wins() {
        const MAC: &str = "00:E0:4C:68:1A:F3";
        const EK: &str = "9C41E7B28A5D03F6C1E94B7A2D8F0563E1B94C7A2F8D3065B1E7C49A2D5F8B30";
        let side = |copy: &str, last_mac: &str, name: &str, blocks: bool| {
            let shape = |text: String| {
                if blocks {
                    text
                } else {
                    crate::report::compare::combined_shape(&text)
                }
            };
            live(&[
                (
                    "SYSTEM INFORMATION",
                    shape(format!(
                        "Computer Name: {name}\n\
                         Profile SID: S-1-5-21-2844193570-1457083921-3920175548-1001\n\
                         ├── Path: C:\\Users\\Alex\n\
                         └── Matches Machine SID: Yes\n"
                    )),
                ),
                (
                    "BOOT CONFIGURATION",
                    shape(format!(
                        "Boot GUID: {{3f2a91c4-7e10-11ef-b2d7-00e04c681af3}}\n\
                         ├── Type: Windows Boot Loader\n\
                         └── Embedded MAC: {MAC}\n\
                         \n\
                         BCD Object GUID: {{8b0e5c27-7e10-11ef-b2d7-00e04c681af3}}\n\
                         └── Embedded MAC: {MAC}\n\
                         \n\
                         BCD Object GUID: {{9a1f6d38-7e10-11ef-b2d7-00e04c681af3}}\n\
                         └── Embedded MAC: {MAC}\n\
                         \n\
                         BCD Object GUID: {{ab207e49-7e10-11ef-b2d7-00e04c681af3}}\n\
                         └── Embedded MAC: {last_mac}\n"
                    )),
                ),
                (
                    "TPM MODULES",
                    shape(format!(
                        "Sha256 Hash: {EK}\nEK Copy Sha256 (NVRAM): {copy}\n└── Matches Current EK: Yes\n"
                    )),
                ),
            ])
        };
        let build = |blocks: bool| {
            let before = side(EK, MAC, "DESKTOP-7Q3M2KD", blocks);
            let after = side(
                &EK.to_ascii_lowercase().replace("9c41", "1d22"),
                "00:E0:4C:68:1A:F4",
                "DESKTOP-4HN8TQ1",
                blocks,
            );
            let result = compare(&before, &after, Path::new("a"), Path::new("b"));
            Table::new(&result, &before, &after)
        };
        let summary = |table: &Table| {
            let rows: Vec<_> = table
                .devices
                .iter()
                .flat_map(|d| &d.fields)
                .map(|f| (f.label.clone(), f.kind, f.identifier, f.weak, f.not_unique))
                .collect();
            let sections: Vec<_> = table
                .sections
                .iter()
                .map(|s| (s.row.counts, s.row.extras))
                .collect();
            (rows, sections, table.counts, table.extras)
        };
        let table = build(true);
        assert_eq!(summary(&table), summary(&build(false)));
        assert!(
            table.devices[0]
                .fields
                .iter()
                .any(|f| f.label == "Computer Name" && f.weak && f.kind == Kind::Changed)
        );
        let system = &table.sections[0].row;
        let boot = &table.sections[1].row;
        let tpm = &table.sections[2].row;
        assert_eq!(system.counts, [1, 0]);
        assert_eq!(boot.label, "BOOT CONFIGURATION");
        assert_eq!(boot.counts, [5, 0]);
        assert_eq!(tpm.counts, [1, 0]);
        assert_eq!(table.counts, [7, 0]);
        let statuses: Vec<_> = table
            .devices
            .iter()
            .flat_map(|d| &d.fields)
            .filter(|f| f.label == "Embedded MAC" || f.label.contains("Sha256"))
            .map(|f| f.kind)
            .collect();
        assert_eq!(statuses.iter().filter(|k| **k == Kind::Changed).count(), 2);
        assert_eq!(statuses.len(), 6);
        assert!(text::verdict(&table).starts_with("Spoof check: 0 of 7 unique IDs changed"));
    }

    #[test]
    fn masked_placeholders_compare_as_text_and_never_as_safe() {
        const GUID: &str = "b27f41e8-902c-4e63-a185-7d36c04982ba";
        let side = |guid: &str, date: &str, masked: bool| {
            from_sections(
                &[Section {
                    title: "SYSTEM INFORMATION",
                    body: format!("Machine GUID: {guid}\nInstall Date: {date}\n"),
                    ids: vec![guid.to_owned()],
                    ..Section::default()
                }],
                masked,
            )
        };
        let pair = |before: &Export, after: &Export| {
            let result = compare(before, after, Path::new("a"), Path::new("b"));
            Table::new(&result, before, after)
        };
        let build = |guid: &str, masked: bool| {
            pair(
                &side(guid, "9/14/2024", masked),
                &side(guid, "9/15/2024", masked),
            )
        };
        let field = |table: &Table| table.devices[0].fields[0].clone();

        let safe = build("00000000-0000-0000-0000-000000000000", false);
        assert!(field(&safe).not_unique);
        assert!(
            field(&safe).line.starts_with("safe  "),
            "{}",
            field(&safe).line
        );

        let mut masked = build(GUID, true);
        let row = field(&masked);
        assert!(!masked.verdicts());
        assert!(row.identifier && !row.not_unique && row.generic == [false; 2]);
        assert_eq!(row.kind, Kind::Same);
        assert!(row.line.starts_with("same  "), "{}", row.line);
        assert_eq!(masked.extras, [0; 5]);
        assert!(masked.all);
        assert_eq!(masked.filters, [true, false, false, true]);
        assert_eq!(masked.text_changes(), 1);
        assert!(text::verdict(&masked).ends_with("1 values differ as text"));
        let date = masked.devices[0]
            .fields
            .iter()
            .find(|f| f.label == "Install Date")
            .unwrap()
            .clone();
        assert!(!date.identifier && date.kind == Kind::Changed);
        assert!(masked.rows.iter().any(|r| r.id == date.id));
        let words = text::export(&masked, Path::new("a"), Path::new("b"), &|s| s);
        assert!(
            words.contains("Showing: Text changed, Devices, All\r\n"),
            "{words}"
        );
        assert!(words.contains("  changed   Install Date"), "{words}");
        assert!(words.contains("  same      Machine GUID"), "{words}");
        assert!(!words.to_lowercase().contains("safe"), "{words}");

        masked.set_filter(1, false);
        assert!(!masked.all);
        masked.set_filter(2, true);
        masked.set_all(true);
        assert_eq!(masked.filters, [true, false, false, true]);
        masked.set_all(false);
        masked.set_filter(3, true);
        masked.rebuild();
        assert!(!masked.includes(&masked.devices[0], &row));
        let ids: Vec<_> = masked.rows.iter().map(|r| r.id).collect();
        assert_eq!(ids, [RowId::Notice, RowId::Empty]);
        assert_eq!(masked.rows[1].label, text::NO_MATCH);
        masked.set_filter(0, true);
        masked.rebuild();
        assert!(masked.rows.iter().any(|r| r.id == date.id));

        let removed = pair(&side(GUID, "9/14/2024", false), &from_sections(&[], false));
        assert_eq!(removed.devices[0].group.row.kind, Kind::Removed);
        assert_eq!(removed.extras[1..4], [0; 3]);
    }

    #[test]
    fn device_headings_note_a_real_slot_change_only() {
        let disks = |drives: &[(u8, &str)]| {
            let mut body = "Device ID\n----------------------------------------\n".to_owned();
            for (slot, serial) in drives {
                body.push_str(&format!(
                    "└── PHYSICALDRIVE{slot}\n    ├── Model: Acme NVMe 1TB\n    └── Serial: {serial}\n"
                ));
            }
            live(&[("DISK DRIVES", body)])
        };
        let build = |before: &Export, after: &Export| {
            let result = compare(before, after, Path::new("a"), Path::new("b"));
            let mut table = Table::new(&result, before, after);
            let open = (table.counts, table.extras, table.sections.clone());
            for index in 0..4 {
                table.set_filter(index, !table.filters[index]);
                table.set_filter(index, !table.filters[index]);
            }
            table.rebuild();
            assert_eq!(open, (table.counts, table.extras, table.sections.clone()));
            let words = text::export(&table, Path::new("a"), Path::new("b"), &|s| s);
            let rows: Vec<_> = table
                .devices
                .iter()
                .map(|d| (d.group.row.kind, d.group.row.position.clone()))
                .collect();
            let lines: Vec<_> = table
                .devices
                .iter()
                .map(|d| d.group.row.line.clone())
                .collect();
            for d in &table.devices {
                assert_eq!(d.heading, d.group.row.position);
            }
            (rows, lines, words, table.extras[1..4].to_vec(), result.text)
        };
        let rows =
            |before: &[(u8, &str)], after: &[(u8, &str)]| build(&disks(before), &disks(after));
        let moved = |text: &str| (Kind::Moved, text.to_owned());
        let same = |text: &str| (Kind::Same, text.to_owned());

        let (swapped, line, words, extras, engine) = rows(
            &[(0, "S6P8NX0W418725"), (2, "S6P8NX0W902231")],
            &[(0, "S6P8NX0W902231"), (2, "S6P8NX0W418725")],
        );
        assert_eq!(
            swapped,
            [
                moved("PHYSICALDRIVE2 (moved 0 → 2)"),
                moved("PHYSICALDRIVE0 (moved 2 → 0)")
            ]
        );
        assert_eq!(extras, [0, 0, 2]);
        assert_eq!(
            line[0],
            "moved  PHYSICALDRIVE2 (moved 0 → 2)  Acme NVMe 1TB"
        );
        assert!(
            words.contains("  moved     PHYSICALDRIVE0 (moved 2 → 0)  Acme NVMe 1TB\r\n"),
            "{words}"
        );
        assert!(
            engine.contains("  moved   PHYSICALDRIVE0  ->  PHYSICALDRIVE2\r\n"),
            "{engine}"
        );

        let (in_order, _, _, extras, engine) = rows(
            &[(0, "S6P8NX0W418725"), (2, "S6P8NX0W902231")],
            &[(2, "S6P8NX0W418725"), (0, "S6P8NX0W902231")],
        );
        assert_eq!(
            in_order,
            [
                moved("PHYSICALDRIVE2 (moved 0 → 2)"),
                moved("PHYSICALDRIVE0 (moved 2 → 0)")
            ]
        );
        assert_eq!(extras, [0, 0, 2]);
        assert!(!engine.contains("Entity"), "{engine}");

        let (single, _, _, extras, _) = rows(&[(2, "S6P8NX0W418725")], &[(0, "S6P8NX0W418725")]);
        assert_eq!(single, [moved("PHYSICALDRIVE0 (moved 2 → 0)")]);
        assert_eq!(extras, [0, 0, 1]);

        let (replaced, _, _, extras, _) = rows(
            &[(0, "S6P8NX0W418725"), (1, "S6P8NX0W902231")],
            &[(0, "S6P8NX0W557310"), (2, "S6P8NX0W902231")],
        );
        assert!(
            replaced.contains(&moved("PHYSICALDRIVE2 (moved 1 → 2)")),
            "{replaced:?}"
        );
        assert_eq!(replaced[0], (Kind::Changed, "PHYSICALDRIVE0".to_owned()));
        assert_eq!(extras, [0, 0, 1]);

        let (shifted, line, words, extras, _) = rows(
            &[(0, "S6P8NX0W418725"), (1, "S6P8NX0W902231")],
            &[(1, "S6P8NX0W902231")],
        );
        assert_eq!(shifted[1], same("PHYSICALDRIVE1"));
        assert_eq!(extras, [0, 1, 0]);
        assert_eq!(line[1], "same  PHYSICALDRIVE1  Acme NVMe 1TB");
        assert!(!words.contains("(moved"), "{words}");

        let monitors = |order: [usize; 2]| {
            let names = [("DELL U2723QE", "7K2N4V3"), ("LG 27GP850", "104NTDV8B215")];
            let body: String = order
                .iter()
                .map(|&i| {
                    format!(
                        "----------------------------------------\nName: {}\nSerial Number: {}\n",
                        names[i].0, names[i].1
                    )
                })
                .collect();
            live(&[("MONITOR INFORMATION", body)])
        };
        let (reordered, _, words, extras, engine) = build(&monitors([0, 1]), &monitors([1, 0]));
        assert!(
            reordered
                .iter()
                .all(|(kind, position)| *kind == Kind::Same && !position.contains("moved")),
            "{reordered:?}"
        );
        assert_eq!(extras, [0, 0, 0]);
        assert!(!words.contains("moved"), "{words}");
        assert!(!engine.contains("moved"), "{engine}");

        let card = "Model: Acme Card\nSerial: 8C31D7A2\n";
        let (headless, _, _, extras, _) = build(
            &live(&[("CUSTOM SECTION", card.to_owned())]),
            &live(&[(
                "CUSTOM SECTION",
                format!(
                    "Model: Other Card\nSerial: 11223344\n----------------------------------------\n{card}"
                ),
            )]),
        );
        assert!(
            headless.iter().all(|(kind, _)| *kind != Kind::Moved),
            "{headless:?}"
        );
        assert_eq!(extras[2], 0);

        assert_eq!(
            text::position("Disk 10", "Disk 12", Kind::Moved),
            "Disk 12 (moved 10 → 12)"
        );
        assert_eq!(
            text::position(
                "Firmware Component #3 (SMBIOS)",
                "Firmware Component #1 (SMBIOS)",
                Kind::Moved
            ),
            "Firmware Component #1 (SMBIOS) (moved 3 → 1)"
        );
        assert_eq!(
            text::position("Port A", "Port B", Kind::Moved),
            "Port B (moved Port A → Port B)"
        );
        assert_eq!(
            text::position("PHYSICALDRIVE0", "PHYSICALDRIVE0", Kind::Moved),
            "PHYSICALDRIVE0"
        );
    }

    #[test]
    fn a_volume_serial_inside_the_ntfs_serial_counts_once() {
        let disk = |ntfs: &str, volume: &str, fat: &str| {
            live(&[(
                "DISK DRIVES",
                format!(
                    "Device ID\n----------------------------------------\n└── PHYSICALDRIVE0\n    ├── Drive: C\n    │   └── Volume-SN: {volume} | NTFS Serial: {ntfs}\n    ├── Drive: F\n    │   └── Volume-SN: {fat}\n    ├── Model: Acme NVMe 1TB\n    └── Serial: S6P8NX0W418725\n"
                ),
            )])
        };
        let counts = |after: Export| {
            let before = disk("5E6F7A8BA1B2C3D4", "A1B2C3D4", "79A34D81");
            let result = compare(&before, &after, Path::new("a"), Path::new("b"));
            Table::new(&result, &before, &after).counts
        };
        assert_eq!(
            counts(disk("5E6F7A8BA1B2C3D4", "A1B2C3D4", "79A34D81")),
            [3, 0]
        );
        assert_eq!(
            counts(disk("0C1D2E3FA1B2C3D4", "A1B2C3D4", "79A34D81")),
            [2, 1]
        );
        assert_eq!(
            counts(disk("0C1D2E3F9B8A7D6C", "9B8A7D6C", "79A34D82")),
            [1, 2]
        );
    }

    #[test]
    fn masking_covers_identifier_values_from_text_exports() {
        let before = crate::report::compare::read_text(
            "===== SYSTEM INFORMATION =====\nMachine GUID: b27f41e8-902c-4e63-a185-7d36c04982ba\nComputer Name: DESKTOP-7Q3M2KD\nInstall Date: 9/14/2024\n",
        );
        let after = live(&[(
            "SYSTEM INFORMATION",
            "Machine GUID: 6c1d93a2-4be7-4f05-9d18-e2a37f5c0b64\nComputer Name: DESKTOP-4HN8TQ1\nInstall Date: 9/14/2024\n".to_owned(),
        )]);
        assert!(before.ids().is_empty());
        let ids = before.mask_ids(&after);
        let result = compare(&before, &after, Path::new("a"), Path::new("b"));
        let mut table = Table::new(&result, &before, &after);
        table.mask(&ids);
        let words = text::export(&table, Path::new("a"), Path::new("b"), &|s| s);
        for value in ["b27f41e8", "6c1d93a2", "DESKTOP-7Q3M2KD", "DESKTOP-4HN8TQ1"] {
            assert!(!words.contains(value), "{value}: {words}");
            assert!(
                table
                    .values()
                    .all(|pair| !pair.iter().any(|v| v.contains(value)))
            );
        }
        assert!(table.values().any(|pair| pair == ["9/14/2024"; 2]));
    }
}
