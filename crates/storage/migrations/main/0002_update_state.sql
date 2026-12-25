-- intellect.db, schema version 2: the installed build (10 §3a, §10).
-- A released migration is never changed; a new one gets the next number (10 §10).

-- One row, or none before a build has journaled its version.
CREATE TABLE update_state (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  installed_build TEXT NOT NULL);   -- the last build that was new to this database: its version and
                                    -- its commit. Never renamed or removed, so that an earlier build
                                    -- can read which one a newer database needs (10 §10)
