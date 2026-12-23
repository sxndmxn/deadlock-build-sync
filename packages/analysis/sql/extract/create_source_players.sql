-- Each revision has the same key. Exclude a player if the newest revision
-- fails the cohort filters. An exclusion takes priority if timestamps are equal.
CREATE OR REPLACE TABLE source_players AS
SELECT
    match_id,
    account_id,
    player_slot,
    team,
    hero_id,
    -- Equal revisions can differ in replay coverage. Ignore conflicting build IDs.
    CASE
        WHEN min(hero_build_id) OVER revision = max(hero_build_id) OVER revision
            THEN max(hero_build_id) OVER revision
    END AS hero_build_id,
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
FROM remote_cache.players
WHERE
    start_time <= $as_of::TIMESTAMPTZ
    -- Most excluded rows belong to matches without a cohort row. The window
    -- must not sort them, because a full patch has 77 million of these rows.
    AND match_id IN (
        SELECT c.match_id
        FROM remote_cache.players AS c
        WHERE c.in_cohort
    )
WINDOW revision AS (PARTITION BY match_id, account_id, start_time, created_at)
QUALIFY row_number() OVER (
    PARTITION BY match_id, account_id, start_time
    ORDER BY created_at DESC, in_cohort ASC
) = 1 AND in_cohort;
