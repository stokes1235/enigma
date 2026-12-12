CREATE TABLE user_weekwalk_v2_statistics (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    hero_id INTEGER NOT NULL,
    all_harm INTEGER NOT NULL DEFAULT 0,
    single_high_harm INTEGER NOT NULL DEFAULT 0,
    all_hurt INTEGER NOT NULL DEFAULT 0,
    all_heal INTEGER NOT NULL DEFAULT 0,
    all_healed INTEGER NOT NULL DEFAULT 0,
    battle_num INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, hero_id)
);
