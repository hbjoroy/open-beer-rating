-- Keep only the origin of the suggestion and the confirmed local relationship.
ALTER TABLE beer_gtins ADD COLUMN source text NOT NULL DEFAULT 'manual'
    CHECK (source IN ('manual', 'open_food_facts', 'kassalapp'));
