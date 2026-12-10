//! C2/C2b flows with the C2c modal compare table.

pub(crate) mod table;
pub(crate) mod text;

use super::controls::{self, ButtonSpec, Ctl, LabelSpec};
use super::layout::{Anchor, FlowDir, Node, Pad, Size, Track};
use super::msgbox::{self, Buttons, Icon};
use super::theme;
use super::window::{self, Event, FindKey, Form, FormSpec, WindowSize};
use crate::report::compare::{self, ReadError};
use crate::report::{self, Section};
use crate::win;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use windows::Win32::Foundation::HWND;

const COPY: u16 = 1;
const TEXT: u16 = 2;
const BEFORE_LABEL: u16 = 3;
const BEFORE_NAME: u16 = 4;
const AFTER_LABEL: u16 = 5;
const AFTER_NAME: u16 = 6;
const SUMMARY: u16 = 7;
const CHANGED: u16 = 8;
const ALL: u16 = 9;
const UNCHANGED: u16 = 10;
const SAFE: u16 = 11;
const DEVICES: u16 = 12;
const SAVE: u16 = 13;
const SHARED_LIST: u16 = 14;
const OLD_COPIES: u16 = 15;
const LEGEND: u16 = 20;
const FILTERS: [u16; 4] = [CHANGED, UNCHANGED, SAFE, DEVICES];
const TITLE: &str = "Compare Exports";

struct Collected {
    ids: Vec<String>,
    table: table::Table,
    live: Option<Arc<Live>>,
}

struct Live {
    before: compare::Export,
    current: Vec<Section>,
}

/// Selects exports, keeps the main window usable while parsing, then shows the comparison.
pub fn show(form: &Form, button: u16) {
    if !form.is_enabled(button) {
        return;
    }
    show_with(
        form,
        None,
        |busy| {
            form.set_text(
                button,
                if busy {
                    "Comparing..."
                } else {
                    "Compare files"
                },
            );
            form.set_enabled(button, !busy);
        },
        || false,
    );
}

/// Shares the picker/worker flow while the caller owns the pair's loading and busy states.
pub(crate) fn show_with(
    form: &Form,
    current: Option<Vec<Section>>,
    busy: impl Fn(bool),
    masked: impl Fn() -> bool,
) {
    let live = current.is_some();
    let folder = match std::env::current_exe() {
        Ok(exe) => exe.parent().unwrap_or(Path::new(".")).to_path_buf(),
        Err(error) => {
            window::show_error(form.hwnd(), &error.to_string(), "Compare Error");
            return;
        }
    };
    let filters = [
        ("Text exports (*.txt)", "*.txt"),
        ("Older JSON exports (*.json)", "*.json"),
        ("All files (*.*)", "*.*"),
    ];
    let Some(before) = win::dialog::open_file(
        form.hwnd(),
        if live {
            "Select the export to compare with the current system"
        } else {
            "Select the BEFORE export"
        },
        &filters,
        &folder,
    ) else {
        return;
    };
    let after = if live {
        PathBuf::from("Current system")
    } else {
        let Some(after) = win::dialog::open_file(
            form.hwnd(),
            "Select the AFTER export",
            &filters,
            before.parent().unwrap_or(&folder),
        ) else {
            return;
        };
        after
    };
    busy(true);
    let result = collect(form, before.clone(), after.clone(), current);
    if !form.is_alive() {
        return;
    }
    busy(false);
    match result {
        Some(Ok(Collected {
            ids,
            mut table,
            live,
        })) => {
            let mask = masked().then(|| {
                table.mask(&ids);
                ids
            });
            if let Err(error) = show_result(form.hwnd(), &before, &after, mask, table, live) {
                window::show_error(msgbox::active_window(), &error.to_string(), "Compare Error");
            }
        }
        Some(Err(error)) => {
            msgbox::show(
                msgbox::active_window(),
                error.message(),
                "Compare Error",
                Buttons::Ok,
                if matches!(error, ReadError::Empty(_)) {
                    Icon::Warning
                } else {
                    Icon::Error
                },
            );
        }
        // WM_QUIT or owner destruction ends the nested pump without displaying stale data.
        None => {}
    }
}

fn collect(
    form: &Form,
    before: PathBuf,
    after: PathBuf,
    current: Option<Vec<Section>>,
) -> Option<Result<Collected, ReadError>> {
    let poster = form.poster()?;
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("compare exports".to_owned())
        .spawn(move || {
            let result = win::catch_panic(|| {
                let list = crate::shared_list::snapshot();
                let current = current.map(|sections| {
                    let mut export = compare::from_sections_with(&sections, false, &list);
                    // A live snapshot always contains the original provider values, even X-like IDs.
                    export.masked = false;
                    (export, sections)
                });
                let left = compare::read_with(&before, &list)?;
                let live = current.is_some();
                let (right, sections) = match current {
                    Some((export, sections)) => (export, Some(sections)),
                    None => (compare::read_with(&after, &list)?, None),
                };
                if right.is_empty() {
                    return Err(if live {
                        ReadError::Empty(format!(
                            "No hardware values found in: {}",
                            after.display()
                        ))
                    } else {
                        compare::empty_file(&after)
                    });
                }
                if left.masked != right.masked {
                    let path = if left.masked { &before } else { &after };
                    let name = path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy();
                    let reason = if live {
                        "It cannot be compared with the current system."
                    } else {
                        "A masked export can only be compared with another masked export."
                    };
                    return Err(ReadError::Empty(format!(
                        "{name} is masked (Mask IDs was on when it was exported). {reason}"
                    )));
                }
                let ids = left.mask_ids(&right);
                let result = compare::compare_with(&left, &right, &before, &after, &list);
                let table = table::Table::new(&result, &left, &right);
                let live = sections.map(|current| {
                    Arc::new(Live {
                        before: left,
                        current,
                    })
                });
                Ok(Collected { ids, table, live })
            })
            .unwrap_or_else(|error| Err(ReadError::Read(error)));
            if tx.send(result).is_ok() {
                // Value-only wakeup: the main handler ignores its type. Poster checks its window
                // generation, so a closed/reused HWND cannot receive a stale result.
                let _ = poster.post(());
            }
        });
    if let Err(error) = spawned {
        return Some(Err(ReadError::Read(
            win::Error::msg("thread::spawn", error.to_string()).to_string(),
        )));
    }
    // Like Old View's collection pump, but without hardware work or UI-thread file reads.
    let result = RefCell::new(None);
    window::pump_until(|| {
        match rx.try_recv() {
            Ok(value) => *result.borrow_mut() = Some(value),
            Err(TryRecvError::Disconnected) if result.borrow().is_none() => {
                *result.borrow_mut() = Some(Err(ReadError::Read(
                    win::Error::msg("Compare exports", "ended without a result").to_string(),
                )));
            }
            Err(TryRecvError::Disconnected | TryRecvError::Empty) => {}
        }
        result.borrow().is_some() || !form.is_alive()
    });
    result.into_inner()
}

fn show_result(
    owner: HWND,
    before: &Path,
    after: &Path,
    mask: Option<Vec<String>>,
    table: table::Table,
    live: Option<Arc<Live>>,
) -> win::Result<()> {
    let table = Rc::new(RefCell::new(table));
    let (mut spec, nodes) = parts(before, after, table.clone(), live.is_some());
    if live.is_some() {
        spec.title = "Compare with Current".to_owned();
    }
    let before_path = before.to_path_buf();
    let (before, after) = (before.to_path_buf(), after.to_path_buf());
    let old_copies_mask = mask.clone();
    let mask = Rc::new(move |text: String| match &mask {
        Some(ids) => {
            report::masked(&Section {
                body: text,
                ids: ids.clone(),
                ..Section::default()
            })
            .body
        }
        None => text,
    });
    let export = {
        let mask = mask.clone();
        move |table: &table::Table| text::export(table, &before, &after, &|text| (*mask)(text))
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let last_dpi = Cell::new(0);
    let reserved_dpi = Cell::new(0);
    window::run_modal(owner, spec, nodes, move |form, event| {
        match &event {
            Event::Created => {
                form.relayout();
                if live.is_some() {
                    reserve_old_copies(form, &reserved_dpi);
                }
                place_shared_list(form, form.client_size(), &last_dpi);
                form.relayout();
                if live.is_some() {
                    form.set_enabled(OLD_COPIES, table.borrow().has_lost_ids());
                }
            }
            Event::Resize { client, .. } => {
                if live.is_some() {
                    reserve_old_copies(form, &reserved_dpi);
                }
                place_shared_list(form, *client, &last_dpi);
            }
            Event::Click(OLD_COPIES) => {
                if let Some(live) = &live {
                    search_old_copies(form, live.clone(), before_path.clone(), cancel.clone());
                }
                return true;
            }
            Event::Worker(_) => {
                match old_copies_result(form, &event) {
                    Some(Ok(found)) => {
                        let text = match &old_copies_mask {
                            Some(ids) => found.to_masked_text(ids),
                            None => found.to_text(),
                        };
                        if let Err(error) =
                            super::raw_view::show_text(form.hwnd(), "Old Copies", text, false)
                        {
                            window::show_error(form.hwnd(), &error.to_string(), "Old Copies Error");
                        }
                    }
                    Some(Err(error)) => window::show_error(form.hwnd(), &error, "Old Copies Error"),
                    None => {}
                }
                return true;
            }
            Event::Destroyed => cancel.store(true, Ordering::Relaxed),
            _ => {}
        }
        handle(form, event, &export, &table)
    })
}

fn search_old_copies(form: &Form, live: Arc<Live>, before: PathBuf, cancel: Arc<AtomicBool>) {
    let Some(poster) = form.poster() else {
        return;
    };
    form.set_text(OLD_COPIES, "Searching...");
    form.set_enabled(OLD_COPIES, false);
    let spawned = std::thread::Builder::new()
        .name("old copies".to_owned())
        .spawn(move || {
            let result = win::catch_panic(|| {
                report::old_copies::find(&live.before, &before, &live.current, &cancel, &|_| {})
            })
            .unwrap_or_else(Err);
            poster.post(OldCopiesResult(result));
        });
    if let Err(error) = spawned {
        form.set_text(OLD_COPIES, "Old copies");
        form.set_enabled(OLD_COPIES, true);
        window::show_error(
            form.hwnd(),
            &win::Error::msg("thread::spawn", error.to_string()).to_string(),
            "Old Copies Error",
        );
    }
}

fn reserve_old_copies(form: &Form, reserved: &Cell<u32>) {
    let dpi = form.dpi();
    if reserved.replace(dpi) == dpi {
        return;
    }
    let set_min = |w: i32| {
        form.with_tree(|t| {
            if let Some(node) = t.find_mut(OLD_COPIES) {
                node.min.w = w;
            }
        });
    };
    let current = form.text(OLD_COPIES);
    let mut widest = form.scale(theme::COPY_BUTTON_SIZE.w);
    set_min(widest);
    for caption in ["Old copies", "Searching..."] {
        form.set_text(OLD_COPIES, caption);
        let w = form.with_tree(|t| t.find(OLD_COPIES).map(|node| node.bounds.w));
        widest = widest.max(w.flatten().unwrap_or(0));
    }
    set_min(widest);
    form.set_text(OLD_COPIES, &current);
}

struct OldCopiesResult(Result<report::old_copies::OldCopies, String>);

fn old_copies_result(
    form: &Form,
    event: &Event,
) -> Option<Result<report::old_copies::OldCopies, String>> {
    let Event::Worker(value) = event else {
        return None;
    };
    let OldCopiesResult(result) = value.downcast_ref::<OldCopiesResult>()?;
    form.set_text(OLD_COPIES, "Old copies");
    form.set_enabled(OLD_COPIES, true);
    Some(result.clone())
}

fn handle(
    form: &Form,
    event: Event,
    export: &dyn Fn(&table::Table) -> String,
    table: &RefCell<table::Table>,
) -> bool {
    match event {
        Event::Created => {
            sync_filters(form, &table.borrow());
            let verdicts = table.borrow().verdicts();
            form.set_enabled(UNCHANGED, verdicts);
            form.set_enabled(SAFE, verdicts);
            form.table_refresh(TEXT);
        }
        Event::Toggled(id, on) if FILTERS.contains(&id) || id == ALL => {
            {
                let mut model = table.borrow_mut();
                if id == ALL {
                    model.set_all(on);
                } else if let Some(index) = FILTERS.iter().position(|filter| *filter == id) {
                    model.set_filter(index, on);
                }
                sync_filters(form, &model);
            }
            form.table_refresh(TEXT);
        }
        Event::Click(COPY) => controls::copy_text(form.hwnd(), &export(&table.borrow())),
        Event::Click(SAVE) => {
            let text = export(&table.borrow());
            if let Err(error) = save(form.hwnd(), &text) {
                window::show_error(form.hwnd(), &error.to_string(), "Save Compare Error");
            }
        }
        Event::Key(FindKey::Escape { .. }) => form.close(),
        Event::Key(_) => return false,
        _ => {}
    }
    true
}

fn place_shared_list(form: &Form, client: Size, last_dpi: &Cell<u32>) {
    let dpi = form.dpi();
    let last = last_dpi.replace(dpi);
    let rescale = |v: i32| {
        if last == 0 || last == dpi {
            v
        } else {
            (i64::from(v) * i64::from(dpi) / i64::from(last)) as i32
        }
    };
    let width =
        client.w - form.scale(theme::CONTENT_PADDING.l) - form.scale(theme::CONTENT_PADDING.r)
            + form.scale(theme::COMPARE_LEGEND_GAP);
    form.with_tree(|t| {
        let mut x = 0;
        for id in (0..5).map(|i| LEGEND + i) {
            let Some(item) = t.find(id) else {
                return;
            };
            let w = rescale(item.bounds.w) + item.margin.horizontal();
            if x > 0 && x + w > width {
                x = 0;
            }
            x += w;
        }
        let Some(label) = t.find_mut(SHARED_LIST) else {
            return;
        };
        let w = rescale(label.bounds.w) + label.margin.r;
        label.margin.l = if label.bounds.w > 0 && x + w <= width {
            width - x - w
        } else {
            0
        };
    });
}

fn sync_filters(form: &Form, table: &table::Table) {
    for (id, on) in FILTERS
        .into_iter()
        .zip(table.filters)
        .chain([(ALL, table.all)])
    {
        form.set_checked(id, on);
        form.set_button_fore(id, Some(if on { theme::TEXT } else { theme::SECONDARY }));
    }
}

fn save(owner: HWND, text: &str) -> win::Result<()> {
    let exe = std::env::current_exe()
        .map_err(|e| win::Error::msg("Locate executable folder", e.to_string()))?;
    let folder = exe
        .parent()
        .ok_or_else(|| win::Error::msg("Locate executable folder", "no parent"))?;
    if let Some(path) = win::dialog::save_compare(owner, folder)? {
        std::fs::write(path, text)
            .map_err(|e| win::Error::msg("Save comparison", e.to_string()))?;
    }
    Ok(())
}

fn parts(
    before: &Path,
    after: &Path,
    table: Rc<RefCell<table::Table>>,
    live: bool,
) -> (FormSpec, Vec<Node>) {
    let mut spec = FormSpec::new(
        TITLE,
        WindowSize::Outer {
            size: theme::COMPARE_SIZE,
            scaled: true,
        },
    );
    spec.min = Some(theme::COMPARE_MIN_SIZE);
    spec.find_keys = true;
    let mut names = Vec::new();
    for (row, caption, path, label, name) in [
        (0, "Before", before, BEFORE_LABEL, BEFORE_NAME),
        (1, "After", after, AFTER_LABEL, AFTER_NAME),
    ] {
        let mut caption = LabelSpec::new(caption, theme::SECTION_META_FONT, theme::SECONDARY);
        caption.compare = Some(controls::CompareLabel::Text);
        names.push(
            Node::leaf(label, Ctl::Label(caption))
                .fill()
                .margin(theme::NO_PAD)
                .cell(0, row),
        );
        names.push(
            Node::leaf(
                name,
                Ctl::Label(
                    LabelSpec::new(
                        &path
                            .file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy(),
                        theme::BODY_FONT,
                        theme::TEXT,
                    )
                    .ellipsis(),
                ),
            )
            .fill()
            .margin(theme::NO_PAD)
            .cell(1, row),
        );
    }
    let names = Node::table(
        vec![
            Track::Absolute(theme::COMPARE_LABEL_WIDTH),
            Track::Percent(100.0),
        ],
        vec![Track::Absolute(theme::COMPARE_FILE_HEIGHT); 2],
        names,
    )
    .fill()
    .margin(theme::NO_PAD)
    .cell(0, 0);
    let actions = [
        (OLD_COPIES, "Old copies", theme::glyph::SEARCH),
        (COPY, "Copy", theme::glyph::COPY),
        (SAVE, "Save as .txt", theme::glyph::SAVE),
    ]
    .into_iter()
    .filter(|(id, _, _)| live || *id != OLD_COPIES)
    .map(|(id, text, icon)| {
        let mut button = ButtonSpec::outline(text).icon(icon);
        button.single_line = true;
        Node::leaf(id, Ctl::Button(button))
            .auto_size()
            .min(theme::COPY_BUTTON_SIZE)
            .padding(Pad {
                l: theme::COMPARE_TEXT_GAP,
                r: theme::COMPARE_TEXT_GAP,
                ..theme::NO_PAD
            })
            .margin(Pad {
                l: theme::COMPARE_GAP,
                ..theme::NO_PAD
            })
    })
    .collect();
    let actions = Node::flow(FlowDir::LeftToRight, false, actions)
        .auto_size()
        .anchor(Anchor::NONE)
        .margin(theme::NO_PAD)
        .cell(1, 0);
    let files = Node::table(
        vec![Track::Percent(100.0), Track::AutoSize],
        vec![Track::Absolute(2 * theme::COMPARE_FILE_HEIGHT)],
        vec![names, actions],
    )
    .fill()
    .margin(theme::NO_PAD)
    .cell(0, 0);
    let model = table.borrow();
    let counts = model.counts;
    let verdicts = model.verdicts();
    let extras = model.extras;
    let verdict_text = text::verdict(&model);
    let mut verdict = LabelSpec::new(&verdict_text, theme::BUTTON_FONT, theme::TEXT);
    verdict.compare = Some(controls::CompareLabel::Verdict(counts, model.verdicts()));
    let verdict = Node::leaf(SUMMARY, Ctl::Label(verdict))
        .fill()
        .margin(theme::NO_PAD)
        .cell(0, 2);
    let shared_list = model.shared_list.clone();
    let captions = [
        if verdicts {
            (
                CHANGED,
                format!("Changed {}", counts[1]),
                Some((theme::SUCCESS, false)),
            )
        } else {
            (
                CHANGED,
                format!("{} {}", text::TEXT_CHANGED, model.text_changes()),
                Some((theme::SECONDARY, false)),
            )
        },
        (
            UNCHANGED,
            if verdicts {
                format!("Unchanged {}", counts[0])
            } else {
                "Unchanged".to_owned()
            },
            Some((theme::DANGER, false)),
        ),
        (
            SAFE,
            if verdicts {
                format!("Safe (not unique) {}", extras[0])
            } else {
                "Safe (not unique)".to_owned()
            },
            Some((theme::COMPARE_SAFE, true)),
        ),
        (
            DEVICES,
            format!("Devices +{} −{} ↔{}", extras[1], extras[2], extras[3]),
            Some((theme::INFO, false)),
        ),
        (ALL, "All".to_owned(), None),
    ];
    drop(model);
    let chips = captions
        .into_iter()
        .map(|(id, text, dot)| {
            let mut button = ButtonSpec::outline(&text).toggle();
            button.single_line = true;
            button.compare_chip = Some(dot);
            Node::leaf(id, Ctl::Button(button))
                .auto_size()
                .min(Size {
                    w: 0,
                    h: theme::COMPARE_FILTER_HEIGHT,
                })
                .padding(Pad {
                    l: theme::COMPARE_TEXT_GAP,
                    r: theme::COMPARE_TEXT_GAP,
                    ..theme::NO_PAD
                })
                .margin(Pad {
                    r: theme::COMPARE_GAP,
                    b: theme::COMPARE_GAP,
                    ..theme::NO_PAD
                })
        })
        .collect();
    let chips = Node::flow(FlowDir::LeftToRight, true, chips)
        .fill()
        .auto_size()
        .margin(theme::NO_PAD)
        .cell(0, 4);
    // Flow's bottom margin supplies the card's bottom 8 px, including wrapped rows.
    let header = Node::table(
        vec![Track::Percent(100.0)],
        vec![
            Track::Absolute(2 * theme::COMPARE_FILE_HEIGHT),
            Track::Absolute(theme::COMPARE_GAP),
            Track::Absolute(theme::COMPARE_FILE_HEIGHT),
            Track::Absolute(theme::COMPARE_GAP),
            Track::AutoSize,
        ],
        vec![files, verdict, chips],
    )
    .fill()
    .auto_size()
    .card(theme::HEADER_RADIUS)
    .back(theme::CARD)
    .padding(theme::COMPARE_HEADER_PADDING)
    .margin(theme::HEADER_MARGIN)
    .cell(0, 0);
    let well = Node::leaf(TEXT, Ctl::Table(table))
        .fill()
        .margin(theme::NO_PAD)
        .cell(0, 1);
    let mut legend: Vec<Node> = [
        ("changed ID: spoof worked", theme::SUCCESS, false),
        ("unchanged unique ID: still the same", theme::DANGER, false),
        ("weak: easy to match, low risk alone", theme::WARNING, false),
        (
            "safe: not unique, fine if it stays",
            theme::COMPARE_SAFE,
            true,
        ),
        ("added / removed / moved device", theme::INFO, false),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (text, color, hollow))| {
        let mut label = LabelSpec::new(text, theme::SMALL_FONT, theme::FAINT);
        label.compare = Some(controls::CompareLabel::Legend(color, hollow));
        Node::leaf(LEGEND + i as u16, Ctl::Label(label))
            .auto_size()
            .min(Size {
                w: 0,
                h: theme::COMPARE_ROW_HEIGHT,
            })
            .margin(Pad {
                r: theme::COMPARE_LEGEND_GAP,
                ..theme::NO_PAD
            })
    })
    .collect();
    let mut source = LabelSpec::new(&shared_list, theme::SMALL_FONT, theme::FAINT);
    source.compare = Some(controls::CompareLabel::Text);
    legend.push(
        Node::leaf(SHARED_LIST, Ctl::Label(source))
            .auto_size()
            .min(Size {
                w: 0,
                h: theme::COMPARE_ROW_HEIGHT,
            })
            .margin(Pad {
                r: theme::COMPARE_LEGEND_GAP,
                ..theme::NO_PAD
            }),
    );
    let legend = Node::flow(FlowDir::LeftToRight, true, legend)
        .fill()
        .auto_size()
        .margin(Pad {
            t: theme::COMPARE_GAP,
            r: -theme::COMPARE_LEGEND_GAP,
            ..theme::NO_PAD
        })
        .cell(0, 2);
    let panel = Node::table(
        vec![Track::Percent(100.0)],
        vec![Track::AutoSize, Track::Percent(100.0), Track::AutoSize],
        vec![header, well, legend],
    )
    .fill()
    .padding(theme::CONTENT_PADDING)
    .margin(theme::NO_PAD);
    (spec, vec![panel])
}
