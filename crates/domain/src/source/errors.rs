use crate::organisation::WhoamiError;
use crate::store::StoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BadSourceLink {
    #[error("a forge is github or gitlab")]
    Forge,
    #[error(
        "a repository url starts with https:// or http://, names a host, and holds no \
         credentials, query or fragment"
    )]
    Url,
    #[error("a github repository url ends with the owner and the repository, as in /acme/shop")]
    GithubPath,
    #[error("a gitlab repository url ends with the group and the project, as in /acme/shop")]
    GitlabPath,
    #[error("a tag prefix is at most {0} letters, digits, dots, dashes, underscores or slashes")]
    TagPrefix(usize),
    #[error("a runtime root is one line of at most {0} bytes")]
    RuntimeRoot(usize),
    #[error("a source root is a folder of the repository, of at most {0} bytes")]
    SourceRoot(usize),
    #[error("a service name is one line of 1 to {0} bytes")]
    Service(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error("no live session carries this token")]
    NoSession,
    #[error("this session holds no membership of that organisation")]
    NotYours,
    #[error("the repositories of a project are an administrator's to link")]
    NotYoursToChange,
    #[error("no project of this organisation carries that id")]
    NoSuchProject,
    #[error("no repository is linked there")]
    NotLinked,
    #[error("a store could not be reached")]
    StoreUnreachable,
}

impl From<WhoamiError> for SourceError {
    fn from(error: WhoamiError) -> Self {
        match error {
            WhoamiError::NoSession => Self::NoSession,
            WhoamiError::StoreUnreachable => Self::StoreUnreachable,
        }
    }
}

impl From<StoreError> for SourceError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unreachable => Self::StoreUnreachable,
        }
    }
}
