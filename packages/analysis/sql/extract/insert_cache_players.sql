-- Each insert copies the cohort rows of one remote file.
-- The start time has no upper limit, so that later runs can use the same rows.
INSERT INTO remote_cache.players
SELECT
    $data_file AS data_file,
    match_id,
    account_id,
    player_slot,
    team,
    hero_id,
    -- Only a processed replay records the selected build. The value 0 means no build.
    CASE WHEN demo_processed = 1 THEN nullif(hero_build_id, 0) END AS hero_build_id,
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
FROM read_vortex($data_file)
WHERE
    start_time >= $since::TIMESTAMPTZ
    AND match_mode = $match_mode
    AND game_mode = $game_mode
    AND average_badge BETWEEN $minimum_badge AND $maximum_badge
UNION ALL
-- Excluded revisions need only a key and a timestamp to supersede older rows.
-- The Vortex extension cannot convert IS NOT TRUE, so coalesce handles an unknown rank.
SELECT
    $data_file AS data_file,
    match_id,
    account_id,
    NULL AS player_slot,
    NULL AS team,
    NULL AS hero_id,
    NULL AS hero_build_id,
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
FROM read_vortex($data_file)
WHERE
    start_time >= $since::TIMESTAMPTZ
    AND NOT coalesce(
        match_mode = $match_mode
        AND game_mode = $game_mode
        AND average_badge BETWEEN $minimum_badge AND $maximum_badge,
        FALSE
    );
