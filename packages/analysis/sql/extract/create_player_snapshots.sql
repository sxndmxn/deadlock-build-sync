-- Keep one value for each player and time. A conflict has no revision order.
CREATE OR REPLACE TABLE player_snapshots AS
WITH samples AS (
    SELECT
        p.match_id,
        p.player_slot,
        unnest(p."stats.time_stamp_s") AS stat_time,
        unnest(p."stats.net_worth") AS net_worth
    FROM source_players AS p
    INNER JOIN eligible_matches AS e ON p.match_id = e.match_id
    WHERE len(p."stats.time_stamp_s") = len(p."stats.net_worth")
)

SELECT
    match_id,
    player_slot,
    stat_time,
    CASE
        WHEN
            min(net_worth) <> max(net_worth)
            OR (count(net_worth) > 0 AND count(net_worth) < count(*))
            THEN error('Conflicting net worth values for one player and time')
        ELSE min(net_worth)
    END AS net_worth
FROM samples
WHERE stat_time IS NOT NULL
GROUP BY match_id, player_slot, stat_time;
