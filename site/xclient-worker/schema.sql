-- D1 schema for moderated X Client capes (database "xclient-capes", binding CAPES_DB).
-- Apply with: npx wrangler d1 execute xclient-capes --remote --file=schema.sql

-- Single-use Mojang join challenges (~5 minutes).
CREATE TABLE IF NOT EXISTS challenges (
  server_id  TEXT PRIMARY KEY,
  ip_hash    TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);

-- Every cape submission. status: pending | approved | denied | revoked
-- (a pending cape replaced by a newer upload becomes denied; an approved one replaced by a newer approval becomes revoked).
CREATE TABLE IF NOT EXISTS submissions (
  id          TEXT PRIMARY KEY,
  uuid        TEXT NOT NULL,
  username    TEXT NOT NULL,
  status      TEXT NOT NULL,
  reason      TEXT,
  token_hash  TEXT NOT NULL UNIQUE,
  r2_key      TEXT NOT NULL,
  width       INTEGER NOT NULL,
  height      INTEGER NOT NULL,
  bytes       INTEGER NOT NULL,
  ip_hash     TEXT NOT NULL,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  decided_by  TEXT,
  decided_at  INTEGER
);
CREATE INDEX IF NOT EXISTS submissions_uuid ON submissions (uuid, created_at);
CREATE INDEX IF NOT EXISTS submissions_status ON submissions (status, created_at);

-- Generic sliding-window rate limit events.
CREATE TABLE IF NOT EXISTS rate_events (
  kind TEXT NOT NULL,
  key  TEXT NOT NULL,
  at   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS rate_events_lookup ON rate_events (kind, key, at);

-- Extra moderators on top of the ADMIN_DISCORD_IDS secret.
CREATE TABLE IF NOT EXISTS admins (
  discord_id TEXT PRIMARY KEY,
  note       TEXT,
  added_at   INTEGER NOT NULL
);

-- Discord OAuth state + PKCE verifier (10 minutes, single use).
CREATE TABLE IF NOT EXISTS oauth_states (
  state      TEXT PRIMARY KEY,
  verifier   TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);

-- Admin sessions. id_hash = SHA-256 of the cookie value (the raw id is never stored).
CREATE TABLE IF NOT EXISTS sessions (
  id_hash      TEXT PRIMARY KEY,
  discord_id   TEXT NOT NULL,
  discord_name TEXT NOT NULL,
  csrf         TEXT NOT NULL,
  created_at   INTEGER NOT NULL,
  expires_at   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS audit (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  at            INTEGER NOT NULL,
  actor_id      TEXT,
  actor_name    TEXT,
  action        TEXT NOT NULL,
  submission_id TEXT,
  target_uuid   TEXT,
  target_name   TEXT,
  detail        TEXT
);
CREATE INDEX IF NOT EXISTS audit_at ON audit (at);

-- Exe downloads per day. kind: download (site / browser) | update (the app's self-updater).
CREATE TABLE IF NOT EXISTS downloads (
  day     TEXT NOT NULL,
  kind    TEXT NOT NULL,
  version TEXT NOT NULL,
  n       INTEGER NOT NULL,
  PRIMARY KEY (day, kind, version)
);
