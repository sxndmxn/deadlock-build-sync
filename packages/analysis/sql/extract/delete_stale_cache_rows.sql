-- The cache drops the files that left the remote manifest,
-- and the rows of an interrupted copy, which has no row in remote_cache.files.
DELETE FROM remote_cache.files
WHERE NOT EXISTS (
    SELECT r.data_file
    FROM remote_files AS r
    WHERE
        remote_cache.files.data_file = r.data_file
        AND remote_cache.files.visibility = r.visibility
);

DELETE FROM remote_cache.players
WHERE data_file NOT IN (SELECT data_file FROM remote_cache.files);
