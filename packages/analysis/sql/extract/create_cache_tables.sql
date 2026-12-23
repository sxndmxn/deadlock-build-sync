-- A file record and its player rows share one transaction.
CREATE TABLE IF NOT EXISTS remote_cache.files (
    data_file VARCHAR PRIMARY KEY,
    visibility VARCHAR NOT NULL
);

CREATE TABLE IF NOT EXISTS remote_cache.snapshot_identity (
    snapshot_id BIGINT PRIMARY KEY,
    snapshot_time TIMESTAMPTZ NOT NULL,
    schema_version BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS remote_cache.players AS
SELECT
    ''::VARCHAR AS data_file,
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
WHERE FALSE;
