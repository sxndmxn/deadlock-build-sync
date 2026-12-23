-- Each eligible match has exactly one player for each participating hero.
-- Include players without a public build in the hero comparison rate.
WITH development AS (
    SELECT
        p.hero_id,
        p.hero_build_id,
        p.account_id,
        p.match_id,
        p.won
    FROM source_players AS p
    INNER JOIN match_folds AS f ON p.match_id = f.match_id
    WHERE
        f.fold = 'development'
        AND p.average_badge BETWEEN $minimum_badge AND $maximum_badge
        AND coalesce(p.player_rank_initial_calibration_games, 0) = 0
),

totals AS (
    SELECT
        hero_id,
        count(*) AS hero_matches,
        count(*) FILTER (WHERE won) AS hero_wins
    FROM development
    GROUP BY hero_id
),

samples AS (
    SELECT
        hero_id,
        hero_build_id,
        count(*) AS matches,
        count(DISTINCT account_id) AS players,
        count(*) FILTER (WHERE won) AS wins,
        list(match_id ORDER BY match_id) AS match_ids
    FROM development
    WHERE hero_build_id > 0
    GROUP BY hero_id, hero_build_id
    HAVING count(*) >= $minimum_matches
)

SELECT
    s.hero_id,
    s.hero_build_id,
    s.matches,
    s.players,
    s.wins,
    s.match_ids,
    t.hero_matches,
    t.hero_wins
FROM samples AS s
INNER JOIN totals AS t ON s.hero_id = t.hero_id
ORDER BY s.hero_id, s.hero_build_id;
