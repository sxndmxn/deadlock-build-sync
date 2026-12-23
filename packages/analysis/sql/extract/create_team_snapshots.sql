CREATE OR REPLACE TABLE team_snapshots AS
SELECT
    s.match_id,
    p.team_id,
    s.stat_time,
    CASE
        WHEN
            count(*) = 6 AND count(DISTINCT s.player_slot) = 6
            AND count(s.net_worth) = 6
            THEN sum(s.net_worth)
    END AS team_net_worth
FROM player_snapshots AS s
INNER JOIN player_matches AS p
    ON s.match_id = p.match_id AND s.player_slot = p.player_slot
GROUP BY s.match_id, p.team_id, s.stat_time;
