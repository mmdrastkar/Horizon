CREATE TABLE organizations (
 id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL,
 hybrid INTEGER NOT NULL DEFAULT 0, control INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE members (
 id INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations, name TEXT NOT NULL,
 role TEXT NOT NULL CHECK(role IN ('owner','admin','technician','employee','auditor')),
 digest TEXT UNIQUE NOT NULL, active INTEGER DEFAULT 1, UNIQUE(org,name)
);
CREATE TABLE groups (
 id INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations, name TEXT NOT NULL, UNIQUE(org,name)
);
CREATE TABLE devices (
 id INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations,
 name TEXT NOT NULL, team INTEGER NOT NULL REFERENCES groups, digest TEXT NOT NULL UNIQUE, active INTEGER DEFAULT 1, UNIQUE(org,name)
);
CREATE TABLE invites (
 digest TEXT PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations, team INTEGER NOT NULL REFERENCES groups,
 expires INTEGER NOT NULL
);
CREATE TABLE assignments (
 org INTEGER NOT NULL REFERENCES organizations, member INTEGER NOT NULL REFERENCES members,
 team INTEGER NOT NULL REFERENCES groups, PRIMARY KEY(org,member,team)
);
CREATE TABLE sessions (
 id INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations, device INTEGER NOT NULL REFERENCES devices,
 member INTEGER NOT NULL REFERENCES members, fingerprint TEXT NOT NULL, ticket TEXT UNIQUE, expires INTEGER NOT NULL,
 created INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'requested', ended INTEGER
);
CREATE TABLE audit (
 id INTEGER PRIMARY KEY, org INTEGER NOT NULL REFERENCES organizations, actor TEXT NOT NULL,
 action TEXT NOT NULL, entity INTEGER, at INTEGER NOT NULL
);
CREATE INDEX sessions_org ON sessions(org,id);
CREATE INDEX audit_org ON audit(org,id);
PRAGMA user_version=1;
