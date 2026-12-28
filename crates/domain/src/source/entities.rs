use super::value_objects::{LinkedService, Repository, RuntimeRoot, SourceRoot, TagPrefix};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLink {
    pub service: Option<LinkedService>,
    pub repository: Repository,
    pub tag_prefix: TagPrefix,
    pub runtime_root: RuntimeRoot,
    pub source_root: SourceRoot,
}
