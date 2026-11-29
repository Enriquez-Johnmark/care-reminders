//! The public demo's addresses (M8), routed only in demo mode, so outside
//! it they are "not found" like any unknown address (K1).

use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::api::{ApiError, ApiJson, ApiMember, IdPath};
use super::{AppState, SESSION_COOKIE, session_cookie_header};
use crate::demo::{COORDINATOR_NAME, Demo, DemoError, DemoPerson};
use crate::engine::accounts::SESSION_LIFETIME;
use crate::reminders::ReminderId;
use crate::sending::{Received, SentEmail, reply_to_sent, sent_email};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/demo", get(people))
        .route("/api/demo/enter", post(enter))
        .route("/api/demo/login", post(log_in))
        .route("/api/demo/reset", post(reset))
        .route("/api/demo/reminders/{id}/email", get(patient_email))
        .route("/api/demo/reminders/{id}/reply", post(reply))
}

/// The demo, which these routes are only given in demo mode.
fn demo(state: &AppState) -> Result<&Demo, ApiError> {
    state.demo.as_ref().ok_or(ApiError::NotFound)
}

/// A demo account a visitor can log in with, for the login page.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct DemoPersonView {
    /// Who.
    pub person: DemoPerson,
    /// Their role, as the page names it.
    pub role: &'static str,
    /// Their name; the administrator has none.
    pub name: Option<&'static str>,
    /// Their account's address.
    pub email: &'static str,
    /// What they can do.
    pub does: &'static str,
}

/// What the login page shows in demo mode.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct DemoInfo {
    /// The demo accounts (K2).
    pub people: Vec<DemoPersonView>,
    /// Both accounts' password, shown to everyone: it opens made-up data.
    pub password: String,
}

async fn people(State(state): State<AppState>) -> Result<Json<DemoInfo>, ApiError> {
    let demo = demo(&state)?;
    // The coordinator's path is the one to try first, so their account leads.
    Ok(Json(DemoInfo {
        people: vec![
            DemoPersonView {
                person: DemoPerson::Coordinator,
                role: "Care coordinator",
                name: Some(COORDINATOR_NAME),
                email: DemoPerson::Coordinator.email(),
                does: "Reads each drafted reminder beside the checks, then approves, edits or skips it.",
            },
            DemoPersonView {
                person: DemoPerson::Administrator,
                role: "Administrator",
                name: None,
                email: DemoPerson::Administrator.email(),
                does: "Sees every patient the clinic's rules found due and the whole activity log; can't approve.",
            },
        ],
        password: demo.password().to_owned(),
    }))
}

/// Logging in to the demo with a demo account.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct DemoLoginRequest {
    /// The account's address.
    pub email: String,
    /// The demo password.
    pub password: String,
}

/// Leaves the password out, so it can never reach a log.
impl std::fmt::Debug for DemoLoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DemoLoginRequest")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

/// K2, K11: logs the visitor in to the newest demo clinic as the demo
/// account `email` names, if `password` is the demo password, with no email.
async fn log_in(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<DemoLoginRequest>,
) -> Result<Response, ApiError> {
    let person = demo(&state)?
        .account(&request.email, &request.password)
        .ok_or_else(|| {
            ApiError::Refused(
                StatusCode::UNAUTHORIZED,
                "That email and password don't match a demo account.".into(),
            )
        })?;
    shared_session(&state, person).await
}

/// Entering the demo as one of its people.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct EnterRequest {
    /// Who.
    pub person: DemoPerson,
}

/// K2: logs the visitor in as `person` of the newest demo clinic, with no
/// email: the shared session the reset made.
async fn enter(State(state): State<AppState>, ApiJson(request): ApiJson<EnterRequest>) -> Result<Response, ApiError> {
    shared_session(&state, request.person).await
}

/// Starts the visitor's session as `person` of the newest demo clinic: the
/// shared session the reset made.
async fn shared_session(state: &AppState, person: DemoPerson) -> Result<Response, ApiError> {
    let session = demo(state)?.session(person).await.map_err(ApiError::internal)?;
    let live = match &session {
        Some(secret) => state
            .logins
            .session(secret)
            .await
            .map_err(ApiError::internal)?
            .is_some(),
        None => false,
    };
    let (Some(secret), true) = (session, live) else {
        return Err(ApiError::Refused(
            StatusCode::CONFLICT,
            "The demo is being set up. Try again in a minute.".into(),
        ));
    };
    // The cookie ends when the shared session does, which the reset began.
    let started = state.logins.started_at(&secret).await.map_err(ApiError::internal)?;
    let left = started.map(|at| at + SESSION_LIFETIME - state.clock.now());
    let cookie = session_cookie_header(state, &secret, left.unwrap_or(SESSION_LIFETIME));
    Ok(([(header::SET_COOKIE, cookie)], Json(serde_json::json!({}))).into_response())
}

/// K6, K7: a fresh demo clinic, unless the last reset was within the
/// cooldown; the visitor's cookie is cleared, so they enter the new one.
async fn reset(State(state): State<AppState>) -> Result<Response, ApiError> {
    match demo(&state)?.reset().await {
        Ok(_) => {
            // Its first reminders are drafted now rather than at the next pass.
            state.wake_worker.notify_one();
            let cookie = format!("{SESSION_COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax");
            Ok(([(header::SET_COOKIE, cookie)], Json(serde_json::json!({}))).into_response())
        }
        Err(err @ (DemoError::TooSoon { .. } | DemoError::Busy)) => {
            Err(ApiError::Refused(StatusCode::TOO_MANY_REQUESTS, err.to_string()))
        }
        Err(err) => Err(ApiError::internal(err)),
    }
}

/// A reminder's email, as the patient received it.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct PatientEmail {
    /// The patient's address.
    pub to: String,
    /// The subject.
    pub subject: String,
    /// The exact text sent.
    pub body: String,
    /// When it went.
    pub sent_at: String,
    /// The opt-out link in it, as the patient got it.
    pub opt_out_url: Option<String>,
}

/// The sent email of `id` in the visitor's clinic: "not found" for
/// another clinic's, refused before it is sent.
async fn sent(state: &AppState, member: &ApiMember, id: uuid::Uuid) -> Result<SentEmail, ApiError> {
    demo(state)?;
    let clinic = member.0.tenant;
    let mine = sqlx::query_scalar!(
        r#"select exists (select 1 from reminders where tenant_id = $1 and id = $2) as "mine!""#,
        clinic.as_uuid(),
        id,
    )
    .fetch_one(&state.pool)
    .await?;
    if !mine {
        return Err(ApiError::NotFound);
    }
    sent_email(&state.pool, clinic, ReminderId::from(id))
        .await?
        .ok_or_else(|| {
            ApiError::Refused(
                StatusCode::CONFLICT,
                "This reminder hasn't been sent yet, so the patient hasn't received anything.".into(),
            )
        })
}

/// K3: the email that otherwise only the patient's inbox (here, Mailpit)
/// shows, with its opt-out link.
async fn patient_email(
    State(state): State<AppState>,
    member: ApiMember,
    IdPath(id): IdPath,
) -> Result<Json<PatientEmail>, ApiError> {
    let email = sent(&state, &member, id).await?;
    // The link as the email gives it, without a sentence's punctuation.
    let opt_out_url = email
        .body
        .split_whitespace()
        .find(|word| word.starts_with(&format!("{}/o/", state.base_url)))
        .map(|word| {
            word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '>'])
                .to_owned()
        });
    Ok(Json(PatientEmail {
        to: email.to,
        subject: email.subject,
        body: email.body,
        sent_at: super::api::time_text(email.sent_at),
        opt_out_url,
    }))
}

/// Replying as the patient.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ReplyRequest {
    /// What the patient writes.
    pub text: String,
}

/// The most a demo reply may hold.
const MAX_REPLY_CHARS: usize = 2000;

/// K10: the patient's reply to the sent email, through the same handling
/// as the reply webhook: it stops the follow-up and shows on Replies.
async fn reply(
    State(state): State<AppState>,
    member: ApiMember,
    IdPath(id): IdPath,
    ApiJson(request): ApiJson<ReplyRequest>,
) -> Result<StatusCode, ApiError> {
    let email = sent(&state, &member, id).await?;
    let text = request.text.trim();
    if text.is_empty() || text.chars().count() > MAX_REPLY_CHARS {
        return Err(ApiError::Refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("Write a reply of 1 to {MAX_REPLY_CHARS} characters."),
        ));
    }
    match reply_to_sent(&state.pool, state.clock.clone(), &state.sending, &email, text)
        .await
        .map_err(ApiError::internal)?
    {
        Received::Reply(_) => Ok(StatusCode::NO_CONTENT),
        _ => Err(ApiError::Refused(
            StatusCode::CONFLICT,
            "That reply couldn't be taken in.".into(),
        )),
    }
}
