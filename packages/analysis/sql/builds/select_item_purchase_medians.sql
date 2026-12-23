SELECT
    hero_id,
    item_id,
    median(buy_time)::DOUBLE AS median_buy_time_s,
    coalesce(round(median(own_net_worth_at_buy)), 0)::UINTEGER AS median_net_worth,
    coalesce(round(quantile_cont(own_net_worth_at_buy, 0.25)), 0)::UINTEGER
        AS lower_quartile_net_worth,
    coalesce(round(quantile_cont(own_net_worth_at_buy, 0.75)), 0)::UINTEGER
        AS upper_quartile_net_worth
FROM purchases
WHERE
    average_badge BETWEEN $minimum_badge AND $maximum_badge
    AND (
        $development_only = 0
        OR match_id IN (
            SELECT m.match_id
            FROM match_folds AS m
            WHERE m.fold <> 'test'
        )
    )
    AND item_purchase_ordinal = 1
    AND NOT calibration
GROUP BY hero_id, item_id
ORDER BY hero_id, item_id;
