extern crate self as ferristrace_application;

mod access;
mod agents;
mod alerts;
#[cfg(test)]
mod alerts_exceptions_tests;
#[cfg(test)]
mod alerts_key_expiry_tests;
#[cfg(test)]
mod alerts_llm_tests;
#[cfg(test)]
mod alerts_quota_tests;
#[cfg(test)]
mod alerts_silence_tests;
mod audit;
mod catalogue;
mod dashboards;
mod digest;
mod explore;
mod export;
mod identity;
mod inbox;
mod incidents;
mod ingestion;
mod issues;
mod llm;
mod logs;
mod metrics;
mod oncall;
mod organisation;
mod panel_queries;
mod postmortems;
mod profile;
mod provisioning;
mod push;
pub mod registry;
mod releases;
mod roster;
mod source;
mod stack;
mod status;
mod subscriptions;
mod teams;
mod usage;
mod views;
mod workspace;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use alerts::SignalReaders;
pub use ferristrace_macros::{repository, transactional};
pub use ingestion::Ingestion;
pub use issues::IssueRuling;
pub use stack::{Adapters, Ferristrace, Stack};
pub use subscriptions::{BillingError, BillingRead, WebhookApplyError};
pub use usage::{OverageReport, UsageBackfill};

#[cfg(test)]
mod fakes;
#[cfg(test)]
mod recording;
#[cfg(test)]
mod tests;
