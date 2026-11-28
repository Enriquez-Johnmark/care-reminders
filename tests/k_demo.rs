//! K6–K8: resetting the public demo: a new demo clinic each time, at most
//! one every cooldown for everyone, and once a day by itself.

#![allow(clippy::unwrap_used, reason = "test code: a failed unwrap is a failed test")]

mod common;

use care_reminders::demo::{Demo, DemoPerson, Settings};
use care_reminders::engine::accounts::{Logins, Role};
use care_reminders::fhir_server::{FhirServers, ServerAddress};
use care_reminders::follow_ups::FollowUps;
use care_reminders::records::ClinicId;
use care_reminders::reminders::Drafter;
use common::{Fake, GOOD_DRAFT, clock};
use sqlx::PgPool;

async fn audit_count(pool: &PgPool, clinic: ClinicId) -> i64 {
    sqlx::query_scalar("select count(*) from audit_events where tenant_id = $1")
        .bind(clinic.as_uuid())
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k6_a_reset_makes_a_new_demo_clinic_with_its_follow_ups_and_the_logins_point_at_it(pool: PgPool) {
    let clock = clock();
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    let first = demo.reset().await.unwrap();
    let first_log = audit_count(&pool, first).await;

    clock.advance(time::Duration::minutes(11));
    let second = demo.reset().await.unwrap();
    assert_ne!(first, second);
    let follow_ups = FollowUps::new(pool.clone(), clock.clone());
    assert_eq!(follow_ups.list(second).await.unwrap().len(), 40);
    // Drafting is the background sweep's; it drafts only the newest demo
    // clinic's first reminders.
    let drafter = Drafter::new(pool.clone(), clock.clone(), Some(Fake(Some(GOOD_DRAFT))));
    assert_eq!(drafter.draft_due().await.unwrap(), 40);

    let logins = Logins::new(pool.clone(), clock.clone());
    for (person, role) in [
        (DemoPerson::Administrator, Role::Owner),
        (DemoPerson::Coordinator, Role::Staff),
    ] {
        let session = demo.session(person).await.unwrap().unwrap();
        let member = logins.session(&session).await.unwrap().unwrap();
        assert_eq!((member.tenant, member.role), (second, role), "{person:?}");
    }
    // The old clinic is left as it was: its follow-ups and its whole log.
    assert_eq!(follow_ups.list(first).await.unwrap().len(), 40);
    assert_eq!(audit_count(&pool, first).await, first_log);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k6_the_hourly_fetch_and_drafting_leave_an_old_demo_clinic_alone(pool: PgPool) {
    let clock = clock();
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    let first = demo.reset().await.unwrap();
    let servers = FhirServers::new(pool.clone(), clock.clone());
    let nowhere = ServerAddress::parse("http://127.0.0.1:1/fhir").unwrap();
    servers.set(first, &nowhere, "operator").await.unwrap();
    let drafter = Drafter::new(pool.clone(), clock.clone(), Some(Fake(Some(GOOD_DRAFT))));

    clock.advance(time::Duration::minutes(10));
    demo.reset().await.unwrap();
    assert_eq!(drafter.draft_due().await.unwrap(), 40, "the new clinic's only");
    assert!(servers.fetch_due().await.unwrap().is_empty());
    // A clinic that isn't the demo's is swept as before.
    let other = common::practice(&pool, clock.clone()).await;
    servers.set(other, &nowhere, "operator").await.unwrap();
    assert_eq!(drafter.draft_due().await.unwrap(), 40);
    let fetched = servers.fetch_due().await.unwrap();
    assert_eq!(fetched.iter().map(|(clinic, _)| *clinic).collect::<Vec<_>>(), [other]);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k7_a_reset_within_the_cooldown_is_refused_saying_when_the_next_is_possible(pool: PgPool) {
    let clock = clock();
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    let first = demo.reset().await.unwrap();
    let coordinator = demo.session(DemoPerson::Coordinator).await.unwrap();

    clock.advance(time::Duration::minutes(3) + time::Duration::seconds(20));
    let refused = demo.reset().await.unwrap_err();
    assert_eq!(
        refused.to_string(),
        "The demo was reset less than 10 minutes ago. The next reset is possible in 7 minutes."
    );
    // Nothing changed: the logins still enter the same clinic.
    assert_eq!(demo.session(DemoPerson::Coordinator).await.unwrap(), coordinator);

    clock.advance(time::Duration::minutes(6));
    let refused = demo.reset().await.unwrap_err();
    assert!(refused.to_string().ends_with("possible in 1 minute."), "{refused}");
    clock.advance(time::Duration::minutes(1));
    assert_ne!(demo.reset().await.unwrap(), first);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k8_the_demo_resets_by_itself_once_a_day_by_the_clock_and_not_again_that_day(pool: PgPool) {
    // The test clock starts at 2026-11-10 09:00 UTC: 4 am in New York, the
    // demo clinic's time zone by default.
    let clock = clock();
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    let first = demo
        .reset_if_due()
        .await
        .unwrap()
        .expect("a first demo when there is none");

    clock.advance(time::Duration::hours(19) + time::Duration::minutes(59));
    assert_eq!(
        demo.reset_if_due().await.unwrap(),
        None,
        "still the same day in New York"
    );

    clock.advance(time::Duration::minutes(1));
    let second = demo.reset_if_due().await.unwrap().expect("a new day");
    assert_ne!(second, first);
    clock.advance(time::Duration::hours(1));
    assert_eq!(demo.reset_if_due().await.unwrap(), None, "once a day");
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k6_a_reset_that_failed_partway_is_left_alone_and_holds_nothing_back(pool: PgPool) {
    let clock = clock();
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    let done = demo.reset().await.unwrap();
    let coordinator = demo.session(DemoPerson::Coordinator).await.unwrap();
    let drafter = Drafter::new(pool.clone(), clock.clone(), Some(Fake(Some(GOOD_DRAFT))));
    assert_eq!(drafter.draft_due().await.unwrap(), 40);

    // A later reset made its clinic, then failed before its logins.
    clock.advance(time::Duration::minutes(20));
    let failed = common::practice(&pool, clock.clone()).await;
    sqlx::query("insert into demo_clinics (tenant_id, created_at) values ($1, $2)")
        .bind(failed.as_uuid())
        .bind(care_reminders::engine::clock::Clock::now(clock.as_ref()))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(drafter.draft_due().await.unwrap(), 0, "the sweeps leave it alone");
    assert_eq!(demo.session(DemoPerson::Coordinator).await.unwrap(), coordinator);
    // Nor does it count as a reset for the cooldown or the nightly one.
    assert_ne!(demo.reset().await.unwrap(), done);
}

#[sqlx::test(migrator = "care_reminders::MIGRATOR")]
async fn k7_a_reset_while_another_runs_is_refused_at_once(pool: PgPool) {
    let clock = clock();
    let demo = Demo::new(pool.clone(), clock.clone(), Settings::default());
    let mut running = pool.begin().await.unwrap();
    sqlx::query("select pg_advisory_xact_lock(7161130662213477741)")
        .execute(&mut *running)
        .await
        .unwrap();
    let refused = demo.reset().await.unwrap_err();
    assert_eq!(
        refused.to_string(),
        "The demo is being reset right now. Try again in a minute."
    );
    assert_eq!(
        demo.reset_if_due().await.unwrap(),
        None,
        "the nightly one tries again later"
    );
    running.rollback().await.unwrap();
    demo.reset().await.unwrap();
}
