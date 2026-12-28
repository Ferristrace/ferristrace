use core::fmt;

use super::errors::BadSourceLink;

pub(super) const MAX_URL_BYTES: usize = 512;
pub(super) const MAX_TAG_PREFIX_BYTES: usize = 32;
pub(super) const MAX_ROOT_BYTES: usize = 256;
pub(super) const MAX_SERVICE_BYTES: usize = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Forge {
    Github,
    Gitlab,
}

impl Forge {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Gitlab => "gitlab",
        }
    }

    fn admits(self, path: &str) -> Result<(), BadSourceLink> {
        let segments = path.split('/').filter(|part| !part.is_empty()).count();
        match self {
            Self::Github if segments != 2 => Err(BadSourceLink::GithubPath),
            Self::Gitlab if segments < 2 => Err(BadSourceLink::GitlabPath),
            Self::Github | Self::Gitlab => Ok(()),
        }
    }
}

impl TryFrom<&str> for Forge {
    type Error = BadSourceLink;

    fn try_from(spelling: &str) -> Result<Self, Self::Error> {
        match spelling {
            "github" => Ok(Self::Github),
            "gitlab" => Ok(Self::Gitlab),
            _ => Err(BadSourceLink::Forge),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    forge: Forge,
    url: Box<str>,
}

impl Repository {
    pub fn at(forge: Forge, typed: &str) -> Result<Self, BadSourceLink> {
        let typed = typed.trim();
        if typed.len() > MAX_URL_BYTES {
            return Err(BadSourceLink::Url);
        }
        let (scheme, rest) = typed.split_once("://").ok_or(BadSourceLink::Url)?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "https" && scheme != "http" {
            return Err(BadSourceLink::Url);
        }
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let authority = authority.to_ascii_lowercase();
        if !names_a_host(&authority) {
            return Err(BadSourceLink::Url);
        }
        let path = path.trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        if !path.is_empty() && !path.split('/').all(is_path_segment) {
            return Err(BadSourceLink::Url);
        }
        forge.admits(path)?;
        Ok(Self {
            forge,
            url: format!("{scheme}://{authority}/{path}").into(),
        })
    }

    pub fn forge(&self) -> Forge {
        self.forge
    }

    pub fn url(&self) -> &str {
        &self.url
    }
}

fn names_a_host(authority: &str) -> bool {
    let (host, port) = authority
        .split_once(':')
        .map_or((authority, None), |(host, port)| (host, Some(port)));
    let named = host.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    });
    let numbered = port.is_none_or(|port| {
        port.bytes().all(|byte| byte.is_ascii_digit())
            && port.parse::<u16>().is_ok_and(|port| port > 0)
    });
    named && numbered
}

fn is_path_segment(segment: &str) -> bool {
    !matches!(segment, "" | "." | "..")
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagPrefix(Box<str>);

impl TagPrefix {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for TagPrefix {
    type Error = BadSourceLink;

    fn try_from(typed: &str) -> Result<Self, Self::Error> {
        let prefix = typed.trim();
        let shaped = prefix
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/'));
        if prefix.len() > MAX_TAG_PREFIX_BYTES || !shaped || prefix.contains("..") {
            return Err(BadSourceLink::TagPrefix(MAX_TAG_PREFIX_BYTES));
        }
        Ok(Self(prefix.into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeRoot(Box<str>);

impl RuntimeRoot {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for RuntimeRoot {
    type Error = BadSourceLink;

    fn try_from(typed: &str) -> Result<Self, Self::Error> {
        let root = typed.trim();
        if root.len() > MAX_ROOT_BYTES || root.contains(char::is_control) {
            return Err(BadSourceLink::RuntimeRoot(MAX_ROOT_BYTES));
        }
        Ok(Self(root.into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRoot(Box<str>);

impl SourceRoot {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for SourceRoot {
    type Error = BadSourceLink;

    fn try_from(typed: &str) -> Result<Self, Self::Error> {
        let root = typed.trim().trim_matches('/');
        let inside = root.is_empty()
            || root
                .split('/')
                .all(|folder| !matches!(folder, "" | "." | ".."));
        let spelled = !root.contains('\\') && !root.contains(char::is_control);
        if root.len() > MAX_ROOT_BYTES || !inside || !spelled {
            return Err(BadSourceLink::SourceRoot(MAX_ROOT_BYTES));
        }
        Ok(Self(root.into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedService(Box<str>);

impl LinkedService {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for LinkedService {
    type Error = BadSourceLink;

    fn try_from(typed: &str) -> Result<Self, Self::Error> {
        let name = typed.trim();
        if name.is_empty() || name.len() > MAX_SERVICE_BYTES || name.contains(char::is_control) {
            return Err(BadSourceLink::Service(MAX_SERVICE_BYTES));
        }
        Ok(Self(name.into()))
    }
}

impl fmt::Display for LinkedService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
