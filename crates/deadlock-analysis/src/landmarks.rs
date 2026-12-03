//! Match snapshot times and their uses in build analysis.

const LANE_PHASE: u32 = 540;
const MID_GAME_PHASE: u32 = 1200;
const LATE_GAME_PHASE: u32 = 1800;
const FIRST_EVALUATION_LANDMARK: u32 = 900;
const SECOND_EVALUATION_LANDMARK: u32 = 1500;

/// Assembly uses one snapshot in each build phase.
pub const PHASES: [u32; 3] = [LANE_PHASE, MID_GAME_PHASE, LATE_GAME_PHASE];
/// Counter and variant selection use the two later phases.
pub const LATE_PHASES: [u32; 2] = [MID_GAME_PHASE, LATE_GAME_PHASE];
/// Evaluation also uses the snapshots between assembly phases.
pub const EVALUATION_LANDMARKS: [u32; 5] = [
    LANE_PHASE,
    FIRST_EVALUATION_LANDMARK,
    MID_GAME_PHASE,
    SECOND_EVALUATION_LANDMARK,
    LATE_GAME_PHASE,
];
/// The run query also loads snapshots needed for research.
pub const SNAPSHOT_LANDMARKS: [u32; 8] = [
    360,
    LANE_PHASE,
    720,
    FIRST_EVALUATION_LANDMARK,
    MID_GAME_PHASE,
    SECOND_EVALUATION_LANDMARK,
    LATE_GAME_PHASE,
    2100,
];

const _: () = assert!(contains_all(&PHASES, &LATE_PHASES));
const _: () = assert!(contains_all(&EVALUATION_LANDMARKS, &PHASES));
const _: () = assert!(contains_all(&SNAPSHOT_LANDMARKS, &EVALUATION_LANDMARKS));

/// Returns true when every item is in the set. The landmark lists use it at compile time.
#[must_use]
const fn contains_all(set: &[u32], items: &[u32]) -> bool {
    let mut index = 0;
    while index < items.len() {
        let mut found = false;
        let mut position = 0;
        while position < set.len() {
            found |= set[position] == items[index];
            position += 1;
        }
        if !found {
            return false;
        }
        index += 1;
    }
    true
}
