//! K3, K10: the patient's side in demo mode: the email as they received
//! it, its opt-out page and replying as them.

#![allow(clippy::unwrap_used, reason = "test code: a failed unwrap is a failed test")]

mod common;

use std::sync::Arc;

use care_reminders::demo::{Demo, Settings};
use care_reminders::engine::clock::FixedClock;
use care_reminders::reminders::Drafter;
use care_reminders::web::{AppState, router};
use common::sends::{approve_first, send};
use common::{BASE_URL, Fake, GOOD_DRAFT, call, clock, fetch, sending};
use serde_json::json;
use sqlx::PgPool;

const BANNER: &str = "Demo: made-up patients, made-up clinic.";

/// The demo at 10 am on Tuesday 10 November in New York, its first
/// reminders drafted; the app and the coordinator's cookie.
async fn demo(pool: &PgPool, clock: Arc<FixedClock>) -> (axum::Router, String) {
    clock.advance(time::Duration::hours(6));
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    demo.reset().await.unwrap();
    Drafter::new(pool.clone(), clock.clone(), Some(Fake(Some(GOOD_DRAFT))))
        .draft_due()
        .await
        .unwrap();
    let app = router(AppState::new(pool.clone(), clock, BASE_URL, sending()).with_demo(demo));
    let entered = call(
        &app,
        "POST",
        "/api/demo/login",
        Some(json!({ "email": "carla.reyes@demo.example.test", "password": "made-up-data" })),
        None,
    )
    .await;
    (app, entered.cookie.unwrap())
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k3_a_sent_reminders_email_and_its_opt_out_page_can_be_opened_in_demo_mode(pool: PgPool) {
    let clock = clock();
    let (app, cookie) = demo(&pool, clock.clone()).await;
    let id = approve_first(&app, &cookie).await;
    let email = format!("/api/demo/reminders/{id}/email");
    let not_yet = call(&app, "GET", &email, None, Some(&cookie)).await;
    assert_eq!(not_yet.status, 409);
    assert_eq!(
        not_yet.body["message"],
        "This reminder hasn't been sent yet, so the patient hasn't received anything."
    );

    send(&pool, clock).await;
    let got = call(&app, "GET", &email, None, Some(&cookie)).await;
    assert_eq!(got.status, 200, "{:?}", got.body);
    let body = got.body["body"].as_str().unwrap();
    assert!(got.body["to"].as_str().unwrap().ends_with("@example.test"));
    assert_eq!(got.body["subject"], "A message from Example Family Practice");
    let opt_out = got.body["opt_out_url"].as_str().unwrap();
    assert!(
        opt_out.starts_with(&format!("{BASE_URL}/o/")) && body.contains(opt_out),
        "{opt_out} in {body}"
    );
    let (status, page) = fetch(&app, "GET", opt_out.trim_start_matches(BASE_URL)).await;
    assert_eq!(status, 200);
    assert!(page.contains(BANNER) && page.contains("Back to the demo"), "{page}");
    assert!(page.contains("Stop these reminders"));
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k3_another_clinics_reminder_email_is_not_found(pool: PgPool) {
    let clock = clock();
    let (app, cookie) = demo(&pool, clock.clone()).await;
    let other = common::practice(&pool, clock.clone()).await;
    Drafter::new(pool.clone(), clock, None::<Fake>)
        .draft_due()
        .await
        .unwrap();
    let theirs: uuid::Uuid = sqlx::query_scalar("select id from reminders where tenant_id = $1 limit 1")
        .bind(other.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    let answer = call(
        &app,
        "GET",
        &format!("/api/demo/reminders/{theirs}/email"),
        None,
        Some(&cookie),
    )
    .await;
    assert_eq!(answer.status, 404);
    let reply = json!({ "text": "Hello" });
    let answer = call(
        &app,
        "POST",
        &format!("/api/demo/reminders/{theirs}/reply"),
        Some(reply),
        Some(&cookie),
    )
    .await;
    assert_eq!(answer.status, 404);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k1_outside_demo_mode_the_opt_out_page_has_no_demo_banner(pool: PgPool) {
    let clock = clock();
    let family = common::practice(&pool, clock.clone()).await;
    let follow_up: uuid::Uuid = sqlx::query_scalar("select id from follow_ups where tenant_id = $1 limit 1")
        .bind(family.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    let link = sending().opt_out_link(follow_up.into());
    let (status, page) = fetch(&common::app(&pool, clock), "GET", link.trim_start_matches(BASE_URL)).await;
    assert_eq!(status, 200);
    assert!(!page.contains(BANNER) && !page.contains("Back to the demo"), "{page}");
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k10_replying_as_the_patient_stops_the_follow_up_and_shows_on_the_replies_page(pool: PgPool) {
    let clock = clock();
    let (app, cookie) = demo(&pool, clock.clone()).await;
    let id = approve_first(&app, &cookie).await;
    let reply = format!("/api/demo/reminders/{id}/reply");
    let early = call(&app, "POST", &reply, Some(json!({ "text": "Hi" })), Some(&cookie)).await;
    assert_eq!(early.status, 409, "nothing was sent to reply to");
    send(&pool, clock).await;

    let blank = call(&app, "POST", &reply, Some(json!({ "text": "  " })), Some(&cookie)).await;
    assert_eq!(blank.status, 422);
    let text = "Thanks, I'll call on Monday.";
    let replied = call(&app, "POST", &reply, Some(json!({ "text": text })), Some(&cookie)).await;
    assert_eq!(replied.status, 204, "{:?}", replied.body);

    let replies = call(&app, "GET", "/api/replies", None, Some(&cookie)).await.body;
    assert_eq!(replies[0]["text"], text);
    let reminder = call(&app, "GET", &format!("/api/reminders/{id}"), None, Some(&cookie))
        .await
        .body;
    let stop: Option<String> = sqlx::query_scalar("select stop from follow_ups where id = $1")
        .bind(reminder["follow_up"].as_str().unwrap().parse::<uuid::Uuid>().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stop.as_deref(), Some("replied"));
}
