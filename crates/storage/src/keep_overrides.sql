CREATE TABLE IF NOT EXISTS keep_overrides (account_id TEXT NOT NULL, month TEXT NOT NULL, payload_json TEXT NOT NULL, PRIMARY KEY (account_id, month));
