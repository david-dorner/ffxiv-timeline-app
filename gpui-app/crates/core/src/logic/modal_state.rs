//! Ephemeral modal state stores. NOT persisted (the update decline persists
//! elsewhere, in declined-update-storage).
//!
//! The seven open/closed modal stores (ability colors, add phase, image export,
//! job defaults, mit lane layout, mit reference, share) are one
//! [`ModalState`] with a field per modal in [`Modals`].
//!
//! The cached evaluation is `state::evaluation::EvaluationCache` and the history
//! record/reset step is the history store's `sync`: neither is re-implemented
//! here.

/// Open/closed flag with `open()` / `close()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModalState {
    pub is_open: bool,
}

impl ModalState {
    pub fn open(&mut self) {
        self.is_open = true;
    }

    pub fn close(&mut self) {
        self.is_open = false;
    }
}

/// One [`ModalState`] per modal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modals {
    pub ability_colors: ModalState,
    pub add_phase: ModalState,
    pub image_export: ModalState,
    pub job_defaults: ModalState,
    pub mit_lane_layout: ModalState,
    pub mit_reference: ModalState,
    pub share: ModalState,
}

/// The pending update surfaced by the startup check (the install action
/// lives with the updater, not here).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingUpdate {
    pub version: String,
    pub body: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Downloading,
    Error,
}

/// Update Notice state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateNoticeState {
    pub pending: Option<PendingUpdate>,
    pub is_open: bool,
    pub status: UpdateStatus,
}

impl UpdateNoticeState {
    pub fn set_pending(&mut self, pending: PendingUpdate) {
        self.pending = Some(pending);
    }

    /// Once a pending update is found: store it,
    /// and open the Notice only when it is not the version the user already declined
    /// (`declined !== pending.version`). Otherwise only the menu-bar button shows.
    pub fn found_update(&mut self, pending: PendingUpdate, declined: Option<&str>) {
        let open = declined != Some(pending.version.as_str());
        self.set_pending(pending);
        if open {
            self.open();
        }
    }

    /// Opening resets the status to `Idle`.
    pub fn open(&mut self) {
        self.is_open = true;
        self.status = UpdateStatus::Idle;
    }

    pub fn close(&mut self) {
        self.is_open = false;
    }

    /// Start of an install: `false` (do nothing) with no pending update or an
    /// install already running, else flips to `Downloading` and returns `true`; the
    /// caller then runs the real install and reports back via [`Self::install_finished`].
    pub fn begin_install(&mut self) -> bool {
        if self.pending.is_none() || self.status == UpdateStatus::Downloading {
            return false;
        }
        self.status = UpdateStatus::Downloading;
        true
    }

    /// End of an install. Success (only the dev mock reaches it; a real install
    /// relaunches the app) clears everything; failure sets `Error`.
    pub fn install_finished(&mut self, ok: bool) {
        if ok {
            self.status = UpdateStatus::Idle;
            self.is_open = false;
            self.pending = None;
        } else {
            self.status = UpdateStatus::Error;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modals_start_closed_and_toggle_independently() {
        let mut m = Modals::default();
        assert!(!m.share.is_open && !m.add_phase.is_open);
        m.share.open();
        assert!(m.share.is_open && !m.add_phase.is_open);
        m.share.close();
        assert!(!m.share.is_open);
    }

    fn pending() -> PendingUpdate {
        PendingUpdate {
            version: "1.3.0".into(),
            body: "notes".into(),
        }
    }

    #[test]
    fn install_requires_a_pending_update_and_is_not_reentrant() {
        let mut s = UpdateNoticeState::default();
        assert!(!s.begin_install());
        s.set_pending(pending());
        s.open();
        assert!(s.begin_install());
        assert_eq!(s.status, UpdateStatus::Downloading);
        assert!(!s.begin_install());
    }

    #[test]
    fn install_failure_sets_error_and_reopen_resets_it() {
        let mut s = UpdateNoticeState::default();
        s.set_pending(pending());
        s.open();
        s.begin_install();
        s.install_finished(false);
        assert_eq!(s.status, UpdateStatus::Error);
        assert!(s.is_open && s.pending.is_some());
        s.close();
        s.open();
        assert_eq!(s.status, UpdateStatus::Idle);
    }

    #[test]
    fn found_update_opens_the_notice_unless_that_version_was_declined() {
        let mut s = UpdateNoticeState::default();
        s.found_update(pending(), None);
        assert!(s.is_open && s.pending.is_some());

        let mut s = UpdateNoticeState::default();
        s.found_update(pending(), Some("1.2.0"));
        assert!(s.is_open);

        // Declined this exact version: pending is stored (menu-bar button) but the
        // Notice stays closed.
        let mut s = UpdateNoticeState::default();
        s.found_update(pending(), Some("1.3.0"));
        assert!(!s.is_open);
        assert_eq!(s.pending, Some(pending()));
    }

    #[test]
    fn install_success_clears_everything() {
        let mut s = UpdateNoticeState::default();
        s.set_pending(pending());
        s.open();
        s.begin_install();
        s.install_finished(true);
        assert_eq!(s, UpdateNoticeState::default());
    }
}
