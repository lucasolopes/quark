// Codigo de teste pode entrar em panico: a falha e o proprio sinal.
#![allow(clippy::unwrap_used)]

//! `QUARK_FORWARD_QUERY` (visitor query string appended to the destination)
//! and `QUARK_NOT_FOUND_URL` (unknown codes redirect instead of `404`).

use axum::body::Body;
use axum::http::{Request, StatusCode};
use quark::api::router;
use quark::cache::Cache;
use quark::store::open_backends;
use std::sync::Arc;
use tower::ServiceExt;

mod common;

async fn app_with(forward_query: bool, not_found_url: Option<&str>) -> axum::Router {
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    let (store, sink) = open_backends(dir.path(), false).await.unwrap();
    let cache = Cache::new(store.clone(), 1000, None);
    let host_router = Arc::new(quark::domain_router::HostRouter::new(
        store.clone(),
        None,
        None,
    ));
    let (analytics_tx, _rx) = tokio::sync::mpsc::channel(100);
    let state = common::TestState::new(store, sink)
        .cache(cache)
        .host_router(host_router)
        .analytics_tx(analytics_tx)
        .webhooks(common::test_webhook_dispatcher())
        .forward_query(forward_query)
        .not_found_url(not_found_url.map(str::to_string))
        .build();
    router(state)
}

async fn create(app: &axum::Router, body: &str) {
    let resp = app
        .clone()
        .oneshot(
            Request::post("/")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

async fn get(app: &axum::Router, path: &str) -> axum::response::Response {
    app.clone()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn query_is_dropped_by_default() {
    let app = app_with(false, None).await;
    create(
        &app,
        r#"{"url":"https://example.com/page","alias":"promo"}"#,
    )
    .await;
    let resp = get(&app, "/promo?utm_source=mail").await;
    assert_eq!(resp.status(), StatusCode::FOUND);
    assert_eq!(resp.headers()["location"], "https://example.com/page");
}

#[tokio::test]
async fn query_is_forwarded_when_enabled() {
    let app = app_with(true, None).await;
    create(
        &app,
        r#"{"url":"https://example.com/page","alias":"promo"}"#,
    )
    .await;
    let resp = get(&app, "/promo?utm_source=mail&x=1").await;
    assert_eq!(resp.status(), StatusCode::FOUND);
    assert_eq!(
        resp.headers()["location"],
        "https://example.com/page?utm_source=mail&x=1"
    );
}

#[tokio::test]
async fn forwarded_query_merges_with_existing_query_and_keeps_fragment() {
    let app = app_with(true, None).await;
    create(
        &app,
        r#"{"url":"https://example.com/page?a=1#top","alias":"promo"}"#,
    )
    .await;
    let resp = get(&app, "/promo?b=2").await;
    assert_eq!(
        resp.headers()["location"],
        "https://example.com/page?a=1&b=2#top"
    );
    // No visitor query: destination untouched.
    let resp = get(&app, "/promo").await;
    assert_eq!(
        resp.headers()["location"],
        "https://example.com/page?a=1#top"
    );
}

#[tokio::test]
async fn unknown_code_is_404_by_default() {
    let app = app_with(false, None).await;
    let resp = get(&app, "/nosuchalias").await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn unknown_code_redirects_to_not_found_url() {
    let app = app_with(false, Some("https://www.example.org/")).await;
    for path in ["/nosuchalias", "/0000001"] {
        let resp = get(&app, path).await;
        assert_eq!(resp.status(), StatusCode::FOUND, "{path}");
        assert_eq!(resp.headers()["location"], "https://www.example.org/");
        assert_eq!(resp.headers()["cache-control"], "no-store");
    }
}

#[test]
fn merge_query_cases() {
    use quark::api::merge_query;
    assert_eq!(merge_query("https://a.b/", None), "https://a.b/");
    assert_eq!(merge_query("https://a.b/", Some("")), "https://a.b/");
    assert_eq!(
        merge_query("https://a.b/p", Some("x=1")),
        "https://a.b/p?x=1"
    );
    assert_eq!(
        merge_query("https://a.b/p?", Some("x=1")),
        "https://a.b/p?x=1"
    );
    assert_eq!(
        merge_query("https://a.b/p?y=2", Some("x=1")),
        "https://a.b/p?y=2&x=1"
    );
    assert_eq!(
        merge_query("https://a.b/p?y=2&", Some("x=1")),
        "https://a.b/p?y=2&x=1"
    );
    assert_eq!(
        merge_query("https://a.b/p#f", Some("x=1")),
        "https://a.b/p?x=1#f"
    );
}

#[test]
fn not_found_url_validation() {
    use quark::api::parse_not_found_url;
    assert_eq!(parse_not_found_url(""), None);
    assert_eq!(parse_not_found_url("  "), None);
    assert_eq!(parse_not_found_url("/relative"), None);
    assert_eq!(parse_not_found_url("javascript:alert(1)"), None);
    assert_eq!(
        parse_not_found_url(" https://x.y/ "),
        Some("https://x.y/".to_string())
    );
}

#[test]
fn env_truthy_values() {
    use quark::api::env_truthy;
    for v in ["1", "true", "TRUE", "yes", "on", " On "] {
        assert!(env_truthy(v), "{v}");
    }
    for v in ["", "0", "false", "no", "off", "maybe"] {
        assert!(!env_truthy(v), "{v}");
    }
}
