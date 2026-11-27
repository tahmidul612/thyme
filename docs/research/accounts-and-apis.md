# Todoist and Google Calendar: APIs, OAuth and crates

Verified on 2026-11-27 against the official docs, the live discovery endpoints and Doist's own CLI source. Verdicts: **CONFIRMED**, **PARTLY**, **REFUTED**, **UNVERIFIED** (not settled by docs; it needs a spike or a live console check).

## Todoist

Main source: the [Authorization doc](https://developer.todoist.com/api/v1/authorization.md) ("Auth doc" below).

- **CONFIRMED: use only the unified [API v1](https://developer.todoist.com/api/v1/).** Sync v9 and REST v2 [shut down on 2026-02-10](https://groups.google.com/a/doist.com/g/todoist-api/c/brwENjfT_tk), after brownouts in January and February.
- **Endpoints: read them from discovery.**
  - `https://api.todoist.com/.well-known/oauth-authorization-server` gives `authorization_endpoint` `https://api.todoist.com/oauth/authorize`, while the docs say `app.todoist.com`. Use the discovery document and hard-code neither.
  - The token endpoint is `https://api.todoist.com/oauth/access_token`.
- **CONFIRMED: PKCE and public clients.** Discovery lists `code_challenge_methods_supported: ["S256"]` and `token_endpoint_auth_methods_supported` including `none`.
  - Auth doc: "`none` — public clients … `client_secret` is not sent or validated; these clients are expected to protect themselves with PKCE."
  - Public clients refresh without a secret.
- **Loopback redirect: PARTLY, and UNCLEAR for our own client.** It depends on how the client is registered:
  - **Dynamic Client Registration** (`POST /oauth/register`): "Must be HTTPS (localhost is allowed for testing)."
  - **Client ID Metadata Documents:** "Must be HTTPS (localhost allowed for testing)." The metadata document itself must be on public HTTPS.
  - **App-console clients:** the docs say nothing, and `client_secret` is required, so they are confidential.
  - **What actually happens:** Doist's own CLI uses the metadata client `https://api.todoist.com/.well-known/oauth-client-cli` with `redirect_uris: ["http://127.0.0.1/callback","http://localhost/callback"]` and `none` auth. It binds port 8765 and up, so the server matches loopback on any port (RFC 8252) ([auth-provider.ts](https://github.com/Doist/todoist-cli/blob/main/src/lib/auth-provider.ts), [cli-core flow.ts](https://github.com/todoist/cli-core/blob/main/src/auth/flow.ts)). That document is hosted by Todoist and may be treated as first-party.
  - **Spike, before Todoist OAuth (M4):** register our own metadata document (on GitHub Pages) or a DCR client with `http://127.0.0.1/callback`, then authorize with a random port.
- **CONFIRMED: tokens.**
  - Access tokens expire after one hour (`expires_in: 3600`).
  - "Refresh tokens are rotated on every successful refresh."
  - A consumed refresh token replayed **within 60 s** counts as a retry. Todoist returns the same access token but **omits `refresh_token`**, so the new one must already be saved from the first response.
  - A replay **after 60 s** revokes "all access and refresh tokens issued to the user for the application."
  - An expired token returns `401`, `error_code` 477.
  - **Consequence:** persist the rotated refresh token atomically (write, fsync, rename) before using the new access token.
- **CONFIRMED: scopes.**
  - `data:read` is the minimal read scope.
  - `access_level=read_only` is an authorize parameter for DCR and metadata clients. It only *pre-selects* read-only, and the user can change it. Always read the granted `scope` from the token response.
  - Completing or closing a task (`POST /api/v1/tasks/{id}/close`) needs `data:read_write`.
  - The response `scope` is space-separated for DCR and metadata clients and comma-separated for console apps; split on `[\s,]+`.
- **CONFIRMED: the personal API token** lives at Settings → Integrations → Developer ([help](https://www.todoist.com/help/articles/find-your-api-token-Jpzx9IIlB)) and works with `/api/v1/sync`. It has no documented expiry; "Issue a new API token" revokes it. This is the MVP auth mode.
- **CONFIRMED: sync.**
  - Sync is `POST /api/v1/sync` (GET was removed) with `sync_token='*'`, then incremental tokens. Filter with `resource_types`, for example `["items","projects","labels","sections","filters"]` ([overview](https://developer.todoist.com/api/v1/sync/overview.md)).
  - [Rate limits](https://developer.todoist.com/api/v1/request-limits.md): 1000 partial and 100 full syncs per 15 min per user. The request body is capped at 1 MiB.
- **CONFIRMED: the filter endpoint.** `GET /api/v1/tasks/filter?query=today | overdue` is paginated (`limit` up to 200). It doesn't support the comma operator ([tasks](https://developer.todoist.com/api/v1/tasks.md)). Saved filters come from the `filters` sync resource.
- **Webhooks need a public HTTPS server**, so we poll.

## Google Calendar

- **CONFIRMED: the desktop flow is loopback plus PKCE** ([native-app guide](https://developers.google.com/identity/protocols/oauth2/native-app)): "start an HTTP listener on a random available port", and "Always use PKCE".
  - OOB copy/paste "is … no longer supported".
  - Loopback is deprecated only for the Android, Chrome app and iOS client types. Custom URI schemes are unsupported, so use loopback only.
  - The desktop client secret "is obviously not treated as a secret" ([OAuth2 overview](https://developers.google.com/identity/protocols/oauth2)).
- **CONFIRMED: Testing status gives 7-day refresh tokens.** "A Google Cloud Platform project with an OAuth consent screen configured for an external user type and a publishing status of "Testing" is issued a refresh token expiring in 7 days, unless the only OAuth scopes requested are a subset of name, email address, and user profile" ([expiration](https://developers.google.com/identity/protocols/oauth2#expiration)).
- **UNVERIFIED: "In production" while unverified lifts the 7-day expiry.** This follows from the rule's wording, but no page says it outright.
- **CONFIRMED: the 100-user cap is lifetime.**
  - "Unverified apps that are accessing restricted or sensitive scopes have a 100 new-user cap restriction … over the entire lifetime of the project" ([13463817](https://support.google.com/cloud/answer/13463817)).
  - The cap is "in effect when an app is in development/testing/staging" ([13464323](https://support.google.com/cloud/answer/13464323)).
- **Personal mode: UNVERIFIED wording, so re-check in the Console.** If you are the only user, a project and OAuth client in Personal mode need no verification and show no "unverified app" warning (13463817). This is the recommended path for bring-your-own (BYO) users.
- **Scopes: PARTLY.**
  - Reading Calendar events is sensitive ([sensitive-scope verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification)).
  - No Calendar scope is restricted, so no CASA assessment is needed ([13464321](https://support.google.com/cloud/answer/13464321)).
  - **UNVERIFIED:** the sensitivity class of `calendar.calendarlist.readonly`; check it in the Console scope picker.
  - The narrowest set is `calendar.calendarlist.readonly` plus `calendar.events.readonly`. `calendar.events.owned.readonly` would drop calendars you subscribe to.
- **CONFIRMED: verification requirements.** A verified domain in Search Console, a public homepage, a privacy policy on the same domain, a demo video and a justification for each scope. Review takes "up to 10 days".
- **CONFIRMED: quota** ([quota](https://developers.google.com/workspace/calendar/api/guides/quota), [tiers](https://developers.google.com/workspace/guides/quota-usage-tiers)).
  - Limits are 10,000 requests per minute per project and 600 per minute per user.
  - From 2026-11-24, raising quota needs enrolment in the Scaled Tier, which requires a billing account.
  - From 2027-04-01, unenrolled projects revert to Standard Tier limits. "Usage on the Standard Tier never produces a charge."
- **CONFIRMED: sync.** `events.list` with `syncToken`; the token comes on the last page only. A `410` means wipe and do a full sync. Use the same query parameters every time. Push needs public HTTPS with a valid certificate ([sync](https://developers.google.com/workspace/calendar/api/guides/sync), [push](https://developers.google.com/workspace/calendar/api/guides/push)), so we poll.
- **CONFIRMED: shared client IDs can't ship in source.** The [API Terms §4(b)(1)](https://developers.google.com/terms) say: "Developer credentials may not be embedded in open source projects." So:
  - KDE's client ID in [kaccounts-providers](https://invent.kde.org/network/kaccounts-providers/-/raw/master/providers/google.provider.in) can't be reused, and it has been blocked before ([bug 404990](https://bugs.kde.org/show_bug.cgi?id=404990)).
  - GNOME Online Accounts takes the ID at build time (`-D google_client_id`) instead.
  - Our plan: BYO client ID now, an optional build-time ID later.
- **BYO precedent:** [gcalcli](https://github.com/insanum/gcalcli/blob/main/docs/api-auth.md) and [vdirsyncer](https://github.com/pimutils/vdirsyncer/blob/main/docs/config.rst).

## OAuth-free sources (same provider trait)

- **ICS URL**, including Google's [secret iCal address](https://support.google.com/calendar/answer/37648): no OAuth, set up per calendar, lags behind live data. The URL is a bearer secret, so store it in the keyring.
- **CalDAV** for Nextcloud, Fastmail and iCloud. Google CalDAV still needs OAuth.

## Task ranking ("decision model")

Researched on 2026-11-27 for the ranking layer.

- **Rule base:** Taskwarrior urgency ([docs](https://taskwarrior.org/docs/urgency/), [Task.cpp](https://github.com/GothenburgBitFactory/taskwarrior/blob/develop/src/Task.cpp)).
  - Default coefficients: next 15, due 12, blocking 8, priority H/M/L 6/3.9/1.8, scheduled 5, active 4, age 2, waiting −3, blocked −5.
  - The due factor ramps from 0.2 (more than 14 days out) to 1.0 (7 or more days overdue).
  - Extensions for us: deadline slack (time to due minus duration), cost of delay divided by duration, and "fits the next free gap".
- **Personal learner:** pairwise logistic regression over about 15 features, trained on completions and snoozes (`linfa-logistic` or `smartcore`). Cold-start it from the rule weights and blend it in after roughly 50 events. No mature LambdaMART crate exists.
- **Jev** ([docs](https://docs.typesafe.ai/models), [OpenRouter](https://openrouter.ai/docs/guides/routing/routers/jev-router)) is TypeSafe's closed, hosted model. It answers typed `choice`/`score`/`noul` questions over a JSON state at `POST /v1/systemone`.
  - Price: $0.042 per Mtok of input; output is free. Latency is 70–500 ms (claimed). Data is processed in the US.
  - [Kev](https://github.com/jaredpalmer/kev) is an Apache-2.0 clone of the API (0.8B / 4B / 9B / 27B on Qwen3.5). llama.cpp serves it at `/v1/systemone` ([blog](https://huggingface.co/blog/ggml-org/decision-models-in-llamacpp)); Kev-0.8B Q8 is 775 MB.
  - Evidence: one independent benchmark covers *Kev*, not Jev ([Leong](https://towardsdatascience.com/jev-your-engines-seven-open-decision-models-vs-a-generative-llm/)). Most other coverage is promotional.
  - Best fit: per-task signals extracted from titles, not the core ranker.
- **LLM re-rank:** Claude Haiku 5.5 with structured output costs roughly $0.01–0.04 a day when run only on data changes. **UNVERIFIED pricing**: check [Anthropic pricing](https://platform.claude.com/docs/en/about-claude/pricing).
- **Local option:** Qwen3.5-4B Q4 (about 3 GB) via Ollama, loaded on demand with `keep_alive: 0`. Keep model weights out of the daemon process.

## Rust crates (late 2026)

- **OAuth:** `oauth2` 5.x ([oauth2-rs](https://github.com/ramosbugs/oauth2-rs)) handles PKCE, public clients and refresh. It has no loopback listener, so write a small one: bind `127.0.0.1:0`, accept one GET, check `state`.
- **Google:** a hand-written `reqwest` + `serde` client for the two read-only endpoints. `yup-oauth2` and `google-calendar3` are heavy.
- **Todoist:** hand-write the `/api/v1/sync` client; the existing crates are stale for v1.
- **Secrets:**
  - `oo7` (pure Rust) talks to Secret Service and has an encrypted-file backend.
  - `keyring` 4.x is split into `keyring-core` plus store crates.
  - KDE Wallet serves the Secret Service API.
  - When no Secret Service is running, use the encrypted file and never plaintext.
- **ICS / CalDAV:** `icalendar` and `libdav`.
