//! K1, K2, K11: demo mode in the pages and the API: the demo accounts, and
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

/// The care coordinator's demo account.
const CARLA: &str = "carla.reyes@demo.example.test";

/// The administrator's demo account.
const ADMIN: &str = "admin@demo.example.test";

/// Logs in to the demo with `email` and `password`.
async fn demo_log_in(app: &axum::Router, email: &str, password: &str) -> common::Answer {
    let body = json!({ "email": email, "password": password });
    call(app, "POST", "/api/demo/login", Some(body), None).await
}

/// Logs in to the demo with the account `email` and the demo password; the
/// session cookie.
async fn enter(app: &axum::Router, email: &str) -> String {
    let entered = demo_log_in(app, email, "made-up-data").await;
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
        ("POST", "/api/demo/login".to_owned()),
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
async fn k2_each_demo_account_logs_in_to_the_newest_demo_clinic_with_its_email_and_the_demo_password(pool: PgPool) {
    let clock = clock();
    let (app, demo) = demo_app(&pool, clock.clone()).await;
    let info = call(&app, "GET", "/api/demo", None, None).await.body;
    let listed: Vec<_> = info["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["role"].as_str().unwrap(),
                p["name"].as_str(),
                p["email"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("Care coordinator", Some("Carla Reyes"), CARLA),
            ("Administrator", None, ADMIN),
        ]
    );
    assert_eq!(info["password"], "made-up-data", "shown on the login page");
    // The password is the only way in: there is no button that skips it.
    let skip = call(
        &app,
        "POST",
        "/api/demo/enter",
        Some(json!({ "person": "coordinator" })),
        None,
    )
    .await;
    assert_eq!(skip.status, 404);

    clock.advance(time::Duration::minutes(10));
    let newest = demo.reset().await.unwrap();
    let emails_before: i64 = sqlx::query_scalar("select count(*) from outbox_messages")
        .fetch_one(&pool)
        .await
        .unwrap();
    // The administrator's address as a visitor might type it.
    for (email, role) in [(CARLA, "coordinator"), (" Admin@Demo.Example.Test ", "administrator")] {
        let cookie = enter(&app, email).await;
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
    assert_eq!(emails_after, emails_before, "logging in sends no email");
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k2_the_operator_sets_the_demo_password_which_the_login_page_shows_and_no_log_prints(pool: PgPool) {
    let clock = clock();
    let settings = Settings::from_env(|name| (name == "DEMO_PASSWORD").then(|| " bench-teal ".to_owned())).unwrap();
    assert!(!format!("{settings:?}").contains("bench-teal"), "{settings:?}");
    let demo = Demo::new(pool.clone(), clock.clone(), settings);
    demo.reset().await.unwrap();
    let app = router(AppState::new(pool.clone(), clock, BASE_URL, sending()).with_demo(demo));

    let info = call(&app, "GET", "/api/demo", None, None).await.body;
    assert_eq!(info["password"], "bench-teal");
    assert_eq!(demo_log_in(&app, CARLA, "bench-teal").await.status, 200);
    assert_eq!(demo_log_in(&app, CARLA, "made-up-data").await.status, 401);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k11_a_demo_login_that_doesnt_match_a_demo_account_is_refused_without_reading_the_database(pool: PgPool) {
    let (app, demo) = demo_app(&pool, clock()).await;
    // The newest clinic's own address for the coordinator isn't a demo account's.
    let session = demo
        .session(care_reminders::demo::DemoPerson::Coordinator)
        .await
        .unwrap()
        .unwrap();
    let me = call(&app, "GET", "/api/me", None, Some(&format!("care_session={session}"))).await;
    let own = me.body["email"].as_str().unwrap().to_owned();
    // A refusal costs nothing: it answers with the database gone.
    pool.close().await;
    for (email, password) in [
        (CARLA, "wrong"),
        (CARLA, ""),
        (CARLA, "MADE-UP-DATA"),
        ("someone@demo.example.test", "made-up-data"),
        ("", "made-up-data"),
        (own.as_str(), "made-up-data"),
    ] {
        let refused = demo_log_in(&app, email, password).await;
        assert_eq!(refused.status, 401, "{email} {password}");
        assert_eq!(
            refused.body["message"],
            "That email and password don't match a demo account."
        );
        assert!(refused.cookie.is_none());
    }
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k2_logging_out_leaves_the_shared_session_to_the_other_visitors(pool: PgPool) {
    let (app, _) = demo_app(&pool, clock()).await;
    let first = enter(&app, CARLA).await;
    let second = enter(&app, CARLA).await;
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
    let request = axum::http::Request::post("/api/demo/login")
        .header("origin", BASE_URL)
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            json!({ "email": CARLA, "password": "made-up-data" }).to_string(),
        ))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let cookie = response.headers()["set-cookie"].to_str().unwrap();
    // The session was made at the reset, three days ago, for 30 days.
    assert!(cookie.contains(&format!("Max-Age={}", 27 * 24 * 60 * 60)), "{cookie}");
}
