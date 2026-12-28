SELECT
    u.hero_id,
    coalesce(sum(a."cost") FILTER (WHERE a.slot = 'spirit'), 0)::DOUBLE
    / sum(a."cost") AS spirit_share
FROM purchases AS u
INNER JOIN item_assets AS a ON u.item_id = a.item_id
INNER JOIN match_folds AS f ON u.match_id = f.match_id
WHERE u.item_purchase_ordinal = 1 AND NOT u.calibration AND f.fold <> 'test'
GROUP BY u.hero_id
ORDER BY u.hero_id;
