-- The team inventories include calibration players.
-- Every enemy player affects a match.
WITH landmarks AS (
    SELECT cast($landmark_s AS INTEGER) AS landmark_s
),

distinct_items AS (
    SELECT DISTINCT
        p.match_id,
        p.team_id,
        p.player_slot,
        u.item_id
    FROM player_matches AS p
    INNER JOIN match_folds AS f ON p.match_id = f.match_id
    INNER JOIN landmarks AS l ON p.duration_s > l.landmark_s
    INNER JOIN purchases AS u
        ON
            p.match_id = u.match_id
            AND p.player_slot = u.player_slot
    WHERE
        u.buy_time <= l.landmark_s
        AND (u.sold_time = 0 OR u.sold_time > l.landmark_s)
)

SELECT
    match_id,
    team_id,
    list(item_id ORDER BY player_slot, item_id)::UBIGINT[] AS item_ids
FROM distinct_items
GROUP BY match_id, team_id;
