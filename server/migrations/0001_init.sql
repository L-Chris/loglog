CREATE TABLE IF NOT EXISTS logs (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id   TEXT    NOT NULL,
    platform     TEXT    NOT NULL CHECK (platform IN ('web', 'rust')),
    environment  TEXT    NOT NULL,
    release      TEXT,
    event_id     TEXT    NOT NULL,
    timestamp_ms INTEGER NOT NULL,
    received_at  INTEGER NOT NULL,
    level        TEXT    NOT NULL CHECK (level IN ('debug', 'info', 'warn', 'error')),
    message      TEXT    NOT NULL,
    user_id      TEXT,
    session_id   TEXT,
    context      TEXT
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_logs_event ON logs (project_id, event_id);
CREATE INDEX IF NOT EXISTS idx_logs_project_time ON logs (project_id, received_at, id);
CREATE INDEX IF NOT EXISTS idx_logs_env_time ON logs (project_id, environment, received_at, id);
CREATE INDEX IF NOT EXISTS idx_logs_user_time ON logs (project_id, user_id, received_at, id);
CREATE INDEX IF NOT EXISTS idx_logs_session_time ON logs (project_id, session_id, received_at, id);
CREATE INDEX IF NOT EXISTS idx_logs_received ON logs (received_at);