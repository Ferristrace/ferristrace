# 0041. A trace has one status, and the trace search reads it

Status: accepted
Date: 2026-12-08

## Context
A span is `unset`, `ok` or `error`, and `unset` is what OpenTelemetry sends by default. The trace list showed two states, ERROR when a span failed and OK otherwise, so a trace nobody had marked `ok` was badged OK. The `status` clause of the trace search read each span on its own: one `unset` child was enough for a trace with an `ok` root to match `status != ok`. The list could be full of OK badges under a filter that excludes them (#419).

## Decision
A trace is `error` when any of its spans failed, and has the status of its root otherwise. The root is the span without a parent, the earliest one when there are several or none, as for the root name. The list returns it as `status`, the trace page applies the same rule, and `unset` has a neutral badge.

In the trace search, a `status` clause reads that status. In a trace that failed, only the spans that failed read as `error`; the others match no status clause, negated or not. `service = checkout AND status = error` therefore still asks for a span of `checkout` that failed. Every other field, and the spans, series, table and facets, keep reading each span on its own.

## Alternatives rejected
- The status of the root alone: `status = error` would lose the traces where only a child failed.
- Showing `unset` as OK and filtering the same way: `status != ok` would be another spelling of `status = error`, and `unset` could not be told from a status somebody set.
- Applying every negation to the whole trace: it reverses the one-span rule of lot 9 for all fields, and `status != ok` would hide a failed trace that holds one `ok` span.

## Consequences
- Gains: what the status column shows and what the status filter selects agree.
- Costs: a trace search with a `status` clause groups the spans of the window by trace once more. Most traces turn from a green badge to a neutral one. `service = payments AND status != error` no longer returns a trace where another service failed; the spans tab answers that question.
- What becomes harder: the status facet and the histogram count spans by their own status, so their figures are not numbers of traces. The list and the search see only the spans inside the window, and the trace page sees the whole trace: a trace whose root started before the window can be `unset` in the list and `ok` on its page.
