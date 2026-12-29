-- One package identifies one beer. Multiple sizes can point to the same beer.
CREATE TABLE beer_gtins (
    gtin TEXT PRIMARY KEY CHECK (gtin ~ '^[0-9]{14}$'),
    beer_id UUID NOT NULL REFERENCES beers(id) ON DELETE CASCADE
);
CREATE INDEX beer_gtins_by_beer ON beer_gtins(beer_id);
