-- A file record and its player rows share one transaction.
CREATE TABLE IF NOT EXISTS remote_cache.files (
    data_file VARCHAR PRIMARY KEY,
    visibility VARCHAR NOT NULL
);

CREATE TABLE IF NOT EXISTS remote_cache.players (
    data_file VARCHAR,
    match_id UBIGINT,
    account_id UINTEGER,
    player_slot UINTEGER,
    team VARCHAR,
    hero_id UTINYINT,
    hero_build_id UBIGINT,
    average_badge UINTEGER,
    won BOOLEAN,
    start_time TIMESTAMPTZ,
    duration_s UINTEGER,
    rewards_eligible BOOLEAN,
    player_match_outcome VARCHAR,
    player_rank_initial_calibration_games UINTEGER,
    "items.item_id" UINTEGER[],
    "items.game_time_s" UINTEGER[],
    "items.sold_time_s" UINTEGER[],
    "items.imbued_ability_id" UINTEGER[],
    "stats.time_stamp_s" UINTEGER[],
    "stats.net_worth" UINTEGER[],
    created_at TIMESTAMPTZ,
    in_cohort BOOLEAN
);
