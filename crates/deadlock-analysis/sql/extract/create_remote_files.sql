CREATE OR REPLACE TEMP TABLE remote_files AS
SELECT
    data_file,
    max(data_file_size_bytes) AS data_file_size_bytes,
    sha256(to_json(list(
        [
            data_file_size_bytes::VARCHAR, data_file_footer_size::VARCHAR,
            delete_file,
            delete_file_size_bytes::VARCHAR,
            delete_file_footer_size::VARCHAR
        ]
        ORDER BY delete_file
    ))) AS visibility
FROM ducklake_list_files('remote', 'match_player', snapshot_version => $version)
GROUP BY data_file;
