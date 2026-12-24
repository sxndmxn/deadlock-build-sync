SELECT count(DISTINCT p.match_id) AS rejected_matches
FROM source_players AS p
ANTI JOIN eligible_matches AS e ON p.match_id = e.match_id;
