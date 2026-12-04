//! FFXIV Raid Timeline planner core: the pure domain layer, the bundled
//! mitigation library, persistence/preferences, the state layer (timeline
//! store, undo/redo history, cached evaluation) and the pure UI logic
//! (framework-independent helpers for layout, view state and share output). No UI.

pub mod data;
pub mod domain;
pub mod js_json;
pub mod logic;
pub mod persistence;
pub mod prefs;
pub mod state;
pub mod util;
