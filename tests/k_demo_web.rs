//! K1, K2: demo mode in the pages and the API: the one-click logins, and
//! nothing of it outside demo mode.

#![allow(clippy::unwrap_used, reason = "test code: a failed unwrap is a failed test")]

mod common;

use std::sync::Arc;

use care_reminders::demo::{Demo, Settings};
use care_reminders::engine::clock::FixedClock;
use care_reminders::web::{AppState, router};
use common::{BASE_URL, app, call, clock, log_in, sending};
use serde_json::json;
use sqlx::PgPool;

/// The web app in demo mode, with a first demo clinic made.
async fn demo_app(pool: &PgPool, clock: Arc<FixedClock>) -> (axum::Router, Demo) {
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    demo.reset().await.unwrap();
    let state = AppState::new(pool.clone(), clock, BASE_URL, sending()).with_demo(demo.clone());
    (router(state), demo)
}

/// Enters the demo as `person`; the session cookie.
async fn enter(app: &axum::Router, person: &str) -> String {
    let entered = call(app, "POST", "/api/demo/enter", Some(json!({ "person": person })), None).await;
    assert_eq!(entered.status, 200, "{:?}", entered.body);
    entered.cookie.unwrap()
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k1_outside_demo_mode_the_demo_addresses_dont_exist_and_the_emailed_login_works(pool: PgPool) {
    let (demo, _) = demo_app(&pool, clock()).await;
    assert_eq!(call(&demo, "GET", "/api/demo", None, None).await.status, 200);

    let normal = app(&pool, clock());
    let nil = uuid::Uuid::nil();
    for (method, path) in [
        ("GET", "/api/demo".to_owned()),
        ("POST", "/api/demo/enter".to_owned()),
        ("POST", "/api/demo/reset".to_owned()),
        ("GET", format!("/api/demo/reminders/{nil}/email")),
        ("POST", format!("/api/demo/reminders/{nil}/reply")),
    ] {
        let answer = call(&normal, method, &path, Some(json!({ "person": "coordinator" })), None).await;
        assert_eq!(answer.status, 404, "{method} {path}");
    }
    // The emailed-link login, as before.
    common::practice(&pool, clock()).await;
    let cookie = log_in(&normal, &pool, "admin@family.test").await;
    let me = call(&normal, "GET", "/api/me", None, Some(&cookie)).await;
    assert_eq!(me.body["email"], "admin@family.test");
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k2_each_enter_logs_in_to_the_newest_demo_clinic_with_no_email(pool: PgPool) {
    let clock = clock();
    let (app, demo) = demo_app(&pool, clock.clone()).await;
    let people = call(&app, "GET", "/api/demo", None, None).await.body;
    let listed: Vec<_> = people["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["person"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();
    assert_eq!(
        listed,
        [("administrator", "The administrator"), ("coordinator", "Carla Reyes")]
    );

    clock.advance(time::Duration::minutes(10));
    let newest = demo.reset().await.unwrap();
    let emails_before: i64 = sqlx::query_scalar("select count(*) from outbox_messages")
        .fetch_one(&pool)
        .await
        .unwrap();
    for (person, role) in [("administrator", "administrator"), ("coordinator", "coordinator")] {
        let cookie = enter(&app, person).await;
        let me = call(&app, "GET", "/api/me", None, Some(&cookie)).await.body;
        assert_eq!(me["role"], role);
        let account: String = sqlx::query_scalar("select name from accounts where tenant_id = $1")
            .bind(newest.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(me["clinic_name"], account);
    }
    let emails_after: i64 = sqlx::query_scalar("select count(*) from outbox_messages")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(emails_after, emails_before, "entering sends no email");
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k2_logging_out_leaves_the_shared_session_to_the_other_visitors(pool: PgPool) {
    let (app, _) = demo_app(&pool, clock()).await;
    let first = enter(&app, "coordinator").await;
    let second = enter(&app, "coordinator").await;
    assert_eq!(call(&app, "POST", "/api/logout", None, Some(&first)).await.status, 204);
    assert_eq!(call(&app, "GET", "/api/me", None, Some(&second)).await.status, 200);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k7_the_reset_button_refuses_within_the_cooldown_saying_when(pool: PgPool) {
    let clock = clock();
    let (app, _) = demo_app(&pool, clock.clone()).await;
    let refused = call(&app, "POST", "/api/demo/reset", None, None).await;
    assert_eq!(refused.status, 429);
    assert_eq!(
        refused.body["message"],
        "The demo was reset less than 10 minutes ago. The next reset is possible in 10 minutes."
    );
    clock.advance(time::Duration::minutes(10));
    let reset = call(&app, "POST", "/api/demo/reset", None, None).await;
    assert_eq!(reset.status, 200);
    // The visitor's cookie is cleared, so they enter the new clinic.
    assert_eq!(reset.cookie.as_deref(), Some("care_session="));
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k2_the_cookie_lasts_no_longer_than_the_shared_session(pool: PgPool) {
    use tower::ServiceExt;
    let clock = clock();
    let (app, _) = demo_app(&pool, clock.clone()).await;
    clock.advance(time::Duration::days(3));
    let request = axum::http::Request::post("/api/demo/enter")
        .header("origin", BASE_URL)
        .header("content-type", "application/json")
        .body(axum::body::Body::from(r#"{"person":"coordinator"}"#))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let cookie = response.headers()["set-cookie"].to_str().unwrap();
    // The session was made at the reset, three days ago, for 30 days.
    assert!(cookie.contains(&format!("Max-Age={}", 27 * 24 * 60 * 60)), "{cookie}");
}
