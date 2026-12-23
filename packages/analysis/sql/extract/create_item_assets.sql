CREATE OR REPLACE TABLE item_assets (
    item_id UBIGINT PRIMARY KEY CHECK (item_id > 0),
    item_name VARCHAR,
    class_name VARCHAR,
    tier INTEGER,
    "cost" INTEGER NOT NULL CHECK ("cost" > 0),
    slot VARCHAR,
    component_items_json VARCHAR
);
