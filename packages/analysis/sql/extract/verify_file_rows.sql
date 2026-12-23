-- An incomplete remote file must not enter the cache as a complete copy.
SELECT
    CASE
        WHEN count(*) = $data_file_rows THEN count(*)
        ELSE error('A remote match file has another row count than the manifest')
    END AS data_file_rows
FROM read_vortex($data_file);
