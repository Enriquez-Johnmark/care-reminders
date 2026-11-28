//! K5: the public demo's daily limit on live model drafts.

#![allow(clippy::unwrap_used, reason = "test code: a failed unwrap is a failed test")]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use care_reminders::demo::DailyLimit;
use care_reminders::drafting::{Tone, request};
use care_reminders::engine::accounts::{Role, Session};
use care_reminders::engine::llm::{LanguageModel, LlmError, LlmReply, LlmRequest};
use care_reminders::fhir::Kind;
use care_reminders::model::{Recorded, Recording};
use care_reminders::reminders::{Drafter, Reminders};
use care_reminders::review::Reviews;
use common::{Fake, GOOD_DRAFT, clock, practice};
use sqlx::PgPool;

/// A stand-in for Claude that counts its calls.
struct Counting(AtomicUsize);

impl LanguageModel for Counting {
    fn model(&self) -> &str {
        "claude-test"
    }

    async fn complete(&self, request: &LlmRequest) -> Result<LlmReply, LlmError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Fake(Some(GOOD_DRAFT)).complete(request).await
    }
}

const LIMIT: &str = "Today's demo limit for live AI drafts is reached";

/// Recordings of the first after-result reminder, in the warm tone, only.
async fn recordings() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    Recording::new(Fake(Some(GOOD_DRAFT)), dir.path())
        .complete(&request(Kind::AfterResult, 1, Tone::Warm))
        .await
        .unwrap();
    dir
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k5_live_drafts_stop_at_the_daily_limit_then_come_from_a_recording_or_the_template(pool: PgPool) {
    let clock = clock();
    let family = practice(&pool, clock.clone()).await;
    let dir = recordings().await;
    let limit = DailyLimit::new(2, "America/New_York", Recorded::new("claude-test", dir.path()));
    let model = Counting(AtomicUsize::new(0));
    let drafter = Drafter::new(pool.clone(), clock.clone(), Some(model)).with_daily_limit(limit);
    assert_eq!(drafter.draft_due().await.unwrap(), 40);

    let drafts = Reminders::new(pool.clone()).latest_drafts(family).await.unwrap();
    let past = |d: &&care_reminders::reminders::LatestDraft| d.warnings.iter().any(|w| w.starts_with(LIMIT));
    assert_eq!(drafts.iter().filter(|d| !past(d)).count(), 2, "two live drafts");
    let (recorded, template): (Vec<_>, Vec<_>) = drafts.iter().filter(past).partition(|d| d.source == "model");
    assert!(!recorded.is_empty() && !template.is_empty());
    assert!(
        recorded
            .iter()
            .all(|d| d.text == GOOD_DRAFT && d.warnings[0].contains("recorded draft"))
    );
    assert!(template.iter().all(|d| d.warnings[0].contains("the clinic's template")));
    // Nothing past the limit is in the cost log: nothing was paid for.
    let logged: i64 = sqlx::query_scalar("select count(*) from llm_calls")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(logged, 2);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k5_the_limit_is_counted_on_the_clocks_day(pool: PgPool) {
    // 09:00 UTC on 10 November is 4 am in New York.
    let clock = clock();
    let dir = tempfile::tempdir().unwrap();
    let limit = DailyLimit::new(1, "America/New_York", Recorded::new("claude-test", dir.path()));
    let now = care_reminders::engine::clock::Clock::now(clock.as_ref());
    assert!(limit.take(&pool, now).await.unwrap());
    assert!(!limit.take(&pool, now + time::Duration::hours(14)).await.unwrap());
    // Midnight in New York is 05:00 UTC on the 11th.
    assert!(limit.take(&pool, now + time::Duration::hours(20)).await.unwrap());
    let none = DailyLimit::new(0, "America/New_York", Recorded::new("claude-test", dir.path()));
    assert!(!none.take(&pool, now).await.unwrap());
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k5_a_new_draft_past_the_limit_says_so_for_the_review_page(pool: PgPool) {
    let clock = clock();
    let family = practice(&pool, clock.clone()).await;
    Drafter::new(pool.clone(), clock.clone(), None::<Fake>)
        .draft_due()
        .await
        .unwrap();
    let dir = recordings().await;
    let limit = DailyLimit::new(0, "America/New_York", Recorded::new("claude-test", dir.path()));
    let reviews = Reviews::new(pool.clone(), clock.clone()).with_daily_limit(limit);
    let member = reviews
        .add_coordinator(family, "carla@family.test", "Carla Reyes", "admin@family.test")
        .await
        .unwrap();
    let carla = Session {
        tenant: family,
        member,
        email: "carla@family.test".into(),
        role: Role::Staff,
    };
    let model = Counting(AtomicUsize::new(0));
    let first = Reminders::new(pool.clone()).latest_drafts(family).await.unwrap()[0].reminder;
    let edited = reviews.new_draft(&carla, first, Some(&model)).await.unwrap();
    assert_eq!(model.0.load(Ordering::SeqCst), 0, "no live call past the limit");
    assert!(edited.warnings[0].starts_with(LIMIT), "{:?}", edited.warnings);
}
