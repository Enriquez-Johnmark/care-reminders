//! The public demo's addresses (M8), routed only in demo mode, so outside
//! it they are "not found" like any unknown address (K1).

use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::api::{ApiError, ApiJson};
use super::{AppState, SESSION_COOKIE, session_cookie_header};
use crate::demo::{COORDINATOR_NAME, Demo, DemoError, DemoPerson};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/demo", get(people))
        .route("/api/demo/enter", post(enter))
        .route("/api/demo/reset", post(reset))
}

/// The demo, which these routes are only given in demo mode.
fn demo(state: &AppState) -> Result<&Demo, ApiError> {
    state.demo.as_ref().ok_or(ApiError::NotFound)
}

/// Someone a visitor can enter as, for the login page.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct DemoPersonView {
    /// Who, for "Enter".
    pub person: DemoPerson,
    /// Their name.
    pub name: &'static str,
    /// What they can do.
    pub does: &'static str,
}

/// What the login page shows in demo mode.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct DemoInfo {
    /// The people a visitor can enter as (K2).
    pub people: Vec<DemoPersonView>,
}

async fn people(State(state): State<AppState>) -> Result<Json<DemoInfo>, ApiError> {
    demo(&state)?;
    Ok(Json(DemoInfo {
        people: vec![
            DemoPersonView {
                person: DemoPerson::Administrator,
                name: "The administrator",
                does: "Sees every patient the clinic's rules found due and the whole activity log; can't approve.",
            },
            DemoPersonView {
                person: DemoPerson::Coordinator,
                name: COORDINATOR_NAME,
                does: "The care coordinator: reads each drafted reminder beside the checks, then approves, edits or skips it.",
            },
        ],
    }))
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
    let session = demo(&state)?
        .session(request.person)
        .await
        .map_err(ApiError::internal)?;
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
    let cookie = session_cookie_header(&state, &secret);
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
        Err(err @ DemoError::TooSoon { .. }) => Err(ApiError::Refused(StatusCode::TOO_MANY_REQUESTS, err.to_string())),
        Err(err) => Err(ApiError::internal(err)),
    }
}
