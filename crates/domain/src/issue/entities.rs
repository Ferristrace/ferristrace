use super::value_objects::{Counted, Decision, History, Regression, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub counted: Counted,
    pub decision: Decision,
    pub introduced_in: Option<Box<str>>,
    pub regression: Option<Regression>,
}

impl Issue {
    pub fn of(counted: Counted, decision: Decision, history: History) -> Self {
        let regression = match decision.status {
            Status::Ignored => None,
            Status::Resolved => returned(&counted, &decision).then_some(Regression {
                version: history.returned_in,
            }),
            Status::Unresolved => history
                .deploys
                .into_iter()
                .filter(|deploy| {
                    deploy.spiked() && Some(&deploy.version) != history.introduced_in.as_ref()
                })
                .max_by_key(|deploy| deploy.at_unix_nanos)
                .map(|deploy| Regression {
                    version: Some(deploy.version),
                }),
        };
        Self {
            counted,
            decision,
            introduced_in: history.introduced_in,
            regression,
        }
    }
}

pub(super) fn returned(counted: &Counted, decision: &Decision) -> bool {
    decision.status == Status::Resolved
        && counted.last_seen_unix_nanos > decision.decided_at_unix_nanos
}
