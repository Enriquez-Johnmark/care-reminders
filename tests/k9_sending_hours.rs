//! K9: a reminder that waits for the sending hours says when it will go.

#![allow(clippy::unwrap_used, reason = "test code: a failed unwrap is a failed test")]

mod common;

use care_reminders::reminders::Drafter;
use common::sends::{approve_first, send};
use common::{Fake, GOOD_DRAFT, call, clock};
use serde_json::Value;
use sqlx::PgPool;

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k9_a_reminder_approved_outside_the_sending_hours_says_when_it_will_go_out(pool: PgPool) {
    // 4 am on Tuesday 10 November in New York: before the sending hours.
    let clock = clock();
    let family = common::practice(&pool, clock.clone()).await;
    care_reminders::settings::set_phone(&pool, family, "(555) 010-0100")
        .await
        .unwrap();
    Drafter::new(pool.clone(), clock.clone(), Some(Fake(Some(GOOD_DRAFT))))
        .draft_due()
        .await
        .unwrap();
    care_reminders::review::Reviews::new(pool.clone(), clock.clone())
        .add_coordinator(family, "carla@family.test", "Carla Reyes", "admin@family.test")
        .await
        .unwrap();
    let app = common::app(&pool, clock.clone());
    let cookie = common::log_in(&app, &pool, "carla@family.test").await;
    let id = approve_first(&app, &cookie).await;
    send(&pool, clock).await;

    let reminder: Value = call(&app, "GET", &format!("/api/reminders/{id}"), None, Some(&cookie))
        .await
        .body;
    let delivery = &reminder["delivery"];
    assert_eq!(delivery["status"], "queued");
    // 8 am in New York, standard time.
    assert_eq!(delivery["goes_at"], "2026-11-10T13:00:00Z");
    assert!(
        delivery["detail"]
            .as_str()
            .unwrap()
            .contains("8 am to 6 pm on weekdays")
    );
    assert_eq!(reminder["time_zone"], "America/New_York");
}
