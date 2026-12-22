-- Unique completed actions needed by achievements with multiple prerequisites.
-- Replays of the same plot/episode cannot increase a distinct-completion count.
CREATE TABLE user_achievement_facts (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    scope_id INTEGER NOT NULL,
    entry_id INTEGER NOT NULL,
    completed_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, kind, scope_id, entry_id)
);
