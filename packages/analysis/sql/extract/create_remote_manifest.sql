-- One read of the manifest gives a version and the file list of that version.
CREATE OR REPLACE TEMP TABLE remote_manifest AS
WITH manifest AS (
    SELECT
        format_version,
        "version",
        "format",
        public_url,
        struct_extract("tables", 'match_player') AS match_player
    FROM read_json(
        $manifest_url,
        "columns" = {
            'format_version': 'UBIGINT',
            'version': 'UBIGINT',
            'format': 'VARCHAR',
            'public_url': 'VARCHAR',
            'tables':
            'STRUCT(match_player STRUCT(status VARCHAR, generation UBIGINT, '
            || 'files STRUCT("key" VARCHAR, kind VARCHAR, generation UBIGINT, '
            || '"rows" UBIGINT, bytes UBIGINT, built_at VARCHAR, '
            || 'max_start_time BIGINT)[]))'
        },
        maximum_object_size = 67108864
    )
)

SELECT
    format_version,
    "version",
    "format",
    public_url,
    struct_extract(match_player, 'status') AS status,
    struct_extract(match_player, 'generation') AS generation,
    struct_extract(match_player, 'files') AS files
FROM manifest;
