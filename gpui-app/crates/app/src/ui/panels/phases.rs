//! The phases list in the left sidebar.
//!
//! Entry: `cx.new(|cx| PhasesPanel::new(window, cx))` (the left sidebar, top).
//!
//! Empty until the user adds a phase (header + "+ Add Phase" only); from two phases on one
//! row per phase: pill, name, start time, delete. Pure rules (pill text, delete title /
//! enablement, name commit) live in `logic::phases_panel`.

use std::collections::HashMap;

use gpui::{
    div, prelude::*, px, Context, Entity, FontWeight, IntoElement, Render, Subscription, Window,
};

use ffxiv_timeline_core::{
    domain::types::{Phase, MAX_NAME_LEN},
    logic::phases_panel::{delete_enabled, delete_title, name_commit, pill_text},
};

use crate::{
    app::state::{AppState, ModalKind},
    ui::{
        buttons::ButtonClass,
        controls::{ButtonLook, CssButton},
        fields::{DraftEvent, FieldLook, TextField, TimecodeField},
        shared::observe_state,
        text::{letter_spaced, letter_spaced_upper},
        theme::{self, rgb_hex},
    },
};

/// The editable fields of one phase row.
struct PhaseFields {
    name: Entity<TextField>,
    start: Entity<TimecodeField>,
    _subs: Vec<Subscription>,
}

pub struct PhasesPanel {
    state: Entity<AppState>,
    /// By phase id: a row keeps its draft across re-renders.
    rows: HashMap<String, PhaseFields>,
    _state_sub: Subscription,
}

impl PhasesPanel {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (state, sub) = observe_state(cx);
        Self {
            state,
            rows: HashMap::new(),
            _state_sub: sub,
        }
    }

    /// Renames the phase when the committed draft differs from the current name.
    fn commit_name(&mut self, phase_id: &str, draft: &str, cx: &mut Context<Self>) {
        let current = self.state.read(cx).timeline().and_then(|t| {
            t.phases
                .iter()
                .find(|p| p.id == phase_id)
                .map(|p| p.name.clone())
        });
        let Some(current) = current else {
            return;
        };
        if let Some(name) = name_commit(draft, &current) {
            self.state.update(cx, |s, cx| {
                s.edit(cx, |store, _| store.rename_phase(phase_id, &name));
            });
        }
    }

    /// Sets the phase start time; on a rejected start the field paints red and reverts.
    fn commit_start(
        &mut self,
        phase_id: &str,
        start: f64,
        field: &Entity<TimecodeField>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| store.set_phase_start_time(phase_id, start))
        });
        if result.is_err() {
            field.update(cx, |f, cx| f.reject(window, cx));
        }
    }

    fn fields_for(
        &mut self,
        phase: &Phase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<TextField>, Entity<TimecodeField>) {
        if !self.rows.contains_key(&phase.id) {
            let name = cx.new(|cx| {
                TextField::new_text(phase.name.clone(), FieldLook::PhaseName, window, cx)
                    .max_length(MAX_NAME_LEN, cx)
            });
            let start = cx.new(|cx| {
                TimecodeField::new_timecode(phase.start_time, FieldLook::PhaseStart, window, cx)
            });
            let id = phase.id.clone();
            let name_sub = cx.subscribe_in(&name, window, {
                let id = id.clone();
                move |this, _, ev: &DraftEvent<String>, _, cx| {
                    if let DraftEvent::Commit(draft) = ev {
                        this.commit_name(&id, draft, cx);
                    }
                }
            });
            let start_sub = cx.subscribe_in(&start, window, {
                move |this, field, ev: &DraftEvent<f64>, window, cx| {
                    if let DraftEvent::Commit(parsed) = ev {
                        this.commit_start(&id, *parsed, field, window, cx);
                    }
                }
            });
            self.rows.insert(
                phase.id.clone(),
                PhaseFields {
                    name,
                    start,
                    _subs: vec![name_sub, start_sub],
                },
            );
        }
        let fields = &self.rows[&phase.id];
        (fields.name.clone(), fields.start.clone())
    }
}

/// Panel title row.
fn header(window: &Window) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .pb(theme::rem(0.5))
        .border_b_1()
        .border_color(rgb_hex(theme::BORDER_PANEL_RULE))
        .child(
            div()
                .text_size(theme::rem(0.85))
                .line_height(theme::line_height(0.0, 0.85))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb_hex(theme::TEXT_LABEL))
                .child(letter_spaced_upper(
                    window,
                    "Phases",
                    0.04,
                    0.85,
                    FontWeight::BOLD,
                )),
        )
}

/// The `P{ordinal}` pill of a phase row.
fn pill(window: &Window, ordinal: usize) -> impl IntoElement {
    div()
        .flex_none()
        .px(theme::rem(0.35))
        .py(theme::rem(0.15))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(rgb_hex(theme::SELECTION_BORDER))
        .bg(rgb_hex(theme::BG_SELECTED))
        .text_color(rgb_hex(theme::TEXT_LINK))
        .text_size(theme::rem(0.7))
        .line_height(theme::line_height(0.0, 0.7))
        .font_weight(FontWeight::BOLD)
        .child(letter_spaced(
            window,
            pill_text(ordinal),
            0.04,
            0.7,
            FontWeight::BOLD,
        ))
}

impl Render for PhasesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _perf = crate::ui::perf::scope("PhasesPanel");
        let phases: Vec<Phase> = self
            .state
            .read(cx)
            .timeline()
            .map(|t| t.phases.clone())
            .unwrap_or_default();
        self.rows.retain(|id, _| phases.iter().any(|p| &p.id == id));

        let state = self.state.clone();
        let add = CssButton::new(
            "add-phase-toggle",
            ButtonLook::Class(ButtonClass::AddPhaseToggle),
        )
        .label("+ Add Phase")
        .on_click(move |_, _, cx| {
            state.update(cx, |s, cx| s.open_modal(ModalKind::AddPhase, cx));
        });

        let mut panel = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(theme::rem(0.5))
            .mb(theme::rem(1.0))
            .child(header(window));

        if !phases.is_empty() {
            let mut list = div().flex().flex_col().gap(theme::rem(0.3));
            for (idx, phase) in phases.iter().enumerate() {
                let is_first = idx == 0;
                let (name, start) = self.fields_for(phase, window, cx);
                // Follow the document when the name or start time changed elsewhere.
                if name.read(cx).value() != &phase.name {
                    let value = phase.name.clone();
                    name.update(cx, |f, cx| f.set_value(value, window, cx));
                }
                if *start.read(cx).value() != phase.start_time {
                    let value = phase.start_time;
                    start.update(cx, |f, cx| f.set_value(value, window, cx));
                }
                start.update(cx, |f, cx| f.set_read_only(is_first, cx));

                let state = self.state.clone();
                let phase_id = phase.id.clone();
                let delete = CssButton::new(
                    ("phase-row-delete", idx),
                    ButtonLook::Class(ButtonClass::PhaseRowDelete),
                )
                .label("×")
                .tooltip(delete_title(is_first))
                .disabled(!delete_enabled(is_first))
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.edit(cx, |store, _| store.delete_phase(&phase_id));
                    });
                });

                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::rem(0.4))
                        .px(theme::rem(0.4))
                        .py(theme::rem(0.3))
                        .bg(rgb_hex(theme::BG_PHASE_ROW))
                        .border_1()
                        .border_color(rgb_hex(theme::BORDER_PANEL_RULE))
                        .rounded(px(theme::RADIUS_SM))
                        .child(pill(window, idx + 1))
                        .child(div().flex_1().min_w_0().child(name))
                        .child(div().flex_none().w(px(64.)).child(start))
                        .child(delete),
                );
            }
            panel = panel.child(list);
        }
        panel.child(add)
    }
}
