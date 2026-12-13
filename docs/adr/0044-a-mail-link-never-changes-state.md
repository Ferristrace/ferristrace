# 0044. A mail link never changes state

Status: accepted
Date: 2026-12-13

## Context
The page mail carried `GET /api/pages/ack?token=…`, and opening it acknowledged the page. Mail gateways and previews (Defender Safe Links, Proofpoint, mobile link previews) open links before anyone reads the mail. The page was then acknowledged, the escalation stopped, and nobody had been told.

## Decision
A link in a mail only leads somewhere; it never changes state. The page mail links to `/ack?token=…`, a public page of the web app that calls nothing when it loads and shows an "Acknowledge the page" button. The click sends `POST /api/pages/ack` with `{"token": "…"}`, the route the push notification already uses (`docs/specs/push-ack.md`).

`GET /api/pages/ack?token=…` stays, for the mails already sent, and redirects with 303 to `/ack?token=…` without reading the token.

## Alternatives rejected
- Detecting scanners by user agent or IP range: the list is never complete and a missed scanner stops an escalation.
- A confirmation form rendered by the API: a second page to style and keep in step with the web app.
- Dropping the old GET route: mails sent in the last 24 hours would lead to a 404.

## Consequences
- Gains: a scanner or a preview that opens the link acknowledges nothing; the mail and the push share one route.
- Costs: one more tap at 3 a.m., on a page that has to load first.
- What becomes harder: every new mail link that acts (status page confirm and unsubscribe included) needs a page and a POST.
