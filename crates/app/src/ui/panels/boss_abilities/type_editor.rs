//! The expanded entry of an ability type: header (chevron, name field, remove), the type
//! fields, the instance list (phase-grouped from two phases on) and the add-placement form.

use std::{collections::HashMap, rc::Rc};

use gpui::{
    div, prelude::*, px, App, BoxShadow, Context, Entity, Focusable as _, FontWeight, IntoElement,
    Render, Subscription, Window,
};
use gpui_component::input::InputEvent;

use ffxiv_timeline_core::{
    domain::{
        tank_buster::tank_buster_tag,
        types::{
            BossAbilityType, DamageType, TankBuster, TargetPattern, MAX_DESC_LEN, MAX_NAME_LEN,
        },
    },
    logic::{
        ability_color::ability_text_color,
        boss_panel::{
            base_damage_for_update, base_damage_valid, description_edit, group_by_phase,
            grouped_by_phase, instances_by_type, name_edit, tank_hits_valid, tank_spacing_valid,
            NameEdit, DAMAGE_TYPES, NAME_REQUIRED, TANK_BUSTER_PATTERNS, TANK_BUSTER_TANKS,
            TARGET_PATTERNS, YES_NO,
        },
    },
    state::timeline_store::BossTypePatch,
    util::{truncate_utf16, utf16_len},
};

use super::{
    add_placement::AddPlacementForm,
    form_error,
    instance_row::InstanceRow,
    plain::{PlainLook, PlainTextarea, TextareaEvent},
    scroll::SidebarScroll,
    select::{SelectChanged, SelectField, SelectLook},
};
use crate::{
    app::state::AppState,
    ui::{
        buttons::ButtonKind,
        controls::{AppButton, ButtonLook},
        fields::{DraftEvent, FieldLook, NumberField, TextField},
        shared::observe_state,
        text::letter_spaced_upper,
        theme::{self, rgb_hex},
    },
};

/// Fired by the chevron.
pub type ToggleCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// The fields only a tank buster has.
struct TankFields {
    tanks: Entity<SelectField>,
    hits: Entity<NumberField>,
    spacing: Entity<NumberField>,
}

pub struct TypeEditor {
    state: Entity<AppState>,
    tank: Option<TankFields>,
    type_id: String,
    scroll: Rc<SidebarScroll>,
    on_toggle: ToggleCallback,
    name: Entity<TextField>,
    /// The rejection message of the name field.
    name_error: Option<String>,
    base_damage: Entity<NumberField>,
    damage_type: Entity<SelectField>,
    pattern: Entity<SelectField>,
    targetable: Entity<SelectField>,
    description: Entity<PlainTextarea>,
    /// The description the textarea was last synced to.
    synced_description: String,
    rows: HashMap<String, Entity<InstanceRow>>,
    add: Entity<AddPlacementForm>,
    _subs: Vec<Subscription>,
}

fn damage_type_index(d: DamageType) -> usize {
    DAMAGE_TYPES.iter().position(|x| *x == d).unwrap_or(0)
}

/// The Pattern select's options: a tank buster is never raidwide.
fn patterns(tank_buster: bool) -> &'static [TargetPattern] {
    if tank_buster {
        &TANK_BUSTER_PATTERNS
    } else {
        &TARGET_PATTERNS
    }
}

fn pattern_index(p: TargetPattern, tank_buster: bool) -> usize {
    patterns(tank_buster)
        .iter()
        .position(|x| *x == p)
        .unwrap_or(0)
}

impl TypeEditor {
    pub fn new(
        ty: &BossAbilityType,
        scroll: Rc<SidebarScroll>,
        on_toggle: ToggleCallback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (state, state_sub) = observe_state(cx);
        let type_id = ty.id.clone();
        let mut subs = vec![state_sub];

        let name =
            cx.new(|cx| TextField::new_text(ty.name.clone(), FieldLook::TypeName, window, cx));
        subs.push(
            cx.subscribe_in(&name, window, |this, _, ev: &DraftEvent<String>, _, cx| {
                if let DraftEvent::Commit(draft) = ev {
                    this.commit_name(draft, cx);
                }
            }),
        );
        // The length limit, the error clearing on typing and the blur of an unchanged draft all
        // watch the kit input beneath the field.
        let name_input = name.read(cx).input().clone();
        subs.push(cx.subscribe_in(
            &name_input,
            window,
            |this, input, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    if utf16_len(&text) > MAX_NAME_LEN {
                        let clipped = truncate_utf16(&text, MAX_NAME_LEN).to_string();
                        input.update(cx, |s, cx| s.set_value(clipped, window, cx));
                    }
                    // Typing (not a programmatic revert) clears the error.
                    if input.read(cx).focus_handle(cx).is_focused(window)
                        && this.name_error.take().is_some()
                    {
                        cx.notify();
                    }
                }
                InputEvent::Blur => {
                    let text = input.read(cx).value().to_string();
                    let current = this.current_name(cx);
                    if current.as_deref() == Some(ffxiv_timeline_core::util::trim_whitespace(&text))
                        && this.name_error.take().is_some()
                    {
                        cx.notify();
                    }
                }
                _ => {}
            },
        ));

        let base_damage = cx.new(|cx| {
            NumberField::new_number(ty.base_damage, None, FieldLook::TypeField, window, cx)
                .validate(|n| base_damage_valid(*n))
        });
        subs.push(cx.subscribe_in(
            &base_damage,
            window,
            |this, _, ev: &DraftEvent<f64>, _, cx| {
                if let DraftEvent::Commit(n) = ev {
                    let value = base_damage_for_update(*n);
                    this.update_type(
                        BossTypePatch {
                            base_damage: Some(value),
                            ..Default::default()
                        },
                        cx,
                    )
                    .ok();
                }
            },
        ));

        let damage_labels: Vec<&str> = DAMAGE_TYPES.iter().map(|d| d.as_str()).collect();
        let damage_type = cx.new(|cx| {
            SelectField::new(
                &damage_labels,
                damage_type_index(ty.damage_type),
                SelectLook::TypeField,
                cx,
            )
        });
        subs.push(
            cx.subscribe(&damage_type, |this, _, ev: &SelectChanged, cx| {
                if let Some(d) = DAMAGE_TYPES.get(ev.0) {
                    this.update_type(
                        BossTypePatch {
                            damage_type: Some(*d),
                            ..Default::default()
                        },
                        cx,
                    )
                    .ok();
                }
            }),
        );
        let is_buster = ty.tank_buster.is_some();
        let pattern_labels: Vec<&str> = patterns(is_buster).iter().map(|p| p.as_str()).collect();
        let pattern = cx.new(|cx| {
            SelectField::new(
                &pattern_labels,
                pattern_index(ty.target_pattern, is_buster),
                SelectLook::TypeField,
                cx,
            )
        });
        subs.push(
            cx.subscribe(&pattern, move |this, _, ev: &SelectChanged, cx| {
                if let Some(p) = patterns(is_buster).get(ev.0) {
                    this.update_type(
                        BossTypePatch {
                            target_pattern: Some(*p),
                            ..Default::default()
                        },
                        cx,
                    )
                    .ok();
                }
            }),
        );
        let tank = ty.tank_buster.map(|tb| {
            let tanks = cx.new(|cx| {
                SelectField::new(
                    &TANK_BUSTER_TANKS,
                    usize::from(!tb.all_tanks),
                    SelectLook::TypeField,
                    cx,
                )
            });
            subs.push(cx.subscribe(&tanks, |this, _, ev: &SelectChanged, cx| {
                this.update_tank_buster(|tb| tb.all_tanks = ev.0 == 0, cx);
            }));
            let hits = cx.new(|cx| {
                NumberField::new_number(f64::from(tb.hits), None, FieldLook::TypeField, window, cx)
                    .validate(|n| tank_hits_valid(*n))
            });
            subs.push(
                cx.subscribe_in(&hits, window, |this, _, ev: &DraftEvent<f64>, _, cx| {
                    if let DraftEvent::Commit(n) = ev {
                        this.update_tank_buster(|tb| tb.hits = *n as u8, cx);
                    }
                }),
            );
            let spacing = cx.new(|cx| {
                NumberField::new_number(tb.hit_spacing_sec, None, FieldLook::TypeField, window, cx)
                    .validate(|n| tank_spacing_valid(*n))
            });
            subs.push(
                cx.subscribe_in(&spacing, window, |this, _, ev: &DraftEvent<f64>, _, cx| {
                    if let DraftEvent::Commit(n) = ev {
                        this.update_tank_buster(|tb| tb.hit_spacing_sec = *n, cx);
                    }
                }),
            );
            TankFields {
                tanks,
                hits,
                spacing,
            }
        });
        let targetable = cx.new(|cx| {
            SelectField::new(
                &YES_NO,
                usize::from(!ty.boss_targetable),
                SelectLook::TypeField,
                cx,
            )
        });
        subs.push(
            cx.subscribe(&targetable, |this, _, ev: &SelectChanged, cx| {
                this.update_type(
                    BossTypePatch {
                        boss_targetable: Some(ev.0 == 0),
                        ..Default::default()
                    },
                    cx,
                )
                .ok();
            }),
        );

        let synced_description = ty.description.clone().unwrap_or_default();
        let description = cx.new(|cx| {
            PlainTextarea::new(PlainLook::TypeTextarea, &synced_description, window, cx)
                .max_len(MAX_DESC_LEN)
        });
        subs.push(
            cx.subscribe(&description, |this, _, _: &TextareaEvent, cx| {
                this.commit_description(cx);
            }),
        );

        let add = {
            let id = type_id.clone();
            cx.new(|cx| AddPlacementForm::new(id, window, cx))
        };

        Self {
            state,
            tank,
            type_id,
            scroll,
            on_toggle,
            name,
            name_error: None,
            base_damage,
            damage_type,
            pattern,
            targetable,
            description,
            synced_description,
            rows: HashMap::new(),
            add,
            _subs: subs,
        }
    }

    fn current_name(&self, cx: &App) -> Option<String> {
        self.state.read(cx).timeline().and_then(|t| {
            t.boss_ability_types
                .iter()
                .find(|ty| ty.id == self.type_id)
                .map(|ty| ty.name.clone())
        })
    }

    /// Changes the type's tank-buster settings with `change` (the store clamps them).
    fn update_tank_buster(&mut self, change: impl FnOnce(&mut TankBuster), cx: &mut Context<Self>) {
        let Some(mut tb) = self.state.read(cx).timeline().and_then(|t| {
            t.boss_ability_types
                .iter()
                .find(|ty| ty.id == self.type_id)
                .and_then(|ty| ty.tank_buster)
        }) else {
            return;
        };
        change(&mut tb);
        self.update_type(
            BossTypePatch {
                tank_buster: Some(tb),
                ..Default::default()
            },
            cx,
        )
        .ok();
    }

    /// Applies `patch` to this type; a rejected name is reported by the caller.
    fn update_type(
        &mut self,
        patch: BossTypePatch,
        cx: &mut Context<Self>,
    ) -> Result<(), ffxiv_timeline_core::state::timeline_store::StoreError> {
        let id = self.type_id.clone();
        self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| store.update_boss_ability_type(&id, patch))
        })
    }

    /// Commits the edited name, or records why it was rejected.
    fn commit_name(&mut self, draft: &str, cx: &mut Context<Self>) {
        let Some(current) = self.current_name(cx) else {
            return;
        };
        match name_edit(draft, &current) {
            NameEdit::Unchanged => self.name_error = None,
            NameEdit::Empty => self.name_error = Some(NAME_REQUIRED.to_string()),
            NameEdit::Update(name) => {
                let result = self.update_type(
                    BossTypePatch {
                        name: Some(name),
                        ..Default::default()
                    },
                    cx,
                );
                self.name_error = result.err().map(|e| e.to_string());
            }
        }
        cx.notify();
    }

    /// Commits the description when the textarea loses focus.
    fn commit_description(&mut self, cx: &mut Context<Self>) {
        let Some(timeline) = self.state.read(cx).timeline() else {
            return;
        };
        let Some(ty) = timeline
            .boss_ability_types
            .iter()
            .find(|t| t.id == self.type_id)
        else {
            return;
        };
        let draft = self.description.read(cx).text(cx);
        if let Some(text) = description_edit(&draft, ty.description.as_deref()) {
            self.update_type(
                BossTypePatch {
                    description: Some(text),
                    ..Default::default()
                },
                cx,
            )
            .ok();
        }
    }

    fn remove(&self, cx: &mut Context<Self>) {
        let id = self.type_id.clone();
        self.state.update(cx, |s, cx| {
            s.edit(cx, |store, _| store.remove_boss_ability_type(&id));
        });
    }
}

/// A field row: the caption over the control.
fn field(window: &Window, caption: &str, control: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(theme::rem(0.15))
        .text_size(theme::rem(0.72))
        .child(
            div()
                .text_size(theme::rem(0.62))
                .line_height(theme::line_height(0.0, 0.62))
                .text_color(rgb_hex(theme::TEXT_SUBTLE))
                .child(letter_spaced_upper(
                    window,
                    caption,
                    0.04,
                    0.62,
                    FontWeight::NORMAL,
                )),
        )
        .child(control)
}

/// Says when the hit fields take effect.
pub(super) fn placement_hint() -> impl IntoElement {
    div()
        .text_size(theme::rem(0.68))
        .line_height(theme::line_height(0.0, 0.68))
        .text_color(rgb_hex(theme::TEXT_MUTED))
        .child("Hits and spacing apply when a placement is added.")
}

/// A list of instance rows.
fn instance_list(rows: Vec<Entity<InstanceRow>>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::rem(0.2))
        .pt(theme::rem(0.4))
        .border_t_1()
        .border_color(rgb_hex(theme::BORDER))
        .children(rows)
}

impl Render for TypeEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(timeline) = self.state.read(cx).timeline() else {
            return div().into_any_element();
        };
        let Some(ty) = timeline
            .boss_ability_types
            .iter()
            .find(|t| t.id == self.type_id)
            .cloned()
        else {
            return div().into_any_element();
        };

        // The fields follow the document.
        let colors = self.state.read(cx).ability_colors();
        let name_color = ability_text_color(
            ty.damage_type,
            ty.target_pattern,
            colors.surfaced_scheme,
            colors,
        )
        .and_then(theme::parse_hex_color)
        .map(theme::readable_text);
        if self.name.read(cx).value() != &ty.name {
            let value = ty.name.clone();
            self.name.update(cx, |f, cx| f.set_value(value, window, cx));
        }
        self.name
            .update(cx, |f, cx| f.set_text_color(name_color, cx));
        if *self.base_damage.read(cx).value() != ty.base_damage {
            let value = ty.base_damage;
            self.base_damage
                .update(cx, |f, cx| f.set_value(value, window, cx));
        }
        self.damage_type.update(cx, |s, cx| {
            s.set_selected(damage_type_index(ty.damage_type), cx)
        });
        self.pattern.update(cx, |s, cx| {
            s.set_selected(
                pattern_index(ty.target_pattern, ty.tank_buster.is_some()),
                cx,
            )
        });
        if let (Some(tank), Some(tb)) = (&self.tank, ty.tank_buster) {
            tank.tanks
                .update(cx, |s, cx| s.set_selected(usize::from(!tb.all_tanks), cx));
            if *tank.hits.read(cx).value() != f64::from(tb.hits) {
                tank.hits
                    .update(cx, |f, cx| f.set_value(f64::from(tb.hits), window, cx));
            }
            if *tank.spacing.read(cx).value() != tb.hit_spacing_sec {
                tank.spacing
                    .update(cx, |f, cx| f.set_value(tb.hit_spacing_sec, window, cx));
            }
        }
        self.targetable.update(cx, |s, cx| {
            s.set_selected(usize::from(!ty.boss_targetable), cx)
        });
        let doc_description = ty.description.clone().unwrap_or_default();
        if doc_description != self.synced_description {
            self.synced_description = doc_description.clone();
            self.description
                .update(cx, |t, cx| t.set_text(&doc_description, window, cx));
        }

        // Instance rows.
        let mine: Vec<_> = timeline
            .boss_ability_instances
            .iter()
            .filter(|i| i.type_id == ty.id)
            .cloned()
            .collect();
        let sorted = instances_by_type(&mine).remove(&ty.id).unwrap_or_default();
        self.rows.retain(|id, _| sorted.iter().any(|i| &i.id == id));
        for inst in &sorted {
            if !self.rows.contains_key(&inst.id) {
                let id = inst.id.clone();
                let scroll = self.scroll.clone();
                let row = cx.new(|cx| InstanceRow::new(id, scroll, window, cx));
                self.rows.insert(inst.id.clone(), row);
            }
        }
        let list = if sorted.is_empty() {
            None
        } else if grouped_by_phase(timeline.phases.len()) {
            let mut groups = div().flex().flex_col().gap(theme::rem(0.4));
            for group in group_by_phase(&sorted, &timeline.phases) {
                let rows: Vec<_> = group
                    .instances
                    .iter()
                    .filter_map(|i| self.rows.get(&i.id).cloned())
                    .collect();
                for row in &rows {
                    row.update(cx, |r, cx| r.set_phase_ordinal(Some(group.ordinal), cx));
                }
                groups = groups.child(
                    div()
                        .child(
                            div()
                                .px(theme::rem(0.25))
                                .py(theme::rem(0.15))
                                .border_b_1()
                                .border_color(rgb_hex(theme::BORDER_PHASE_GROUP))
                                .text_size(theme::rem(0.7))
                                .line_height(theme::line_height(0.0, 0.7))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb_hex(theme::TEXT_LINK))
                                .child(letter_spaced_upper(
                                    window,
                                    group.header(),
                                    0.04,
                                    0.7,
                                    FontWeight::SEMIBOLD,
                                )),
                        )
                        .child(instance_list(rows)),
                );
            }
            Some(groups.into_any_element())
        } else {
            let rows: Vec<_> = sorted
                .iter()
                .filter_map(|i| self.rows.get(&i.id).cloned())
                .collect();
            for row in &rows {
                row.update(cx, |r, cx| r.set_phase_ordinal(None, cx));
            }
            Some(instance_list(rows).into_any_element())
        };

        let toggle = self.on_toggle.clone();
        let this = cx.weak_entity();
        let chevron = div().flex_none().child(
            AppButton::new(
                "boss-type-chevron",
                ButtonLook::Kind(ButtonKind::BossTypeChevron),
            )
            .label("\u{25be}")
            .on_click(move |_, window, cx| toggle(window, cx)),
        );
        let remove = {
            let this = this.clone();
            AppButton::new(
                "boss-type-remove",
                ButtonLook::Kind(ButtonKind::RemoveGlyph),
            )
            .label("\u{00d7}")
            .tooltip("Delete type (also removes its instances)")
            .on_click(move |_, _, cx| {
                this.update(cx, |editor, cx| editor.remove(cx)).ok();
            })
        };
        let summary = tank_buster_tag(&ty).map(|text| {
            div()
                .text_size(theme::rem(0.68))
                .line_height(theme::line_height(0.0, 0.68))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb_hex(theme::TANK_BUSTER))
                .child(text)
        });
        let name_field = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(theme::rem(0.2))
            .child(self.name.clone())
            .children(self.name_error.clone().map(form_error))
            .children(summary);
        let header = div()
            .flex()
            .items_start()
            .gap(theme::rem(0.3))
            .child(chevron)
            .child(name_field)
            .child(remove);

        let mut fields = div()
            .flex()
            .flex_col()
            .gap(theme::rem(0.35))
            .child(field(window, "Base damage", self.base_damage.clone()))
            .child(field(window, "Damage type", self.damage_type.clone()))
            .child(field(window, "Pattern", self.pattern.clone()));
        if let Some(tank) = &self.tank {
            fields = fields
                .child(field(window, "Hits on", tank.tanks.clone()))
                .child(field(window, "Hits per placement", tank.hits.clone()))
                .child(field(window, "Seconds between hits", tank.spacing.clone()))
                .child(placement_hint());
        }
        let fields = fields
            .child(field(window, "Boss targetable", self.targetable.clone()))
            .child(field(window, "Description", self.description.clone()));

        let stripe = BoxShadow {
            color: rgb_hex(if ty.tank_buster.is_some() {
                theme::TANK_BUSTER
            } else {
                theme::SELECTION
            }),
            // Painted under the 1px border: 4px leaves the 3px stripe inside it.
            offset: gpui::point(px(4.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: true,
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::rem(0.45))
            .p(theme::rem(0.5))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb_hex(theme::BORDER_BUTTON))
            .bg(rgb_hex(theme::BG_BUTTON))
            .shadow(vec![stripe])
            .child(header)
            .child(fields)
            .children(list)
            .child(self.add.clone())
            .into_any_element()
    }
}
