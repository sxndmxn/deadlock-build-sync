-- A missing field reads as NULL. Without this check, the run ignores such a file
-- or reuses its old rows.
CREATE OR REPLACE TABLE source_snapshot AS
WITH files AS (
    SELECT unnest(files) AS remote_file
    FROM remote_manifest
),

complete_files AS (
    SELECT
        count(*) > 0
        AND bool_and(
            struct_extract(remote_file, 'key') IS NOT NULL
            AND struct_extract(remote_file, 'generation') IS NOT NULL
            AND struct_extract(remote_file, 'rows') IS NOT NULL
            AND struct_extract(remote_file, 'bytes') IS NOT NULL
            AND struct_extract(remote_file, 'built_at') IS NOT NULL
            AND (
                coalesce(struct_extract(remote_file, 'kind'), '')
                IN ('delta', 'residual')
                OR struct_extract(remote_file, 'max_start_time') IS NOT NULL
            )
        ) AS is_complete
    FROM files
)

SELECT
    CASE
        WHEN
            m.format_version = 1 AND m."format" = 'vortex' AND m.status = 'ready'
            AND m."version" IS NOT NULL
            AND m.public_url IS NOT NULL
            AND m.generation IS NOT NULL
            AND f.is_complete
            THEN m."version"::BIGINT
        ELSE error('The remote match manifest is not ready or has a new format')
    END AS "version"
FROM remote_manifest AS m
CROSS JOIN complete_files AS f;
