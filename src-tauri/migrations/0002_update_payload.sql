-- Full update status snapshot (release notes, dates) so the UI can render without re-fetching.
ALTER TABLE updates ADD COLUMN payload TEXT;
CREATE UNIQUE INDEX ux_updates_installation ON updates(installation_id);
