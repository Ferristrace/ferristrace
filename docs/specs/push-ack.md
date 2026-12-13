# Acknowledge a page from its notification

Goal
  The person paged at night acknowledges from the notification, without
  signing in and without opening the app (#460).

Decisions
  D1  The push payload carries the same signed ack token as the page mail:
      one page, one account, valid 24 hours (`ACK_LIFETIME_SECS`), signed
      again on every send, so each escalation step brings a fresh one.
      The payload is encrypted for the device (RFC 8291); the push service
      cannot read it.
  D2  Without an ack key configured the payload has `ack: null` and the
      notification shows no button, as before.
  D3  A new route `POST /api/pages/ack` takes `{"token": "..."}` and answers
      204. No session, no redirect, the token stays out of URLs and logs.
      Errors are those of the mail link: 403 tampered or missing, 410
      expired, 404 without an ack key. Acknowledging twice is harmless.
  D4  The service worker adds one action, "Acknowledge". It posts the token
      without cookies and does not open the app.
  D5  After it, the notification is replaced in place (same tag, silent):
      "Acknowledged." which can be swiped away, or "Could not acknowledge.
      Tap to open." which stays until tapped. A tap opens the page as before.
  D6  The audit entry says `via: link`, as for the mail: same token, same
      path in the domain.
  D7  The mail link opens `/ack?token=...`, a page whose button posts the
      token to this same route. A GET never acknowledges (ADR 0044).

Invariants
  - The push and the mail carry a token that opens to their recipient.  [test: domain]
  - The payload carries the token or null and stays under 3 KB.         [test: infra]
  - A posted token acknowledges without a session; a forged, expired or
    missing one acknowledges nothing.                                    [test: api]
  - The button exists only with a token; a tap on the body never
    acknowledges.                                                        [test: web]

Out of scope
  - Safari on iOS: it shows no notification actions; a tap still opens.
  - Closing the notification on other devices once someone acknowledges.
  - A separate audit `via: push`.

Frozen contracts
  push payload:  { title, body, path, tag, ack: string | null }
  api:           POST /api/pages/ack  {token} -> 204 | 403 | 404 | 410
