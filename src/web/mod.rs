//! The web layer: the JSON API the React app calls (`api`) and the built
//! React app itself (`spa`).
//!
//! - Every clinic endpoint takes the logged-in member from the session cookie
//!   and passes their clinic to the repositories, so another clinic's IDs are
//!   "not found" (A4).
//! - Changes must come from our own pages: the `Origin` header has to match
//!   the configured base URL. With `SameSite=Lax` cookies this stops
//!   cross-site posts.

mod api;
mod demo;
mod hooks;
mod opt_out;
mod spa;

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use sqlx::PgPool;
use tokio::sync::Notify;
use tower_http::trace::TraceLayer;

use crate::demo::Demo;
use crate::engine::accounts::Logins;
use crate::engine::clock::Clock;
use crate::model::AnyModel;
use crate::review::Reviews;

/// The session cookie's name.
const SESSION_COOKIE: &str = "care_session";

/// What every handler can reach.
#[derive(Clone)]
pub struct AppState {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    logins: Logins,
    reviews: Reviews,
    /// The inbound provider's signing secret (`INBOUND_SECRET`); without
    /// it, the reply webhook doesn't exist.
    inbound_secret: Option<Arc<String>>,
    /// Signs and reads the reminders' links.
    sending: crate::sending::Sending,
    /// The model a coordinator's "new draft" asks; the template without one.
    model: Option<Arc<AnyModel>>,
    /// Where links in emails point, e.g. `http://127.0.0.1:3000`.
    base_url: String,
    /// `scheme://host[:port]` of the base URL; posts must come from it.
    origin: String,
    /// Mark cookies `Secure` (when served over HTTPS).
    secure_cookies: bool,
    /// Wakes the outbox sender so a login email goes out at once.
    wake_sender: Arc<Notify>,
    /// Wakes the worker, so a reset demo's reminders are drafted at once.
    wake_worker: Arc<Notify>,
    /// The built React app (`WEB_DIR`), when served by this server.
    web_dir: Option<Arc<std::path::PathBuf>>,
    /// The public demo, in demo mode only (M8).
    demo: Option<Demo>,
}

impl AppState {
    /// The app's state; links in emails point at `base_url`.
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, base_url: &str, sending: crate::sending::Sending) -> Self {
        let base_url = base_url.trim_end_matches('/').to_owned();
        let origin = match base_url.split_once("://") {
            Some((scheme, rest)) => format!("{scheme}://{}", rest.split('/').next().unwrap_or(rest)),
            None => base_url.clone(),
        };
        Self {
            logins: Logins::new(pool.clone(), clock.clone()),
            reviews: Reviews::new(pool.clone(), clock.clone()).with_sending(sending.clone()),
            sending,
            inbound_secret: None,
            model: None,
            secure_cookies: base_url.starts_with("https://"),
            wake_sender: Arc::new(Notify::new()),
            wake_worker: Arc::new(Notify::new()),
            web_dir: None,
            demo: None,
            pool,
            clock,
            base_url,
            origin,
        }
    }

    /// Takes replies on the webhook, signed with `secret`.
    #[must_use]
    pub fn with_inbound_secret(mut self, secret: &str) -> Self {
        self.inbound_secret = Some(Arc::new(secret.to_owned()));
        self
    }

    /// Asks `model` for a coordinator's new drafts.
    #[must_use]
    pub fn with_model(mut self, model: AnyModel) -> Self {
        self.model = Some(Arc::new(model));
        self
    }

    /// Serves the built React app from `dir` (`web/dist`).
    #[must_use]
    pub fn with_web_dir(mut self, dir: &std::path::Path) -> Self {
        if !spa::is_built(dir) {
            tracing::warn!(dir = %dir.display(), "the React app isn't built there; run `pnpm --dir web build`");
        }
        self.web_dir = Some(Arc::new(dir.to_owned()));
        self
    }

    /// Notified whenever an email is approved and should go out now.
    pub fn sender_wake_up(&self) -> Arc<Notify> {
        self.wake_sender.clone()
    }

    /// Notified whenever new reminders wait to be drafted now.
    pub fn worker_wake_up(&self) -> Arc<Notify> {
        self.wake_worker.clone()
    }

    /// Demo mode (M8): the demo's addresses under `/api/demo/`, which
    /// otherwise don't exist (K1).
    #[must_use]
    pub fn with_demo(mut self, demo: Demo) -> Self {
        self.demo = Some(demo);
        self
    }

    /// New drafts within the demo's daily limit on live drafts (K5).
    #[must_use]
    pub fn with_daily_limit(mut self, limit: crate::demo::DailyLimit) -> Self {
        self.reviews = self.reviews.with_daily_limit(limit);
        self
    }
}

/// The web app.
pub fn router(state: AppState) -> Router {
    let demo = if state.demo.is_some() {
        demo::routes()
    } else {
        Router::new()
    };
    Router::new()
        .merge(api::routes())
        .merge(demo)
        .merge(opt_out::routes())
        .merge(hooks::routes())
        .route("/health", get(health))
        .fallback(spa::app)
        .layer(middleware::from_fn_with_state(state.clone(), same_origin_posts))
        .layer(middleware::from_fn(security_headers))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// What a page may load: our own scripts, styles, images and fonts, nothing
/// from anywhere else, and no inline scripts.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     img-src 'self'; font-src 'self'; connect-src 'self'; manifest-src 'self'; form-action 'self'; \
     frame-ancestors 'none'; base-uri 'none'";

/// Security headers on every response.
async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    response
}

/// "ok" while the database answers, for an uptime monitor.
async fn health(State(state): State<AppState>) -> Response {
    match sqlx::query_scalar!(r#"select 1 as "one!""#)
        .fetch_one(&state.pool)
        .await
    {
        Ok(_) => "ok".into_response(),
        Err(err) => {
            tracing::error!(%err, "health check: the database didn't answer");
            (StatusCode::SERVICE_UNAVAILABLE, "unavailable").into_response()
        }
    }
}

/// Refuses changes whose `Origin` isn't our own.
async fn same_origin_posts(State(state): State<AppState>, request: Request, next: Next) -> Response {
    // Machine endpoints prove where they came from with a signature instead.
    let safe = matches!(*request.method(), Method::GET | Method::HEAD) || request.uri().path().starts_with("/hooks/");
    let ours = request
        .headers()
        .get(header::ORIGIN)
        .is_some_and(|origin| origin.as_bytes() == state.origin.as_bytes());
    if safe || ours {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, "Forbidden").into_response()
    }
}

/// The `Set-Cookie` value that keeps the session `secret` for `lasts`.
fn session_cookie_header(state: &AppState, secret: &str, lasts: time::Duration) -> String {
    let secure = if state.secure_cookies { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE}={secret}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{secure}",
        lasts.whole_seconds().max(0)
    )
}

/// The session secret from the request's cookies.
fn session_cookie(parts: &Parts) -> Option<String> {
    parts
        .headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == SESSION_COOKIE)
        .map(|(_, value)| value.to_owned())
}
