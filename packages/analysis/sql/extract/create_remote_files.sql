-- Only base files record their start times. The run reads all other files.
-- The visibility changes when the provider replaces the contents of a file.
CREATE OR REPLACE TEMP TABLE remote_files AS
WITH files AS (
    SELECT
        public_url,
        generation,
        unnest(files) AS remote_file
    FROM remote_manifest
),

file_fields AS (
    SELECT
        public_url || '/' || struct_extract(remote_file, 'key') AS data_file,
        struct_extract(remote_file, 'bytes') AS data_file_size_bytes,
        struct_extract(remote_file, 'rows') AS data_file_rows,
        struct_extract(remote_file, 'built_at') AS built_at,
        struct_extract(remote_file, 'max_start_time') AS max_start_time
    FROM files
    WHERE struct_extract(remote_file, 'generation') = generation
)

SELECT
    data_file,
    data_file_size_bytes,
    data_file_rows,
    sha256(to_json([
        data_file_size_bytes::VARCHAR, data_file_rows::VARCHAR, built_at
    ])) AS visibility
FROM file_fields
WHERE
    max_start_time IS NULL
    OR to_timestamp(max_start_time) >= $since::TIMESTAMPTZ;
