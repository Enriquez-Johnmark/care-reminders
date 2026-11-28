//! The `care-reminders` command.

use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Context;
use care_reminders::engine::accounts::Accounts;
use care_reminders::engine::clock::SystemClock;
use care_reminders::fhir_server::{FhirServers, ServerAddress};
use care_reminders::records::ClinicId;

const USAGE: &str = "usage: care-reminders migrate | demo-data | clinic add --name NAME --email EMAIL | \
                     clinic add-coordinator --clinic ID --email EMAIL --name NAME | \
                     clinic set-phone --clinic ID --phone PHONE | clinic set-time-zone --clinic ID --zone ZONE | \
                     clinic set-fhir-server --clinic ID --url URL | fetch --clinic ID | load-made-up --url URL | \
                     work [--recorded] | serve [--recorded] | outbox-drain | eval [--record] | simulate-reply --clinic ID --patient FHIR_ID --text TEXT | \
                     evidence --commit SHA [--signed true|false] [--junit FILE] [--out FILE]";

fn main() -> ExitCode {
    let result = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the async runtime")
        .and_then(|runtime| runtime.block_on(run()));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("care-reminders: {err:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("migrate") => {
            let pool = connect().await?;
            care_reminders::MIGRATOR
                .run(&pool)
                .await
                .context("running migrations")?;
            println!("migrations applied");
            Ok(())
        }
        Some("clinic") if args.get(1).map(String::as_str) == Some("add") => {
            let (name, email) = (option(&args, "--name")?, option(&args, "--email")?);
            let pool = connect().await?;
            let accounts = Accounts::new(pool.clone(), clock()?);
            let clinic = accounts.create(name, email).await.context("adding the clinic")?;
            care_reminders::rules::Rules::new(pool, clock()?)
                .install_defaults(clinic, "operator")
                .await
                .context("giving the clinic its default rules")?;
            println!("{clinic}");
            Ok(())
        }
        Some("clinic") if args.get(1).map(String::as_str) == Some("set-fhir-server") => {
            let clinic = clinic_option(&args)?;
            let address = ServerAddress::parse(option(&args, "--url")?)?;
            FhirServers::new(connect().await?, clock()?)
                .set(clinic, &address, "operator")
                .await
                .context("setting the FHIR server")?;
            println!("{clinic} fetches from {address}");
            Ok(())
        }
        Some("clinic") if args.get(1).map(String::as_str) == Some("add-coordinator") => {
            let clinic = clinic_option(&args)?;
            let (email, name) = (option(&args, "--email")?, option(&args, "--name")?);
            care_reminders::review::Reviews::new(connect().await?, clock()?)
                .add_coordinator(clinic, email, name, "operator")
                .await
                .context("adding the coordinator")?;
            println!("added {name} <{email}>");
            Ok(())
        }
        Some("clinic") if args.get(1).map(String::as_str) == Some("set-phone") => {
            let clinic = clinic_option(&args)?;
            let phone = option(&args, "--phone")?;
            care_reminders::settings::set_phone(&connect().await?, clinic, phone).await?;
            println!("{clinic}'s reminders give {phone}");
            Ok(())
        }
        Some("clinic") if args.get(1).map(String::as_str) == Some("set-time-zone") => {
            let clinic = clinic_option(&args)?;
            let zone = option(&args, "--zone")?;
            care_reminders::settings::set_time_zone(&connect().await?, clinic, zone).await?;
            println!("{clinic} sends and chooses on {zone} time");
            Ok(())
        }
        Some("serve") => serve(args.iter().any(|arg| arg == "--recorded")).await,
        Some("fetch") => {
            let clinic = clinic_option(&args)?;
            let outcome = FhirServers::new(connect().await?, clock()?)
                .fetch(clinic, "operator")
                .await?;
            println!(
                "from {}: {} new, {} updated, {} unchanged, {} refused; {} follow-ups chosen, {} stopped as booked",
                outcome.server,
                outcome.new,
                outcome.updated,
                outcome.unchanged,
                outcome.refused.len(),
                outcome.follow_ups_chosen,
                outcome.follow_ups_booked
            );
            for refused in &outcome.refused {
                println!("  {}: {}", refused.patient, refused.reason);
            }
            Ok(())
        }
        Some("load-made-up") => {
            let address = ServerAddress::parse(option(&args, "--url")?)?;
            let today = clock()?.now().date();
            let loaded = care_reminders::fhir_server::load_made_up(&address, today).await?;
            println!("loaded {loaded} made-up patients into {address}");
            Ok(())
        }
        Some("work") => work(&args).await,
        Some("outbox-drain") => outbox_drain().await,
        Some("eval") => evaluate(args.iter().any(|arg| arg == "--record")).await,
        Some("simulate-reply") => {
            let clinic = clinic_option(&args)?;
            let (patient, text) = (option(&args, "--patient")?, option(&args, "--text")?);
            let master = care_reminders::engine::files::MasterKey::from_hex(
                &std::env::var("MASTER_KEY").context("MASTER_KEY is not set (see .env.example)")?,
            )
            .context("MASTER_KEY is not 64 hex digits")?;
            let setting = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.to_owned());
            let sending = care_reminders::sending::Sending::new(
                &master,
                &setting("PUBLIC_BASE_URL", "http://127.0.0.1:3000"),
                &setting("REPLY_DOMAIN", "replies.example-family-practice.test"),
            );
            let received =
                care_reminders::sending::simulate_reply(&connect().await?, clock()?, &sending, clinic, patient, text)
                    .await
                    .context("taking in the reply")?;
            println!("{received:?}");
            Ok(())
        }
        Some("demo-data") => write_demo_data(),
        Some("evidence") => evidence(&args),
        _ => anyhow::bail!(USAGE),
    }
}

async fn connect() -> anyhow::Result<sqlx::PgPool> {
    let url = std::env::var("DATABASE_URL").context("DATABASE_URL is not set")?;
    sqlx::PgPool::connect(&url).await.context("connecting to the database")
}

/// The value after `name` in `args`.
fn option<'a>(args: &'a [String], name: &str) -> anyhow::Result<&'a str> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|at| args.get(at + 1))
        .map(String::as_str)
        .with_context(|| format!("{name} is missing"))
}

/// Writes the evidence pack and fails if a finished milestone has a gap (J1).
fn evidence(args: &[String]) -> anyhow::Result<()> {
    let read = |path: &str| std::fs::read_to_string(path).with_context(|| format!("reading {path}"));
    let junit = option(args, "--junit").unwrap_or("target/nextest/ci/junit.xml");
    let out = std::path::Path::new(option(args, "--out").unwrap_or("target/evidence/index.html"));
    let signed = match option(args, "--signed").ok() {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    };
    let evidence = care_reminders::evidence::Evidence::build(
        &read("docs/product/spec.md")?,
        &read("docs/architecture.md")?,
        &read(junit)?,
    )?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).context("creating the evidence folder")?;
    }
    std::fs::write(out, evidence.html(option(args, "--commit")?, signed)).context("writing the evidence page")?;
    println!("wrote {}", out.display());
    let gaps = evidence.gaps();
    anyhow::ensure!(gaps.is_empty(), "{} gap(s):\n{}", gaps.len(), gaps.join("\n"));
    Ok(())
}

/// Writes the made-up patients, made for the demo day, to `demo/patients/`.
fn write_demo_data() -> anyhow::Result<()> {
    use care_reminders::demo_data::{DEMO_DAY, DIR, generate};
    let dir = std::path::Path::new(DIR);
    std::fs::create_dir_all(dir).context("creating the demo folder")?;
    let files = generate(DEMO_DAY);
    for file in &files {
        std::fs::write(dir.join(&file.name), &file.json).with_context(|| format!("writing {}", file.name))?;
    }
    println!("wrote {} made-up patients to {}", files.len(), dir.display());
    Ok(())
}

/// The clinic named by `--clinic`.
fn clinic_option(args: &[String]) -> anyhow::Result<ClinicId> {
    Ok(option(args, "--clinic")?
        .parse::<uuid::Uuid>()
        .context("--clinic is not a clinic ID")?
        .into())
}

/// The background worker: every minute, the hourly fetch for each clinic
/// that is due (H2), then drafting each reminder that is due (E6). Drafts are
/// worded by the live model with the owner's key, by recorded answers with
/// `--recorded`, or by the clinic's template when there is neither.
async fn work(args: &[String]) -> anyhow::Result<()> {
    let recorded = args.iter().any(|arg| arg == "--recorded");
    let model = choose_model(recorded)?;
    let limit = daily_limit(demo_settings()?.as_ref(), recorded);
    let clock = clock()?;
    run_worker(connect().await?, clock, model, limit, None).await;
    Ok(())
}

/// Demo mode's settings when `DEMO_MODE` is `1` or `true`; refuses a real
/// mailer (K4).
fn demo_settings() -> anyhow::Result<Option<care_reminders::demo::Settings>> {
    let on = std::env::var("DEMO_MODE").is_ok_and(|value| matches!(value.trim(), "1" | "true"));
    if !on {
        return Ok(None);
    }
    let settings =
        care_reminders::demo::Settings::from_env(|name| std::env::var(name).ok()).context("demo mode won't start")?;
    Ok(Some(settings))
}

/// The demo's daily limit on live drafts (K5), in demo mode with the live
/// model; replayed recordings cost nothing and need none.
fn daily_limit(
    demo: Option<&care_reminders::demo::Settings>,
    recorded: bool,
) -> Option<care_reminders::demo::DailyLimit> {
    let demo = demo.filter(|_| !recorded)?;
    Some(care_reminders::demo::DailyLimit::new(
        demo.daily_drafts,
        &demo.time_zone,
        care_reminders::model::Recorded::new(&drafting_model(), std::path::Path::new(care_reminders::model::DIR)),
    ))
}

/// Recorded answers, the live model with the owner's key, or none.
fn choose_model(recorded: bool) -> anyhow::Result<Option<care_reminders::model::AnyModel>> {
    use care_reminders::model::{AnyModel, DIR, Recorded};
    Ok(if recorded {
        Some(AnyModel::Recorded(Recorded::new(
            &drafting_model(),
            std::path::Path::new(DIR),
        )))
    } else {
        live_model()?.map(AnyModel::Live)
    })
}

/// Runs the fetch and drafting sweeps every minute, or at once when woken,
/// for good. A failed pass is reported and tried again; it never stops the
/// worker. Live drafts stay within the demo's daily `limit`, if given.
async fn run_worker(
    pool: sqlx::PgPool,
    clock: Arc<dyn care_reminders::engine::clock::Clock>,
    model: Option<care_reminders::model::AnyModel>,
    limit: Option<care_reminders::demo::DailyLimit>,
    wake: Option<Arc<tokio::sync::Notify>>,
) {
    let servers = FhirServers::new(pool.clone(), clock.clone());
    let mut drafter = care_reminders::reminders::Drafter::new(pool, clock, model);
    if let Some(limit) = limit {
        drafter = drafter.with_daily_limit(limit);
    }
    loop {
        match servers.fetch_due().await {
            Ok(done) => {
                for (clinic, result) in done {
                    if let Err(err) = result {
                        eprintln!("care-reminders: the hourly fetch for {clinic} failed: {err}");
                    }
                }
            }
            Err(err) => eprintln!("care-reminders: the hourly fetch failed: {err}"),
        }
        match drafter.draft_due().await {
            Ok(0) => {}
            Ok(drafted) => println!("drafted {drafted} reminder(s)"),
            Err(err) => eprintln!("care-reminders: drafting failed: {err}"),
        }
        match &wake {
            Some(wake) => {
                let _ = tokio::time::timeout(worker_tick(), wake.notified()).await;
            }
            None => tokio::time::sleep(worker_tick()).await,
        }
    }
}

/// How long the worker rests between passes: a minute, or
/// `WORKER_TICK_SECS` (the browser tests use a second or two).
fn worker_tick() -> std::time::Duration {
    let seconds = std::env::var("WORKER_TICK_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(60);
    std::time::Duration::from_secs(seconds)
}

/// How often `serve` drains the outbox when nothing wakes it.
const TICK: std::time::Duration = std::time::Duration::from_secs(15);

/// Runs the web app, the outbox sender (login emails go out at once) and the
/// worker, until stopped. Development settings by default: the app on
/// 127.0.0.1:3000 and email caught by Mailpit. With `DEMO_MODE=1`, the
/// public demo (M8) too: its addresses, its daily limit on live drafts and
/// its nightly reset.
async fn serve(recorded: bool) -> anyhow::Result<()> {
    use care_reminders::engine::mail::MailpitMailer;
    use care_reminders::engine::outbox::Sender;
    use care_reminders::sending::{Sending, finish};
    use care_reminders::web::{AppState, router};

    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let setting = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.to_owned());
    // Checked first, so a demo never starts with a real mailer (K4).
    let demo_settings = demo_settings()?;
    let bind = setting("BIND_ADDR", "127.0.0.1:3000");
    let base_url = setting("PUBLIC_BASE_URL", &format!("http://{bind}"));
    let pool = connect().await?;
    care_reminders::MIGRATOR
        .run(&pool)
        .await
        .context("running migrations")?;
    let clock = clock()?;

    let master = care_reminders::engine::files::MasterKey::from_hex(
        &std::env::var("MASTER_KEY")
            .context("MASTER_KEY is not set: it signs the reminders' links (see .env.example)")?,
    )
    .context("MASTER_KEY is not 64 hex digits")?;
    let reply_domain = setting("REPLY_DOMAIN", "replies.example-family-practice.test");
    let sending = Sending::new(&master, &base_url, &reply_domain);
    let mut state = AppState::new(pool.clone(), clock.clone(), &base_url, sending);
    if let Some(model) = choose_model(recorded)? {
        state = state.with_model(model);
    }
    if let Some(secret) = std::env::var("INBOUND_SECRET")
        .ok()
        .filter(|secret| !secret.trim().is_empty())
    {
        state = state.with_inbound_secret(&secret);
    }
    if let Ok(dir) = std::env::var("WEB_DIR") {
        state = state.with_web_dir(std::path::Path::new(&dir));
    }
    let demo = demo_settings
        .clone()
        .map(|settings| care_reminders::demo::Demo::new(pool.clone(), clock.clone(), settings));
    if let Some(demo) = &demo {
        state = state.with_demo(demo.clone());
    }
    if let Some(limit) = daily_limit(demo_settings.as_ref(), recorded) {
        state = state.with_daily_limit(limit);
    }
    let wake = state.sender_wake_up();
    let wake_worker = state.worker_wake_up();
    let mailer = MailpitMailer::new(
        &setting("MAILPIT_URL", "http://localhost:8025"),
        &setting("MAIL_FROM_ADDRESS", "reminders@example-family-practice.test"),
    )
    .context("setting up Mailpit")?;
    let rules = sending_rules(&pool, clock.clone(), demo.is_some());
    let sender = Sender::new(pool.clone(), mailer, clock.clone(), rules);
    let (sender_pool, sender_clock) = (pool.clone(), clock.clone());
    tokio::spawn(async move {
        loop {
            // Releases waiting reminders, sends, then marks what went out.
            if let Err(err) = finish(&sender_pool, sender_clock.clone()).await {
                tracing::error!(%err, "releasing reminders failed");
            }
            if let Err(err) = sender.drain_once(50).await {
                tracing::error!(%err, "sending failed");
            }
            if let Err(err) = finish(&sender_pool, sender_clock.clone()).await {
                tracing::error!(%err, "marking reminders sent failed");
            }
            let _ = tokio::time::timeout(TICK, wake.notified()).await;
        }
    });
    tokio::spawn(run_worker(
        pool.clone(),
        clock.clone(),
        choose_model(recorded)?,
        daily_limit(demo_settings.as_ref(), recorded),
        Some(wake_worker.clone()),
    ));
    if let Some(demo) = demo {
        spawn_nightly_reset(demo, wake_worker);
    }

    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("listening on {bind}"))?;
    tracing::info!(%bind, %base_url, "serving");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .context("serving")
}

/// The sending rules, checked at approval and before each send; in demo
/// mode, after refusing any address outside the reserved test domains (K4).
fn sending_rules(
    pool: &sqlx::PgPool,
    clock: Arc<dyn care_reminders::engine::clock::Clock>,
    demo: bool,
) -> Arc<dyn care_reminders::engine::outbox::PreSendCheck> {
    let rules = care_reminders::sending::SendingRules::new(pool.clone(), clock);
    if demo {
        Arc::new(care_reminders::demo::ReservedRecipients::new(rules))
    } else {
        Arc::new(rules)
    }
}

/// Makes the first demo clinic at once, then a fresh one each night, clinic
/// time (K8), checking every minute; its first reminders are drafted at once.
fn spawn_nightly_reset(demo: care_reminders::demo::Demo, wake_worker: Arc<tokio::sync::Notify>) {
    tokio::spawn(async move {
        loop {
            match demo.reset_if_due().await {
                Ok(Some(clinic)) => {
                    tracing::info!(%clinic, "the demo was reset");
                    wake_worker.notify_one();
                }
                Ok(None) => {}
                Err(err) => tracing::error!(%err, "resetting the demo failed"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
}

/// The model that words the drafts (`LLM_MODEL`); Sonnet unless set.
fn drafting_model() -> String {
    std::env::var("LLM_MODEL").unwrap_or_else(|_| "claude-sonnet-5-5".to_owned())
}

/// The live model, with the owner's key (`OWNER_ANTHROPIC_API_KEY`, never
/// `ANTHROPIC_API_KEY`, which Claude Code itself reads), if it is set.
fn live_model() -> anyhow::Result<Option<care_reminders::engine::llm::AnthropicClient>> {
    let Some(key) = std::env::var("OWNER_ANTHROPIC_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty())
    else {
        return Ok(None);
    };
    let base = std::env::var("ANTHROPIC_BASE_URL").unwrap_or_else(|_| "https://api.anthropic.com".to_owned());
    let client = care_reminders::engine::llm::AnthropicClient::new(
        &base,
        key.into(),
        &drafting_model(),
        std::time::Duration::from_secs(90),
    )
    .context("setting up the model client")?;
    Ok(Some(client))
}

/// Releases waiting reminders, sends what is due once, and marks what went
/// out: what the server's sender does each round, as one command (E2).
async fn outbox_drain() -> anyhow::Result<()> {
    use care_reminders::engine::mail::MailpitMailer;
    use care_reminders::engine::outbox::Sender;
    use care_reminders::sending::finish;

    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let setting = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.to_owned());
    let pool = connect().await?;
    let clock = clock()?;
    finish(&pool, clock.clone()).await.context("releasing reminders")?;
    let mailer = MailpitMailer::new(
        &setting("MAILPIT_URL", "http://localhost:8025"),
        &setting("MAIL_FROM_ADDRESS", "reminders@example-family-practice.test"),
    )
    .context("setting up Mailpit")?;
    let rules = sending_rules(&pool, clock.clone(), demo_settings()?.is_some());
    let report = Sender::new(pool.clone(), mailer, clock.clone(), rules)
        .drain_once(50)
        .await
        .context("sending")?;
    finish(&pool, clock).await.context("marking reminders sent")?;
    println!("{report:?}");
    Ok(())
}

/// The system clock. In a test build only (`--features failpoints`), with
/// `CARE_REMINDERS_NOW` set, the real clock moved so that it started at that
/// time and runs on from it: the crash test and the showcase then send inside
/// the sending hours, and show the demo day, whatever the real time is.
fn clock() -> anyhow::Result<Arc<dyn care_reminders::engine::clock::Clock>> {
    #[cfg(feature = "failpoints")]
    if let Ok(now) = std::env::var("CARE_REMINDERS_NOW") {
        use care_reminders::engine::clock::{Clock, ShiftedClock};
        let at = time::OffsetDateTime::parse(&now, &time::format_description::well_known::Rfc3339)
            .context("CARE_REMINDERS_NOW is not an RFC 3339 time")?;
        return Ok(Arc::new(ShiftedClock::new(at - SystemClock.now())));
    }
    Ok(Arc::new(SystemClock))
}

/// Measures Sonnet, Haiku and the template on every request the demo can
/// make, and writes `evalset/report.md` (I2, I3). From the recordings by
/// default; with `--record`, asks Claude with the owner's key for what isn't
/// recorded yet.
async fn evaluate(record: bool) -> anyhow::Result<()> {
    use care_reminders::engine::llm::AnthropicClient;
    use care_reminders::eval::{MODELS, evaluate, evaluate_template, report};
    use care_reminders::model::{DIR, RecordMissing, Recorded};

    let dir = std::path::Path::new(DIR);
    std::fs::create_dir_all(dir).context("making the recordings folder")?;
    let mut results = Vec::new();
    let mut recorders = Vec::new();
    for model in MODELS {
        let result = if record {
            let key = std::env::var("OWNER_ANTHROPIC_API_KEY")
                .ok()
                .filter(|key| !key.trim().is_empty())
                .context("--record needs the owner's key in OWNER_ANTHROPIC_API_KEY")?;
            let base = std::env::var("ANTHROPIC_BASE_URL").unwrap_or_else(|_| "https://api.anthropic.com".to_owned());
            let client = AnthropicClient::new(&base, key.into(), model, std::time::Duration::from_secs(90))
                .context("setting up the model client")?;
            let recorder = RecordMissing::new(client, dir);
            let result = evaluate(&recorder).await;
            println!(
                "{model}: asked Claude {} time(s); the rest were already recorded",
                recorder.live_calls()
            );
            recorders.push(recorder);
            result
        } else {
            evaluate(&Recorded::new(model, dir)).await
        };
        results.push(result);
    }
    results.push(evaluate_template());
    if record {
        // Only after every model ran: one model's recordings are another's unused.
        let mut used = std::collections::HashSet::new();
        for recorder in &recorders {
            used.extend(recorder.used());
        }
        let removed = care_reminders::model::remove_unused(dir, &used).context("removing unused recordings")?;
        println!("removed {removed} recording(s) no request uses any more");
    }
    let text = report(&results);
    std::fs::write("evalset/report.md", &text).context("writing evalset/report.md")?;
    print!("{text}");
    Ok(())
}
