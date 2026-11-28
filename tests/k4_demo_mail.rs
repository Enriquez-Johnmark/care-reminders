//! K4: demo mode never emails a real person; its settings.

#![allow(clippy::unwrap_used, reason = "test code: a failed unwrap is a failed test")]

use care_reminders::demo::{ReservedRecipients, Settings};
use care_reminders::engine::ids::{MessageId, TenantId};
use care_reminders::engine::mail::Email;
use care_reminders::engine::outbox::{CheckFailed, NoExtraChecks, PreSendCheck};

/// Demo mode's settings from these variables alone.
fn settings(vars: &[(&str, &str)]) -> Result<Settings, String> {
    Settings::from_env(|name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    })
    .map_err(|err| err.to_string())
}

#[test]
fn k4_demo_mode_refuses_to_start_unless_mail_goes_to_a_mailpit_nearby() {
    for allowed in [
        vec![],
        vec![("MAILPIT_URL", "http://localhost:8025")],
        vec![("MAILPIT_URL", "http://127.0.0.1:18025")],
        // Mailpit beside the app in the same Docker network.
        vec![("MAILPIT_URL", "http://mailpit:8025")],
        vec![("RESEND_API_KEY", " ")],
    ] {
        assert!(settings(&allowed).is_ok(), "{allowed:?}");
    }
    assert_eq!(
        settings(&[("RESEND_API_KEY", "re_123")]).unwrap_err(),
        "demo mode sends no real email: unset RESEND_API_KEY"
    );
    assert_eq!(
        settings(&[("MAILPIT_URL", "https://mail.example.org")]).unwrap_err(),
        "demo mode sends email only to a Mailpit on this computer or beside it in Docker, not https://mail.example.org"
    );
}

fn email(to: &str) -> Email {
    Email {
        to_address: to.to_owned(),
        from_name: "Example Family Practice".to_owned(),
        reply_to: None,
        subject: "A message from Example Family Practice".to_owned(),
        body_text: "Hello".to_owned(),
    }
}

#[tokio::test]
async fn k4_demo_mode_sends_nothing_to_an_address_outside_the_reserved_test_domains() {
    let checks = ReservedRecipients::new(NoExtraChecks);
    let check = async |to: &str| {
        let email = email(to);
        checks.check(TenantId::new(), MessageId::new(), &email).await
    };
    for reserved in [
        "ana.reyes@example.test",
        "carla.1a2b3c4d@demo.example.test",
        "someone@example.com",
        "Someone@Mail.Example.ORG",
        "x@clinic.invalid",
    ] {
        assert!(check(reserved).await.is_ok(), "{reserved}");
    }
    for real in [
        "someone@gmail.com",
        "a@example.com.evil.test.org",
        "a@examples.com",
        "no-at-sign",
    ] {
        assert!(matches!(check(real).await, Err(CheckFailed::Refused(_))), "{real}");
    }
}

#[test]
fn k4_demo_settings_come_from_the_environment_with_defaults() {
    let defaults = settings(&[]).unwrap();
    assert_eq!((defaults.daily_drafts, defaults.cooldown.whole_minutes()), (200, 10));
    assert_eq!(defaults.time_zone, "America/New_York");
    assert!(defaults.fhir_server.is_none());
    let set = settings(&[
        ("DEMO_DAILY_DRAFTS", "5"),
        ("DEMO_RESET_COOLDOWN_MINUTES", "1"),
        ("DEMO_FHIR_URL", "http://localhost:8090/fhir"),
        ("DEMO_TIME_ZONE", "Asia/Manila"),
    ])
    .unwrap();
    assert_eq!((set.daily_drafts, set.cooldown.whole_minutes()), (5, 1));
    assert_eq!(set.fhir_server.unwrap().as_str(), "http://localhost:8090/fhir");
    assert_eq!(set.time_zone, "Asia/Manila");
    assert_eq!(
        settings(&[("DEMO_DAILY_DRAFTS", "lots")]).unwrap_err(),
        "DEMO_DAILY_DRAFTS must be a whole number of at least 0"
    );
    assert_eq!(
        settings(&[("DEMO_TIME_ZONE", "Mars/Olympus")]).unwrap_err(),
        "DEMO_TIME_ZONE: \"Mars/Olympus\" isn't a time zone; use a name such as America/New_York"
    );
}
