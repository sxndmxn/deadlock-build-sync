CREATE OR REPLACE TABLE match_folds AS
WITH labels AS (
    SELECT $test_fold AS test_label
)

SELECT
    p.match_id,
    CASE
        WHEN epoch(min(p.start_time)) <= b.development_end THEN 'development'
        ELSE f.test_label
    END AS fold
FROM player_matches AS p
CROSS JOIN split_boundaries AS b
CROSS JOIN labels AS f
GROUP BY p.match_id, b.development_end, f.test_label;
