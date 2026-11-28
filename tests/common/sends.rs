//! Approving and sending through the web app, as a coordinator would and
//! as the server does.

use std::sync::Arc;

use care_reminders::engine::clock::{Clock, FixedClock};
use care_reminders::engine::mail::MailpitMailer;
use care_reminders::engine::outbox::Sender;
use care_reminders::sending::{SendingRules, finish};
use serde_json::json;
use sqlx::PgPool;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::call;

/// Sends what is due, as the server does, to a fake Mailpit.
pub async fn send(pool: &PgPool, clock: Arc<FixedClock>) {
    let mailpit = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/send"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "ID": "mp_1" })))
        .mount(&mailpit)
        .await;
    let clock: Arc<dyn Clock> = clock;
    let mailer = MailpitMailer::new(&mailpit.uri(), "reminders@family.example.test").unwrap();
    let rules = Arc::new(SendingRules::new(pool.clone(), clock.clone()));
    finish(pool, clock.clone()).await.unwrap();
    Sender::new(pool.clone(), mailer, clock.clone(), rules)
        .drain_once(100)
        .await
        .unwrap();
    finish(pool, clock).await.unwrap();
}

/// Approves the first reminder ready to review that goes by email, as the
/// coordinator of `cookie`; its ID.
pub async fn approve_first(app: &axum::Router, cookie: &str) -> String {
    let queue = call(app, "GET", "/api/queue", None, Some(cookie)).await.body;
    let row = queue
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["status"] == "waiting" && row["contact_another_way"] == false)
        .unwrap();
    let id = row["id"].as_str().unwrap().to_owned();
    let reminder = call(app, "GET", &format!("/api/reminders/{id}"), None, Some(cookie))
        .await
        .body;
    let body = json!({ "draft_id": reminder["draft"]["id"], "content_hash": reminder["draft"]["content_hash"] });
    let approved = call(
        app,
        "POST",
        &format!("/api/reminders/{id}/approve"),
        Some(body),
        Some(cookie),
    )
    .await;
    assert_eq!(approved.status, 204, "{:?}", approved.body);
    id
}
