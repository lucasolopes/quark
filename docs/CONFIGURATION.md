**English** · [Português](CONFIGURATION.PT_BR.md)

# Configuration reference

Every quark setting is an environment variable read once at startup. There is
no config file and no build-time feature flag: which backends run is decided
purely by which `QUARK_*` variables are set. This page documents every variable
the binary reads, its default, and what it does. The core self-hosted surface is
below; the cloud multi-tenant, secret-encryption, and privacy variables have
their own section further down, with pointers to the runbooks that cover them in
full. The source of truth is `src/main.rs`, plus `src/cluster.rs` (the cluster
preflight), `src/store/mod.rs` (backend selection), `src/secretbox.rs`
(encryption), and `src/api/router.rs` (CORS).

Only `QUARK_KEY` matters for a real deployment. Leave everything else unset and
quark runs as a single zero-dependency binary on `0.0.0.0:8080` with an LMDB
store.

## Core

| Variable | Default | Purpose |
|---|---|---|
| `QUARK_KEY` | dev fallback `11400714819323198485` (loud warning) | The permutation key, parsed as a **decimal** `u64`. It is what makes the code space unpredictable per instance. Set a random value in production and keep it out of source control. A hex string will not parse and silently falls back to the dev key. |
| `QUARK_SIGNING_KEY` | random per process (loud warning) | Base64 secret (>= 32 bytes) that signs link-password unlock cookies, kept separate from `QUARK_KEY`. Unset means a fresh random key each start, so unlock cookies do not survive a restart and are not shared across nodes. Set it (and share it across replicas) for multi-node or persistent deployments. Only relevant if you use password-protected links. |
| `QUARK_HEALTH_CHECK_SECS` | unset (disabled) | Enables broken-link monitoring: seconds between destination-health sweeps (clamped up to 60). Lease-coordinated (Postgres); safe to enable on all replicas. See [LINK-HEALTH](LINK-HEALTH.md). |
| `QUARK_ADDR` | `0.0.0.0:8080` | HTTP bind address. |
| `QUARK_DATA` | `./data` (container image: `/data`) | LMDB data directory, created if missing. Only used when the store is LMDB (unset `QUARK_DATABASE_URL`). |

Generate a key with `od -An -N8 -tu8 /dev/urandom | tr -d ' '`. Changing
`QUARK_KEY` remaps the entire code space, so every already-issued code stops
resolving. Keep it stable once links exist.

## Backends

Each backend is opt-in and selected independently. The store follows
`QUARK_DATABASE_URL`; the analytics sink follows `QUARK_CLICKHOUSE_URL` if set,
otherwise it is the store's own embedded sink; the L2 cache and the shared
control connection follow `QUARK_VALKEY_URL`.

| Variable | Default | Purpose |
|---|---|---|
| `QUARK_DATABASE_URL` | unset (LMDB) | Use Postgres for the store, e.g. `postgres://user:pass@host:5432/db`. Postgres is the shared, multi-node-safe store and also implements the analytics sink. Unset falls back to the embedded LMDB store. |
| `QUARK_REPLICA_DATABASE_URL` | unset (reads use the primary) | Optional local Postgres **read replica**, e.g. `postgres://user:pass@replica:5432/db`. When set, reads go to the replica and writes stay on the primary (`QUARK_DATABASE_URL`); the auth reads still hit the primary for freshness. Only meaningful with `QUARK_DATABASE_URL` set. Unset means reads use the primary, identical to today. See [SCALING](SCALING.md). |
| `QUARK_VALKEY_URL` | unset (L1 + store only) | Enable the L2 Valkey cache, e.g. `redis://host:6379`. The same connection also backs the global rate limit and the cross-node invalidation pub/sub. |
| `QUARK_CLICKHOUSE_URL` | unset (store's embedded sink) | Use ClickHouse for the analytics sink, e.g. `http://user:pass@host:8123/db`. ClickHouse is analytics-only; it never becomes the link store. |
| `QUARK_NODE_ID` | unset (full 40-bit id space) | LMDB-only id-space partitioning, `0`-`255`. The top 8 bits become the node id and the low 32 bits a node-local counter. Ignored on the Postgres backend (the shared sequence handles allocation) and quark logs that it was ignored. An out-of-range value crashes the process at startup. See [SCALING](SCALING.md). |

`QUARK_NODE_ID` partitions the id space so codes never collide between LMDB
nodes; it does not make separate LMDB files share links. Real multi-node needs
Postgres. The id must be unique per replica and quark cannot detect a duplicate.

## Cluster preflight

| Variable | Default | Purpose |
|---|---|---|
| `QUARK_STRICT_CLUSTER` | unset (off) | When set to any non-empty value, quark refuses to start unless both `QUARK_DATABASE_URL` and `QUARK_VALKEY_URL` are present, and names the missing one. This turns a silent multi-node misconfiguration (per-node LMDB files, N-times rate limits, stale caches) into a startup error. Leave unset for single-node. |

The check is `cluster_preflight` in `src/cluster.rs`. When strict is off it always
passes and single-node behavior is untouched.

## Admin and access

| Variable | Default | Purpose |
|---|---|---|
| `QUARK_ADMIN_TOKEN` | unset | The operator token, sent in the `x-admin-token` header. It always behaves as the `full` scope. When unset, `POST /` stays a public open shortener and every `/admin/*` endpoint plus `GET /:code/stats` answers `404` (fully disabled). When set, those endpoints require it or a scoped API token, and `POST /` requires a token that covers `links_write`. See [API-TOKENS](API-TOKENS.md). |
| `QUARK_CORS_ORIGINS` | unset (same-origin only) | Comma-separated list of origins allowed to call the API, for the separately hosted web panel. Empty means no CORS layer. Credentialed CORS is enabled (for the OIDC session cookie) when set. |
| `QUARK_OIDC_ISSUER` (+ `QUARK_OIDC_CLIENT_ID`/`_SECRET`/`_REDIRECT_URL`/`_SCOPES`/`_ADMIN_CLAIM`/`_ADMIN_VALUE`/`_READONLY_VALUE`) | unset (OIDC off) | Enables "sign in with your identity provider" (OIDC Authorization Code + PKCE). Off unless `QUARK_OIDC_ISSUER` is set; the admin token stays a break-glass. Full details and per-provider setup in [OIDC-LOGIN](OIDC-LOGIN.md). |
| `QUARK_SHEETS_CLIENT_ID` (+ `QUARK_SHEETS_CLIENT_SECRET`/`_REDIRECT_URL`/`_SYNC_SECS`) | unset (connector off) | Enables the Google Sheets connector, which mirrors the link catalog into a spreadsheet you own (OAuth, scope `drive.file`). Off unless the client id, secret, and redirect URL are all set; `_SYNC_SECS` (floored to 60) turns on scheduled sync. Full setup in [SHEETS](SHEETS.md). |
| `QUARK_SLACK_CLIENT_ID` (+ `QUARK_SLACK_CLIENT_SECRET`/`_REDIRECT_URL`) | unset (connector off) | Enables the Slack "Add to Slack" connector: an OAuth v2 install that returns an incoming webhook URL, stored as a `kind: slack` webhook subscription. Off unless all three are set. The only scope requested is `incoming-webhook`. See [WEBHOOKS](WEBHOOKS.md). |
| `QUARK_LOG_FORMAT` | unset (human-readable) | Set to `json` for one JSON object per log event, which is what a log pipeline wants. Anything else keeps the human-readable format. The log level is set by `RUST_LOG`, not by a `QUARK_` variable, because that is what `tracing-subscriber` reads and it also reaches the events emitted by tokio, sqlx and reqwest. The per-request access log lives at debug level: `RUST_LOG=tower_http=debug`. At the default `info` level the redirect hot path pays only a level check. |

## Cloud, encryption, and privacy

These drive the multi-tenant (cloud) mode, secret-at-rest encryption, and the
privacy knobs. All are off unless set, so a self-hosted single-tenant deployment
never needs them. Each has a dedicated page with the full detail.

| Variable | Default | Purpose |
|---|---|---|
| `QUARK_MULTI_TENANT` | unset / `0` (off) | Any value other than `0` turns on multi-tenant mode: FORCE row-level security, per-tenant transactions, and `Host`-based tenant resolution on the redirect path. Needs the Postgres store. Off means single-tenant, the OSS default. **Enterprise only.** Ignored by a Community build; see [LICENSING.md](LICENSING.md). |
| `QUARK_LICENSE_KEY` | unset | Enterprise subscription key for a self-hosted Enterprise build. Read once at boot, verified offline, never sent anywhere. Unset on an Enterprise build means `unlicensed`: reads keep working and Enterprise creation is refused, and the redirect path is never affected. **Enterprise only.** Ignored by a Community build; see [LICENSING.md](LICENSING.md). |
| `QUARK_TENANT_DOMAIN_SUFFIX` | unset (feature off) | Base suffix for the auto per-tenant subdomain, e.g. `quarkus.com.br` gives tenant `acme` the host `acme.quarkus.com.br`. Unset disables the whole subdomain-auto feature (no seed on tenant create, no boot backfill, `/admin/me` reports `null`). Cloud-only. **Enterprise only.** Ignored by a Community build; see [LICENSING.md](LICENSING.md). |
| `QUARK_ENCRYPTION_KEY` (+ `QUARK_ENCRYPTION_KEY_OLD`) | unset (secrets stored as-is) | Base64 key that encrypts stored secrets at rest (the OIDC `client_secret` and the Sheets refresh token). Setting it triggers a boot backfill that re-encrypts any legacy plaintext. `_OLD` is a comma-separated list of retired keys still accepted for decryption during rotation. Full procedure in [RUNBOOK-secret-encryption](RUNBOOK-secret-encryption.md). |
| `QUARK_PIXEL_ANONYMIZE_IP` | unset / `0` (off) | Any value other than `0` anonymizes the client IP before it is forwarded to conversion-pixel providers. See [PRIVACY](PRIVACY.md) and [CONVERSION-FORWARDING](CONVERSION-FORWARDING.md). |
| `QUARK_ANALYTICS_RETENTION_DAYS` | unset (keep indefinitely) | Retention window in days for stored click analytics; older rows are pruned. See [PRIVACY](PRIVACY.md). |
| `QUARK_KEYCLOAK_BASE_URL` (+ the `QUARK_KEYCLOAK_*` family) | unset (provisioning off) | Enables per-tenant Keycloak realm provisioning: the admin client (`_ADMIN_CLIENT_ID`/`_ADMIN_CLIENT_SECRET`), realm SMTP (`_SMTP_HOST`/`_PORT`/`_USER`/`_PASSWORD`/`_FROM`/`_STARTTLS`), `_LOGIN_THEME`, and `_PANEL_URL`. `_PANEL_URL` is the public base URL of the admin panel (e.g. `https://app.example.com`): when set, it is registered as a valid redirect URI (`{panel}/*`) and set-password emails return the user to `{panel}/login` instead of Keycloak's account console. Cloud-only; the full list and setup are in [RUNBOOK-keycloak-p2e](RUNBOOK-keycloak-p2e.md). **Enterprise only.** Ignored by a Community build; see [LICENSING.md](LICENSING.md). |

## Redirect behavior

Both are off by default, so a redirect keeps answering with exactly the stored
destination and an unknown code keeps answering `404`.

| Variable | Default | Purpose |
|---|---|---|
| `QUARK_FORWARD_QUERY` | unset (off) | When `1`/`true`/`yes`/`on`, the visitor's query string is appended to the destination: `/promo?utm_source=mail` sends the visitor to `https://example.com/page?utm_source=mail`. A destination that already has a query gets `&`, and a `#fragment` stays at the end. Applies to the final destination after app links, rules, and variants. Useful when migrating from shorteners that forward the query (Shlink does by default). |
| `QUARK_NOT_FOUND_URL` | unset (`404`) | Absolute `http(s)` URL that an unknown code redirects to, with `302` and `Cache-Control: no-store`, instead of a bare `404`. Anything that is not an absolute `http(s)` URL is ignored with a warning at boot. Expired and visit-exhausted links keep their own per-link `fallback_url`. |

## Abuse protection

These apply to `POST /` only. The redirect path is never touched by them.

| Variable | Default | Purpose |
|---|---|---|
| `QUARK_RATELIMIT_PER_MIN` | unset / `0` (off) | Creations per minute per client IP on `POST /`, a fixed 60-second window. With `QUARK_VALKEY_URL` set it is a global limit across replicas (Valkey `INCR`/`EXPIRE`); otherwise it is in-memory per replica. Fail-open: a Valkey error lets the request through. |
| `QUARK_REAL_IP_HEADER` | `cf-connecting-ip` | Header to read the client IP from, with a socket-address fallback. Because the header is trusted, only enable the rate limit behind a proxy that overwrites it, or a client can forge it. |
| `QUARK_BLOCK_PRIVATE` | on (set `0` to disable) | The internal/loop guard. Rejects a destination whose host is a private, loopback, or link-local IP literal (v4 and v6, including IPv4-mapped like `::ffff:127.0.0.1`), `localhost`, or the instance's own host. It never resolves DNS. |
| `QUARK_PUBLIC_HOST` | unset (uses the `Host` header) | This instance's own host, used by the anti-loop check so a link cannot point back at quark itself. |

## Defaults baked into the binary

These are compile-time constants, not environment variables, but they bound
behavior and are useful when sizing a deployment. All live in `src/main.rs`
unless noted.

| Constant | Value | What it bounds |
|---|---|---|
| L1 cache capacity | 100,000 records | Max `id -> Record` entries held in the moka L1 cache per process. |
| L1 cache TTL | 60s (`src/cache/mod.rs`) | How long an L1 entry lives before reload. Also the staleness backstop across nodes. |
| L2 cache TTL | 3600s (`src/cache/mod.rs`) | Valkey L2 entry TTL, capped shorter for a link near its expiry. |
| L2 op timeout | 100ms (`src/cache/mod.rs`) | Per-op bound on a Valkey call; a timeout counts as a breaker failure. |
| Analytics channel capacity | 10,000 events | Buffered `ClickEvent`s before the redirect's `try_send` drops (at-most-once ingestion). |
| Webhook channel capacity | 1,024 events (`src/webhooks/delivery.rs`) | In-memory best-effort webhook queue depth. |
| Id space width | 40 bits (`src/permute.rs`) | `MAX_ID = 2^40 - 1`, about 1.1 trillion links. |
| Import row cap | 10,000 rows (`src/import.rs`) | Max rows per `POST /admin/import` request. |

## Related pages

- [Deploy on Coolify](DEPLOY.md) shows these variables in a real deployment.
- [Development](DEVELOPMENT.md) covers the local Docker stack and the gated
  integration tests keyed on `QUARK_TEST_*` variables.
- [Scaling](SCALING.md) explains `QUARK_STRICT_CLUSTER`, `QUARK_NODE_ID`, and
  the single-node versus multi-node matrix.
