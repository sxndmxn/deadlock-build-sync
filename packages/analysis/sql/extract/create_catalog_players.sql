-- DuckLake can keep new rows in its catalog instead of a file. These rows can change,
-- so the cache does not keep them. In lake format 1.1, their file names start with
-- ducklake_inlined_data_. Check this prefix after each update of the duckdb crate.
CREATE OR REPLACE TEMP TABLE catalog_players AS
SELECT
    match_id,
    account_id,
    player_slot,
    team,
    hero_id,
    average_badge,
    won,
    start_time,
    duration_s,
    rewards_eligible,
    player_match_outcome,
    player_rank_initial_calibration_games,
    "items.item_id",
    "items.game_time_s",
    "items.sold_time_s",
    "items.imbued_ability_id",
    "stats.time_stamp_s",
    "stats.net_worth",
    created_at,
    TRUE AS in_cohort
FROM remote."main".match_player
WHERE
    ($read_all OR starts_with(filename, 'ducklake_inlined_data_'))
    AND start_time >= $since::TIMESTAMPTZ
    AND match_mode = $match_mode
    AND game_mode = $game_mode
    AND average_badge BETWEEN $minimum_badge AND $maximum_badge
UNION ALL
-- Excluded revisions need only a key and a timestamp to supersede older rows.
SELECT
    match_id,
    account_id,
    NULL AS player_slot,
    NULL AS team,
    NULL AS hero_id,
    NULL AS average_badge,
    NULL AS won,
    start_time,
    NULL AS duration_s,
    NULL AS rewards_eligible,
    NULL AS player_match_outcome,
    NULL AS player_rank_initial_calibration_games,
    NULL AS "items.item_id",
    NULL AS "items.game_time_s",
    NULL AS "items.sold_time_s",
    NULL AS "items.imbued_ability_id",
    NULL AS "stats.time_stamp_s",
    NULL AS "stats.net_worth",
    created_at,
    FALSE AS in_cohort
FROM remote."main".match_player
WHERE
    ($read_all OR starts_with(filename, 'ducklake_inlined_data_'))
    AND start_time >= $since::TIMESTAMPTZ
    AND (
        match_mode = $match_mode
        AND game_mode = $game_mode
        AND average_badge BETWEEN $minimum_badge AND $maximum_badge
    ) IS NOT TRUE;
