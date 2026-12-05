//! The inline form that creates a boss ability type, or a tank buster (a type that lands on
//! tanks only and may place several hits).

use gpui::{
    div, prelude::*, px, App, Context, ElementId, Entity, FocusHandle, Focusable as _, IntoElement,
    Render, SharedString, Subscription, Window,
};

use ffxiv_timeline_core::{
    domain::types::{TankBuster, DEFAULT_HIT_SPACING_SEC, MAX_DESC_LEN, MAX_NAME_LEN},
    logic::boss_panel::{
        base_damage_for_form, base_damage_valid, check_new_name, new_type_description,
        tank_hits_valid, tank_spacing_valid, DAMAGE_TYPES, TANK_BUSTER_PATTERNS, TANK_BUSTER_TANKS,
        TARGET_PATTERNS, YES_NO,
    },
    state::timeline_store::BossTypeInput,
};

use super::{
    form_error,
    plain::{PlainEvent, PlainInput, PlainLook, PlainTextarea},
    select::{SelectChanged, SelectField, SelectLook},
    type_editor::{placement_hint, ToggleCallback},
};
use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonKind,
        controls::{AppButton, ButtonLook},
        fields::{DraftEvent, FieldLook, NumberField},
        shared::observe_state,
        theme::{self, rgb_hex},
    },
};

/// The fields only a tank buster has.
struct TankFields {
    tanks: Entity<SelectField>,
    hits: Entity<NumberField>,
    hits_value: f64,
    spacing: Entity<NumberField>,
    spacing_value: f64,
}

pub struct NewTypeForm {
    state: Entity<AppState>,
    tank: Option<TankFields>,
    name: Entity<PlainInput>,
    base_damage: Entity<NumberField>,
    /// The committed base damage.
    base_value: f64,
    damage_type: Entity<SelectField>,
    pattern: Entity<SelectField>,
    targetable: Entity<SelectField>,
    description: Entity<PlainTextarea>,
    error: Option<String>,
    on_close: ToggleCallback,
    focused_name: bool,
    _subs: Vec<Subscription>,
}

impl NewTypeForm {
    pub fn new(
        tank_buster: bool,
        on_close: ToggleCallback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (state, state_sub) = observe_state(cx);
        let mut subs = vec![state_sub];

        let name = cx
            .new(|cx| PlainInput::new(PlainLook::FormInput, "", window, cx).max_len(MAX_NAME_LEN));
        subs.push(cx.subscribe_in(
            &name,
            window,
            |this, _, ev: &PlainEvent, window, cx| match ev {
                // Typing clears the error.
                PlainEvent::Changed => {
                    if this.error.take().is_some() {
                        cx.notify();
                    }
                }
                // Implicit form submission.
                PlainEvent::Enter => this.submit(window, cx),
                PlainEvent::Escape => {}
            },
        ));

        let base_damage = cx.new(|cx| {
            NumberField::new_number(0.0, None, FieldLook::FormField, window, cx)
                .validate(|n| base_damage_valid(*n))
        });
        subs.push(cx.subscribe_in(
            &base_damage,
            window,
            |this, field, ev: &DraftEvent<f64>, window, cx| {
                if let DraftEvent::Commit(n) = ev {
                    let value = base_damage_for_form(*n);
                    this.base_value = value;
                    field.update(cx, |f, cx| f.set_value(value, window, cx));
                }
            },
        ));

        let damage_labels: Vec<&str> = DAMAGE_TYPES.iter().map(|d| d.as_str()).collect();
        let damage_type =
            cx.new(|cx| SelectField::new(&damage_labels, 0, SelectLook::FormField, cx));
        subs.push(cx.subscribe(&damage_type, Self::on_select));
        let patterns: &[_] = if tank_buster {
            &TANK_BUSTER_PATTERNS
        } else {
            &TARGET_PATTERNS
        };
        let pattern_labels: Vec<&str> = patterns.iter().map(|p| p.as_str()).collect();
        let pattern = cx.new(|cx| SelectField::new(&pattern_labels, 0, SelectLook::FormField, cx));
        subs.push(cx.subscribe(&pattern, Self::on_select));
        let tank = tank_buster.then(|| {
            let tanks =
                cx.new(|cx| SelectField::new(&TANK_BUSTER_TANKS, 0, SelectLook::FormField, cx));
            subs.push(cx.subscribe(&tanks, Self::on_select));
            let hits = cx.new(|cx| {
                NumberField::new_number(1.0, None, FieldLook::FormField, window, cx)
                    .validate(|n| tank_hits_valid(*n))
            });
            subs.push(cx.subscribe_in(
                &hits,
                window,
                |this, field, ev: &DraftEvent<f64>, window, cx| {
                    if let (DraftEvent::Commit(n), Some(t)) = (ev, this.tank.as_mut()) {
                        t.hits_value = *n;
                        field.update(cx, |f, cx| f.set_value(*n, window, cx));
                    }
                },
            ));
            let spacing = cx.new(|cx| {
                NumberField::new_number(
                    DEFAULT_HIT_SPACING_SEC,
                    None,
                    FieldLook::FormField,
                    window,
                    cx,
                )
                .validate(|n| tank_spacing_valid(*n))
            });
            subs.push(cx.subscribe_in(
                &spacing,
                window,
                |this, field, ev: &DraftEvent<f64>, window, cx| {
                    if let (DraftEvent::Commit(n), Some(t)) = (ev, this.tank.as_mut()) {
                        t.spacing_value = *n;
                        field.update(cx, |f, cx| f.set_value(*n, window, cx));
                    }
                },
            ));
            TankFields {
                tanks,
                hits,
                hits_value: 1.0,
                spacing,
                spacing_value: DEFAULT_HIT_SPACING_SEC,
            }
        });
        let targetable = cx.new(|cx| SelectField::new(&YES_NO, 0, SelectLook::FormField, cx));
        subs.push(cx.subscribe(&targetable, Self::on_select));

        let description = cx.new(|cx| {
            PlainTextarea::new(PlainLook::FormTextarea, "", window, cx).max_len(MAX_DESC_LEN)
        });

        Self {
            state,
            tank,
            name,
            base_damage,
            base_value: 0.0,
            damage_type,
            pattern,
            targetable,
            description,
            error: None,
            on_close,
            focused_name: false,
            _subs: subs,
        }
    }

    /// The form owns the choice: apply the picked option to the select.
    fn on_select(
        &mut self,
        select: Entity<SelectField>,
        ev: &SelectChanged,
        cx: &mut Context<Self>,
    ) {
        select.update(cx, |s, cx| s.set_selected(ev.0, cx));
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.name.read(cx).text(cx);
        // The name is required: an empty one only moves the focus there.
        if raw.is_empty() {
            let handle = self.name.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
            return;
        }
        let name = match check_new_name(&raw) {
            Ok(name) => name,
            Err(message) => {
                self.error = Some(message.to_string());
                cx.notify();
                return;
            }
        };
        let index = |select: &Entity<SelectField>, cx: &App| select.read(cx).selected();
        let patterns: &[_] = if self.tank.is_some() {
            &TANK_BUSTER_PATTERNS
        } else {
            &TARGET_PATTERNS
        };
        let (Some(damage_type), Some(target_pattern)) = (
            DAMAGE_TYPES.get(index(&self.damage_type, cx)).copied(),
            patterns.get(index(&self.pattern, cx)).copied(),
        ) else {
            return;
        };
        // Out-of-range hits or spacing keep the form open; the field already shows the error.
        let tank_buster = match &self.tank {
            None => None,
            Some(t) => {
                if !tank_hits_valid(t.hits_value) || !tank_spacing_valid(t.spacing_value) {
                    return;
                }
                Some(TankBuster {
                    all_tanks: index(&t.tanks, cx) == 0,
                    hits: t.hits_value as u8,
                    hit_spacing_sec: t.spacing_value,
                })
            }
        };
        let input = BossTypeInput {
            name,
            base_damage: self.base_value,
            damage_type,
            target_pattern,
            boss_targetable: index(&self.targetable, cx) == 0,
            description: new_type_description(&self.description.read(cx).text(cx)),
            tank_buster,
        };
        let result = self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| store.add_boss_ability_type(input))
        });
        match result {
            Ok(_) => (self.on_close)(window, cx),
            Err(err) => {
                self.error = Some(err.to_string());
                cx.notify();
            }
        }
    }
}

/// A form field: the caption over the control; a click on the caption focuses the control.
fn field(
    id: impl Into<ElementId>,
    caption: &'static str,
    focus: FocusHandle,
    control: impl IntoElement,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(theme::rem(0.2))
        .text_size(theme::rem(0.8))
        .line_height(theme::line_height(0.0, 0.8))
        .child(
            div()
                .id(id)
                .text_color(rgb_hex(theme::TEXT_CAPTION))
                .on_click(move |_, window, cx| window.focus(&focus, cx))
                .child(SharedString::from(caption)),
        )
        .child(control)
}

impl Render for NewTypeForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused_name {
            self.focused_name = true;
            let handle = self.name.read(cx).focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&handle, cx));
        }
        let name_focus = self.name.read(cx).focus_handle(cx);
        let damage_focus = self.base_damage.read(cx).input().focus_handle(cx);
        let damage_type_focus = self.damage_type.read(cx).focus_handle().clone();
        let pattern_focus = self.pattern.read(cx).focus_handle().clone();
        let targetable_focus = self.targetable.read(cx).focus_handle().clone();
        let description_focus = self.description.read(cx).focus_handle(cx);

        let tank_fields = self.tank.as_ref().map(|t| {
            let tanks_focus = t.tanks.read(cx).focus_handle().clone();
            let hits_focus = t.hits.read(cx).input().focus_handle(cx);
            let spacing_focus = t.spacing.read(cx).input().focus_handle(cx);
            div()
                .flex()
                .flex_col()
                .gap(theme::rem(0.5))
                .child(field(
                    "new-type-tanks-label",
                    "Hits on",
                    tanks_focus,
                    t.tanks.clone(),
                ))
                .child(field(
                    "new-type-hits-label",
                    "Hits per placement",
                    hits_focus,
                    t.hits.clone(),
                ))
                .child(field(
                    "new-type-spacing-label",
                    "Seconds between hits",
                    spacing_focus,
                    t.spacing.clone(),
                ))
                .child(placement_hint())
        });
        let heading = self.tank.is_some().then(|| {
            div()
                .text_size(theme::rem(0.8))
                .line_height(theme::line_height(0.0, 0.8))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb_hex(theme::TEXT_TOGGLE))
                .child("New tank buster")
        });

        let close = self.on_close.clone();
        let actions = div()
            .flex()
            .justify_end()
            .items_center()
            .gap(theme::rem(0.75))
            .child(
                AppButton::new("new-type-cancel", ButtonLook::Kind(ButtonKind::LinkButton))
                    .size_rem(1.0)
                    .label("cancel")
                    .on_click(move |_, window, cx| close(window, cx)),
            )
            .child(
                AppButton::new("new-type-add", ButtonLook::Kind(ButtonKind::FormPrimary))
                    .label("Add")
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            );

        div()
            .flex()
            .flex_col()
            .gap(theme::rem(0.5))
            .p(theme::rem(0.6))
            .mb(theme::rem(0.75))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb_hex(theme::BORDER))
            .bg(rgb_hex(theme::BG_PANEL))
            .children(heading)
            .child(field(
                "new-type-name-label",
                "Name *",
                name_focus,
                self.name.clone(),
            ))
            .child(field(
                "new-type-damage-label",
                "Base damage",
                damage_focus,
                self.base_damage.clone(),
            ))
            .child(field(
                "new-type-damage-type-label",
                "Damage type",
                damage_type_focus,
                self.damage_type.clone(),
            ))
            .child(field(
                "new-type-pattern-label",
                "Target pattern",
                pattern_focus,
                self.pattern.clone(),
            ))
            .children(tank_fields)
            .child(field(
                "new-type-targetable-label",
                "Boss targetable",
                targetable_focus,
                self.targetable.clone(),
            ))
            .child(field(
                "new-type-description-label",
                "Description",
                description_focus,
                self.description.clone(),
            ))
            .children(self.error.clone().map(form_error))
            .child(actions)
    }
}
