//! Owned by WP-14: device removal confirmation dialog (`DeviceRemovalConfirmationForm.cs`).

use super::controls::{Align, ButtonSpec, Ctl, LabelSpec};
use super::layout::{Anchor, FlowDir, Node, Size, Track};
use super::msgbox::{self, Buttons, Icon};
use super::theme;
use super::window::{self, Event, FormSpec, FormStyle, WindowSize};
use std::cell::Cell;
use std::rc::Rc;
use windows::Win32::Foundation::HWND;

const MESSAGE: u16 = 1;
const WARNING: u16 = 2;
const REMOVE_AND_CLOSE: u16 = 3;
const REMOVE: u16 = 4;
const CANCEL: u16 = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfirmResult {
    RemoveAndClose,
    Remove,
    Cancel,
}

/// Confirms the device count and optional automatic close behavior.
pub fn show(owner: HWND, count: usize) -> ConfirmResult {
    // C# parity: DeviceRemovalConfirmationForm.cs:26,31. Title-bar X and Alt+F4 leave Cancel.
    let result = Rc::new(Cell::new(ConfirmResult::Cancel));
    let r = Rc::clone(&result);
    let mut spec = FormSpec::new(
        "Confirm Device Removal",
        WindowSize::Client(theme::CONFIRM_CLIENT_SIZE),
    );
    spec.min = Some(theme::CONFIRM_MIN_SIZE);
    spec.style = FormStyle::FixedDialog;
    spec.back = theme::CONFIRM_BACKGROUND;
    spec.accept = Some(REMOVE_AND_CLOSE);
    spec.cancel = Some(CANCEL);
    let shown = window::run_modal(owner, spec, tree(count), move |form, event| {
        let handled = crate::win::catch_panic(|| match event {
            Event::Resize { client, .. } => {
                // C# parity: DeviceRemovalConfirmationForm.cs:186-191. Device pixels; the
                // 220 and 40 are not DPI scaled. Set again on every resize because a DPI
                // change rescales `max` from the logical values.
                let wrap = Size {
                    w: (client.w - theme::CONFIRM_LABEL_WRAP_INSET)
                        .max(theme::CONFIRM_LABEL_WRAP_MIN),
                    h: 0,
                };
                form.with_tree(|t| {
                    for id in [MESSAGE, WARNING] {
                        if let Some(n) = t.find_mut(id) {
                            n.max = wrap;
                        }
                    }
                });
            }
            Event::Click(id) => {
                r.set(match id {
                    REMOVE_AND_CLOSE => ConfirmResult::RemoveAndClose,
                    REMOVE => ConfirmResult::Remove,
                    _ => ConfirmResult::Cancel,
                });
                form.destroy();
            }
            _ => {}
        });
        if let Err(panic) = handled {
            // Nothing was confirmed: close as No and say why.
            r.set(ConfirmResult::Cancel);
            msgbox::show(form.hwnd(), &panic, "Error", Buttons::Ok, Icon::Error);
            form.destroy();
        }
        true
    });
    if let Err(error) = shown {
        // The dialog never appeared, so nothing was confirmed.
        msgbox::show(owner, &error.to_string(), "Error", Buttons::Ok, Icon::Error);
        return ConfirmResult::Cancel;
    }
    result.get()
}

fn tree(count: usize) -> Vec<Node> {
    let wrap = Size {
        w: (theme::CONFIRM_CLIENT_SIZE.w - theme::CONFIRM_LABEL_WRAP_INSET)
            .max(theme::CONFIRM_LABEL_WRAP_MIN),
        h: 0,
    };
    let label = |id: u16, text: &str, font, fore, margin| {
        Node::leaf(
            id,
            Ctl::Label(LabelSpec::new(text, font, fore).align(Align::MiddleCenter)),
        )
        .auto_size()
        .anchor(Anchor::NONE)
        .max(wrap)
        .margin(margin)
    };
    vec![
        Node::table(
            vec![Track::Percent(100.0)],
            vec![
                Track::Percent(50.0),
                Track::AutoSize,
                Track::AutoSize,
                Track::AutoSize,
                Track::Percent(50.0),
            ],
            vec![
                label(
                    MESSAGE,
                    &format!("Remove {count} ghost devices?"),
                    theme::CONFIRM_MESSAGE_FONT,
                    theme::CONFIRM_MESSAGE_TEXT,
                    theme::CONFIRM_MESSAGE_MARGIN,
                )
                .cell(0, 1),
                label(
                    WARNING,
                    "Warning: This action cannot be undone",
                    theme::CONFIRM_WARNING_FONT,
                    theme::CONFIRM_WARNING_TEXT,
                    theme::CONFIRM_WARNING_MARGIN,
                )
                .cell(0, 2),
                // Tab order 0, 1, 2 = add order; the first tab stop gets the initial focus.
                Node::flow(
                    FlowDir::LeftToRight,
                    true,
                    vec![
                        button(REMOVE_AND_CLOSE, "Remove and close", true),
                        button(REMOVE, "Remove", false),
                        button(CANCEL, "Cancel", false),
                    ],
                )
                .auto_size()
                .anchor(Anchor::NONE)
                .margin(theme::NO_PAD)
                .cell(0, 3),
            ],
        )
        .fill()
        .padding(theme::CONFIRM_PADDING),
    ]
}

/// `CreateActionButton` (`DeviceRemovalConfirmationForm.cs:139-166`): the C# primary flag picks
/// the kit's primary kind (`Remove and close` is the accept button), the others are outline.
fn button(id: u16, text: &str, primary: bool) -> Node {
    let (spec, min_w) = if primary {
        (ButtonSpec::primary(text), theme::CONFIRM_PRIMARY_MIN_WIDTH)
    } else {
        (
            ButtonSpec::outline(text),
            theme::CONFIRM_SECONDARY_MIN_WIDTH,
        )
    };
    Node::leaf(id, Ctl::Button(spec))
        .auto_size()
        .min(Size {
            w: min_w,
            h: theme::CONFIRM_BUTTON_HEIGHT,
        })
        .padding(theme::CONFIRM_BUTTON_PADDING)
        .margin(if primary {
            theme::NO_PAD
        } else {
            theme::CONFIRM_BUTTON_MARGIN
        })
}
