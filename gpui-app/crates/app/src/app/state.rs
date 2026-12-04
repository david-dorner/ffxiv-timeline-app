//! The one shared application state (`Entity<AppState>`): the timeline, its history, the
//! preferences, the ephemeral view state and the modal state, plus the hydration and
//! auto-save that glue them to disk.
//!
//! Rules:
//! * every document mutation goes through [`AppState::edit`] (or undo/redo/load/close),
//!   which records history, arms the working-file auto-save and notifies;
//! * every preference mutation goes through an `update_*` method (notifies and arms that
//!   preference's debounced save);
//! * view state, modal state and selection have their own small notifying methods.
//!
//! Fields are private on purpose: screens read through the getters and write through
//! the methods, so the gateway cannot be bypassed.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Global, Task};

use ffxiv_timeline_core::{
    domain::{
        evaluate_timeline::TimelineEvaluation,
        job_hp::JobHpDefaults,
        types::{JobOrUnset, TimelineFile},
    },
    logic::{
        js_format::to_locale_time_string,
        modal_state::{PendingUpdate, UpdateNoticeState},
        view_state::{
            AppearanceState, BossGuidesState, ChipLayoutState, ColumnWidthState,
            CoverageMarkersState, EditorViewState, RowSizeState, SimpleIconSizeState, ViewState,
            ZoomState,
        },
    },
    persistence::{
        auto_save::{
            AutoSaveStatus, AUTO_SAVE_DEBOUNCE_MS, PREFERENCE_AUTO_SAVE_DEBOUNCE_MS,
            PREFERENCE_LABELS,
        },
        hydrate::{hydrate, HydrateResult},
        storage::{
            default_app_data_dir, delete_working_timeline, read_timeline_file, save_ability_colors,
            save_declined_update_version, save_image_export_options, save_job_hp_defaults,
            save_mit_lane_layout, save_share_options, save_working_timeline,
        },
    },
    prefs::{
        ability_colors::{AbilityColorConfig, AbilityColorsStore},
        declined_update::DeclinedUpdate,
        image_export_options::{ImageExportOptions, ImageExportOptionsStore},
        job_hp_defaults::JobHpDefaultsStore,
        mit_lane_layout::{MitLaneLayout, MitLaneLayoutStore},
        share_options::{ShareOptions, ShareOptionsStore},
    },
    state::{
        evaluation::EvaluationCache,
        history::History,
        timeline_store::{SelectedInstance, TimelineStore},
    },
};

/// Which modal is open. The Update Notice is NOT here: it keeps its own
/// [`UpdateNoticeState`] and its own layer (it can be open on top of another modal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    AddPhase,
    ClearTimeline,
    JobDefaults,
    AbilityColors,
    MitLaneLayout,
    MitReference,
    Share,
    ImageExport,
    /// The Keyboard Shortcuts help page.
    HelpShortcuts,
    /// The About help page.
    HelpAbout,
}

/// What store actions need besides the store itself (the Job HP defaults are passed in).
pub struct EditContext<'a> {
    /// Pass to `set_slot_job`, `set_slot_hp`, `apply_job_defaults_to_roster`.
    pub job_hp_defaults: &'a JobHpDefaults,
}

/// Ephemeral per-viewer view state (`logic::view_state`); never persisted.
#[derive(Clone, Debug, Default)]
pub struct ViewSettings {
    /// Canvas or Simple Timeline View.
    pub editor_view: EditorViewState,
    /// Zoom level.
    pub zoom: ZoomState,
    /// Hidden roster slots (lane visibility).
    pub lanes: ViewState,
    /// Canvas icon size.
    pub row_size: RowSizeState,
    /// Simple grid column width.
    pub column_width: ColumnWidthState,
    /// Simple grid icon size.
    pub simple_icon_size: SimpleIconSizeState,
    /// Coverage markers.
    pub coverage_markers: CoverageMarkersState,
    /// Chip layout.
    pub chip_layout: ChipLayoutState,
    /// Boss guides.
    pub boss_guides: BossGuidesState,
    /// Appearance.
    pub appearance: AppearanceState,
}

/// The five auto-saved preference files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pref {
    JobHpDefaults,
    AbilityColors,
    MitLaneLayout,
    ShareOptions,
    ImageExportOptions,
}

/// Registered with `cx.set_global`; read it back with [`AppState::get`].
struct GlobalAppState(Entity<AppState>);
impl Global for GlobalAppState {}

/// "Scroll to this mit" of the conflicts panel: the canvas / Simple grid scroll
/// the mit's bar / chip into view and flash it. `generation` grows with every request, so the
/// target plays `anim::flash(.., generation, ..)` once per request (see `request_mit_jump`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MitJump {
    pub mit_id: String,
    pub generation: u64,
}

pub struct AppState {
    // ── document ────────────────────────────────────────────────────────────
    store: TimelineStore,
    history: History,
    evaluations: RefCell<EvaluationCache>,
    // ── preferences (auto-saved) ────────────────────────────────────────────
    job_hp_defaults: JobHpDefaultsStore,
    ability_colors: AbilityColorsStore,
    mit_lane_layout: MitLaneLayoutStore,
    share_options: ShareOptionsStore,
    image_export_options: ImageExportOptionsStore,
    declined_update: DeclinedUpdate,
    // ── ephemeral ───────────────────────────────────────────────────────────
    view: ViewSettings,
    modal: Option<ModalKind>,
    update_notice: UpdateNoticeState,
    popover_pickers: HashSet<EntityId>,
    mit_jump: Option<MitJump>,
    /// Grows with every `select_boss_instance` (re-selecting the same boss still counts),
    /// so the Simple grid re-fires its scroll + flash.
    boss_selection_serial: u64,
    // ── hydrate / auto-save ─────────────────────────────────────────────────
    app_data_dir: Option<PathBuf>,
    hydrated: bool,
    hydrate_error: Option<String>,
    save_status: AutoSaveStatus,
    /// Auto-save is active: hydrated and a timeline exists.
    autosave_active: bool,
    autosave_baseline: Option<Arc<TimelineFile>>,
    timeline_save: Option<Task<()>>,
    pending_timeline: Option<Arc<TimelineFile>>,
    pref_saves: HashMap<Pref, Task<()>>,
}

impl AppState {
    /// Creates the state, registers it as a global and starts hydration. Call once from
    /// `main` before opening the window.
    pub fn init(cx: &mut App) -> Entity<AppState> {
        let data_dir = std::env::var_os("FFXIV_TIMELINE_DATA_DIR")
            .map(PathBuf::from)
            .or_else(default_app_data_dir);
        let state = cx.new(|_| AppState {
            store: TimelineStore::new(),
            history: History::new(),
            evaluations: RefCell::new(EvaluationCache::new()),
            job_hp_defaults: JobHpDefaultsStore::default(),
            ability_colors: AbilityColorsStore::default(),
            mit_lane_layout: MitLaneLayoutStore::default(),
            share_options: ShareOptionsStore::default(),
            image_export_options: ImageExportOptionsStore::default(),
            declined_update: DeclinedUpdate::default(),
            view: ViewSettings::default(),
            modal: None,
            update_notice: UpdateNoticeState::default(),
            popover_pickers: HashSet::new(),
            mit_jump: None,
            boss_selection_serial: 0,
            app_data_dir: data_dir,
            hydrated: false,
            hydrate_error: None,
            save_status: AutoSaveStatus::default(),
            autosave_active: false,
            autosave_baseline: None,
            timeline_save: None,
            pending_timeline: None,
            pref_saves: HashMap::new(),
        });
        cx.set_global(GlobalAppState(state.clone()));
        state.update(cx, |s, cx| s.start_hydrate(cx));
        state
    }

    /// The registered state handle. Panics only if [`AppState::init`] was never called
    /// (a programmer error, not a user-input path).
    pub fn get(cx: &App) -> Entity<AppState> {
        cx.global::<GlobalAppState>().0.clone()
    }

    // ── hydrate ───────────────────────────────────────────────────────────

    fn start_hydrate(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.app_data_dir.clone() else {
            // No app-data directory: run without persistence.
            self.finish_hydrate(None, cx);
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { hydrate(&dir) })
                .await;
            this.update(cx, |s, cx| s.finish_hydrate(Some(result), cx))
                .ok();
        })
        .detach();
    }

    fn finish_hydrate(&mut self, result: Option<HydrateResult>, cx: &mut Context<Self>) {
        if let Some(r) = result {
            self.job_hp_defaults = r.job_hp_defaults;
            self.ability_colors = r.ability_colors;
            self.mit_lane_layout = r.mit_lane_layout;
            self.share_options = r.share_options;
            self.image_export_options = r.image_export_options;
            self.hydrate_error = r.error.map(|e| e.to_string());
            if let Some(tl) = r.timeline {
                self.store.load_timeline(tl);
            }
        }
        // Development aid: open a timeline file as if the user had opened it.
        if let Some(path) = std::env::var_os("FFXIV_TIMELINE_OPEN") {
            match read_timeline_file(Path::new(&path), &self.job_hp_defaults.defaults) {
                Ok(tl) => self.store.load_timeline(tl),
                Err(e) => eprintln!("FFXIV_TIMELINE_OPEN failed: {e}"),
            }
        }
        // The first history sync is a boundary and remembers the loaded document.
        self.history.sync(self.store.timeline());
        self.hydrated = true;
        crate::ui::perf::stage("hydrated");
        // Auto-save starts here: the loaded document becomes the baseline and is not
        // echoed back to disk.
        self.sync_autosave(cx);
        cx.notify();
        // The declined update version is read for the update flow (never auto-saved).
        if let Some(dir) = self.app_data_dir.clone() {
            if let Ok(Some(version)) =
                ffxiv_timeline_core::persistence::storage::load_declined_update_version(&dir)
            {
                self.declined_update.version = Some(version);
            }
        }
    }

    pub fn hydrated(&self) -> bool {
        self.hydrated
    }

    /// Non-`None` when the working file existed but could not be loaded (the wizard
    /// shows "Couldn't load the previous auto-save (...). Starting fresh.").
    pub fn hydrate_error(&self) -> Option<&str> {
        self.hydrate_error.as_deref()
    }

    // ── document: reads ───────────────────────────────────────────────────

    /// The current timeline. The `Arc` is never mutated: compare with `Arc::ptr_eq` to
    /// detect a change.
    pub fn timeline(&self) -> Option<Arc<TimelineFile>> {
        self.store.timeline().cloned()
    }

    pub fn has_timeline(&self) -> bool {
        self.store.timeline().is_some()
    }

    pub fn selected_instance(&self) -> Option<&SelectedInstance> {
        self.store.selected_instance()
    }

    /// The cached survival evaluation of the current timeline (one run per document
    /// `Arc`, shared by every view).
    pub fn evaluation(&self) -> Arc<TimelineEvaluation> {
        self.evaluations.borrow_mut().get(self.store.timeline())
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// True right after an undo/redo until the next recorded edit (the target picker's
    /// auto-open on creation must not fire while it is true).
    pub fn is_restored_view(&self) -> bool {
        self.history.is_restored_view()
    }

    // ── document: the gateway ─────────────────────────────────────────────

    /// THE way to mutate the document. Runs `f` on the store, then records the previous
    /// snapshot in the history when the document `Arc` changed (a document boundary
    /// resets the history), arms the working-file auto-save and notifies. Call once per gesture (pointer-up / commit),
    /// never per mouse-move: every call that changes the document is one undo step.
    pub fn edit<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut TimelineStore, &EditContext<'_>) -> R,
    ) -> R {
        let ctx = EditContext {
            job_hp_defaults: &self.job_hp_defaults.defaults,
        };
        let result = f(&mut self.store, &ctx);
        self.after_document_change(cx);
        result
    }

    /// Selects a boss ability instance. Selection never touches the document, never records history.
    pub fn select_boss_instance(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.select_boss_instance(id);
        self.boss_selection_serial += 1;
        cx.notify();
    }

    /// Counts `select_boss_instance` calls (see the field).
    pub fn boss_selection_serial(&self) -> u64 {
        self.boss_selection_serial
    }

    /// Selects a mitigation instance.
    pub fn select_mit_instance(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.select_mit_instance(id);
        cx.notify();
    }

    /// Asks the visible view to scroll the mit into view and flash it. Consumers read [`AppState::mit_jump`]; a bar / chip with `mit_id` plays
    /// `anim::flash(id, jump.generation, ..)`. Never touches the document or the selection.
    pub fn request_mit_jump(&mut self, mit_id: &str, cx: &mut Context<Self>) {
        let generation = self.mit_jump.as_ref().map_or(1, |j| j.generation + 1);
        self.mit_jump = Some(MitJump {
            mit_id: mit_id.to_string(),
            generation,
        });
        cx.notify();
    }

    /// The latest [`AppState::request_mit_jump`], if any.
    pub fn mit_jump(&self) -> Option<&MitJump> {
        self.mit_jump.as_ref()
    }

    /// Clears the selection.
    pub fn deselect_instance(&mut self, cx: &mut Context<Self>) {
        self.store.deselect_instance();
        cx.notify();
    }

    /// Ctrl+Z / Edit > Undo. Returns whether anything changed.
    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.history.undo(&mut self.store);
        if changed {
            self.after_document_change(cx);
        }
        changed
    }

    /// Ctrl+Y / Ctrl+Shift+Z / Edit > Redo.
    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.history.redo(&mut self.store);
        if changed {
            self.after_document_change(cx);
        }
        changed
    }

    /// Opening a file: replaces the document (a document boundary resets the history;
    /// auto-save treats it as a change).
    pub fn load_timeline(&mut self, timeline: TimelineFile, cx: &mut Context<Self>) {
        self.store.load_timeline(timeline);
        self.after_document_change(cx);
    }

    /// Discard / New Timeline: no timeline, back to the wizard.
    pub fn close_timeline(&mut self, cx: &mut Context<Self>) {
        self.store.close_timeline();
        self.after_document_change(cx);
    }

    /// The wizard's Create: a new timeline, then `set_slot_job` for every roster slot
    /// (each a separate store action, so each is its own history step), then an immediate
    /// working-file save so a quick close does not lose the wizard input. Does not touch
    /// the save status.
    pub fn create_timeline(&mut self, name: &str, jobs: &[JobOrUnset; 8], cx: &mut Context<Self>) {
        self.store.new_timeline(name);
        self.history.sync(self.store.timeline());
        for (i, job) in jobs.iter().enumerate() {
            self.store
                .set_slot_job(i, *job, &self.job_hp_defaults.defaults);
            self.history.sync(self.store.timeline());
        }
        self.after_document_change(cx);
        if let (Some(dir), Some(tl)) = (self.app_data_dir.clone(), self.store.timeline().cloned()) {
            cx.background_executor()
                .spawn(async move {
                    if let Err(e) = save_working_timeline(&dir, &tl) {
                        eprintln!("Initial save failed: {e}");
                    }
                })
                .detach();
        }
    }

    /// Delete the working file (Discard). Synchronous (a tiny file).
    pub fn delete_working_file(&self) -> std::io::Result<()> {
        match &self.app_data_dir {
            Some(dir) => delete_working_timeline(dir),
            None => Ok(()),
        }
    }

    fn after_document_change(&mut self, cx: &mut Context<Self>) {
        self.history.sync(self.store.timeline());
        self.sync_autosave(cx);
        cx.notify();
    }

    // ── auto-save of the working file ─────────────────────────────────────

    /// Starts, stops or re-arms the auto-save as needed. Called after every document
    /// change.
    fn sync_autosave(&mut self, cx: &mut Context<Self>) {
        let current = self.store.timeline().cloned();
        let enabled = self.hydrated && current.is_some();
        match (enabled, self.autosave_active) {
            (true, false) => {
                // Auto-save starts: the current document is the baseline.
                self.autosave_active = true;
                self.autosave_baseline = current;
            }
            (false, true) => {
                // Auto-save stops with no timeline: a pending timer is cancelled and
                // nothing is saved.
                self.autosave_active = false;
                self.timeline_save = None;
                self.pending_timeline = None;
            }
            (true, true) => {
                let Some(tl) = current else { return };
                let same = self
                    .autosave_baseline
                    .as_ref()
                    .is_some_and(|b| Arc::ptr_eq(b, &tl));
                if same {
                    return;
                }
                self.autosave_baseline = Some(tl.clone());
                self.pending_timeline = Some(tl);
                self.arm_timeline_save(cx);
            }
            (false, false) => {}
        }
    }

    fn arm_timeline_save(&mut self, cx: &mut Context<Self>) {
        // Replacing the task drops (cancels) the previous timer: trailing debounce.
        self.timeline_save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(AUTO_SAVE_DEBOUNCE_MS))
                .await;
            this.update(cx, |s, cx| s.flush_timeline_save(cx)).ok();
        }));
    }

    fn flush_timeline_save(&mut self, cx: &mut Context<Self>) {
        if let Some(task) = self.timeline_save.take() {
            task.detach();
        }
        let (Some(snapshot), Some(dir)) = (self.pending_timeline.take(), self.app_data_dir.clone())
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { save_working_timeline(&dir, &snapshot) })
                .await;
            if let Err(e) = &result {
                eprintln!("Auto-save failed: {e}");
            }
            this.update(cx, |s, cx| {
                s.save_status.record_save_result(&result);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The header subtitle: `saved <time>` / `updated <time>` / `save failed — see
    /// console`.
    pub fn saved_label(&self) -> String {
        if self.save_status.error.is_some() {
            return "save failed — see console".to_string();
        }
        if let Some(at) = &self.save_status.last_saved_at {
            return format!("saved {}", to_locale_time_string(at));
        }
        match self.store.timeline() {
            Some(tl) => format!("updated {}", to_locale_time_string(&tl.metadata.updated_at)),
            None => String::new(),
        }
    }

    /// Writes every pending save synchronously. Call before the
    /// process exits (`file_ops::exit_app` and the window close hook do).
    pub fn flush_pending_saves(&mut self) {
        let Some(dir) = self.app_data_dir.clone() else {
            return;
        };
        if self.timeline_save.take().is_some() {
            if let Some(tl) = self.store.timeline() {
                if let Err(e) = save_working_timeline(&dir, tl) {
                    eprintln!("Auto-save failed: {e}");
                }
            }
            self.pending_timeline = None;
        }
        let pending: Vec<Pref> = self.pref_saves.keys().copied().collect();
        for pref in pending {
            self.pref_saves.remove(&pref);
            self.write_pref(pref, &dir);
        }
    }

    // ── preferences (auto-saved, 1500 ms trailing debounce each) ──────────

    pub fn job_hp_defaults(&self) -> &JobHpDefaults {
        &self.job_hp_defaults.defaults
    }

    pub fn ability_colors(&self) -> &AbilityColorConfig {
        &self.ability_colors.config
    }

    pub fn mit_lane_layout(&self) -> &MitLaneLayout {
        &self.mit_lane_layout.layout
    }

    pub fn share_options(&self) -> ShareOptions {
        self.share_options.options
    }

    pub fn image_export_options(&self) -> ImageExportOptions {
        self.image_export_options.options
    }

    /// Mutates the Job HP defaults (`set_job_hp`, `set_all`). Every call counts as a
    /// change, notifies and arms the save.
    pub fn update_job_hp_defaults<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut JobHpDefaultsStore) -> R,
    ) -> R {
        let r = f(&mut self.job_hp_defaults);
        self.arm_pref_save(Pref::JobHpDefaults, cx);
        cx.notify();
        r
    }

    /// Mutates the Ability colours (`set_damage_type_color`, `set_config`, ...).
    pub fn update_ability_colors<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut AbilityColorsStore) -> R,
    ) -> R {
        let r = f(&mut self.ability_colors);
        self.arm_pref_save(Pref::AbilityColors, cx);
        cx.notify();
        r
    }

    /// Mutates the Mit lane layout (`set_job_layout`, `reset_job`, `set_all`).
    pub fn update_mit_lane_layout<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut MitLaneLayoutStore) -> R,
    ) -> R {
        let r = f(&mut self.mit_lane_layout);
        self.arm_pref_save(Pref::MitLaneLayout, cx);
        cx.notify();
        r
    }

    /// Mutates the Share options (`set_option`, `set_all`).
    pub fn update_share_options<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ShareOptionsStore) -> R,
    ) -> R {
        let r = f(&mut self.share_options);
        self.arm_pref_save(Pref::ShareOptions, cx);
        cx.notify();
        r
    }

    /// Mutates the Image export options (`set_option`, `set_all`).
    pub fn update_image_export_options<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ImageExportOptionsStore) -> R,
    ) -> R {
        let r = f(&mut self.image_export_options);
        self.arm_pref_save(Pref::ImageExportOptions, cx);
        cx.notify();
        r
    }

    fn arm_pref_save(&mut self, pref: Pref, cx: &mut Context<Self>) {
        if !self.hydrated {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(PREFERENCE_AUTO_SAVE_DEBOUNCE_MS))
                .await;
            this.update(cx, |s, _| {
                if let Some(task) = s.pref_saves.remove(&pref) {
                    task.detach();
                }
                if let Some(dir) = s.app_data_dir.clone() {
                    s.write_pref(pref, &dir);
                }
            })
            .ok();
        });
        self.pref_saves.insert(pref, task);
    }

    fn write_pref(&self, pref: Pref, dir: &Path) {
        let (label, result) = match pref {
            Pref::JobHpDefaults => (
                PREFERENCE_LABELS.job_hp_defaults,
                save_job_hp_defaults(dir, &self.job_hp_defaults.defaults),
            ),
            Pref::AbilityColors => (
                PREFERENCE_LABELS.ability_colors,
                save_ability_colors(dir, &self.ability_colors.config),
            ),
            Pref::MitLaneLayout => (
                PREFERENCE_LABELS.mit_lane_layout,
                save_mit_lane_layout(dir, &self.mit_lane_layout.layout),
            ),
            Pref::ShareOptions => (
                PREFERENCE_LABELS.share_options,
                save_share_options(dir, &self.share_options.options),
            ),
            Pref::ImageExportOptions => (
                PREFERENCE_LABELS.image_export_options,
                save_image_export_options(dir, &self.image_export_options.options),
            ),
        };
        if let Err(e) = result {
            eprintln!("{label} save failed: {e}");
        }
    }

    // ── ephemeral view state ──────────────────────────────────────────────

    pub fn view(&self) -> &ViewSettings {
        &self.view
    }

    /// Mutates the view state (zoom, lanes, sizes, chip layout, ...) and notifies.
    /// Not persisted.
    pub fn update_view<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ViewSettings) -> R,
    ) -> R {
        let r = f(&mut self.view);
        cx.notify();
        r
    }

    // ── modals ────────────────────────────────────────────────────────────

    pub fn modal(&self) -> Option<ModalKind> {
        self.modal
    }

    /// True while a modal or the Update Notice covers the window: pointer and wheel input
    /// belongs to its backdrop, not to the screens underneath.
    pub fn modal_layer_open(&self) -> bool {
        self.modal.is_some() || self.update_notice.is_open
    }

    /// Opens a modal. Opening a modal while another is open replaces it.
    pub fn open_modal(&mut self, kind: ModalKind, cx: &mut Context<Self>) {
        self.modal = Some(kind);
        cx.notify();
    }

    /// Closes whichever modal is open (no-op when none).
    pub fn close_modal(&mut self, cx: &mut Context<Self>) {
        if self.modal.take().is_some() {
            cx.notify();
        }
    }

    /// The Image export rasters the live Simple grid, so switch
    /// to that view, then open the dialog.
    pub fn open_image_export(&mut self, cx: &mut Context<Self>) {
        self.view
            .editor_view
            .set_view(ffxiv_timeline_core::logic::view_state::EditorView::Simple);
        self.open_modal(ModalKind::ImageExport, cx);
    }

    // ── popover-mode TargetPicker flag ────────────────────────────────────

    /// A popover-mode `TargetPicker` registers itself while it exists (its entity id as
    /// key) so the global Delete/Escape/undo shortcuts defer to it. Does not notify.
    pub fn set_popover_picker_open(&mut self, picker: EntityId, open: bool) {
        if open {
            self.popover_pickers.insert(picker);
        } else {
            self.popover_pickers.remove(&picker);
        }
    }

    /// True while any popover-mode TargetPicker is open.
    pub fn popover_picker_open(&self) -> bool {
        !self.popover_pickers.is_empty()
    }

    // ── update notice ─────────────────────────────────────────────────────

    pub fn update_notice(&self) -> &UpdateNoticeState {
        &self.update_notice
    }

    /// A pending update whose Notice is closed shows as the menu-bar "Update available"
    /// button.
    pub fn update_deferred(&self) -> bool {
        self.update_notice.pending.is_some() && !self.update_notice.is_open
    }

    /// The tail of the update check: store the pending update and open the Notice unless
    /// this version was declined.
    pub fn found_update(&mut self, pending: PendingUpdate, cx: &mut Context<Self>) {
        let declined = self.declined_update.version.clone();
        self.update_notice
            .found_update(pending, declined.as_deref());
        cx.notify();
    }

    /// Opens the Update Notice (the menu-bar button).
    pub fn open_update_notice(&mut self, cx: &mut Context<Self>) {
        self.update_notice.open();
        cx.notify();
    }

    /// Closes the Update Notice.
    pub fn close_update_notice(&mut self, cx: &mut Context<Self>) {
        self.update_notice.close();
        cx.notify();
    }

    /// Remember a declined version; not auto-saved, written
    /// right away.
    pub fn decline_update_version(&mut self, version: &str, cx: &mut Context<Self>) {
        self.declined_update.version = Some(version.to_string());
        if let Some(dir) = self.app_data_dir.clone() {
            let version = version.to_string();
            cx.background_executor()
                .spawn(async move {
                    if let Err(e) = save_declined_update_version(&dir, &version) {
                        eprintln!("Declined update save failed: {e}");
                    }
                })
                .detach();
        }
        cx.notify();
    }
}
