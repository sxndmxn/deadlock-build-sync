#![forbid(unsafe_code)]

fn main() -> deadlock_data::Result<()> {
    deadlock_analysis::reference_checks::check_item_statistics()
}
