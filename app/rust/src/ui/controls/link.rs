use super::*;
use windows::Win32::Graphics::Gdi::{
    GetTextExtentPoint32W, SetTextAlign, TA_BASELINE, TA_LEFT, TextOutW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// A one-line text run with one link part: `prefix` in `FAINT`, `link` in `SECONDARY`, and on
/// hover `TEXT` with an underline and the hand cursor (`DESIGN.md` 6). A click on the link part
/// opens `url` in the user's default browser, never elevated. No tab stop, no focus.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkSpec {
    pub prefix: String,
    pub link: String,
    pub url: String,
    pub font: FontSpec,
    /// The text sits on the baseline a vertically centered line of this font would have, so
    /// the run lines up with buttons of the same height.
    pub baseline: FontSpec,
}

impl LinkSpec {
    /// `SMALL_FONT`, on its own centered baseline.
    pub fn new(prefix: &str, link: &str, url: &str) -> Self {
        Self {
            prefix: prefix.to_owned(),
            link: link.to_owned(),
            url: url.to_owned(),
            font: theme::SMALL_FONT,
            baseline: theme::SMALL_FONT,
        }
    }

    /// Aligns the run with the centered text of `font` (for example `BUTTON_FONT`).
    pub fn baseline_of(mut self, font: FontSpec) -> Self {
        self.baseline = font;
        self
    }

    pub(crate) fn text(&self) -> String {
        format!("{}{}", self.prefix, self.link)
    }
}

pub const CREDIT_NAME: &str = "Lyntner";
pub const CREDIT_URL: &str = "https://github.com/Fundryi";

/// The main-window credit `by Lyntner`, on the baseline of the footer buttons.
pub fn credit_link() -> LinkSpec {
    LinkSpec::new("by ", CREDIT_NAME, CREDIT_URL).baseline_of(theme::BUTTON_FONT)
}

pub(crate) struct LinkData {
    pub(crate) spec: LinkSpec,
    pub(crate) hover: Cell<bool>,
    span: Cell<(i32, i32)>,
}

impl LinkData {
    pub(crate) fn new(spec: &LinkSpec) -> Self {
        Self {
            spec: spec.clone(),
            hover: Cell::new(false),
            span: Cell::new((0, 0)),
        }
    }
}

fn extent(hdc: HDC, text: &str) -> Size {
    let buf: Vec<u16> = text.encode_utf16().collect();
    let mut size = windows::Win32::Foundation::SIZE::default();
    // SAFETY: `buf` and `size` are valid for the call; the caller selected the font.
    let _ = unsafe { GetTextExtentPoint32W(hdc, &buf, &mut size) };
    Size {
        w: size.cx,
        h: size.cy,
    }
}

fn metrics(hdc: HDC, font: HFONT) -> TEXTMETRICW {
    let _sel = Select::new(hdc, font);
    let mut tm = TEXTMETRICW::default();
    // SAFETY: `tm` is writable; the DC has the font selected.
    let _ = unsafe { GetTextMetricsW(hdc, &mut tm) };
    tm
}

pub(crate) fn measure(spec: &LinkSpec, font: HFONT, padding: Pad) -> Size {
    let dc = ScreenDc::new();
    let _sel = Select::new(dc.0, font);
    let size = extent(dc.0, &spec.text());
    Size {
        w: size.w + padding.horizontal(),
        h: size.h + padding.vertical(),
    }
}

fn baseline(hdc: HDC, spec: &LinkSpec, font: HFONT, height: i32, dpi: u32) -> i32 {
    let own = metrics(hdc, font);
    let line = dpi::Font::new(spec.baseline, dpi)
        .map(|f| metrics(hdc, f.handle()))
        .unwrap_or(own);
    (height - line.tmHeight) / 2 + line.tmAscent
}

impl CtlState {
    pub(crate) fn paint_link(&self, data: &LinkData) {
        let paint = Paint::begin(self.hwnd);
        let hdc = paint.hdc();
        let area = client(self.hwnd);
        let face = area.deflate(self.padding.get());
        let back = self.back.get();
        let font = self.font.get();
        let spec = &data.spec;
        let hover = data.hover.get();
        buffered(hdc, area, |hdc| {
            fill(hdc, area, back);
            let y = face.y + baseline(hdc, spec, font, face.h, self.dpi.get());
            let _sel = Select::new(hdc, font);
            let prefix_w = extent(hdc, &spec.prefix).w;
            let link_w = extent(hdc, &spec.link).w;
            let x = face.x + prefix_w;
            data.span.set((x, x + link_w));
            let link_color = if hover { theme::TEXT } else { theme::SECONDARY };
            // SAFETY: Plain DC state changes and draw calls with valid buffers.
            unsafe {
                SetBkMode(hdc, TRANSPARENT);
                let old = SetTextAlign(hdc, TA_LEFT | TA_BASELINE);
                for (text, at, color) in [
                    (&spec.prefix, face.x, theme::FAINT),
                    (&spec.link, x, link_color),
                ] {
                    let buf: Vec<u16> = text.encode_utf16().collect();
                    SetTextColor(hdc, color.colorref());
                    let _ = TextOutW(hdc, at, y, &buf);
                }
                SetTextAlign(hdc, windows::Win32::Graphics::Gdi::TEXT_ALIGN_OPTIONS(old));
            }
            if hover {
                fill(
                    hdc,
                    Rect {
                        x,
                        y: y + dpi::scale(theme::LINK_UNDERLINE_OFFSET, self.dpi.get())
                            - theme::STROKE,
                        w: link_w,
                        h: theme::STROKE,
                    },
                    theme::TEXT,
                );
            }
        });
    }

    pub(crate) fn link_message(
        &self,
        data: &LinkData,
        msg: u32,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONUP, WM_NCHITTEST};
        let hwnd = self.hwnd;
        let x = i32::from((lparam.0 & 0xFFFF) as u16 as i16);
        let on_link = || {
            let (l, r) = data.span.get();
            x >= l && x < r
        };
        match msg {
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_PAINT => {
                self.paint_link(data);
                Some(LRESULT(0))
            }
            WM_NCHITTEST => Some(LRESULT(HTCLIENT as isize)),
            WM_MOUSEMOVE => {
                let inside = on_link();
                if inside != data.hover.get() {
                    data.hover.set(inside);
                    if inside {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        // SAFETY: `tme` is a valid, initialized structure for this window.
                        unsafe {
                            let _ = TrackMouseEvent(&mut tme);
                        }
                    }
                    invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                data.hover.set(false);
                invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_SETCURSOR if data.hover.get() => {
                // SAFETY: IDC_HAND is a system cursor; no ownership is transferred.
                unsafe {
                    if let Ok(cursor) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(Some(cursor));
                    }
                }
                Some(LRESULT(1))
            }
            WM_LBUTTONDOWN => Some(LRESULT(0)),
            WM_LBUTTONUP => {
                if on_link() {
                    open_url(&data.spec.url);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// The program and parameters that open `url`: an elevated process hands it to `explorer.exe`,
/// which starts the default browser as the signed-in user instead of inheriting admin rights.
pub(crate) fn launch(url: &str, elevated: bool) -> (String, String) {
    if elevated {
        ("explorer.exe".to_owned(), format!("\"{url}\""))
    } else {
        (url.to_owned(), String::new())
    }
}

/// Opens `url` in the user's default browser, never with this process's elevation.
pub fn open_url(url: &str) {
    let (file, params) = launch(url, crate::win::security::is_admin());
    let file = to_wide(&file);
    let params = to_wide(&params);
    // SAFETY: Both buffers are NUL-terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        win::record(win::Error::msg("ShellExecuteW", "could not open the link"));
    }
}

#[cfg(test)]
mod tests {
    use super::launch;

    #[test]
    fn link_launch_never_inherits_elevation() {
        let url = "https://example.com/user";
        assert_eq!(
            launch(url, true),
            (
                "explorer.exe".to_owned(),
                "\"https://example.com/user\"".to_owned()
            )
        );
        assert_eq!(launch(url, false), (url.to_owned(), String::new()));
    }
}
