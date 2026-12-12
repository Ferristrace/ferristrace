use core::future::Future;

use ferristrace_domain::digest::{Section, Sections, Usage, slowest, top_errors};
use ferristrace_domain::{
    Clock, DecompressedBytes, DigestMailer, DigestSource, IssueFilter, IssueReader, Mailed,
    Postman, ServiceFilter, SpanReader, StoreError, TenantId, UsageHistory, UsageReader, Window,
};

use crate::registry::DigestRepos;
use crate::{Ferristrace, Stack, transactional};

const EVERY_GROUP: u32 = 500;

#[derive(Debug)]
struct Week<'a, H, I, P, M> {
    history: H,
    issues: Option<&'a I>,
    spans: Option<&'a P>,
    meter: &'a M,
}

impl<H, I, P, M> DigestSource for Week<'_, H, I, P, M>
where
    H: UsageHistory + Sync,
    I: IssueReader + Sync,
    P: SpanReader + Sync,
    M: UsageReader + Sync,
{
    async fn sections(&self, org: TenantId, window: Window) -> Result<Sections, StoreError> {
        let errors = match self.issues {
            None => Section::Unavailable,
            Some(issues) => Section::Ready(top_errors(
                issues
                    .issues(org, &IssueFilter::over(window).at_most(EVERY_GROUP))
                    .await?,
            )),
        };
        let slowest = match self.spans {
            None => Section::Unavailable,
            Some(spans) => Section::Ready(slowest(
                spans.services(org, &ServiceFilter::over(window)).await?,
            )),
        };
        let included = self.history.included(org).await?;
        Ok(Sections {
            errors,
            slowest,
            usage: Usage {
                used_bytes: self.meter.used(org).await.get(),
                included_bytes: included.ingest.map(DecompressedBytes::get),
            },
        })
    }
}

impl<S: Stack> Ferristrace<S>
where
    S::Repos: DigestRepos,
    S::Mailer: DigestMailer,
{
    #[allow(clippy::manual_async_fn)]
    pub fn send_digests(&self) -> impl Future<Output = Result<Mailed, StoreError>> + Send {
        async move { self.digest_once().await }
    }

    #[transactional(inbox, alert_duty, usage_history, unavailable = StoreError::Unreachable)]
    async fn digest_once(&self) -> Result<Mailed, StoreError> {
        let week = Week {
            history: usage_history,
            issues: self.issue_store.as_ref(),
            spans: self.span_store.as_ref(),
            meter: &self.meter,
        };
        Postman::new(inbox, alert_duty, &week, &self.mailer)
            .tick(self.clock.now())
            .await
    }
}
