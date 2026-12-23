WITH landmarks AS (
    SELECT unnest(cast($landmark_seconds AS INTEGER[])) AS landmark_s
),

players AS (
    SELECT
        p.match_id,
        p.player_slot,
        p.team_id,
        p.hero_id,
        p.calibration,
        p.won,
        p.average_badge,
        p.duration_s,
        f.fold
    FROM player_matches AS p
    INNER JOIN match_folds AS f ON p.match_id = f.match_id
),

hero_profiles AS (
    SELECT
        u.hero_id,
        coalesce(sum(a."cost") FILTER (WHERE a.slot = 'spirit'), 0)::DOUBLE
        / sum(a."cost") AS spirit_share
    FROM purchases AS u
    INNER JOIN item_assets AS a ON u.item_id = a.item_id
    INNER JOIN match_folds AS f ON u.match_id = f.match_id
    WHERE u.item_purchase_ordinal = 1 AND NOT u.calibration AND f.fold <> 'test'
    GROUP BY u.hero_id
),

team_profiles AS (
    SELECT
        p.match_id,
        p.team_id,
        avg(h.spirit_share) AS team_spirit_share
    FROM player_matches AS p
    INNER JOIN hero_profiles AS h ON p.hero_id = h.hero_id
    GROUP BY p.match_id, p.team_id
),

states AS (
    SELECT
        pl.match_id,
        pl.player_slot,
        pl.team_id,
        pl.hero_id,
        pl.calibration,
        pl.won,
        pl.average_badge,
        pl.fold,
        l.landmark_s,
        s.net_worth,
        (own_team.team_net_worth - enemy_team.team_net_worth)
        / (own_team.team_net_worth + enemy_team.team_net_worth) AS team_lead
    FROM players AS pl
    INNER JOIN landmarks AS l ON pl.duration_s > l.landmark_s
    INNER JOIN player_snapshots AS s
        ON
            pl.match_id = s.match_id
            AND pl.player_slot = s.player_slot
            AND l.landmark_s = s.stat_time
    INNER JOIN team_snapshots AS own_team
        ON
            pl.match_id = own_team.match_id
            AND pl.team_id = own_team.team_id
            AND l.landmark_s = own_team.stat_time
    INNER JOIN team_snapshots AS enemy_team
        ON
            pl.match_id = enemy_team.match_id
            AND pl.team_id <> enemy_team.team_id
            AND l.landmark_s = enemy_team.stat_time
    WHERE
        s.net_worth IS NOT NULL
        AND own_team.team_net_worth + enemy_team.team_net_worth > 0
),

distinct_items AS (
    SELECT DISTINCT
        st.match_id,
        st.player_slot,
        st.landmark_s,
        pu.item_id
    FROM (
        SELECT
            p.match_id,
            p.player_slot,
            l.landmark_s
        FROM players AS p
        INNER JOIN landmarks AS l ON p.duration_s > l.landmark_s
    ) AS st
    INNER JOIN purchases AS pu
        ON
            st.match_id = pu.match_id
            AND st.player_slot = pu.player_slot
    WHERE
        pu.buy_time <= st.landmark_s
        AND (pu.sold_time = 0 OR pu.sold_time > st.landmark_s)
),

owned_items AS (
    SELECT
        d.match_id,
        d.player_slot,
        d.landmark_s,
        list_sort(list(d.item_id)) AS item_ids,
        sum(a."cost") AS owned_cost
    FROM distinct_items AS d
    INNER JOIN item_assets AS a ON d.item_id = a.item_id
    GROUP BY d.match_id, d.player_slot, d.landmark_s
),

team_items AS (
    SELECT
        d.match_id,
        p.team_id,
        d.landmark_s,
        list(d.item_id ORDER BY d.player_slot, d.item_id) AS item_ids
    FROM distinct_items AS d
    INNER JOIN players AS p ON d.match_id = p.match_id AND d.player_slot = p.player_slot
    GROUP BY d.match_id, p.team_id, d.landmark_s
)

SELECT
    st.match_id,
    st.player_slot,
    st.team_id,
    st.hero_id,
    st.fold,
    st.landmark_s,
    st.won,
    st.average_badge,
    st.net_worth,
    st.team_lead::DOUBLE AS team_lead,
    coalesce(o.item_ids, [])::UBIGINT[] AS item_ids,
    coalesce(enemy.team_spirit_share, 0.0)::DOUBLE AS enemy_spirit_share,
    coalesce(o.owned_cost, 0)::UINTEGER AS owned_cost,
    coalesce(t.item_ids, [])::UBIGINT[] AS enemy_item_ids
FROM states AS st
LEFT JOIN team_items AS t
    ON
        st.match_id = t.match_id
        AND st.team_id <> t.team_id
        AND st.landmark_s = t.landmark_s
LEFT JOIN owned_items AS o
    ON
        st.match_id = o.match_id
        AND st.player_slot = o.player_slot
        AND st.landmark_s = o.landmark_s
LEFT JOIN team_profiles AS enemy
    ON
        st.match_id = enemy.match_id
        AND st.team_id <> enemy.team_id
WHERE
    st.average_badge BETWEEN $minimum_badge AND $maximum_badge
    AND NOT st.calibration
ORDER BY st.hero_id, st.landmark_s, st.match_id, st.player_slot;
