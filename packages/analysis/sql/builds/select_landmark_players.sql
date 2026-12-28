-- One row holds all purchases and net worth samples of a player, so the
-- purchases need only one join for all landmarks.
-- A sample is TIME * 2^32 + NET_WORTH.
-- A purchase is ITEM_ID * 2^32 + BUY_TIME * 2^16 + SOLD_TIME. The highest time
-- of 65535 seconds is after every landmark.
WITH players AS (
    SELECT
        match_id,
        player_slot,
        team_id,
        hero_id,
        won,
        average_badge,
        duration_s,
        calibration
    FROM player_matches
    WHERE match_id BETWEEN $first_match_id AND $last_match_id
),

landmarks AS (
    SELECT unnest(string_split($landmarks, ','))::UINTEGER AS landmark_s
),

samples AS (
    SELECT
        s.match_id,
        s.player_slot,
        list(
            s.stat_time::UBIGINT * 4294967296 + s.net_worth::UBIGINT
        ) AS net_worths
    FROM player_snapshots AS s
    WHERE
        s.match_id BETWEEN $first_match_id AND $last_match_id
        AND s.net_worth IS NOT NULL
        AND s.stat_time IN (SELECT l.landmark_s FROM landmarks AS l)
    GROUP BY s.match_id, s.player_slot
),

player_items AS (
    SELECT
        u.match_id,
        u.player_slot,
        list(
            u.item_id::UBIGINT * 4294967296
            + least(u.buy_time, 65535)::UBIGINT * 65536
            + least(u.sold_time, 65535)::UBIGINT
        ) AS items
    FROM purchases AS u
    WHERE u.match_id BETWEEN $first_match_id AND $last_match_id
    GROUP BY u.match_id, u.player_slot
)

SELECT
    p.match_id,
    p.player_slot,
    p.team_id,
    p.hero_id,
    p.won,
    p.average_badge,
    p.duration_s,
    coalesce(s.net_worths, [])::UBIGINT[] AS net_worths,
    coalesce(i.items, [])::UBIGINT[] AS items,
    f.fold = 'test' AS is_test,
    p.average_badge BETWEEN $minimum_badge AND $maximum_badge
    AND NOT p.calibration AS is_subject
FROM players AS p
INNER JOIN match_folds AS f ON p.match_id = f.match_id
LEFT JOIN samples AS s
    ON p.match_id = s.match_id AND p.player_slot = s.player_slot
LEFT JOIN player_items AS i
    ON p.match_id = i.match_id AND p.player_slot = i.player_slot
ORDER BY p.match_id, p.player_slot;
