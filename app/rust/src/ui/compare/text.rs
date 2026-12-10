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
    if kind != Kind::Moved || before == after {
        return if before.is_empty() { after } else { before }.to_owned();
    }
    let prefix = before.trim_end_matches(|c: char| c.is_ascii_digit());
    let after_prefix = after.trim_end_matches(|c: char| c.is_ascii_digit());
    let destination = if prefix == after_prefix && prefix.len() < before.len() {
        &after[prefix.len()..]
    } else {
        after
    };
    format!("{before} -> {destination}")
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
