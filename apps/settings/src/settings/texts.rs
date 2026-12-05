//! EvolutionX's text settings (ExpressiveDialogs.showTextInputDialog): a
//! title, a line saying what to type, a field holding the current text,
//! and Cancel beside the button that keeps it. The custom carrier label
//! may be left empty (the real label comes back); a custom date format
//! may not. Its date format list shows each format as today's date in the
//! date style's case, as Evolver's parseClockDateFormats does, and ends at
//! Custom, which asks for a pattern.

use std::rc::Rc;

use gpui::{Context, Focusable, SharedString, Window};
use serde_json::{Value, json};

use super::{Dialog, Settings};
use crate::catalog::{self, DATE_FORMATS, Item};
use crate::clock;

/// The carrier label row's text when none is set.
const CARRIER_UNSET: &str = "Tap to set a custom carrier label";

impl Settings {
    /// Asks for `item`'s text.
    pub(super) fn ask_text(
        &mut self,
        item: &'static Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = self
            .kept(text_path(item))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        self.text_field
            .update(cx, |input, cx| input.set_text(old, cx));
        self.show(Dialog::Text { item }, cx);
        window.focus(&self.text_field.focus_handle(cx), cx);
    }

    /// The dialog's words for `item`: title, what to type, the keeping
    /// button, and whether empty may be kept.
    pub(super) fn text_words(item: &Item) -> (&'static str, &'static str, &'static str, bool) {
        if item.key == "statusbar.customcarrier" {
            (
                "Custom carrier label",
                "Replace the carrier label with custom text. Leave empty to use the real carrier label.",
                "OK",
                true,
            )
        } else {
            // Evolver's title and message, as they are.
            (
                "Must be in DateFormat, e.g. MM/dd/yy",
                "Enter format string",
                "Save",
                false,
            )
        }
    }

    /// Keeps the typed text for the dialog's item.
    pub(super) fn submit_text(
        &mut self,
        item: &'static Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.text_field.read(cx).text().trim().to_owned();
        let (.., empty_ok) = Self::text_words(item);
        if text.is_empty() && !empty_ok {
            return;
        }
        self.dismiss(window, cx);
        let path = text_path(item);
        self.change(
            item.title,
            move |document| crate::denial::put(document, path, json!(text)),
            cx,
        );
    }

    /// The custom carrier label row's line: the label, or what to do.
    pub(super) fn carrier_shown(&self) -> SharedString {
        match self
            .kept("statusBar.customCarrierLabel")
            .and_then(Value::as_str)
        {
            Some(text) if !text.is_empty() => text.to_owned().into(),
            _ => CARRIER_UNSET.into(),
        }
    }

    /// `pattern` as today's date, in the date style's case.
    fn date_sample(&self, pattern: &str) -> String {
        let date = java_date(pattern, &clock::now());
        match catalog::find("statusbar.datestyle").and_then(|item| self.picked(item)) {
            Some(1) => date.to_lowercase(),
            Some(2) => date.to_uppercase(),
            _ => date,
        }
    }

    /// The date format row's value: the kept format as today's date.
    pub(super) fn date_shown(&self) -> SharedString {
        let pattern = self
            .kept("statusBar.dateFormat")
            .and_then(Value::as_str)
            .filter(|pattern| !pattern.is_empty())
            .unwrap_or("EEE");
        self.date_sample(pattern).into()
    }

    /// The date format list: each format as today's date, then Custom.
    pub(super) fn choose_date_format(&mut self, item: &'static Item, cx: &mut Context<Self>) {
        let mut options: Vec<SharedString> = DATE_FORMATS
            .iter()
            .map(|pattern| self.date_sample(pattern).into())
            .collect();
        options.push("Custom".into());
        let custom = DATE_FORMATS.len();
        self.show(
            Dialog::Pick {
                title: item.title.into(),
                options,
                picked: self.picked(item).unwrap_or(custom),
                pick: Rc::new(move |this, option, window, cx| {
                    if option == custom {
                        this.ask_text(item, window, cx)
                    } else {
                        this.pick_option(item, option, window, cx)
                    }
                }),
            },
            cx,
        );
    }
}

/// Where `item`'s text is kept in Denial's document.
fn text_path(item: &Item) -> &'static str {
    if item.key == "statusbar.customcarrier" {
        "statusBar.customCarrierLabel"
    } else {
        "statusBar.dateFormat"
    }
}

/// `tm` in a java.text.SimpleDateFormat `pattern`: the date and time
/// letters Android's date formats use, words in quotes, anything else as
/// it is. Names come in English, as the C locale has them.
pub fn java_date(pattern: &str, tm: &libc::tm) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut ix = 0;
    while ix < chars.len() {
        let c = chars[ix];
        if c == '\'' {
            // '' is a quote; otherwise words up to the next quote.
            if chars.get(ix + 1) == Some(&'\'') {
                out.push('\'');
                ix += 2;
                continue;
            }
            ix += 1;
            while ix < chars.len() && chars[ix] != '\'' {
                out.push(chars[ix]);
                ix += 1;
            }
            ix += 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            out.push(c);
            ix += 1;
            continue;
        }
        let run = chars[ix..].iter().take_while(|&&each| each == c).count();
        ix += run;
        let number = |value: i32| {
            if run >= 2 {
                format!("{value:0run$}")
            } else {
                value.to_string()
            }
        };
        out += &match c {
            'd' => number(tm.tm_mday),
            'M' | 'L' if run >= 4 => strftime("%B", tm),
            'M' | 'L' if run == 3 => strftime("%b", tm),
            'M' | 'L' => number(tm.tm_mon + 1),
            'y' if run == 2 => format!("{:02}", (tm.tm_year + 1900) % 100),
            'y' => (tm.tm_year + 1900).to_string(),
            'E' if run >= 4 => strftime("%A", tm),
            'E' => strftime("%a", tm),
            'H' => number(tm.tm_hour),
            'k' => number(if tm.tm_hour == 0 { 24 } else { tm.tm_hour }),
            'h' => number(if tm.tm_hour % 12 == 0 {
                12
            } else {
                tm.tm_hour % 12
            }),
            'm' => number(tm.tm_min),
            's' => number(tm.tm_sec),
            'a' => strftime("%p", tm),
            'D' => number(tm.tm_yday + 1),
            _ => String::new(),
        };
    }
    out
}

fn strftime(format: &str, tm: &libc::tm) -> String {
    let mut buffer = [0u8; 64];
    let format = std::ffi::CString::new(format).unwrap_or_default();
    // SAFETY: strftime writes at most the buffer's length into it, from a
    // valid `tm` and a NUL-terminated format.
    let written = unsafe {
        libc::strftime(
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            format.as_ptr(),
            tm,
        )
    };
    String::from_utf8_lossy(&buffer[..written]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> libc::tm {
        // SAFETY: an all-zero tm is valid; the fields are set below.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        tm.tm_year = 126;
        tm.tm_mon = 11;
        tm.tm_mday = 5;
        tm.tm_wday = 6;
        tm.tm_hour = 9;
        tm.tm_min = 7;
        tm
    }

    #[test]
    fn android_formats() {
        let tm = day();
        assert_eq!(java_date("dd/MM/yy", &tm), "05/12/26");
        assert_eq!(java_date("MMM dd, yyyy", &tm), "Dec 05, 2026");
        assert_eq!(java_date("EEEE dd/MM", &tm), "Saturday 05/12");
        assert_eq!(java_date("EEE MMMM dd", &tm), "Sat December 05");
        assert_eq!(java_date("'week' d", &tm), "week 5");
    }
}
