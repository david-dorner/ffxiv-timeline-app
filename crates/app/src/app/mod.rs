//! Application layer on top of the UI foundation: the shared state, the dialogs, the
//! file operations, the menus and the root views (wizard, editor layout, header).

pub mod dialogs;
pub mod editor;
pub mod file_ops;
pub mod home;
pub mod locale;
pub mod menus;
pub mod root;
pub mod state;
pub mod update_check;
pub mod update_install;
pub mod wizard;
