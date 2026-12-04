//! State machines for the universal draft/commit text fields (timecode and
//! number) used by every numeric / time input in the app.
//!
//! Both own: draft text, parse, blur-commit, Escape-revert, Enter-to-blur and the
//! invalid-paint signal, with two opt-in policy hooks:
//!   - `validate(parsed)`: live red-paint while the user types a complete-but-out-of-range
//!     value. Parse-failure intermediates do not paint (so `"1:"` typed toward `"1:30"` is
//!     silent). Without it, no live painting.
//!   - the commit callback may reject (by returning `Err`): rejection
//!     paints red and reverts the draft; red clears on the next keystroke.
//!
//! `validate` does NOT gate commit: callers wanting hard rejection fail the commit.
//!
//! | Constructor | What |
//! |---|---|
//! | [`FieldDraft::timecode`] | `m:ss` timecode field |
//! | [`FieldDraft::number`] | numeric field (incl. `format_display`, `on_clear`) |
//!
//! Wiring in the view: the text input shows [`FieldDraft::display`]; call
//! [`FieldDraft::sync_value`] whenever the bound `value` changes;
//! `on_focus` / `on_input` / `on_blur` / `on_escape` map to the events; Enter = blur;
//! Escape = `on_escape` then blur.

use super::parse_number::parse_numeric_input;
use super::timeline_constants::{parse_timecode, seconds_to_timecode};
use crate::util::{js_number_to_string, js_trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Timecode,
    Number,
}

/// What a blur did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlurOutcome {
    /// Read-only (timecode) / disabled (number): nothing happens (number still drops
    /// the focus flag).
    Skipped,
    /// `on_clear` was requested and the draft is blank: the caller runs its reset.
    Cleared,
    /// The draft did not parse: reverted to the value.
    Reverted,
    /// The parsed value equals the current value: no commit.
    Unchanged,
    /// The commit callback accepted the value.
    Committed,
    /// The commit callback rejected it: invalid paint + revert.
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDraft {
    kind: Kind,
    /// Current draft text.
    pub draft: String,
    /// Red paint.
    pub invalid: bool,
    /// Number field only: focus flag (drives `format_display`).
    pub focused: bool,
}

fn format_value(kind: Kind, value: f64) -> String {
    match kind {
        Kind::Timecode => seconds_to_timecode(value),
        Kind::Number => js_number_to_string(value),
    }
}

fn parse(kind: Kind, text: &str) -> Option<f64> {
    match kind {
        Kind::Timecode => parse_timecode(text),
        Kind::Number => parse_numeric_input(text),
    }
}

impl FieldDraft {
    /// `m:ss` timecode field for `value` seconds.
    pub fn timecode(value: f64) -> FieldDraft {
        FieldDraft {
            kind: Kind::Timecode,
            draft: format_value(Kind::Timecode, value),
            invalid: false,
            focused: false,
        }
    }

    /// Numeric field (`parse_numeric_input`: commas, `k` suffix, ...) for `value`.
    pub fn number(value: f64) -> FieldDraft {
        FieldDraft {
            kind: Kind::Number,
            draft: format_value(Kind::Number, value),
            invalid: false,
            focused: false,
        }
    }

    /// The bound value changed from outside (Open, undo/redo, a clamp): resync the
    /// draft and clear red. For a number field with `format_display` the blurred
    /// display reads `value` directly and the draft is NOT resynced: pass
    /// `has_format_display = true` to skip it.
    pub fn sync_value(&mut self, value: f64, has_format_display: bool) {
        if self.kind == Kind::Number && has_format_display {
            return;
        }
        self.draft = format_value(self.kind, value);
        self.invalid = false;
    }

    /// Text shown: with `format_display` a blurred number field shows the formatted
    /// value and the raw draft only while focused; otherwise always the draft.
    pub fn display(&self, value: f64, format_display: Option<&dyn Fn(f64) -> String>) -> String {
        match (self.kind, format_display) {
            (Kind::Number, Some(f)) if !self.focused => f(value),
            _ => self.draft.clone(),
        }
    }

    /// Number field focus: with `format_display`, seed the draft with the raw value
    /// (the view also selects all text so typing replaces it).
    pub fn on_focus(&mut self, value: f64, has_format_display: bool) {
        self.focused = true;
        if has_format_display {
            self.draft = js_number_to_string(value);
        }
    }

    /// Keystroke / paste: store the text; repaint red only for a complete,
    /// out-of-range value.
    pub fn on_input(&mut self, text: &str, validate: Option<&dyn Fn(f64) -> bool>) {
        self.draft = text.to_string();
        match validate {
            Some(v) => {
                self.invalid = parse(self.kind, text).is_some_and(|p| !v(p));
            }
            None => {
                if self.invalid {
                    self.invalid = false;
                }
            }
        }
    }

    /// Escape: revert the draft to the value and clear red; the view then blurs the
    /// input (a blur after this is `Unchanged`).
    pub fn on_escape(&mut self, value: f64) {
        self.draft = format_value(self.kind, value);
        self.invalid = false;
    }

    /// Blur: parse and commit. `disabled` = the field is read-only (timecode) /
    /// disabled (number). `on_clear_enabled` = the caller supports clearing (number
    /// only): a truly empty draft then reports `Cleared` instead of reverting.
    /// `commit` returns `Err` to reject.
    pub fn on_blur<E>(
        &mut self,
        value: f64,
        disabled: bool,
        on_clear_enabled: bool,
        commit: impl FnOnce(f64) -> Result<(), E>,
    ) -> BlurOutcome {
        if self.kind == Kind::Number {
            self.focused = false;
        }
        if disabled {
            return BlurOutcome::Skipped;
        }
        if self.kind == Kind::Number && on_clear_enabled && js_trim(&self.draft).is_empty() {
            self.invalid = false;
            return BlurOutcome::Cleared;
        }
        let Some(parsed) = parse(self.kind, &self.draft) else {
            self.draft = format_value(self.kind, value);
            self.invalid = false;
            return BlurOutcome::Reverted;
        };
        if parsed == value {
            self.invalid = false;
            return BlurOutcome::Unchanged;
        }
        match commit(parsed) {
            Ok(()) => {
                self.invalid = false;
                // Number fields also seed the draft with the CURRENT value: when the
                // commit clamps back to it the bound value never changes and the
                // resync wouldn't fire, leaving the rejected text showing. If the
                // value did change, `sync_value` re-syncs.
                if self.kind == Kind::Number {
                    self.draft = js_number_to_string(value);
                }
                BlurOutcome::Committed
            }
            Err(_) => {
                self.invalid = true;
                self.draft = format_value(self.kind, value);
                BlurOutcome::Rejected
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(_: f64) -> Result<(), ()> {
        Ok(())
    }

    #[test]
    fn timecode_formats_the_initial_value_and_resyncs() {
        let mut f = FieldDraft::timecode(90.0);
        assert_eq!(f.draft, "1:30");
        f.on_input("9:99", None);
        f.sync_value(120.0, false);
        assert_eq!(f.draft, "2:00");
        assert!(!f.invalid);
    }

    #[test]
    fn timecode_live_validation_ignores_parse_failures() {
        let valid = |n: f64| n <= 100.0;
        let mut f = FieldDraft::timecode(10.0);
        f.on_input("1:", Some(&valid)); // "1:" does not parse: silent
        assert!(!f.invalid);
        f.on_input("2:00", Some(&valid)); // parses, out of range
        assert!(f.invalid);
        f.on_input("0:30", Some(&valid));
        assert!(!f.invalid);
        // Without validate, typing clears a stale red.
        f.invalid = true;
        f.on_input("0:31", None);
        assert!(!f.invalid);
    }

    #[test]
    fn timecode_blur_commits_reverts_or_rejects() {
        let mut f = FieldDraft::timecode(30.0);
        f.on_input("1:00", None);
        let mut got = None;
        let out = f.on_blur(30.0, false, false, |n| {
            got = Some(n);
            Ok::<(), ()>(())
        });
        assert_eq!((out, got), (BlurOutcome::Committed, Some(60.0)));
        // Unparseable: revert silently.
        f.on_input("abc", None);
        assert_eq!(f.on_blur(30.0, false, false, ok), BlurOutcome::Reverted);
        assert_eq!(f.draft, "0:30");
        // Unchanged: no commit call.
        f.on_input("0:30", None);
        let out = f.on_blur(30.0, false, false, |_| -> Result<(), ()> {
            panic!("no commit")
        });
        assert_eq!(out, BlurOutcome::Unchanged);
        // Rejected: red + revert.
        f.on_input("5:00", None);
        let out = f.on_blur(30.0, false, false, |_| Err("phase rejected"));
        assert_eq!(out, BlurOutcome::Rejected);
        assert!(f.invalid);
        assert_eq!(f.draft, "0:30");
        // Read-only skips everything.
        f.on_input("1:00", None);
        assert_eq!(f.on_blur(30.0, true, false, ok), BlurOutcome::Skipped);
    }

    #[test]
    fn escape_reverts_and_a_following_blur_is_unchanged() {
        let mut f = FieldDraft::timecode(30.0);
        f.on_input("5:00", None);
        f.on_escape(30.0);
        assert_eq!(f.draft, "0:30");
        assert_eq!(f.on_blur(30.0, false, false, ok), BlurOutcome::Unchanged);
    }

    #[test]
    fn number_field_parses_k_suffix_and_commas() {
        let mut f = FieldDraft::number(0.0);
        f.on_input("1.5k", None);
        let mut got = None;
        let out = f.on_blur(0.0, false, false, |n| {
            got = Some(n);
            Ok::<(), ()>(())
        });
        assert_eq!((out, got), (BlurOutcome::Committed, Some(1500.0)));
        // The draft is seeded back to the CURRENT (pre-commit) value; sync follows.
        assert_eq!(f.draft, "0");
        f.sync_value(1500.0, false);
        assert_eq!(f.draft, "1500");
    }

    #[test]
    fn number_field_on_clear_and_disabled() {
        let mut f = FieldDraft::number(5.0);
        f.on_input("   ", None);
        assert_eq!(f.on_blur(5.0, false, true, ok), BlurOutcome::Cleared);
        // Without on_clear a blank draft just reverts.
        f.on_input("", None);
        assert_eq!(f.on_blur(5.0, false, false, ok), BlurOutcome::Reverted);
        assert_eq!(f.draft, "5");
        f.on_input("7", None);
        assert_eq!(f.on_blur(5.0, true, false, ok), BlurOutcome::Skipped);
        assert!(!f.focused);
    }

    #[test]
    fn number_field_format_display_shows_raw_draft_only_while_focused() {
        let fmt = |n: f64| format!("{n:.0} HP");
        let mut f = FieldDraft::number(1234.0);
        assert_eq!(f.display(1234.0, Some(&fmt)), "1234 HP");
        f.on_focus(1234.0, true);
        assert!(f.focused);
        assert_eq!(f.display(1234.0, Some(&fmt)), "1234");
        f.on_input("2k", None);
        assert_eq!(f.display(1234.0, Some(&fmt)), "2k");
        // With format_display the draft is not resynced from the value.
        f.sync_value(99.0, true);
        assert_eq!(f.draft, "2k");
        // Without format_display the draft is always visible.
        assert_eq!(f.display(1234.0, None), "2k");
    }

    #[test]
    fn number_validate_paints_only_complete_out_of_range_values() {
        let v = |n: f64| (0.0..=100.0).contains(&n);
        let mut f = FieldDraft::number(1.0);
        f.on_input("-", Some(&v));
        assert!(!f.invalid);
        f.on_input("-5", Some(&v));
        assert!(f.invalid);
        f.on_input("5", Some(&v));
        assert!(!f.invalid);
    }
}
