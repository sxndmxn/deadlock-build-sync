-- Each revision has the same key. Exclude a player if the newest revision
-- fails the cohort filters. An exclusion takes priority if timestamps are equal.
CREATE OR REPLACE TABLE source_players AS
WITH cohort_rows AS (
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
        in_cohort
    FROM remote_cache.players
    UNION ALL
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
        in_cohort
    FROM catalog_players
)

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
    "stats.net_worth"
FROM cohort_rows
WHERE start_time <= $as_of::TIMESTAMPTZ
QUALIFY row_number() OVER (
    PARTITION BY match_id, account_id, start_time
    ORDER BY created_at DESC, in_cohort ASC
) = 1 AND in_cohort;
