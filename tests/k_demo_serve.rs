//! Demo mode in the real `serve` command: it refuses a real mailer (K4),
//! and otherwise makes the first demo clinic by itself (K8) and lets a
//! visitor in (K2).

#![allow(clippy::unwrap_used, reason = "test code: a failed unwrap is a failed test")]

use std::process::{Child, Command, Stdio};

use sqlx::PgPool;

async fn database_url(pool: &PgPool) -> String {
    let name: String = sqlx::query_scalar("select current_database()")
        .fetch_one(pool)
        .await
        .unwrap();
    let base = std::env::var("DATABASE_URL").unwrap();
    format!("{}/{name}", base.rsplit_once('/').unwrap().0)
}

/// A port nothing listens on now, from the system.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

/// `serve` in demo mode on `port`, with the extra variables.
async fn serve(pool: &PgPool, port: u16, extra: &[(&str, &str)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_care-reminders"));
    command
        .arg("serve")
        .env("DEMO_MODE", "1")
        .env("DATABASE_URL", database_url(pool).await)
        .env("BIND_ADDR", format!("127.0.0.1:{port}"))
        .env("MAILPIT_URL", "http://127.0.0.1:1")
        .env("MASTER_KEY", "ab".repeat(32))
        .env("WORKER_TICK_SECS", "1")
        .env_remove("PUBLIC_BASE_URL")
        .env_remove("RESEND_API_KEY")
        .env_remove("DEMO_FHIR_URL")
        .env_remove("CARE_REMINDERS_NOW")
        .env_remove("OWNER_ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .stdout(Stdio::null());
    for (name, value) in extra {
        command.env(name, value);
    }
    command
}

#[sqlx::test(migrations = false)]
async fn k4_serve_in_demo_mode_refuses_to_start_with_a_real_mailer(pool: PgPool) {
    let port = free_port();
    let mut server = Killed(
        serve(&pool, port, &[("RESEND_API_KEY", "re_123")])
            .await
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut exited = None;
    for _ in 0..200 {
        exited = server.0.try_wait().unwrap();
        if exited.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(exited.is_some_and(|status| !status.success()), "it started: {exited:?}");
    let mut said = String::new();
    std::io::Read::read_to_string(&mut server.0.stderr.take().unwrap(), &mut said).unwrap();
    assert!(
        said.contains("demo mode sends no real email: unset RESEND_API_KEY"),
        "{said}"
    );
}

#[sqlx::test(migrations = false)]
async fn k8_serve_in_demo_mode_makes_the_first_demo_by_itself_and_lets_a_visitor_in(pool: PgPool) {
    let port = free_port();
    let mut server = Killed(serve(&pool, port, &[]).await.stderr(Stdio::piped()).spawn().unwrap());
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");
    let mut entered = None;
    for _ in 0..300 {
        let answer = client
            .post(format!("{base}/api/demo/login"))
            .header("origin", &base)
            .json(&serde_json::json!({ "email": "carla.reyes@demo.example.test", "password": "made-up-data" }))
            .send()
            .await;
        if let Ok(answer) = answer.as_ref()
            && answer.status() == 200
        {
            entered = answer.headers().get("set-cookie").cloned();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let Some(cookie) = entered else {
        let _ = server.0.kill();
        let mut said = String::new();
        std::io::Read::read_to_string(&mut server.0.stderr.take().unwrap(), &mut said).unwrap();
        panic!("the demo never let anyone in: {said}");
    };
    let cookie = cookie.to_str().unwrap().split(';').next().unwrap();
    // The worker drafts the first reminders in the background.
    let mut drafted = 0;
    for _ in 0..300 {
        let queue: serde_json::Value = client
            .get(format!("{base}/api/queue"))
            .header("cookie", cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        drafted = queue.as_array().unwrap().len();
        if drafted == 40 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(drafted, 40);
}
