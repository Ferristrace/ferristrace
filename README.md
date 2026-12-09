# FerrisTrace

Find what broke. Fix it and go back to bed.

FerrisTrace is open source observability you host yourself. Traces, logs and
metrics arrive over OpenTelemetry (OTLP). The same application runs the alerts,
the incidents, the on-call rotation and a public status page. It is built for
the developer on call in a small team with no platform team, and for the SRE
who lives in production all day. Everyone signs in through FerrisKey, so
FerrisTrace stores no password.

Documentation: <https://docs.ferristrace.dev>

<!--
Screenshot: the Overview page (/) in the dark theme, on a project with live
traffic and one open incident, the sidebar open, 1600x1000.
Uncomment the line below once docs/assets/overview.png exists.
![The FerrisTrace overview](docs/assets/overview.png)
-->

## What you get

Signals:

- **Traces** over OTLP gRPC or HTTP, protobuf or JSON, with search and saved views.
- **Logs** kept beside the spans, searched with a volume histogram.
- **Metrics**: gauges, sums and explicit-bucket histograms, with their exemplars.
- **Services**: request rate, errors and latency percentiles per operation, and a service map.
- **Kubernetes**: nodes, workloads and pods from the Collector's metrics, and a placement filter on every signal.
- **Issues**: exceptions grouped into issues, each with a status and an owner.
- **Releases** taken from `service.version`, with a deploy marker per environment.
- **Dashboards** whose panels query traces, logs and metrics.
- **AI spend**: LLM calls from the OpenTelemetry GenAI attributes, with their cost by feature, model or customer.

Incidents:

- **Alerts** on traces, logs, metrics or LLM spend, sent by email or signed webhook.
- **Incidents** with severities, an append-only timeline and attached evidence.
- **On-call** schedules per team, with escalation when a page goes unacknowledged.
- **Postmortems** drafted from the incident timeline.
- **Status pages**, public, with email subscriptions and scheduled maintenance.

Platform:

- **Organisations, projects and teams**, with an audit log of every change.
- **An MCP server** behind a gateway that applies your Cedar policies.
- **An installable app** for phones, which keeps the incidents you last opened readable offline.
- **Signed images** for linux/amd64 and linux/arm64, and a Helm chart.

## Quick start

```sh
echo '127.0.0.1 ferriskey' | sudo tee -a /etc/hosts
cd deploy
docker compose up --build --detach
docker compose exec server ferristrace bootstrap --email you@example.com
```

The hosts line is the one thing the stack cannot do for you: the browser and
the server have to reach FerrisKey under the same name. Create a user with
that address in the `ferristrace` realm of FerrisKey's console at
<http://ferriskey:5555> (`admin` / `admin`, marking the address verified),
then sign in at <http://localhost:4318> with *Continue with FerrisKey*.

Send a first trace with an ingest key:

```sh
docker compose exec server ferristrace issue-key --org <the printed org id>

START=$(( $(date +%s) * 1000000000 ))
END=$(( START + 250000000 ))
curl -X POST http://localhost:4318/v1/traces \
  -H 'authorization: Bearer <the printed key>' \
  -H 'content-type: application/json' \
  -d '{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeSpans":[{"spans":[{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"eee19b7ec3c1b174","name":"pay","kind":2,"startTimeUnixNano":"'$START'","endTimeUnixNano":"'$END'"}]}]}]}'
```

The `checkout` service shows up under Traces. To instrument an application,
see [OpenTelemetry SDKs](https://docs.ferristrace.dev/en/ferristrace/sending-data/opentelemetry-sdks).
Every setting is in the
[configuration reference](https://docs.ferristrace.dev/en/ferristrace/reference/configuration).

## Kubernetes

```sh
helm install ferristrace oci://ghcr.io/ferristrace/charts/ferristrace \
  --version 0.1.1 -n ferristrace --create-namespace -f my-values.yaml
```

Postgres, ClickHouse and Redis come from outside. See
[Kubernetes with Helm](https://docs.ferristrace.dev/en/ferristrace/getting-started/kubernetes-helm)
and the [chart's values](charts/ferristrace/README.md).

## MCP

Claude Code, Claude Desktop or any MCP client can read FerrisTrace and act on
incidents through a gateway that asks FerrisKey, call by call, what the person
may do; the rules are your own Cedar policies. See
[MCP gateway](https://docs.ferristrace.dev/en/ferristrace/ai-agents-and-mcp/mcp-gateway).

## Architecture

| Path | What it holds |
| --- | --- |
| `crates/domain` | The domain, one directory per bounded context: value objects, entities, port traits, domain services. Depends on nothing that does I/O. |
| `crates/application` | The use cases: each control plane use case runs in one transaction through the unit of work port. |
| `crates/macros` | `#[repository]` and `#[transactional]`. |
| `crates/otlp` | OTLP protobuf in, domain spans out. |
| `crates/postgres` | The control plane adapters and their migrations. |
| `crates/clickhouse` | The span store adapters and their migrations. |
| `crates/redis` | The usage counter. |
| `crates/infra` | S3 photos, SMTP, OIDC, the secret seal, clocks, in-memory adapters. |
| `crates/api` | The driving adapters: the HTTP routers, the OTLP gRPC service, the DTOs. |
| `apps/server` | The binary: configuration, wiring, the CLI, the server. |
| `apps/mcp`, `apps/mcp-gateway` | The MCP server and the policy gateway in front of it. |
| `web` | The front end: React, Vite, TypeScript. |
| `deploy` | The self-hosted stack and its guide. |
| `docs/adr` | Every architecture decision, in the order it was taken. |

Dependencies point inward: the adapter crates know `crates/application`
and `crates/domain`, `crates/api` knows `crates/application`, and neither
the application nor the domain knows any of them. `apps/server` is the only
place that names a concrete adapter. See ADR 0023 and ADR 0024.

## Releases

A tag `vX.Y.Z` publishes the server, MCP server and gateway images, with
provenance and an SBOM, and the Helm chart at the same version. There is one build, and
the hosted service runs it too. Versioning is
[ADR 0018](docs/adr/0018-a-version-is-cut-from-a-tag-that-matches-the-manifest.md),
the runbook is [docs/releasing.md](docs/releasing.md).

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) has the toolchain, the tests, what the code
is held to, and what a pull request needs. Contributions come in under the
[DCO](DCO), with no CLA. Everybody taking part is held to the
[code of conduct](CODE_OF_CONDUCT.md). A vulnerability goes to
[SECURITY.md](SECURITY.md), not to an issue.

## License

Apache-2.0. See [LICENSE](LICENSE).
