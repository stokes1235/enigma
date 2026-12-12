CREATE TABLE IF NOT EXISTS user_weekwalk_v2_season_archives (
    user_id INTEGER NOT NULL REFERENCES users(id),
    time_id INTEGER NOT NULL,
    state_json TEXT NOT NULL,
    archived_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (user_id, time_id)
);
