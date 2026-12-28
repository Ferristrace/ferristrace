CREATE TABLE project_source_links (
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    service text CHECK (service <> ''),
    forge text NOT NULL CHECK (forge IN ('github', 'gitlab')),
    url text NOT NULL,
    tag_prefix text NOT NULL,
    runtime_root text NOT NULL,
    source_root text NOT NULL
);

CREATE UNIQUE INDEX project_source_links_one_per_service
    ON project_source_links (project_id, (COALESCE(service, '')));
