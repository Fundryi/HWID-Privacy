use super::table::{Row, Table};
use crate::report::compare::Kind;
use crate::report::pad_right_utf16;
use std::path::Path;

const FIELD_ORDER: [Kind; 4] = [Kind::Changed, Kind::Removed, Kind::Added, Kind::Same];
const CHIPS: [&str; 4] = ["Changed", "Unchanged", "Safe (not unique)", "Devices"];
pub(crate) const TEXT_CHANGED: &str = "Text changed";
pub(crate) const NO_FILTER: &str = "No filter selected.";
pub(crate) const NO_MATCH: &str = "No rows match the selected filters.";

pub(crate) fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Changed => "changed",
        Kind::Moved => "moved",
        Kind::Removed => "removed",
        Kind::Added => "added",
        Kind::Same => "same",
    }
}

pub(super) fn position(before: &str, after: &str, kind: Kind) -> String {
    let current = if after.is_empty() { before } else { after };
    if kind != Kind::Moved || before == after || before.is_empty() || after.is_empty() {
        return current.to_owned();
    }
    let (from, to) = slots(before, after).unwrap_or((before, after));
    format!("{current} (moved {from} → {to})")
}

fn slots<'a>(before: &'a str, after: &'a str) -> Option<(&'a str, &'a str)> {
    let digit = |s: &str, at: usize| s.as_bytes().get(at).is_some_and(u8::is_ascii_digit);
    let mut prefix = before
        .char_indices()
        .zip(after.chars())
        .find(|((_, a), b)| a != b)
        .map_or(before.len().min(after.len()), |((i, _), _)| i);
    while prefix > 0 && digit(before, prefix - 1) {
        prefix -= 1;
    }
    let (before, after) = (&before[prefix..], &after[prefix..]);
    let mut suffix = before
        .chars()
        .rev()
        .zip(after.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    while suffix > 0 && digit(before, before.len() - suffix) {
        suffix -= 1;
    }
    let (from, to) = (
        &before[..before.len() - suffix],
        &after[..after.len() - suffix],
    );
    let number = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    (number(from) && number(to)).then_some((from, to))
}

pub(super) fn verdict(table: &Table) -> String {
    let counts = table.counts;
    if !table.verdicts() {
        format!(
            "Masked exports: spoof verdict unavailable · {} values differ as text",
            table.text_changes()
        )
    } else if counts == [0; 2] {
        if table.has_rows() {
            "No comparable unique IDs"
        } else {
            "No identifiers found"
        }
        .to_owned()
    } else {
        format!(
            "Spoof check: {} of {} unique IDs changed · {} unchanged",
            counts[1],
            counts[0] + counts[1],
            counts[0]
        )
    }
}

pub(crate) fn status(field: &Row, verdicts: bool) -> &'static str {
    if !verdicts {
        kind_text(field.kind)
    } else if field.not_unique {
        "safe"
    } else if field.weak && field.kind == Kind::Same {
        "weak"
    } else if field.identifier && field.kind == Kind::Same {
        "unchanged"
    } else {
        kind_text(field.kind)
    }
}

fn fields(text: &mut String, rows: &[&Row], indent: &str, width: usize, verdicts: bool) {
    for kind in FIELD_ORDER {
        for field in rows.iter().filter(|f| f.kind == kind) {
            let value = if kind == Kind::Changed {
                format!("{}  ->  {}", field.before, field.after)
            } else if field.after.is_empty() {
                field.before.clone()
            } else {
                field.after.clone()
            };
            text.push_str(&format!(
                "{indent}{:10}{}{value}\r\n",
                status(field, verdicts),
                pad_right_utf16(&field.label, width)
            ));
        }
    }
}

pub(super) fn export(
    table: &Table,
    before_path: &Path,
    after_path: &Path,
    mask: &dyn Fn(String) -> String,
) -> String {
    let showing = if table.all && table.verdicts() {
        "All".to_owned()
    } else {
        let mut chips = CHIPS;
        if !table.verdicts() {
            chips[0] = TEXT_CHANGED;
        }
        chips
            .iter()
            .zip(table.filters)
            .filter(|(_, on)| *on)
            .map(|(chip, _)| *chip)
            .chain(table.all.then_some("All"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let head = format!(
        "Before: {}\r\nAfter:  {}\r\nShowing: {}\r\n",
        before_path.display(),
        after_path.display(),
        if showing.is_empty() { "None" } else { &showing },
    );
    format!(
        "{}{}\r\n{}",
        mask(head),
        table.shared_list,
        mask(rows(table, &showing))
    )
}

fn rows(table: &Table, showing: &str) -> String {
    let mut text = verdict(table);
    if table.verdicts() {
        text.push_str(" (whole comparison)");
    }
    text.push_str("\r\n");
    if let Some(notice) = table.notice() {
        text.push_str(notice);
        text.push_str("\r\n");
    }
    text.push_str("\r\n");
    if showing.is_empty() {
        text.push_str(NO_FILTER);
        text.push_str("\r\n");
        return text;
    }
    let selected = table.selected();
    if selected.is_empty() {
        text.push_str(NO_MATCH);
        text.push_str("\r\n");
        return text;
    }
    let verdicts = table.verdicts();
    for section in selected {
        text.push_str(section.section);
        text.push_str("\r\n");
        let label_width = section
            .devices
            .iter()
            .flat_map(|(_, _, rows)| rows)
            .map(|f| f.label.encode_utf16().count())
            .max()
            .unwrap_or(0)
            + 2;
        let position_width = section
            .devices
            .iter()
            .filter(|(device, _, _)| !device.flat)
            .map(|(_, heading, _)| heading.encode_utf16().count())
            .max()
            .unwrap_or(0)
            + 2;
        for (device, heading, rows) in &section.devices {
            if device.flat {
                fields(&mut text, rows, "  ", label_width, verdicts);
                continue;
            }
            text.push_str(&format!(
                "  {:10}{}{}\r\n",
                kind_text(device.kind),
                pad_right_utf16(heading, position_width),
                device.label
            ));
            fields(&mut text, rows, "    ", label_width, verdicts);
        }
        text.push_str("\r\n");
    }
    text
}
