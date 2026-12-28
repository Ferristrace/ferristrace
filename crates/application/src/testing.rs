use core::future::Future;

pub use ferristrace_domain::testing::{
    AlertLedger, Beeper, Bench, Couriered, Crew, IncidentLedger, Notebook, OncallLedger,
    PostmortemLedger, PriceLedger, QueuedLetter, StatusLedger,
};
use ferristrace_domain::{
    AccountId, Admission, AgentToken, AgentTokens, Aggregation, AlertMailer, ApiKey, ApiKeys,
    ApiSecret, AuditEntry, AuditFilter, AuditPage, AuditTrail, BillingGateway, BillingHour,
    Buckets, CallPage, CallQuery, Carried, CheckoutUrl, Clock, ClusterFilter, ClusterReader,
    ClusterSnapshot, Counted, CustomerRef, DecompressedBytes, DeliveryError, Deploy, DeployFeed,
    Deployed, Device, Dispatch, Email, EmailList, Fingerprint, GatewayError, InfraFilter,
    InfraReader, IngestKey, IssueFilter, IssueHistories, IssueReader, IssuedKey, KeyExpiries,
    KeyExpiry, KeyId, KeyName, KeyScopes, Letter, LlmReader, LogBucket, LogPage, LogQuery,
    LogReader, LogRecord, LogSink, Lookback, Metric, MetricDescriptor, MetricKind, MetricQuery,
    MetricReader, MetricSink, Occurrence, PageDispatch, PageSize, PortalUrl, PriceRef, ProjectId,
    PushRefused, Pusher, QuotaPolicy, ReadGrant, Recalled, Release, ReleaseDetail, ReleaseFilter,
    ReleaseReader, Resource, Scope, SeenModel, SeriesSet, ServiceEdge, ServiceFilter,
    ServiceSeries, ServiceSummary, SessionToken, SinkError, Span, SpanCursor, SpanPage, SpanPages,
    SpanReader, SpanSink, SpendQuery, SpendRead, StatusMailer, StoreError, TenantDirectory,
    TenantId, TokenRefusal, TraceFilter, TraceId, TraceSummary, UnixSeconds, UnknownKey,
    UsageMeter, UsageReader, UserRefusal, UserTokens, VerifiedToken, WebhookError, WebhookEvent,
    WebhookSecret, WebhookSender, WebhookUrl, Window,
};

use crate::registry::{Settle, UnitOfWork};

pub trait Untransacted: Send + Sync + 'static {}

impl<T: Untransacted> UnitOfWork for T {
    type Tx = ();

    fn transaction<R, E, F, Fut>(
        &self,
        _unavailable: impl Fn() -> E + Send,
        _settle: Settle,
        work: F,
    ) -> impl Future<Output = Result<R, E>> + Send
    where
        R: Send,
        E: Send,
        F: FnOnce(Self::Tx) -> Fut + Send,
        Fut: Future<Output = Result<R, E>> + Send,
    {
        work(())
    }
}

#[derive(Debug, Default)]
pub struct Inert(());

impl Clock for Inert {
    fn now(&self) -> UnixSeconds {
        UnixSeconds::new(0)
    }
}

impl AlertMailer for Inert {
    async fn send_alert(&self, _to: &EmailList, _dispatch: &Dispatch) -> Result<(), DeliveryError> {
        Err(DeliveryError::new("no mail relay is configured"))
    }

    async fn send_page(&self, _to: &Email, _dispatch: &PageDispatch) -> Result<(), DeliveryError> {
        Err(DeliveryError::new("no mail relay is configured"))
    }
}

impl Pusher for Inert {
    fn public_key(&self) -> &'static str {
        ""
    }

    async fn send_page(&self, _to: &Device, _dispatch: &PageDispatch) -> Result<(), PushRefused> {
        Err(PushRefused::Failed(DeliveryError::new(
            "push is not configured",
        )))
    }
}

impl StatusMailer for Inert {
    async fn send_status(&self, _to: &Email, _letter: &Letter) -> Result<(), DeliveryError> {
        Err(DeliveryError::new("no mail relay is configured"))
    }
}

impl WebhookSender for Inert {
    fn admits(&self, _url: &WebhookUrl) -> bool {
        false
    }

    async fn send(
        &self,
        _url: &WebhookUrl,
        _secret: &WebhookSecret,
        _dispatch: &Dispatch,
    ) -> Result<(), DeliveryError> {
        Err(DeliveryError::new("no webhook sender is configured"))
    }

    async fn send_chat(
        &self,
        _chat: ferristrace_domain::Chat,
        _url: &WebhookUrl,
        _design: &ferristrace_domain::Design,
        _dispatch: &Dispatch,
    ) -> Result<(), DeliveryError> {
        Err(DeliveryError::new("no webhook sender is configured"))
    }

    fn render_chat(
        &self,
        _chat: ferristrace_domain::Chat,
        _design: &ferristrace_domain::Design,
        _dispatch: &Dispatch,
    ) -> String {
        String::from("{}")
    }

    async fn send_incident(
        &self,
        _chat: ferristrace_domain::Chat,
        _url: &WebhookUrl,
        _notice: &ferristrace_domain::IncidentNotice,
    ) -> Result<(), DeliveryError> {
        Err(DeliveryError::new("no webhook sender is configured"))
    }
}

impl ferristrace_domain::CulpritReader for Inert {
    async fn culprits(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
        _signal: &ferristrace_domain::Signal,
        _window: ferristrace_domain::Window,
    ) -> Result<ferristrace_domain::Culprits, StoreError> {
        Ok(ferristrace_domain::Culprits::default())
    }
}

impl ferristrace_domain::ServicePulse for Inert {
    async fn heard(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
        _service: &str,
        _window: ferristrace_domain::Window,
    ) -> Result<u64, StoreError> {
        Ok(0)
    }
}

impl ferristrace_domain::NewIssues for Inert {
    async fn first_seen(
        &self,
        _tenant: TenantId,
        _project: Option<ProjectId>,
        _service: Option<&str>,
        _window: ferristrace_domain::Window,
    ) -> Result<Vec<ferristrace_domain::Counted>, StoreError> {
        Ok(Vec::new())
    }
}

impl ferristrace_domain::PlacementReader for Inert {
    async fn placements(
        &self,
        _tenant: TenantId,
        _window: ferristrace_domain::Window,
        _project: Option<ProjectId>,
    ) -> Result<ferristrace_domain::Placements, StoreError> {
        Ok(ferristrace_domain::Placements::default())
    }
}

impl SpanReader for Inert {
    async fn services(
        &self,
        _tenant: TenantId,
        _filter: &ServiceFilter,
    ) -> Result<Vec<ServiceSummary>, StoreError> {
        Ok(Vec::new())
    }

    async fn operations(
        &self,
        _tenant: TenantId,
        _service: &str,
        _filter: &ServiceFilter,
    ) -> Result<Vec<ServiceSummary>, StoreError> {
        Ok(Vec::new())
    }

    async fn dependencies(
        &self,
        _tenant: TenantId,
        _filter: &ServiceFilter,
    ) -> Result<Vec<ServiceEdge>, StoreError> {
        Ok(Vec::new())
    }

    async fn series(
        &self,
        _tenant: TenantId,
        _service: Option<&str>,
        _filter: &ServiceFilter,
    ) -> Result<ServiceSeries, StoreError> {
        Ok(ServiceSeries::default())
    }

    async fn traces(
        &self,
        _tenant: TenantId,
        _filter: &TraceFilter,
    ) -> Result<Vec<TraceSummary>, StoreError> {
        Ok(Vec::new())
    }

    async fn trace(
        &self,
        _tenant: TenantId,
        _id: TraceId,
        _project: Option<ProjectId>,
    ) -> Result<Vec<Span>, StoreError> {
        Ok(Vec::new())
    }
}

impl SpanPages for Inert {
    async fn page(
        &self,
        _org: TenantId,
        _after: Option<&SpanCursor>,
        _limit: u32,
    ) -> Result<SpanPage, StoreError> {
        Ok(SpanPage::default())
    }
}

impl IssueHistories for Inert {
    async fn histories(
        &self,
        _tenant: TenantId,
        _of: &[Lookback],
        _window: Window,
    ) -> Result<Vec<Recalled>, StoreError> {
        Ok(Vec::new())
    }
}

impl IssueReader for Inert {
    async fn issues(
        &self,
        _tenant: TenantId,
        _filter: &IssueFilter,
    ) -> Result<Vec<Counted>, StoreError> {
        Ok(Vec::new())
    }

    async fn occurrences(
        &self,
        _tenant: TenantId,
        _project: ProjectId,
        _print: Fingerprint,
        _window: Window,
        _limit: u32,
    ) -> Result<Vec<Occurrence>, StoreError> {
        Ok(Vec::new())
    }
}

impl UsageMeter for Inert {
    async fn record_ingest(
        &self,
        _tenant: TenantId,
        _project: Option<ProjectId>,
        _decompressed: DecompressedBytes,
        _carried: Carried,
    ) {
    }
}

impl UsageReader for Inert {
    async fn used(&self, _tenant: TenantId) -> DecompressedBytes {
        DecompressedBytes::new(0)
    }
}

impl UserTokens for Inert {
    async fn verify(&self, _token: &str) -> Result<SessionToken, UserRefusal> {
        Err(UserRefusal::Off)
    }
}

pub const PERSON_PREFIX: &str = "ft.person.";

#[derive(Debug, Clone, Copy, Default)]
pub struct Bearers;

impl UserTokens for Bearers {
    async fn verify(&self, token: &str) -> Result<SessionToken, UserRefusal> {
        if token.starts_with(PERSON_PREFIX) {
            Ok(SessionToken::for_subject(token))
        } else {
            Err(UserRefusal::NotAPerson)
        }
    }
}

impl SpanSink for Inert {
    async fn accept(&self, _scope: Scope, _spans: Vec<Span>) -> Result<(), SinkError> {
        Ok(())
    }
}

impl LogSink for Inert {
    async fn accept_logs(&self, _scope: Scope, _records: Vec<LogRecord>) -> Result<(), SinkError> {
        Ok(())
    }
}

impl MetricSink for Inert {
    async fn accept_metrics(&self, _scope: Scope, _metrics: Vec<Metric>) -> Result<(), SinkError> {
        Ok(())
    }
}

impl MetricReader for Inert {
    async fn catalogue(
        &self,
        _org: TenantId,
        _search: Option<&str>,
        _project: Option<ProjectId>,
    ) -> Result<Vec<MetricDescriptor>, StoreError> {
        Ok(Vec::new())
    }

    async fn series(
        &self,
        _org: TenantId,
        _kind: MetricKind,
        _aggregation: Aggregation,
        query: &MetricQuery,
    ) -> Result<SeriesSet, StoreError> {
        Ok(SeriesSet {
            step_nanos: query.step_nanos(),
            ..SeriesSet::default()
        })
    }
}

impl ReleaseReader for Inert {
    async fn releases(
        &self,
        _org: TenantId,
        _filter: &ReleaseFilter,
    ) -> Result<Vec<Release>, StoreError> {
        Ok(Vec::new())
    }

    async fn release(
        &self,
        _org: TenantId,
        _service: &str,
        _version: &str,
        _project: Option<ProjectId>,
    ) -> Result<Option<ReleaseDetail>, StoreError> {
        Ok(None)
    }

    async fn deploys(
        &self,
        _org: TenantId,
        _filter: &ReleaseFilter,
    ) -> Result<Vec<Deploy>, StoreError> {
        Ok(Vec::new())
    }
}

impl LlmReader for Inert {
    async fn calls(&self, _org: TenantId, _query: &CallQuery) -> Result<CallPage, StoreError> {
        Ok(CallPage::default())
    }

    async fn spend(&self, _org: TenantId, _query: &SpendQuery) -> Result<SpendRead, StoreError> {
        Ok(SpendRead::default())
    }

    async fn models(
        &self,
        _org: TenantId,
        _window: Window,
        _project: Option<ProjectId>,
    ) -> Result<Vec<SeenModel>, StoreError> {
        Ok(Vec::new())
    }
}

impl DeployFeed for Inert {
    async fn deployed(&self, _window: Window) -> Result<Vec<Deployed>, StoreError> {
        Ok(Vec::new())
    }
}

impl ClusterReader for Inert {
    async fn snapshot(
        &self,
        _org: TenantId,
        _window: Window,
        _filter: &ClusterFilter,
    ) -> Result<ClusterSnapshot, StoreError> {
        Ok(ClusterSnapshot::default())
    }
}

impl InfraReader for Inert {
    async fn resources(
        &self,
        _org: TenantId,
        _figures: Window,
        _filter: &InfraFilter,
    ) -> Result<Vec<Resource>, StoreError> {
        Ok(Vec::new())
    }
}

impl LogReader for Inert {
    async fn search(&self, _org: TenantId, _query: &LogQuery) -> Result<LogPage, StoreError> {
        Ok(LogPage::default())
    }

    async fn histogram(
        &self,
        _org: TenantId,
        _query: &LogQuery,
        _buckets: Buckets,
    ) -> Result<Vec<LogBucket>, StoreError> {
        Ok(Vec::new())
    }
}

impl QuotaPolicy for Inert {
    async fn admit(&self, _tenant: TenantId, _incoming: DecompressedBytes) -> Admission {
        Admission::Within
    }
}

impl BillingGateway for Inert {
    async fn checkout_url(
        &self,
        _org: TenantId,
        _customer: Option<&CustomerRef>,
        _price: &PriceRef,
        _overage_price: Option<&PriceRef>,
        _success_url: &str,
        _cancel_url: &str,
    ) -> Result<(CheckoutUrl, CustomerRef), GatewayError> {
        Err(GatewayError::Unreachable)
    }

    async fn portal_url(
        &self,
        _customer: &CustomerRef,
        _return_url: &str,
    ) -> Result<PortalUrl, GatewayError> {
        Err(GatewayError::Unreachable)
    }

    async fn report_usage(
        &self,
        _customer: &CustomerRef,
        _hour: BillingHour,
        _over_by: DecompressedBytes,
    ) -> Result<(), GatewayError> {
        Err(GatewayError::Unreachable)
    }

    fn verify(&self, _signature: &str, _body: &[u8]) -> Result<WebhookEvent, WebhookError> {
        Err(WebhookError::BadSignature)
    }
}

impl TenantDirectory for Inert {
    async fn resolve(&self, _key: &IngestKey) -> Result<Scope, UnknownKey> {
        Err(UnknownKey)
    }
}

impl ApiKeys for Inert {
    async fn list(&self, _org: TenantId) -> Result<Vec<ApiKey>, StoreError> {
        Ok(Vec::new())
    }

    async fn issue(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
        _name: &KeyName,
        _scopes: &KeyScopes,
        _by: AccountId,
        _expiry: Option<KeyExpiry>,
    ) -> Result<IssuedKey, StoreError> {
        Err(StoreError::Unreachable)
    }

    async fn revoke(&self, _org: TenantId, _id: KeyId) -> Result<bool, StoreError> {
        Ok(false)
    }

    async fn grant_for(&self, _secret: &ApiSecret) -> Result<Option<ReadGrant>, StoreError> {
        Ok(None)
    }
}

impl AgentTokens for Inert {
    async fn verify(&self, _token: &AgentToken) -> Result<VerifiedToken, TokenRefusal> {
        Err(TokenRefusal::Off)
    }
}

impl AuditTrail for Inert {
    async fn record(&self, _entry: &AuditEntry) -> Result<(), StoreError> {
        Ok(())
    }

    async fn list(
        &self,
        _org: TenantId,
        _filter: &AuditFilter,
        _page: PageSize,
    ) -> Result<AuditPage, StoreError> {
        Ok(AuditPage::default())
    }
}

impl KeyExpiries for Inert {
    async fn soonest_expiry(
        &self,
        _org: TenantId,
        _project: Option<ProjectId>,
    ) -> Result<Option<u64>, StoreError> {
        Ok(None)
    }
}
