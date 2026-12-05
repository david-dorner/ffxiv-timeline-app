//! Timeline-file serialization and the AppData file I/O around it. Pure
//! (de)serialization is in [`serialize`]; everything that touches the disk takes
//! the app-data directory (or a file path) explicitly so tests use a temp dir.

pub mod auto_save;
pub mod import_error_message;
pub mod library;
pub mod load;
pub mod persisted_preference;
pub mod serialize;
pub mod storage;
pub mod upgrade;
