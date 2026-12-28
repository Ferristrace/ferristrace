# 0046. A repository is linked to a project and a service can have its own

Status: accepted
Date: 2026-12-28

## Context
Stack traces and releases have to lead to the code (#444). Telemetry names a project, a service and a version, and rarely a repository. Some projects are one monorepo, others hold services that each live in their own repository.

## Decision
A project holds one default source link and at most one link per service, which replaces the default for that service. A link carries the forge, the repository url, the prefix of its tags, and the pair of folders that maps a path in a stack trace to a path in the repository. It lives in Postgres, in `project_source_links`, and holds no secret.

The service is named by the text telemetry sends in `service.name`. It is not checked against the services seen so far, so a link can be set before the first span arrives.

## Alternatives rejected
- One repository per project: the services of the other repositories get links that open the wrong place.
- Reading `vcs.repository.url.full` from telemetry: it depends on every service sending it, and it says nothing about the folder the code runs from.
- Keeping the credentials of the forge on the link: every member reads a link, nobody reads a credential.

## Consequences
- Gains: a monorepo needs one link, a project of many repositories one per service.
- Costs: a service that is renamed loses its link until somebody sets it again.
- What becomes harder: a third forge needs its own rule for the path of a repository and its own shape of urls.
