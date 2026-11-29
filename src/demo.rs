//! The public demo (M8): with demo mode on, anyone with the link can try
//! the app as its administrator or care coordinator, on made-up data.
//!
//! - A reset is a new demo clinic with the made-up patients, never a
//!   deletion, so the append-only log stays as it is (K6). The demo
//!   accounts log in to the newest; the sweeps leave the older ones alone.
//! - Each demo clinic's two people share one session each, made at the
//!   reset through the engine's own login, since the engine allows only a
//!   few login links per address an hour; logging in with a demo account
//!   (its fixed email and the demo password, both shown on the login page)
//!   hands it to every visitor. It opens made-up data that the page gives
//!   anyone.
//! - `demo_clinics` is read before any clinic is known, like a login: the
//!   one lookup here not scoped to a clinic.

use std::sync::Arc;

use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use crate::engine::accounts::{AccountError, Accounts, LoginError, LoginLink, Logins};
use crate::engine::clock::Clock;
use crate::engine::ids::{MessageId, TenantId};
use crate::engine::mail::Email;
use crate::engine::outbox::{BoxFuture, CheckFailed, NoExtraChecks, PreSendCheck};
use crate::fhir::PatientRecord;
use crate::fhir_server::{FhirServers, ServerAddress};
use crate::follow_ups::FollowUps;
use crate::records::{ClinicId, Records};
use crate::review::{ReviewError, Reviews};
use crate::rules::Rules;
use crate::sending_hours::{HoursError, local_day};

/// Who does a reset, in the activity log.
pub const ACTOR: &str = "demo";

/// The demo clinic's name, as in the rest of the demo.
pub const CLINIC_NAME: &str = "Example Family Practice";

/// The care coordinator's name.
pub const COORDINATOR_NAME: &str = "Carla Reyes";

/// The care coordinator's demo account: the address a visitor logs in
/// with, whichever demo clinic is the newest.
pub const COORDINATOR_EMAIL: &str = "carla.reyes@demo.example.test";

/// The administrator's demo account.
pub const ADMINISTRATOR_EMAIL: &str = "admin@demo.example.test";

/// The demo password unless `DEMO_PASSWORD` sets another. It only opens
/// made-up data, and the login page shows it to everyone.
pub const DEFAULT_PASSWORD: &str = "made-up-data";

/// The number the demo's reminders give, from the range kept for fiction.
pub const PHONE: &str = "(555) 010-0100";

/// Held while a reset runs, so two resets never pass the checks together.
const RESET_LOCK: i64 = 0x6361_7265_5f64_656d;

/// Demo mode's settings.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The demo's FHIR server on this computer, loaded with the made-up
    /// patients at each reset; without one, or when it fails, the reset
    /// saves the generator's records directly.
    pub fhir_server: Option<ServerAddress>,
    /// The least time between two visitors' resets, for everyone (K7).
    pub cooldown: Duration,
    /// The most live model drafts a day (K5).
    pub daily_drafts: i32,
    /// The demo clinic's time zone: its day, its sending hours and its
    /// nightly reset.
    pub time_zone: String,
    /// The password of both demo accounts (K2). Not a secret, since the
    /// login page shows it, but kept out of logs all the same.
    pub password: SecretString,
}

impl Default for Settings {
    /// No FHIR server, resets at most every 10 minutes, 200 live drafts a
    /// day, on New York time, and the [`DEFAULT_PASSWORD`].
    fn default() -> Self {
        Self {
            fhir_server: None,
            cooldown: Duration::minutes(10),
            daily_drafts: 200,
            time_zone: crate::settings::DEFAULT_TIME_ZONE.to_owned(),
            password: DEFAULT_PASSWORD.into(),
        }
    }
}

/// Why demo mode won't start.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// A provider that delivers real email is set up (K4).
    #[error("demo mode sends no real email: unset RESEND_API_KEY")]
    RealMailer,
    /// Mail would go to a Mailpit elsewhere, which could pass it on (K4).
    #[error("demo mode sends email only to a Mailpit on this computer or beside it in Docker, not {0}")]
    MailpitElsewhere(String),
    /// A number that isn't one.
    #[error("{0} must be a whole number of at least 0")]
    NotANumber(&'static str),
    /// The demo's FHIR server's address.
    #[error("DEMO_FHIR_URL: {0}")]
    FhirServer(#[from] crate::fhir_server::AddressError),
    /// The demo clinic's time zone.
    #[error("DEMO_TIME_ZONE: {0}")]
    TimeZone(#[from] crate::settings::UnknownTimeZone),
}

impl Settings {
    /// Demo mode's settings from the variables `var` finds: `DEMO_FHIR_URL`,
    /// `DEMO_RESET_COOLDOWN_MINUTES`, `DEMO_DAILY_DRAFTS`, `DEMO_TIME_ZONE`
    /// and `DEMO_PASSWORD`. Refuses them unless mail goes to Mailpit
    /// (`MAILPIT_URL`, as `serve` uses it) on this computer or beside it in
    /// Docker (a host name with no dots), and never to Resend (K4).
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Result<Self, SettingsError> {
        let set = |name: &str| var(name).filter(|value| !value.trim().is_empty());
        if set("RESEND_API_KEY").is_some() {
            return Err(SettingsError::RealMailer);
        }
        if let Some(mailpit) = set("MAILPIT_URL") {
            let host = reqwest::Url::parse(mailpit.trim())
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned));
            let near = host.is_some_and(|host| {
                matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") || !host.contains(['.', ':'])
            });
            if !near {
                return Err(SettingsError::MailpitElsewhere(mailpit));
            }
        }
        // Each set number replaces the default.
        let number = |name: &'static str| {
            set(name)
                .map(|value| value.trim().parse::<i32>().ok().filter(|n| *n >= 0))
                .map(|n| n.ok_or(SettingsError::NotANumber(name)))
                .transpose()
        };
        let mut settings = Self::default();
        if let Some(url) = set("DEMO_FHIR_URL") {
            settings.fhir_server = Some(ServerAddress::parse(&url)?);
        }
        if let Some(minutes) = number("DEMO_RESET_COOLDOWN_MINUTES")? {
            settings.cooldown = Duration::minutes(minutes.into());
        }
        if let Some(drafts) = number("DEMO_DAILY_DRAFTS")? {
            settings.daily_drafts = drafts;
        }
        if let Some(zone) = set("DEMO_TIME_ZONE") {
            settings.time_zone = crate::settings::time_zone(&zone)?;
        }
        if let Some(password) = set("DEMO_PASSWORD") {
            settings.password = password.trim().into();
        }
        Ok(settings)
    }
}

/// The send-time check in demo mode (K4): nothing goes to an address
/// outside the domains reserved for tests and examples (RFC 2606), then
/// `inner`'s checks as usual. All the demo's people and patients are on them.
pub struct ReservedRecipients<C> {
    inner: C,
}

impl<C> ReservedRecipients<C> {
    /// `inner`'s checks, with the reserved domains first.
    pub fn new(inner: C) -> Self {
        Self { inner }
    }
}

impl<C: PreSendCheck> PreSendCheck for ReservedRecipients<C> {
    fn check<'a>(
        &'a self,
        tenant: TenantId,
        id: MessageId,
        email: &'a Email,
    ) -> BoxFuture<'a, Result<(), CheckFailed>> {
        Box::pin(async move {
            if !is_reserved(&email.to_address) {
                return Err(CheckFailed::Refused(
                    "demo mode sends email only to reserved test addresses".to_owned(),
                ));
            }
            self.inner.check(tenant, id, email).await
        })
    }
}

/// Whether `address` is on a domain reserved for tests and examples.
fn is_reserved(address: &str) -> bool {
    let Some((_, domain)) = address.trim().rsplit_once('@') else {
        return false;
    };
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    [
        "test",
        "example",
        "invalid",
        "localhost",
        "example.com",
        "example.net",
        "example.org",
    ]
    .iter()
    .any(|reserved| domain == *reserved || domain.ends_with(&format!(".{reserved}")))
}

/// The demo's daily limit on live model drafts (K5), and the recordings a
/// draft comes from past it.
pub struct DailyLimit {
    drafts: i32,
    time_zone: String,
    recorded: crate::model::Recorded,
}

impl DailyLimit {
    /// At most `drafts` live drafts a day, the days being `time_zone`'s;
    /// past that, `recorded`'s answers.
    pub fn new(drafts: i32, time_zone: &str, recorded: crate::model::Recorded) -> Self {
        Self {
            drafts,
            time_zone: time_zone.to_owned(),
            recorded,
        }
    }

    /// The recordings a draft comes from past the limit.
    pub fn recorded(&self) -> &crate::model::Recorded {
        &self.recorded
    }

    /// Counts one live draft on the Clock's day, if the day's limit allows
    /// it. Taken before the call, in one statement, so parallel drafts can't
    /// pass the limit together; a call that fails still counts.
    pub async fn take(&self, pool: &PgPool, now: OffsetDateTime) -> Result<bool, sqlx::Error> {
        if self.drafts <= 0 {
            return Ok(false);
        }
        let day = local_day(now, &self.time_zone).map_err(|err| sqlx::Error::Protocol(err.to_string()))?;
        let taken = sqlx::query_scalar!(
            "insert into demo_live_drafts (day, drafts) values ($1, 1)
             on conflict (day) do update set drafts = demo_live_drafts.drafts + 1
             where demo_live_drafts.drafts < $2
             returning drafts",
            day,
            self.drafts,
        )
        .fetch_optional(pool)
        .await?;
        Ok(taken.is_some())
    }
}

/// The two people a visitor can log in as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum DemoPerson {
    /// The clinic's owner: fetching, the activity log; can't approve.
    Administrator,
    /// Carla Reyes: reviews, edits and approves the reminders.
    Coordinator,
}

impl DemoPerson {
    /// The address of their demo account.
    pub fn email(self) -> &'static str {
        match self {
            Self::Administrator => ADMINISTRATOR_EMAIL,
            Self::Coordinator => COORDINATOR_EMAIL,
        }
    }
}

/// Why a demo step failed.
#[derive(Debug, thiserror::Error)]
pub enum DemoError {
    /// Creating the demo clinic failed.
    #[error(transparent)]
    Account(#[from] AccountError),
    /// Adding the coordinator failed.
    #[error(transparent)]
    Review(#[from] ReviewError),
    /// Logging a demo person in failed.
    #[error(transparent)]
    Login(#[from] LoginError),
    /// The made-up data couldn't be read or dated.
    #[error("the made-up data: {0}")]
    Data(String),
    /// The last reset was less than the cooldown ago (K7).
    #[error(
        "The demo was reset less than {} minutes ago. The next reset is possible in {}.",
        .cooldown.whole_minutes(),
        minutes(*.wait)
    )]
    TooSoon {
        /// The cooldown.
        cooldown: Duration,
        /// How long until the next reset is possible.
        wait: Duration,
    },
    /// Another reset is running.
    #[error("The demo is being reset right now. Try again in a minute.")]
    Busy,
    /// The engine wouldn't log a demo person in.
    #[error("the engine didn't log {0} in")]
    NotLoggedIn(String),
    /// The database failed.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl From<HoursError> for DemoError {
    fn from(err: HoursError) -> Self {
        Self::Data(err.to_string())
    }
}

/// The public demo's clinics.
#[derive(Clone)]
pub struct Demo {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    settings: Arc<Settings>,
}

impl Demo {
    /// The demo in `pool`.
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, settings: Settings) -> Self {
        Self {
            pool,
            clock,
            settings: Arc::new(settings),
        }
    }

    /// The demo's settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Gives the demo a fresh clinic, which the demo accounts then log in to,
    /// unless the last reset was less than the cooldown ago (K7).
    pub async fn reset(&self) -> Result<ClinicId, DemoError> {
        let cooldown = self.settings.cooldown;
        let made = self
            .reset_when(|newest, now| match newest.map(|at| at + cooldown - now) {
                Some(wait) if wait.is_positive() => Err(DemoError::TooSoon { cooldown, wait }),
                _ => Ok(true),
            })
            .await?;
        // Never `None`: the check above either says yes or refuses.
        made.ok_or(DemoError::Database(sqlx::Error::RowNotFound))
    }

    /// The nightly reset (K8): a fresh clinic when there is none yet, or the
    /// newest was made before the clinic's day began; `None` otherwise, or
    /// while another reset runs (it tries again later). A visitor's recent
    /// reset doesn't hold it back.
    pub async fn reset_if_due(&self) -> Result<Option<ClinicId>, DemoError> {
        let zone = self.settings.time_zone.clone();
        let made = self
            .reset_when(move |newest, now| match newest {
                None => Ok(true),
                Some(at) => Ok(local_day(at, &zone)? < local_day(now, &zone)?),
            })
            .await;
        match made {
            Err(DemoError::Busy) => Ok(None),
            other => other,
        }
    }

    /// Makes a new demo clinic if `due`, given when the newest finished one
    /// was made and the time now, says so. One at a time: while one runs,
    /// another is refused at once rather than holding a connection to wait.
    async fn reset_when(
        &self,
        due: impl FnOnce(Option<OffsetDateTime>, OffsetDateTime) -> Result<bool, DemoError>,
    ) -> Result<Option<ClinicId>, DemoError> {
        let mut tx = self.pool.begin().await?;
        let locked = sqlx::query_scalar!(r#"select pg_try_advisory_xact_lock($1) as "locked!""#, RESET_LOCK)
            .fetch_one(&mut *tx)
            .await?;
        // Each way out ends the transaction at once, not when its connection
        // is next used, so the lock is free for the next reset as soon as
        // this one answers.
        if !locked {
            tx.rollback().await?;
            return Err(DemoError::Busy);
        }
        let newest =
            sqlx::query_scalar!("select max(created_at) from demo_clinics where coordinator_session is not null")
                .fetch_one(&mut *tx)
                .await?;
        let made = match due(newest, self.clock.now()) {
            Ok(true) => self.new_clinic().await.map(Some),
            Ok(false) => Ok(None),
            Err(err) => Err(err),
        };
        let (clinic, administrator, coordinator) = match made {
            Ok(Some(made)) => made,
            other => {
                tx.rollback().await?;
                return other.map(|_| None);
            }
        };
        sqlx::query!(
            "update demo_clinics set administrator_session = $2, coordinator_session = $3 where tenant_id = $1",
            clinic.as_uuid(),
            administrator,
            coordinator,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(clinic))
    }

    /// The password of both demo accounts, for the login page to show.
    pub fn password(&self) -> &str {
        self.settings.password.expose_secret()
    }

    /// The demo person whose account `email` and `password` log in to, if
    /// any. The address is read as a visitor might type it (any case, spaces
    /// around it). Every comparison is made, each in constant time, so the
    /// answer takes as long whichever part is wrong; nothing is read from
    /// the database, so a wrong guess costs nothing (K11).
    pub fn account(&self, email: &str, password: &str) -> Option<DemoPerson> {
        let email = email.trim().to_ascii_lowercase();
        let password_matches = same(password.as_bytes(), self.password().as_bytes());
        let coordinator = same(email.as_bytes(), COORDINATOR_EMAIL.as_bytes());
        let administrator = same(email.as_bytes(), ADMINISTRATOR_EMAIL.as_bytes());
        match (password_matches, coordinator, administrator) {
            (true, true, _) => Some(DemoPerson::Coordinator),
            (true, false, true) => Some(DemoPerson::Administrator),
            _ => None,
        }
    }

    /// The shared session of `person` in the newest finished demo clinic,
    /// if there is one.
    pub async fn session(&self, person: DemoPerson) -> Result<Option<String>, DemoError> {
        let newest = sqlx::query!(
            "select administrator_session, coordinator_session from demo_clinics
             where coordinator_session is not null
             order by created_at desc limit 1"
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(newest.and_then(|row| match person {
            DemoPerson::Administrator => row.administrator_session,
            DemoPerson::Coordinator => row.coordinator_session,
        }))
    }

    /// Whether `secret` is a demo person's shared session, which logging
    /// out must leave to the other visitors.
    pub async fn is_shared_session(&self, secret: &str) -> Result<bool, DemoError> {
        Ok(sqlx::query_scalar!(
            r#"select exists (select 1 from demo_clinics
                              where administrator_session = $1 or coordinator_session = $1) as "shared!""#,
            secret,
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// A demo clinic with its two people, its rules, phone and time zone,
    /// and the made-up patients made for its day, their follow-ups chosen;
    /// returns the clinic and the administrator's and coordinator's
    /// sessions. The drafting sweep then drafts the first reminders.
    async fn new_clinic(&self) -> Result<(ClinicId, String, String), DemoError> {
        // An address logs in to one account only, so each clinic has its
        // own, on a domain reserved for tests.
        let suffix = uuid::Uuid::now_v7().simple().to_string();
        let suffix = &suffix[suffix.len() - 8..];
        let administrator = format!("admin.{suffix}@demo.example.test");
        let coordinator = format!("carla.{suffix}@demo.example.test");
        let clinic = Accounts::new(self.pool.clone(), self.clock.clone())
            .create(CLINIC_NAME, &administrator)
            .await?;
        // Listed at once, without its sessions: if a step below fails, the
        // sweeps still know it as a demo clinic and leave it alone (K6).
        sqlx::query!(
            "insert into demo_clinics (tenant_id, created_at) values ($1, $2)",
            clinic.as_uuid(),
            self.clock.now(),
        )
        .execute(&self.pool)
        .await?;
        Rules::new(self.pool.clone(), self.clock.clone())
            .install_defaults(clinic, ACTOR)
            .await?;
        crate::settings::set_phone(&self.pool, clinic, PHONE).await?;
        crate::settings::set_time_zone(&self.pool, clinic, &self.settings.time_zone)
            .await
            .map_err(|err| DemoError::Data(err.to_string()))?;
        Reviews::new(self.pool.clone(), self.clock.clone())
            .add_coordinator(clinic, &coordinator, COORDINATOR_NAME, ACTOR)
            .await?;
        let today = local_day(self.clock.now(), &self.settings.time_zone)?;
        if !self.fetch_from_server(clinic, today).await? {
            let records = Records::new(self.pool.clone(), self.clock.clone());
            for file in crate::demo_data::generate(today) {
                let record = PatientRecord::read(&file.json).map_err(|err| DemoError::Data(err.to_string()))?;
                records.save(clinic, &record).await?;
            }
            FollowUps::new(self.pool.clone(), self.clock.clone())
                .refresh(clinic, ACTOR)
                .await?;
        }
        Ok((
            clinic,
            self.log_in(&administrator).await?,
            self.log_in(&coordinator).await?,
        ))
    }

    /// With a demo FHIR server, loads the made-up patients made for `today`
    /// into it, sets it as `clinic`'s and fetches from it, as the
    /// administrator's button does; `false` without a server or when any of
    /// it fails, which the clinic's log and the server's log say.
    async fn fetch_from_server(&self, clinic: ClinicId, today: time::Date) -> Result<bool, DemoError> {
        let Some(server) = &self.settings.fhir_server else {
            return Ok(false);
        };
        if let Err(err) = crate::fhir_server::load_made_up(server, today).await {
            tracing::warn!(%err, "the demo's FHIR server didn't take the made-up patients; using the generator");
            return Ok(false);
        }
        let servers = FhirServers::new(self.pool.clone(), self.clock.clone());
        servers.set(clinic, server, ACTOR).await?;
        match servers.fetch(clinic, ACTOR).await {
            Ok(_) => Ok(true),
            Err(crate::fhir_server::FetchError::Database(err)) => Err(err.into()),
            Err(err) => {
                tracing::warn!(%err, "the demo's FHIR server didn't answer; using the generator");
                Ok(false)
            }
        }
    }

    /// A session for `email`, through the engine's emailed-link login. The
    /// email, caught by Mailpit, carries no link: the demo uses it at once.
    async fn log_in(&self, email: &str) -> Result<String, DemoError> {
        let logins = Logins::new(self.pool.clone(), self.clock.clone());
        let mut token = None;
        let compose = |link: &LoginLink<'_>| {
            token = Some(link.token.to_owned());
            Email {
                to_address: link.to_address.to_owned(),
                from_name: link.account_name.to_owned(),
                reply_to: None,
                subject: "Logged in to the demo".to_owned(),
                body_text: "The demo logged you in with its own button. This email is only a record of it.\n"
                    .to_owned(),
            }
        };
        logins.send_link(email, compose, &NoExtraChecks).await?;
        let not_logged_in = || DemoError::NotLoggedIn(email.to_owned());
        let token = token.ok_or_else(not_logged_in)?;
        logins.log_in(&token).await?.ok_or_else(not_logged_in)
    }
}

/// Whether `a` and `b` are the same, in time that doesn't depend on where
/// they differ, nor on their lengths: their SHA-256 digests are compared
/// byte by byte, every byte.
fn same(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = (Sha256::digest(a), Sha256::digest(b));
    a.iter().zip(b.iter()).fold(0, |differ, (x, y)| differ | (x ^ y)) == 0
}

/// "7 minutes", rounded up, so the wait is never said to be shorter than it is.
fn minutes(wait: Duration) -> String {
    match (wait.whole_seconds() + 59) / 60 {
        1 => "1 minute".to_owned(),
        n => format!("{n} minutes"),
    }
}
