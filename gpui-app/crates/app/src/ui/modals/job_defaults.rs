//! The Job HP Defaults modal, one HP input per job grouped by role.
//!
//! Entry: `cx.new(|cx| JobDefaultsModal::new(window, cx))`. The modal host creates the
//! view when the modal opens and drops it on close, so the draft is re-seeded from the
//! saved defaults on every open (Cancel discards this session's edits).

use ffxiv_timeline_core::{
    domain::{
        job_hp::{JobHpDefaults, SLOT_HP_MAX, SLOT_HP_MIN},
        types::{Job, JobOrUnset},
    },
    logic::{
        jobs_by_role::{JobGroup, JOBS_BY_ROLE},
        parse_number::parse_numeric_input,
    },
    util::{js_number_to_string, js_trim},
};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, Focusable as _, FontWeight, IntoElement,
    Render, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};

use super::form_input::{input_state, plain_input, JOB_DEFAULTS_INPUT};
use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonClass,
        controls::{ButtonLook, CssButton},
        modal::{form_actions, modal_header, Modal},
        shared::JobIcon,
        snap::snap_stack,
        text::letter_spaced_upper,
        theme::{self, rgb_hex},
    },
};

/// The exact height of one row: a 0.85rem input (18px line) with 0.3rem padding and a border.
const ROW_HEIGHT: f32 = 29.6;

/// One row's draft text per job, in `JOBS_BY_ROLE` order.
type Draft<'a> = &'a [(Job, String)];

/// Invalid only when non-blank and unparseable or out of range; blank clears the default.
fn field_invalid(raw: &str) -> bool {
    if js_trim(raw).is_empty() {
        return false;
    }
    match parse_numeric_input(raw) {
        None => true,
        Some(n) => !(SLOT_HP_MIN..=SLOT_HP_MAX).contains(&n),
    }
}

/// The draft as the sparse config map: blanks drop out, the rest parse (the store
/// clamps again at its boundary). Assumes no invalid fields.
fn normalize_draft(draft: Draft) -> JobHpDefaults {
    draft
        .iter()
        .filter(|(_, raw)| !js_trim(raw).is_empty())
        .filter_map(|(job, raw)| parse_numeric_input(raw).map(|n| (*job, n)))
        .collect()
}

fn draft_dirty(draft: Draft, defaults: &JobHpDefaults) -> bool {
    !draft.iter().any(|(_, raw)| field_invalid(raw)) && normalize_draft(draft) != *defaults
}

pub struct JobDefaultsModal {
    inputs: Vec<(Job, Entity<InputState>)>,
    focused_first: bool,
    _subs: Vec<Subscription>,
}

impl JobDefaultsModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let defaults = AppState::get(cx).read(cx).job_hp_defaults().clone();
        let mut inputs = Vec::new();
        let mut subs = Vec::new();
        for group in JOBS_BY_ROLE {
            for &job in group.jobs {
                let text = defaults
                    .get(&job)
                    .map_or(String::new(), |v| js_number_to_string(*v));
                let state = input_state(text, "\u{2014}", window, cx);
                subs.push(cx.subscribe(&state, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }));
                inputs.push((job, state));
            }
        }
        Self {
            inputs,
            focused_first: false,
            _subs: subs,
        }
    }

    fn draft(&self, cx: &gpui::App) -> Vec<(Job, String)> {
        self.inputs
            .iter()
            .map(|(job, state)| (*job, state.read(cx).value().to_string()))
            .collect()
    }

    /// Saves the defaults and, with `also_apply`, re-seeds the roster's default-derived slots;
    /// closes the modal.
    fn commit(&mut self, also_apply: bool, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        let state = AppState::get(cx);
        if !draft_dirty(&draft, state.read(cx).job_hp_defaults()) {
            return;
        }
        let map = normalize_draft(&draft);
        state.update(cx, |s, cx| {
            s.update_job_hp_defaults(cx, |store| store.set_all(&map));
            if also_apply {
                s.edit(cx, |store, ctx| {
                    store.apply_job_defaults_to_roster(ctx.job_hp_defaults)
                });
            }
            s.close_modal(cx);
        });
    }

    fn row(
        &self,
        job: Job,
        index: usize,
        height: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((_, state)) = self.inputs.iter().find(|(j, _)| *j == job) else {
            return div().into_any_element();
        };
        let invalid = field_invalid(&state.read(cx).value());
        let focus = state.focus_handle(cx);
        div()
            .id(("job-defaults-row", index))
            .flex()
            .items_center()
            .gap(theme::rem(0.4))
            .on_click(move |_, window, cx| window.focus(&focus, cx))
            .child(JobIcon::new(("job-defaults-icon", index), JobOrUnset::Job(job)).size(px(22.0)))
            .child(
                div()
                    .flex_none()
                    .w(theme::rem(2.5))
                    .text_size(theme::rem(0.8))
                    .line_height(theme::line_height(0.0, 0.8))
                    .text_color(rgb_hex(theme::TEXT_LABEL))
                    .child(job.as_str()),
            )
            .child(
                plain_input(
                    ("job-defaults-input", index),
                    state,
                    JOB_DEFAULTS_INPUT,
                    invalid,
                    window,
                    cx,
                )
                .flex_1()
                .min_w_0()
                .h(px(height)),
            )
            .into_any_element()
    }

    fn group(
        &self,
        group: &JobGroup,
        first_index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Each row is 29.59px (a 0.85rem input with 0.3rem padding and a border) under a
        // 0.25rem gap; whole-pixel rows would drift (see `snap`).
        let rows = snap_stack(&vec![ROW_HEIGHT; group.jobs.len()], 0.25 * theme::REM);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(theme::rem(0.3))
            .child(role_label(window, group.role))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .children(group.jobs.iter().zip(rows).enumerate().map(
                        |(i, (job, snapped))| {
                            div().mt(px(snapped.gap_before)).child(self.row(
                                *job,
                                first_index + i,
                                snapped.height,
                                window,
                                cx,
                            ))
                        },
                    )),
            )
            .into_any_element()
    }
}

/// A role caption: 0.7rem semibold, uppercase, letter spacing 0.05em.
fn role_label(window: &Window, role: &str) -> impl IntoElement {
    div()
        .text_size(theme::rem(0.7))
        .line_height(theme::line_height(0.0, 0.7))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb_hex(theme::TEXT_CAPTION))
        .child(letter_spaced_upper(
            window,
            role,
            0.05,
            0.7,
            FontWeight::SEMIBOLD,
        ))
}

fn note(size: f32, text: &'static str) -> impl IntoElement {
    div()
        .flex_none()
        .text_size(theme::rem(size))
        .line_height(theme::line_height(0.0, size))
        .text_color(rgb_hex(theme::TEXT_MUTED))
        .child(text)
}

impl Render for JobDefaultsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused_first {
            self.focused_first = true;
            if let Some((_, first)) = self.inputs.first() {
                let handle = first.focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&handle, cx));
            }
        }

        let dirty = draft_dirty(
            &self.draft(cx),
            AppState::get(cx).read(cx).job_hp_defaults(),
        );
        let close = |cx: &mut gpui::App| AppState::get(cx).update(cx, |s, cx| s.close_modal(cx));

        // The 2-column grid: groups pair up (Tanks | Healers, ...), a lone last group
        // leaves its partner cell empty.
        let mut index = 0;
        let cells: Vec<AnyElement> = JOBS_BY_ROLE
            .iter()
            .map(|group| {
                let cell = self.group(group, index, window, cx);
                index += group.jobs.len();
                cell
            })
            .collect();
        let mut rows = Vec::new();
        let mut cells = cells.into_iter();
        while let Some(left) = cells.next() {
            let right = cells
                .next()
                .unwrap_or_else(|| div().flex_1().min_w_0().into_any_element());
            rows.push(
                div()
                    .flex()
                    .gap(theme::rem(1.25))
                    .child(left)
                    .child(right)
                    .into_any_element(),
            );
        }

        Modal::new("job-defaults", 560.0)
            .max_height_vh(0.85)
            .on_close(move |_, cx| close(cx))
            .child(modal_header(window, "job-defaults-close", "Job HP Defaults", move |_, cx| {
                close(cx)
            }))
            .child(note(
                0.8,
                "Newly assigned slots adopt these values. Leave a field blank to use the 100k baseline.",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(theme::rem(0.75))
                    .children(rows),
            )
            .child(note(
                0.75,
                "Updates roster slots still on their default; hand-tuned and empty slots are left alone.",
            ))
            .child(form_actions(
                0.75,
                [
                    CssButton::new(
                        "job-defaults-cancel",
                        ButtonLook::Class(ButtonClass::LinkButton),
                    )
                    .label("Cancel")
                    .on_click(move |_, _, cx| close(cx))
                    .into_any_element(),
                    CssButton::new(
                        "job-defaults-save",
                        ButtonLook::Class(ButtonClass::FormPrimary),
                    )
                    .label("Save")
                    .disabled(!dirty)
                    .on_click(cx.listener(|this, _, _, cx| this.commit(false, cx)))
                    .into_any_element(),
                    CssButton::new(
                        "job-defaults-save-apply",
                        ButtonLook::Class(ButtonClass::FormPrimary),
                    )
                    .label("Save & Apply")
                    .disabled(!dirty)
                    .on_click(cx.listener(|this, _, _, cx| this.commit(true, cx)))
                    .into_any_element(),
                ],
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(entries: &[(Job, &str)]) -> Vec<(Job, String)> {
        entries.iter().map(|(j, s)| (*j, s.to_string())).collect()
    }

    #[test]
    fn blank_is_valid_and_out_of_range_or_garbage_is_not() {
        assert!(!field_invalid(""));
        assert!(!field_invalid("   "));
        assert!(!field_invalid("55,000"));
        assert!(!field_invalid("300k"));
        assert!(!field_invalid("1000"));
        assert!(!field_invalid("999000"));
        assert!(field_invalid("999"));
        assert!(field_invalid("1,000,000"));
        assert!(field_invalid("abc"));
    }

    #[test]
    fn normalize_drops_blanks_and_parses_the_rest() {
        let d = draft(&[(Job::PLD, "55,000"), (Job::WAR, ""), (Job::DRK, " 90k ")]);
        let map = normalize_draft(&d);
        assert_eq!(map.len(), 2);
        assert_eq!(map[&Job::PLD], 55_000.0);
        assert_eq!(map[&Job::DRK], 90_000.0);
    }

    #[test]
    fn dirty_needs_a_change_and_no_invalid_field() {
        let mut defaults = JobHpDefaults::new();
        defaults.insert(Job::PLD, 55_000.0);
        assert!(!draft_dirty(
            &draft(&[(Job::PLD, "55000"), (Job::WAR, "")]),
            &defaults
        ));
        assert!(!draft_dirty(&draft(&[(Job::PLD, "55,000")]), &defaults));
        assert!(draft_dirty(&draft(&[(Job::PLD, "56000")]), &defaults));
        assert!(draft_dirty(&draft(&[(Job::PLD, "")]), &defaults));
        assert!(!draft_dirty(
            &draft(&[(Job::PLD, "56000"), (Job::WAR, "5")]),
            &defaults
        ));
    }
}
