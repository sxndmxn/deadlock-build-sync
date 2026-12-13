-- Reuse rows only across a complete sequence of insert-only snapshots.
WITH history AS (
    SELECT
        s.snapshot_id,
        s.snapshot_time,
        s.schema_version,
        map_keys(s.changes) AS changes
    FROM remote.snapshots() AS s
)

SELECT count(*)
FROM remote_cache.snapshot_identity AS c
INNER JOIN history AS h
    ON
        c.snapshot_id = h.snapshot_id
        AND c.snapshot_time = h.snapshot_time
        AND c.schema_version = h.schema_version
WHERE
    c.snapshot_id <= $version
    AND (
        SELECT count(DISTINCT n.snapshot_id)
        FROM history AS n
        WHERE
            n.snapshot_id > c.snapshot_id
            AND n.snapshot_id <= $version
            AND n.schema_version = c.schema_version
            AND len(n.changes) > 0
            AND list_has_all(['tables_inserted_into', 'inlined_insert'], n.changes)
    ) = $version::BIGINT - c.snapshot_id;
