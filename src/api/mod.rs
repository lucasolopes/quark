//! The core's internal namespace, flat on purpose: submodules `use super::*`
//! and see everything. The Enterprise modules in `src/ee/api/` reach the same
//! items with `use crate::api::*`, which works because the re-exports below are
//! `pub(crate)`. There is no separate `prelude` module: it would be indirection
//! with nothing to show for it (LUC-19).

pub(crate) use crate::abuse::{extract_host, is_internal_host};
pub(crate) use crate::analytics::{device_from_ua, AnalyticsSink, ClickEvent};
pub(crate) use crate::auth::{generate_token, hash_token, ApiToken, Scope};
pub(crate) use crate::cache::Cache;
pub(crate) use crate::dns::Dns;
pub(crate) use crate::domain::SHARED_DOMAIN_ID;
pub(crate) use crate::pixel::{PixelConfig, PixelCredentials, Provider};
pub(crate) use crate::store::{
    matched_rule_index, normalize_folder, normalize_tags, pick_variant, AlertRule, LinkHealth,
    Record, Rule, RuleField, Store, StoreError, Variant,
};
pub(crate) use crate::webhooks::delivery::WebhookDispatcher;
pub(crate) use crate::webhooks::{
    self, EventType, SubscriptionKind, WebhookEvent, WebhookSubscription, WebhookUrl,
};
pub(crate) use crate::{codec, now, permute};
pub(crate) use axum::body::Bytes;
pub(crate) use axum::extract::{ConnectInfo, Path, Query, RawQuery, Request, State};
pub(crate) use axum::http::Method;
pub(crate) use axum::http::{header, HeaderMap, StatusCode};
pub(crate) use axum::middleware::Next;
pub(crate) use axum::response::{IntoResponse, Redirect, Response};
pub(crate) use axum::routing::{get, post};
pub(crate) use axum::{Json, Router};
pub(crate) use base64::Engine as _;
pub(crate) use secrecy::ExposeSecret as _;

pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use std::net::SocketAddr;
pub(crate) use std::sync::atomic::Ordering;
pub(crate) use std::sync::Arc;
pub(crate) use tower_http::cors::CorsLayer;

/// The peer socket address, when the server was built with
/// `into_make_service_with_connect_info`. `None` otherwise, which is the normal
/// case in tests and behind a proxy that only forwards a header.
///
/// This exists because axum 0.8 made `Option<T>` as an extractor require
/// `OptionalFromRequestParts`, and `ConnectInfo` is a foreign type, so the
/// orphan rule rules out implementing it there. Extracting into a local newtype
/// that never fails keeps the handler signatures honest: a missing peer address
/// is a normal outcome, not a rejected request.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PeerAddr(pub(crate) Option<SocketAddr>);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for PeerAddr {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        Ok(PeerAddr(
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(addr)| *addr),
        ))
    }
}

pub struct AppState {
    pub cache: Cache,
    pub store: Arc<dyn Store>,
    pub key: u64,
    /// Dedicated 32-byte secret for signing unlock cookies (link passwords).
    /// Kept separate from `key` (the 64-bit code-permutation key) so the MAC
    /// secret has full entropy and no shared purpose with the public codec.
    ///
    /// Wrapped in `SecretBox` so a `Debug` derive on anything holding it cannot
    /// print the key: `AppState` deliberately does not derive `Debug`, but that
    /// absence only holds until someone adds it. Every read goes through
    /// `expose_secret()`, which also makes the call sites that touch key
    /// material greppable.
    pub signing_key: secrecy::SecretBox<[u8; 32]>,
    pub analytics_tx: tokio::sync::mpsc::Sender<ClickEvent>,
    pub sink: Arc<dyn AnalyticsSink>,
    pub admin_token: Option<String>,
    pub ratelimiter: crate::abuse::ratelimit::RateLimiter,
    pub block_private: bool,
    pub public_host: Option<String>,
    pub real_ip_header: String,
    /// Append the visitor's query string to the redirect destination
    /// (`QUARK_FORWARD_QUERY`). Off by default: the redirect keeps its
    /// historical exact-destination behavior unless the operator opts in.
    pub forward_query: bool,
    /// Where an unknown code sends the visitor (`QUARK_NOT_FOUND_URL`), as a
    /// `302`. `None` keeps the plain `404`.
    pub not_found_url: Option<String>,
    pub webhooks: Arc<WebhookDispatcher>,
    /// OIDC login runtime, present only when OIDC is configured AND initialized.
    pub oidc: Option<Arc<crate::oidc::OidcRuntime>>,
    /// Whether OIDC was configured at all (`QUARK_OIDC_ISSUER` set), independent
    /// of whether init succeeded. Gates the "public shortener" fallback so a
    /// failed IdP init on an OIDC-only deploy fails closed, not open.
    pub oidc_configured: bool,
    /// Google Sheets connector config, present only when the connector is
    /// opted in (`QUARK_SHEETS_CLIENT_ID`/`_SECRET`/`_REDIRECT_URL` all set).
    pub sheets: Option<Arc<crate::sheets::SheetsConfig>>,
    /// The Sheets HTTP seam (real `GoogleSheetsApi` in `main`, absent in tests
    /// that never drive a real sync). `None` is treated as "connector off".
    pub sheets_api: Option<Arc<dyn crate::sheets::client::SheetsApi>>,
    /// Slack "Add to Slack" connector config, present only when the connector is
    /// opted in (`QUARK_SLACK_CLIENT_ID`/`_SECRET`/`_REDIRECT_URL` all set). The
    /// install persists a `kind: Slack` webhook subscription; there is no
    /// bespoke Slack storage.
    pub slack: Option<Arc<crate::slack::SlackConfig>>,
    /// Multi-tenant (cloud) mode, from `QUARK_MULTI_TENANT`. Gates FORCE RLS,
    /// per-tenant tx, and (P3 Task 4) whether `redirect`/`unlock` resolve the
    /// `Host` header at all: off, they skip straight to the shared route.
    pub multi_tenant: bool,
    /// Maps a request `Host` header to `{domain_id, tenant_id}` for custom
    /// domains (multi-tenancy P3). In OSS/single-tenant mode every host still
    /// resolves through `public_host` to the shared route. `redirect`/`unlock`
    /// consult this (via `resolve_host_route`) to pick the alias domain and
    /// the tenant the link fetch is scoped by.
    pub host_router: Arc<crate::domain_router::HostRouter>,
    /// TXT lookup seam for custom-domain verification (multi-tenancy P3).
    /// Only `admin_domains_verify` calls it; never on the redirect path.
    pub dns: Arc<dyn Dns>,
    /// Base suffix for the auto per-tenant subdomain (multi-tenancy P3-completion),
    /// e.g. `quarkus.com.br` from `QUARK_TENANT_DOMAIN_SUFFIX`. Cloud-only; `None`
    /// disables the whole subdomain-auto feature (no seed on create, no boot
    /// backfill, `/admin/me` reports `null`).
    pub tenant_domain_suffix: Option<String>,
    /// Panel base URL, from the env var `QUARK_STRIPE_PANEL_URL` (LUC-41).
    /// Despite the name, the core reads this ONLY to redirect a login denied
    /// by the member-quota gate (`MemberLoginDenied::Quota`) back to the
    /// panel's `/login` screen — it is not wired to anything Enterprise here.
    /// `EeState`/`StripeBilling` reads the same env var independently for its
    /// own checkout/webhook/return URLs, so the two never need to agree on a
    /// shared field.
    pub panel_url: Option<String>,
    /// Which edition this process is running (LUC-146). Resolved once at boot;
    /// always `Community` in a build without the `ee` feature.
    pub license: license::LicenseStatus,
    /// Enterprise state (LUC-19): the Keycloak admin runtime and its base URL.
    /// Aggregated into a single field, behind the `ee` feature, because these
    /// are the only fields that name a type which leaves the core along with
    /// `src/ee/`. Without this, `AppState` would not compile with the directory
    /// absent.
    #[cfg(feature = "ee")]
    pub ee: crate::ee::EeState,
}

/// Break-glass admin token header, checked by `admin_guard` and allowed through
/// CORS. Kept as a const so the guard, the CSRF check, and the CORS allow-list
/// never drift apart on the literal.
pub(crate) const HEADER_ADMIN_TOKEN: &str = "x-admin-token";
/// Double-submit CSRF header for the cookie-session admin path.
pub(crate) const HEADER_CSRF: &str = "x-quark-csrf";
/// Response header carrying the running binary's `CARGO_PKG_VERSION`, set on
/// `GET /health` so operators can confirm which build is live without a body
/// format change (the health body stays the plain string `"ok"`).
pub(crate) const HEADER_QUARK_VERSION: &str = "x-quark-version";

/// Whether this instance can provision per-tenant identity. Always `false` in
/// the Community edition, which ships no realm provisioner (LUC-19). It exists
/// so `oidc_login.rs`, which stays in the core, needs no `cfg` mid-body.
pub(crate) fn sso_provisioning(_st: &AppState) -> bool {
    #[cfg(feature = "ee")]
    {
        _st.ee.keycloak.is_some()
    }
    #[cfg(not(feature = "ee"))]
    {
        false
    }
}

impl AppState {
    /// Public short code for a link id: permute the id with the instance key,
    /// then base62-encode. The inverse is `permute::deobfuscate` (guarded by
    /// `permute::MAX_ID`). Centralizes the composition that the create/redirect
    /// and admin-list paths would otherwise repeat.
    pub(crate) fn encode_code(&self, id: u64) -> String {
        codec::to_base62(permute::obfuscate(id, self.key))
    }
}

pub mod entitlement;
mod guard;
pub mod license;
mod links;
mod links_admin;
mod oidc_login;
mod router;
mod sheets;
mod slack;
pub(crate) mod tenant_idp;
mod webhooks_api;

pub use guard::*;
pub use links::*;
pub(crate) use links_admin::*;
// `pub`, not `pub(crate)`: `member_quota_allows_login`/`MemberLoginDenied`
// (LUC-148) need to reach `tests/plan_it.rs`, an Enterprise integration
// crate outside this one. Every other item in `oidc_login` stays
// `pub(crate)` at its own declaration, so this glob does not widen them —
// a glob re-export can only forward an item as public as the item already
// declared itself.
pub use oidc_login::*;
pub use router::*;
pub(crate) use sheets::*;
pub(crate) use slack::*;
pub(crate) use webhooks_api::*;

#[cfg(test)]
pub(crate) mod tests;
