-- The ranges have almost equal match counts. No match is in two ranges.
WITH ranked_matches AS (
    SELECT
        match_id,
        ntile($ranges::BIGINT) OVER (ORDER BY match_id) AS range_id
    FROM match_folds
)

SELECT
    min(match_id)::UBIGINT AS first_match_id,
    max(match_id)::UBIGINT AS last_match_id
FROM ranked_matches
GROUP BY range_id
ORDER BY range_id;
