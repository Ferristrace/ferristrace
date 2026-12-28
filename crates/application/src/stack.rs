use ferristrace_domain::{
    AckKey, AgentTokens, AlertMailer, BillingGateway, Clock, ClusterReader, CulpritReader,
    DeployFeed, ESCALATE_AFTER_SECS, InfraReader, IssueHistories, IssueReader, LinkKey, LlmReader,
    LogReader, LogSink, MetricReader, MetricSink, NewIssues, Photos, PlacementReader, Pusher,
    QuotaPolicy, ReleaseReader, ServicePulse, SpanPages, SpanReader, SpanSink, StatusMailer,
    TenantDirectory, UsageMeter, UsageReader, UserTokens, WebhookSender,
};

use ferristrace_domain::telemetry::{Allowances, PriceList};

use crate::registry::UnitOfWork;

pub trait Stack: Send + Sync + 'static {
    type Repos: UnitOfWork;
    type Clock: Clock + Send + Sync + 'static;
    type Mailer: AlertMailer + StatusMailer + Send + Sync + 'static;
    type Pusher: Pusher + Send + Sync + 'static;
    type Photos: Photos + Send + Sync + 'static;
    type SpanStore: SpanReader
        + SpanPages
        + PlacementReader
        + CulpritReader
        + ServicePulse
        + Send
        + Sync
        + 'static;
    type IssueStore: IssueReader
        + IssueHistories
        + NewIssues
        + ReleaseReader
        + LlmReader
        + DeployFeed
        + Send
        + Sync
        + 'static;
    type LogStore: LogReader + CulpritReader + Send + Sync + 'static;
    type MetricStore: MetricReader + ClusterReader + InfraReader + Send + Sync + 'static;
    type Meter: UsageMeter + UsageReader + Send + Sync + 'static;
    type Users: UserTokens + Send + Sync + 'static;
    type Agents: AgentTokens + Send + Sync + 'static;
    type Sink: SpanSink + LogSink + MetricSink + Send + Sync + 'static;
    type Quota: QuotaPolicy + Send + Sync + 'static;
    type Directory: TenantDirectory + Send + Sync + 'static;
    type Webhooks: WebhookSender + Send + Sync + 'static;
    type Billing: BillingGateway + Send + Sync + 'static;
}

#[derive(Debug)]
pub struct Adapters<S: Stack> {
    pub clock: S::Clock,
    pub mailer: S::Mailer,
    pub webhooks: S::Webhooks,
    pub photos: S::Photos,
    pub meter: S::Meter,
    pub span_store: Option<S::SpanStore>,
    pub issue_store: Option<S::IssueStore>,
    pub log_store: Option<S::LogStore>,
    pub metric_store: Option<S::MetricStore>,
    pub users: Option<S::Users>,
    pub billing: Option<S::Billing>,
}

#[derive(Debug)]
pub struct Ferristrace<S: Stack> {
    pub(crate) repos: S::Repos,
    pub(crate) clock: S::Clock,
    pub(crate) mailer: S::Mailer,
    pub(crate) pusher: Option<S::Pusher>,
    pub(crate) webhooks: S::Webhooks,
    pub(crate) photos: S::Photos,
    pub(crate) meter: S::Meter,
    pub(crate) span_store: Option<S::SpanStore>,
    pub(crate) issue_store: Option<S::IssueStore>,
    pub(crate) log_store: Option<S::LogStore>,
    pub(crate) metric_store: Option<S::MetricStore>,
    pub(crate) users: Option<S::Users>,
    pub(crate) agents: Option<S::Agents>,
    pub(crate) billing: Option<S::Billing>,
    pub(crate) ack_key: Option<AckKey>,
    pub(crate) status_key: Option<LinkKey>,
    pub(crate) escalate_after_secs: u64,
    pub(crate) prices: Option<PriceList>,
    pub(crate) allowances: Option<Allowances>,
}

impl<S: Stack> Ferristrace<S> {
    #[must_use]
    pub fn with_ack_key(mut self, key: Option<AckKey>) -> Self {
        self.ack_key = key;
        self
    }

    #[must_use]
    pub fn with_pusher(mut self, pusher: Option<S::Pusher>) -> Self {
        self.pusher = pusher;
        self
    }

    #[must_use]
    pub fn with_agent_tokens(mut self, tokens: Option<S::Agents>) -> Self {
        self.agents = tokens;
        self
    }

    #[must_use]
    pub fn with_status_key(mut self, key: Option<LinkKey>) -> Self {
        self.status_key = key;
        self
    }

    #[must_use]
    pub fn with_prices(mut self, prices: Option<PriceList>) -> Self {
        self.prices = prices;
        self
    }

    #[must_use]
    pub fn with_allowances(mut self, allowances: Option<Allowances>) -> Self {
        self.allowances = allowances;
        self
    }

    #[must_use]
    pub fn escalating_after(mut self, secs: u64) -> Self {
        self.escalate_after_secs = secs;
        self
    }

    pub fn new(repos: S::Repos, adapters: Adapters<S>) -> Self {
        Self {
            repos,
            clock: adapters.clock,
            mailer: adapters.mailer,
            pusher: None,
            webhooks: adapters.webhooks,
            photos: adapters.photos,
            meter: adapters.meter,
            span_store: adapters.span_store,
            issue_store: adapters.issue_store,
            log_store: adapters.log_store,
            metric_store: adapters.metric_store,
            users: adapters.users,
            billing: adapters.billing,
            agents: None,
            ack_key: None,
            status_key: None,
            escalate_after_secs: ESCALATE_AFTER_SECS,
            prices: None,
            allowances: None,
        }
    }
}
