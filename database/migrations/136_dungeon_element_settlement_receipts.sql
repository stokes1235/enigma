-- A solved puzzle and a claimed map element are separate operations.
-- Receipts keep legacy recovery and repeated requests from paying twice.
CREATE TABLE user_dungeon_element_settlement_receipts (
    user_id INTEGER NOT NULL,
    element_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, element_id),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
