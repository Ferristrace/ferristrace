# 0045. The web app takes its path prefix from the base element

Status: accepted
Date: 2026-12-19

## Context
The web app only worked at the root of its origin. Autharie serves FerrisTrace beside a FerrisKey instance on the same host, at `/observability` (#483). ADR 0030 keeps one image for every deployment, so the prefix cannot be chosen when the app is built.

## Decision
The server reads `FERRISTRACE_BASE_PATH` (default `/`) and writes it into the `<base href="/">` element of `index.html` when it serves the page. Vite builds with a relative base, so every asset and chunk resolves through that element. The browser reads the prefix back from `document.baseURI`: the router takes it as its `basepath`, and the API client puts it in front of every server path.

The server routes stay at `/`. The proxy in front of FerrisTrace strips the prefix, for example with a Gateway `URLRewrite`. The two server redirects into the app (the acknowledge link of a page, the status page confirm and unsubscribe links) answer with a relative `Location`, so the prefix the browser asked for survives.

## Alternatives rejected
- A Vite `base` set at build time: one image per prefix, against ADR 0030.
- A global variable written into an inline script: a second source of truth beside the asset URLs, which still need the base element or a rewritten bundle.
- Serving the API under the prefix as well: every route and test would carry it, while a proxy already strips it in one line.

## Consequences
- Gains: one image runs at `/` or under any prefix, chosen at deploy time.
- Costs: a fragment-only link (`href="#x"`) now resolves against the base and leaves the page, so in-page links carry the current path.
- What becomes harder: an absolute path handed to `fetch` without the API client misses the prefix. A redirect added to the server must stay relative or know the prefix.
