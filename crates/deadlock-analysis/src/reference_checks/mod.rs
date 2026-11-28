//! Executable reference checks that link the analysis implementation.

mod imbues;
mod item_statistics;
mod variants;

pub use imbues::check_imbue_selection;
pub use item_statistics::check_item_statistics;
pub use variants::check_variants;
