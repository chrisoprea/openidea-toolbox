-- OpenIDEA Toolbox initial schema (TDD §11.2 + PRD additions)
CREATE TABLE products (
    id TEXT PRIMARY KEY,
    product_key TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    description TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE product_installations (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    display_name TEXT NOT NULL,
    executable_path TEXT NOT NULL UNIQUE,
    installation_path TEXT NOT NULL,
    version TEXT,
    architecture TEXT,
    channel TEXT,
    launch_args TEXT NOT NULL DEFAULT '[]',
    is_default INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'detected',
    detected_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX ux_installations_default ON product_installations(product_id) WHERE is_default = 1;

CREATE TABLE product_capabilities (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    capability_key TEXT NOT NULL,
    supported INTEGER NOT NULL DEFAULT 1,
    capability_version INTEGER NOT NULL DEFAULT 1,
    UNIQUE (product_id, capability_key)
);

CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    canonical_path TEXT NOT NULL UNIQUE,
    project_type TEXT,
    description TEXT,
    is_favorite INTEGER NOT NULL DEFAULT 0,
    is_pinned INTEGER NOT NULL DEFAULT 0,
    git_remote_url TEXT,
    git_branch TEXT,
    missing_at TEXT,
    last_opened_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX ix_projects_name ON projects(name COLLATE NOCASE);
CREATE INDEX ix_projects_last_opened ON projects(last_opened_at);

CREATE TABLE project_technologies (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    technology TEXT NOT NULL,
    detected_version TEXT,
    detected_at TEXT NOT NULL,
    UNIQUE (project_id, technology)
);
CREATE INDEX ix_project_technologies_tech ON project_technologies(technology);

CREATE TABLE workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE workspace_projects (
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (workspace_id, project_id)
);

CREATE TABLE workspace_products (
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    product_id TEXT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    installation_id TEXT REFERENCES product_installations(id) ON DELETE SET NULL,
    configuration TEXT NOT NULL DEFAULT '{}',
    PRIMARY KEY (workspace_id, product_id)
);

CREATE TABLE project_groups (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE project_group_assignments (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    group_id TEXT NOT NULL REFERENCES project_groups(id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, group_id)
);

CREATE TABLE project_tags (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE project_tag_assignments (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES project_tags(id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, tag_id)
);

CREATE TABLE environments (
    id TEXT PRIMARY KEY,
    tool_key TEXT NOT NULL,
    version TEXT,
    executable_path TEXT NOT NULL UNIQUE,
    architecture TEXT,
    source TEXT NOT NULL,
    detected_at TEXT NOT NULL
);
CREATE INDEX ix_environments_tool ON environments(tool_key);

CREATE TABLE updates (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    installation_id TEXT REFERENCES product_installations(id) ON DELETE CASCADE,
    installed_version TEXT,
    available_version TEXT,
    release_channel TEXT,
    release_url TEXT,
    checked_at TEXT NOT NULL,
    status TEXT NOT NULL
);

CREATE TABLE activity_logs (
    id TEXT PRIMARY KEY,
    event_type TEXT NOT NULL,
    entity_type TEXT,
    entity_id TEXT,
    metadata TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);
CREATE INDEX ix_activity_created ON activity_logs(created_at);
CREATE INDEX ix_activity_type ON activity_logs(event_type);

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE scan_roots (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE scan_index (
    path TEXT PRIMARY KEY,
    dir_mtime INTEGER NOT NULL,
    scanned_at TEXT NOT NULL
);
