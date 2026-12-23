CREATE OR REPLACE TABLE source_snapshot AS
SELECT
    CASE
        WHEN format_version = 1 AND "format" = 'vortex' AND status = 'ready'
            THEN "version"::BIGINT
        ELSE error('The remote match manifest is not ready or has a new format')
    END AS "version"
FROM remote_manifest;
