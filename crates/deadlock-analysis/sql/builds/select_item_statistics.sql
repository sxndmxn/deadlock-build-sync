WITH hero_totals AS (
    SELECT
        hero_id,
        count(*) AS hero_matches
    FROM player_matches
    WHERE
        average_badge BETWEEN $minimum_badge AND $maximum_badge
        AND NOT calibration
    GROUP BY hero_id
),

item_buyers AS (
    SELECT
        u.hero_id,
        u.item_id,
        count(*) AS buyer_matches,
        count(*) FILTER (WHERE p.won) AS buyer_wins
    FROM purchases AS u
    INNER JOIN player_matches AS p
        ON
            u.match_id = p.match_id
            AND u.player_slot = p.player_slot
    WHERE
        u.average_badge BETWEEN $minimum_badge AND $maximum_badge
        AND NOT u.calibration
        AND u.item_purchase_ordinal = 1
    GROUP BY u.hero_id, u.item_id
)

SELECT
    h.hero_id,
    b.item_id,
    h.hero_matches,
    coalesce(b.buyer_matches, 0) AS buyer_matches,
    coalesce(b.buyer_wins, 0) AS buyer_wins
FROM hero_totals AS h
LEFT JOIN item_buyers AS b ON h.hero_id = b.hero_id
ORDER BY h.hero_id, b.item_id;
