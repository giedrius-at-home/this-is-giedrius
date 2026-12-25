//! The Finance server: the app's commands and the built UI over HTTP on a
//! private network (Tailscale), plus what the app does in the background —
//! bank sync, the daily email, AI suggestions, forecasts — so they run with
//! the laptop closed and the phone can open the same screens in a browser.
//!
//! Configuration, all from the environment (see `app/server/README.md`):
//! - `FINANCE_LISTEN`: address and port, never `0.0.0.0`.
//! - `FINANCE_UI_DIST`: the built UI (`app/ui/dist`).
//! - `FINANCE_SECRETS_DIR`: the secret store folder; must be set. Holds
//!   `server-token` and, once moved, the bank and mail secrets.
//! - `FINANCE_ACCESS_TEAM`, `FINANCE_ACCESS_AUD`, `FINANCE_ACCESS_EMAIL`
//!   (optional, all three): trust that Cloudflare Access login (`access.rs`).
//! - `FINANCE_ACCESS_MCP_AUD` (optional): the Access application an AI
//!   assistant's connector signs in to; it opens `/mcp` only.
//! - `FINANCE_DB` (optional): the ledger; default `<data dir>/Finance/finance.sqlite3`.
//! - `MOVE_DB` (optional): Move's data; default `<data dir>/Finance/move.sqlite3`,
//!   with its pictures in `move-photos/` beside it, and RIVM's food tables,
//!   when the owner has downloaded them, in `food-tables/` beside it.
//! - `LEARN_DB` (optional): Learn's progress; default
//!   `<data dir>/Finance/learn.sqlite3`.
//! - `CALENDAR_DB` (optional): Calendar's data; default
//!   `<data dir>/Finance/calendar.sqlite3`.
//! - `FINANCE_MODEL_DIR` (optional): the TimesFM weights; default
//!   `<data dir>/Finance/models/timesfm-3.0`.

use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde_json::Value;
use this_is_giedrius_ai::Assistant;
use this_is_giedrius_bank::{Credentials, Syncer};
use this_is_giedrius_core::daily::SeriesForecaster;
use this_is_giedrius_core::forecast_model::ForecastModel;
use this_is_giedrius_core::service::{Reconciled, Service};
use this_is_giedrius_core::spending_email::html::escape;
use this_is_giedrius_core::spending_email::{Message, Sender, Smtp};
use this_is_giedrius_notify::giphy::{self, Giphy};
use this_is_giedrius_notify::push::{self, Http, PushAlerts, PushMessage, Pusher, Vapid};
use this_is_giedrius_notify::telegram::{self, Bot, Https};
use this_is_giedrius_notify::{EmailAlerts, Fanout, Mailer, MistralBrief, MistralEmail};
use this_is_giedrius_secrets::{Item, Secret};
use this_is_giedrius_server::access::{self, Access};
use this_is_giedrius_server::auth;
use this_is_giedrius_server::calendar_commands::{self, oauth};
use this_is_giedrius_server::commands::{self, arg, ok};
use this_is_giedrius_server::http::{self, Request, respond, respond_with};
use this_is_giedrius_server::learn_commands;
use this_is_giedrius_server::mcp;
use this_is_giedrius_server::move_commands;
use this_is_giedrius_timesfm::{FILES, NAME, TimesFm};
use this_is_giedrius_types::McpAccess;
use this_is_giedrius_types::notify::{
    Brief, BriefPreview, BriefSettings, BriefStatus, DaySummary, EmailNews, EmailSettings,
    MoveNews, Persona, PushStatus, PushSubscription, StateTopic, VoiceOption,
};

/// Bank sync checks for due banks this often; each bank syncs once a day.
const BANK_EVERY: Duration = Duration::from_secs(15 * 60);
/// The daily email's slot is checked this often.
const EMAIL_EVERY: Duration = Duration::from_secs(15 * 60);
/// A suggestion pass every minute, or sooner after a sync wrote transactions.
const AI_EVERY: Duration = Duration::from_secs(60);
/// Mistral writing an email line or the brief's script.
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);
/// Voxtral speaking a brief of a minute or so.
const SPEAK_TIMEOUT: Duration = Duration::from_secs(120);
/// Let the server settle before the first background run.
const FIRST: Duration = Duration::from_secs(60);
/// A wrong login waits this long, to slow guessing (the token is 256 bits).
const WRONG_LOGIN: Duration = Duration::from_secs(1);
/// The gym reminder's hour is checked this often.
const REMINDER_EVERY: Duration = Duration::from_secs(10 * 60);
/// A question to the tutor: a short answer, and the owner waits.
const TEXT_TIMEOUT: Duration = move_commands::TEXT_TIMEOUT;
/// The persona's opening and closing of the week's overview: lively, not
/// the same every week.
const NEWSLETTER_TEMPERATURE: f64 = 0.7;
/// Where the phone's health app posts the watch's data by itself. The
/// app keeps at most 16 MB waiting, so no delivery is larger.
const HEALTH_HOOK: &str = "/move/health-hook";
const MAX_HEALTH_HOOK: usize = 16 << 20;

#[derive(Debug)]
struct App {
    service: Service,
    /// Move's own data (gym, food, body); `None` when it could not be
    /// opened (logged at start), and Money still runs.
    moves: Option<move_core::Service>,
    /// Learn's data; `None` when it could not be opened.
    learn: Option<learn_core::Service>,
    /// How often the tutor may ask a model.
    tutor_limit: learn_commands::Limiter,
    /// Calendar's data; `None` when it could not be opened. Shared with
    /// Money's Service, which matches its events with the entries.
    calendar: Option<Arc<calendar_core::Service>>,
    /// The Google sign-ins asked for and not yet come back.
    states: oauth::States,
    syncer: Syncer,
    assistant: Assistant,
    token: Secret,
    /// The owner's Cloudflare Access login, when configured (the phone).
    access: Option<Access>,
    dist: PathBuf,
    model_dir: PathBuf,
    /// Web Push to the installed web app; `None` when the key could not be
    /// made or read (logged at start).
    pusher: Option<Arc<Pusher<Http>>>,
    /// The Telegram Bot API client; `None` when it could not be built.
    telegram: Option<Https>,
    /// GIPHY, for the GIF after the Telegram brief.
    giphy: Option<Giphy>,
}

fn required(name: &str) -> Result<String> {
    std::env::var(name).with_context(|| format!("{name} must be set"))
}

fn main() -> Result<()> {
    let address = auth::listen_address(&required("FINANCE_LISTEN")?).map_err(anyhow::Error::msg)?;
    let dist = PathBuf::from(required("FINANCE_UI_DIST")?);
    if !dist.join("index.html").is_file() {
        bail!("FINANCE_UI_DIST has no index.html: {}", dist.display());
    }
    // Without it the store would fall back to a macOS path.
    required("FINANCE_SECRETS_DIR")?;
    let token = this_is_giedrius_secrets::get(Item::ServerToken)?
        .map(|t| Secret::new(t.expose().trim().to_owned()))
        .filter(|t| auth::valid_token(t.expose()))
        .context("the secret store needs a server-token of 32 or more letters, digits, - or _ (openssl rand -hex 32)")?;
    let db = match std::env::var_os("FINANCE_DB") {
        Some(path) => PathBuf::from(path),
        None => this_is_giedrius_storage::default_db_path()?,
    };
    let model_dir = match std::env::var_os("FINANCE_MODEL_DIR") {
        Some(path) => PathBuf::from(path),
        None => this_is_giedrius_storage::data_dir()?
            .join("models")
            .join("timesfm-3.0"),
    };
    // Lives as long as the process; every thread borrows it.
    let app: &'static App = Box::leak(Box::new(App {
        service: Service::new(db),
        moves: move_commands::db_path()
            .and_then(|path| move_core::Service::open(&path))
            .inspect_err(|e| eprintln!("move: off ({e})"))
            .ok(),
        learn: learn_commands::db_path()
            .and_then(|path| learn_core::Service::open(&path))
            .inspect_err(|e| eprintln!("learn: off ({e})"))
            .ok(),
        tutor_limit: learn_commands::Limiter::default(),
        calendar: calendar_commands::db_path()
            .and_then(|path| calendar_core::Service::open(&path))
            .inspect_err(|e| eprintln!("calendar: off ({e})"))
            .ok()
            .map(Arc::new),
        states: oauth::States::new(),
        syncer: Syncer::default(),
        assistant: Assistant::default(),
        token,
        access: Access::from_env().map_err(anyhow::Error::msg)?,
        dist,
        model_dir,
        pusher: pusher(),
        telegram: Https::new()
            .inspect_err(|e| eprintln!("telegram: {e}"))
            .ok(),
        giphy: Giphy::new().inspect_err(|e| eprintln!("giphy: {e}")).ok(),
    }));
    // Money's events follow Calendar's entries; without its file, Money
    // runs as before.
    app.service.set_calendar(app.calendar.clone());
    // Notifications are signed by the owner's persona (Gisel or Rafael).
    this_is_giedrius_core::rafael::set_persona(app.service.persona_name());
    install_model(app);
    register_alerts(app);
    if let Some(moves) = &app.moves {
        move_commands::load_food_tables(moves);
    }
    schedule(app);

    let listener = TcpListener::bind(address)?;
    eprintln!("this-is-giedrius-server on http://{address}");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        std::thread::spawn(move || {
            stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
            if let Err(e) = handle(&mut stream, app) {
                eprintln!("request failed: {e}");
            }
        });
    }
    Ok(())
}

const LOGIN_PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>This is Giedrius</title>
<style>body{font-family:system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;margin:0}form{display:grid;gap:12px;width:min(320px,90vw)}input,button{font:inherit;padding:10px;border-radius:8px;border:1px solid #999}</style>
</head><body><form method="post" action="/login">
<label for="token">Server token</label>
<input id="token" name="token" type="password" autocomplete="current-password" required>
<button type="submit">Open</button>
</form></body></html>"#;

fn handle(stream: &mut TcpStream, app: &'static App) -> Result<()> {
    let limit = |route: &str| match route {
        HEALTH_HOOK => MAX_HEALTH_HOOK,
        _ => http::MAX_BODY,
    };
    let Some(request) = http::read_within(stream, limit)? else {
        return respond(stream, "413 Content Too Large", "text/plain", b"too large");
    };
    let route = request.route();
    // The phone's health app is not a browser and has no login: its door
    // is this one route, opened by its own token and nothing else.
    if route == HEALTH_HOOK {
        return health_hook(stream, app, &request);
    }
    // An AI assistant's door: its own token or its own Access application,
    // and neither opens anything else.
    if route == mcp::ROUTE {
        return assistant(stream, app, &request);
    }
    // Through the Cloudflare tunnel the Access login decides, alone: a
    // request that carries its header gets in on that or not at all, and is
    // never offered the token page.
    let via_access = request.header(access::HEADER);
    let by_access = match (&app.access, via_access) {
        (Some(access), Some(token)) => access.allows(token),
        _ => false,
    };
    if via_access.is_some() && !by_access {
        return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    if route == "/login" {
        return if by_access {
            respond_with(
                stream,
                "303 See Other",
                "text/plain",
                &[("Location", "/")],
                b"",
            )
        } else {
            login(stream, app, &request)
        };
    }
    if !by_access && !auth::authorized(&request, app.token.expose()) {
        return if route.starts_with("/invoke/") {
            respond(
                stream,
                "401 Unauthorized",
                "application/json",
                br#""Sign in again.""#,
            )
        } else {
            respond_with(
                stream,
                "303 See Other",
                "text/plain",
                &[("Location", "/login")],
                b"",
            )
        };
    }
    // Google sends the owner back here after the sign-in: only a browser
    // already signed in to the server gets this far.
    if request.method == "GET" && route == oauth::CALLBACK {
        return google_callback(stream, app, &request);
    }
    if request.method == "GET" && route == "/privacy" {
        return respond(
            stream,
            "200 OK",
            "text/html; charset=utf-8",
            PRIVACY_PAGE.as_bytes(),
        );
    }
    if request.method == "GET"
        && let Some(date) = route
            .strip_prefix("/brief/audio/")
            .and_then(|r| r.strip_suffix(".mp3"))
    {
        return match app.service.brief_audio(date) {
            Ok(Some(audio)) => respond_with(
                stream,
                "200 OK",
                "audio/mpeg",
                &[("Cache-Control", "private, max-age=86400")],
                &audio,
            ),
            _ => respond(stream, "404 Not Found", "text/plain", b"no audio"),
        };
    }
    if request.method == "POST"
        && let Some(cmd) = route.strip_prefix("/invoke/")
    {
        if !auth::same_origin(&request) {
            return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
        }
        let args: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        return match run(app, cmd, args) {
            Ok(v) => respond(
                stream,
                "200 OK",
                "application/json",
                v.to_string().as_bytes(),
            ),
            Err(e) => respond(
                stream,
                "400 Bad Request",
                "application/json",
                Value::String(e).to_string().as_bytes(),
            ),
        };
    }
    http::serve_file(stream, &app.dist, route)
}

/// Google's return from the sign-in: on success to Settings at once, while
/// the first sync runs on a thread of its own; otherwise a short page that
/// says why. The query (the state and the code) is never echoed.
fn google_callback(stream: &mut TcpStream, app: &'static App, request: &Request) -> Result<()> {
    let query = request.path.split_once('?').map_or("", |(_, q)| q);
    let signed_in =
        calendar_parts(app).and_then(|parts| parts.callback(query).map(|first| (parts, first)));
    match signed_in {
        Ok((parts, first)) => {
            let handle = first.spawn(parts);
            // Once the first sync is done and its lock released; only when
            // it went well.
            std::thread::spawn(move || {
                if matches!(handle.join(), Ok(true)) {
                    reconcile(app);
                }
            });
            respond_with(
                stream,
                "303 See Other",
                "text/plain",
                &[("Location", "/#settings")],
                b"",
            )
        }
        Err(why) => {
            eprintln!("calendar: sign-in failed ({why})");
            respond(
                stream,
                "400 Bad Request",
                "text/html; charset=utf-8",
                callback_page(&why).as_bytes(),
            )
        }
    }
}

/// The privacy page, the link registered with Google.
const PRIVACY_PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Privacy - This is Giedrius</title>
<style>body{font-family:system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;margin:0}main{width:min(520px,90vw)}</style>
</head><body><main>
<h1>Privacy</h1>
<p>This is one person's own app, run on the owner's own server.</p>
<p>When the owner connects Google Calendar, the app reads the title, the times and the location of the owner's calendar entries. It does not read descriptions or guests.</p>
<p>What it reads is kept on the owner's own server. The owner can connect their own AI assistant to the app: it then receives the entries the owner asks it about. Nothing is shared with anyone else.</p>
<p>To remove access, choose Disconnect in the app's Settings, or remove the app under Third-party access in the Google Account.</p>
</main></body></html>"#;

/// The page a failed Google sign-in shows, `why` escaped.
fn callback_page(why: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>This is Giedrius</title>
<style>body{{font-family:system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;margin:0}}main{{width:min(420px,90vw)}}</style>
</head><body><main>
<p>Google Calendar is not connected: {}</p>
<p>Sign in to Google again from Settings. <a href="/#settings">Open Settings</a></p>
</main></body></html>"#,
        escape(why)
    )
}

/// A delivery from the phone's health app (`move_core::hook`): kept when
/// it carries the hook token as `Authorization: Bearer …`. The server
/// token is not accepted here, and the hook token nowhere else.
fn health_hook(stream: &mut TcpStream, app: &App, request: &Request) -> Result<()> {
    let json = |stream: &mut TcpStream, status: &str, body: Value| {
        respond(
            stream,
            status,
            "application/json",
            body.to_string().as_bytes(),
        )
    };
    if request.method != "POST" {
        return json(
            stream,
            "405 Method Not Allowed",
            Value::String("POST only".into()),
        );
    }
    let token = this_is_giedrius_secrets::get(Item::HealthHookToken)
        .ok()
        .flatten();
    let allowed = token.as_ref().is_some_and(|t| {
        auth::valid_token(t.expose()) && auth::bearer_matches(request, t.expose())
    });
    if !allowed {
        eprintln!("health hook refused: no or wrong token");
        std::thread::sleep(WRONG_LOGIN);
        return json(
            stream,
            "401 Unauthorized",
            Value::String("wrong token".into()),
        );
    }
    let report = moves(app).and_then(|m| m.receive_health(&request.body, jiff::Timestamp::now()));
    match ok(report) {
        Ok(v) => json(stream, "200 OK", v),
        Err(e) => {
            eprintln!("health hook: {e}");
            json(stream, "400 Bad Request", Value::String(e))
        }
    }
}

/// An AI assistant's question (`mcp`): answered when it carries the
/// assistant's token as `Authorization: Bearer …`, or comes through the
/// tunnel with the owner's login to the assistant's Access application. The
/// server token and the app's own login are not accepted here.
fn assistant(stream: &mut TcpStream, app: &App, request: &Request) -> Result<()> {
    if !auth::same_origin(request) {
        return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    if let Some(login) = request.header(access::HEADER) {
        if !app.access.as_ref().is_some_and(|a| a.allows_mcp(login)) {
            return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
        }
    } else {
        let token = this_is_giedrius_secrets::get(Item::McpToken).ok().flatten();
        let allowed = token.as_ref().is_some_and(|t| {
            auth::valid_token(t.expose()) && auth::bearer_matches(request, t.expose())
        });
        if !allowed {
            eprintln!("mcp refused: no or wrong token");
            std::thread::sleep(WRONG_LOGIN);
            return respond_with(
                stream,
                "401 Unauthorized",
                "text/plain",
                &[("WWW-Authenticate", "Bearer")],
                b"wrong token",
            );
        }
    }
    let reply = mcp::answer(
        request,
        &mcp::tools::Platform {
            command: &|cmd, args| run(app, cmd, args),
            now: owners_now(app),
        },
    );
    let body = reply.body.map(|b| b.to_string()).unwrap_or_default();
    respond_with(
        stream,
        reply.status,
        "application/json",
        &[("Allow", "POST")],
        body.as_bytes(),
    )
}

/// Now on the owner's clock (Move's time zone; the server's without it):
/// the machine itself may run on UTC.
fn owners_now(app: &App) -> jiff::Zoned {
    let now = jiff::Zoned::now();
    app.moves
        .as_ref()
        .and_then(|m| m.settings().ok())
        .and_then(|s| now.in_tz(&s.timezone).ok())
        .unwrap_or(now)
}

/// A new token of 256 random bits, saved as `item`.
fn new_token(item: Item) -> Result<String, String> {
    let mut bytes = [0u8; 32];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| "No token could be made.".to_owned())?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    this_is_giedrius_secrets::set(item, &Secret::new(token.clone())).map_err(|e| e.to_string())?;
    Ok(token)
}

/// Where the assistant reaches this server, and whether it has a token;
/// `token` is one just made, shown this once.
fn mcp_access(token: Option<String>) -> Result<McpAccess, String> {
    let listen = std::env::var("FINANCE_LISTEN").unwrap_or_default();
    Ok(McpAccess {
        address: format!("http://{listen}{}", mcp::ROUTE),
        token_set: this_is_giedrius_secrets::get(Item::McpToken)
            .map_err(|e| e.to_string())?
            .is_some(),
        token,
    })
}

/// Whether the phone's token exists; with `renew`, a new one (the old one
/// stops working), shown this once.
fn hook_access(renew: bool) -> Result<move_types::HookAccess, String> {
    if renew {
        return Ok(move_types::HookAccess {
            token_set: true,
            token: Some(new_token(Item::HealthHookToken)?),
        });
    }
    let stored = this_is_giedrius_secrets::get(Item::HealthHookToken).map_err(|e| e.to_string())?;
    Ok(move_types::HookAccess {
        token_set: stored.is_some(),
        token: None,
    })
}

/// The login page, and its form: the right token gets the session cookie.
fn login(stream: &mut TcpStream, app: &App, request: &Request) -> Result<()> {
    if request.method != "POST" {
        return respond(
            stream,
            "200 OK",
            "text/html; charset=utf-8",
            LOGIN_PAGE.as_bytes(),
        );
    }
    // Why a login was refused goes to the log (never the token itself), so a
    // failure behind a proxy can be told apart from a mistyped token.
    let refused = if !auth::same_origin(request) {
        Some(format!(
            "origin {:?} is not host {:?}",
            request.header("origin").unwrap_or(""),
            request.header("host").unwrap_or("")
        ))
    } else {
        match auth::login_token(&request.body) {
            None => Some(format!(
                "no usable token in a {}-byte form (64 letters and digits expected)",
                request.body.len()
            )),
            Some(t) if !auth::token_matches(t, app.token.expose()) => Some(format!(
                "a well-formed {}-character token did not match",
                t.len()
            )),
            Some(_) => None,
        }
    };
    if let Some(reason) = refused {
        eprintln!("login refused: {reason}");
        std::thread::sleep(WRONG_LOGIN);
        return respond_with(
            stream,
            "303 See Other",
            "text/plain",
            &[("Location", "/login")],
            b"",
        );
    }
    // HttpOnly: page scripts never see it. SameSite=Strict: other sites'
    // pages cannot send it. Not `Secure`: the private network is plain
    // HTTP, encrypted by WireGuard underneath.
    let cookie = format!(
        "{}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=31536000",
        auth::COOKIE,
        app.token.expose()
    );
    respond_with(
        stream,
        "303 See Other",
        "text/plain",
        &[("Location", "/"), ("Set-Cookie", &cookie)],
        b"",
    )
}

/// Sends with the secret store's SMTP password, read only when an email
/// goes out (as the app's `StoredMailer`).
#[derive(Debug)]
struct StoredMailer(Smtp);

impl Sender for StoredMailer {
    fn send(&self, message: &Message) -> Result<(), String> {
        let password = this_is_giedrius_secrets::get(Item::SmtpPassword)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Save the SMTP password first.".to_owned())?;
        Mailer::smtp(self.0.clone(), &password)?.send(message)
    }
}

fn password_set() -> bool {
    matches!(
        this_is_giedrius_secrets::get(Item::SmtpPassword),
        Ok(Some(_))
    )
}

fn moves(app: &App) -> Result<&move_core::Service, String> {
    moves_now(app).ok_or_else(|| "Move's data could not be opened on the server.".to_owned())
}

fn calendar(app: &App) -> Result<&calendar_core::Service, String> {
    app.calendar
        .as_deref()
        .ok_or_else(|| "Calendar's data could not be opened on the server.".to_owned())
}

/// Calendar's commands, the sign-in and the sync (`calendar-commands`).
fn calendar_parts(app: &App) -> Result<calendar_commands::Parts<'_>, String> {
    Ok(calendar_commands::Parts {
        calendar: calendar(app)?,
        states: &app.states,
        revoke: &calendar_commands::revoke_live,
    })
}

/// The Calendar commands after which Money's events are matched with the
/// entries, when they answered Ok: only the owner's sync. A role change or
/// a disconnect alone never matches them; the next good sync does.
fn reconciles_after(cmd: &str) -> bool {
    cmd == "calendar_sync_now"
}

/// After `cmd`, one of Calendar's, answered `answer`.
fn after_calendar(app: &App, cmd: &str, answer: &Result<Value, String>) {
    if answer.is_ok() && reconciles_after(cmd) {
        reconcile(app);
    }
}

/// Money's events matched with Calendar's entries, after a sync that went
/// well (or once at start). What changed is logged as counts; a failure is
/// logged in fixed words and fails nothing else.
fn reconcile(app: &App) {
    reconcile_with(|| app.service.reconcile_calendar());
}

/// [`reconcile`] with the reconcile as `run`: a panic in it is caught and
/// logged, so the calendar thread goes on.
fn reconcile_with(run: impl FnOnce() -> Result<Reconciled, String>) {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(Ok(done)) if !done.is_nothing() => eprintln!(
            "calendar: events matched (created {}, followed {}, deleted {}, flagged {}, entries {})",
            done.created, done.followed, done.deleted, done.flagged, done.entries
        ),
        Ok(Ok(_)) => {}
        Ok(Err(_)) => eprintln!("calendar: events could not be matched with the entries"),
        Err(_) => eprintln!("calendar: matching the events with the entries stopped"),
    }
}

/// Move, knowing the days without a gym as they are now. Everything on the
/// server reaches Move through here, so a change to an event shows at once.
fn moves_now(app: &App) -> Option<&move_core::Service> {
    let moves = app.moves.as_ref()?;
    move_commands::follow_events(moves, &app.service);
    Some(moves)
}

/// Learn, knowing the days away from home as they are now.
fn learn_now(app: &App) -> Option<&learn_core::Service> {
    let learn = app.learn.as_ref()?;
    learn_commands::follow_events(learn, &app.service);
    Some(learn)
}

/// The server's date today, `YYYY-MM-DD`.
fn today() -> String {
    jiff::Zoned::now().date().to_string()
}

/// Move's model and web commands with the server's Mistral key and Money's
/// ledger (`move-commands`).
fn move_parts(app: &App) -> Result<move_commands::Parts<'_>, String> {
    Ok(move_commands::Parts {
        moves: moves(app)?,
        finance: &app.service,
        assistant: &app.assistant,
    })
}

/// The week in Move on Telegram, from the bot of the persona who speaks
/// Money's brief: the log's own figures, with the persona's opening and
/// closing when Mistral writes them (without, the sections alone).
fn send_newsletter(app: &App, issue: &move_core::newsletter::Issue) -> Result<(), String> {
    use move_core::newsletter;
    let brief = app.service.brief_settings()?;
    let persona = brief.persona;
    let api = app.telegram.as_ref().ok_or("Telegram is not set up.")?;
    let token = telegram_token(persona)
        .map_err(|why| format!("{why} Add it in Settings → Money → Daily voice brief."))?;
    let bot = Bot { api, token: &token };
    let chat = telegram_chat(app, &bot)?;
    let about = format!("{} {}", brief.about, app.service.can_do().replace('"', "'"));
    let words = move_parts(app)?
        .ask(
            &newsletter::system(persona.name(), &brief.owner_name, about.trim()),
            "The week's overview could not be written",
            &moves(app)?.settings()?.text_model,
            &newsletter::prompt(issue),
            NEWSLETTER_TEMPERATURE,
        )
        .inspect_err(|why| eprintln!("move: {why}"))
        .ok()
        .and_then(|answer| newsletter::parse(&answer));
    let text = newsletter::html(issue, words.as_ref(), persona.name());
    // The sections alone always fit; the persona's words are what is cut.
    let text = if text.chars().count() > telegram::MAX_TEXT {
        newsletter::html(issue, None, persona.name())
    } else {
        text
    };
    bot.send_text(&chat, &text)
}

/// "Send it now" in Move → Plan: this week so far, on Telegram.
fn newsletter_now(app: &App) -> Result<String, String> {
    let issue = moves(app)?.newsletter_at(jiff::Timestamp::now())?;
    send_newsletter(app, &issue)?;
    Ok(format!(
        "Sent on Telegram by {}.",
        app.service.brief_settings()?.persona.name()
    ))
}

/// The week's overview on its day and hour, once (Move → Plan).
fn newsletter_tick(app: &App) -> Result<(), String> {
    let Some(moves) = moves_now(app) else {
        return Ok(());
    };
    let now = jiff::Timestamp::now();
    let Some(issue) = moves.newsletter_due(now)? else {
        return Ok(());
    };
    send_newsletter(app, &issue)?;
    moves.newsletter_sent(now)?;
    eprintln!("move newsletter sent");
    Ok(())
}

/// The commands that need the server's own parts; the rest are shared.
fn run(app: &App, cmd: &str, args: Value) -> Result<Value, String> {
    let (service, syncer) = (&app.service, &app.syncer);
    if cmd == "move_hook_access" {
        return ok(hook_access(false));
    }
    if cmd == "move_hook_new_token" {
        return ok(hook_access(true));
    }
    if cmd == "move_newsletter_now" {
        return ok(newsletter_now(app));
    }
    if cmd.starts_with("learn_") {
        let learn = learn_now(app).ok_or("Learn's data could not be opened on the server.")?;
        // The tutor on the model chosen in Settings; on Mistral, with the
        // key and the model from there. One try a turn: a question to the
        // tutor has a deadline of a minute, and the tunnel gives up near
        // a hundred seconds.
        let tutor = || {
            let client = app
                .assistant
                .mistral(TEXT_TIMEOUT)
                .map_err(|_| "Save the Mistral key first (Settings → General → AI).".to_owned())?;
            Ok(learn_commands::MistralTutor {
                client: client.attempts(1),
                model: chat_model(app),
            })
        };
        let provider = learn_commands::provider(
            app.service
                .ai_settings()
                .map(|s| s.tutor)
                .unwrap_or_default(),
        );
        if let Some(done) =
            learn_commands::run_tutor(learn, cmd, args.clone(), provider, &app.tutor_limit, tutor)
        {
            return done;
        }
        return learn_commands::run(learn, cmd, args)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}")));
    }
    if cmd.starts_with("calendar_") {
        let answer = calendar_parts(app)?
            .run(cmd, args, &today())
            .unwrap_or_else(|| Err(format!("unknown command {cmd}")));
        // The sync's lock is released by now.
        after_calendar(app, cmd, &answer);
        return answer;
    }
    if cmd.starts_with("move_") {
        return move_parts(app)?
            .run(cmd, args)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}")));
    }
    match cmd {
        "bank_sync_status" => ok(syncer.report(service)),
        "sync_bank" => {
            let result = arg::<String>(args, "bank").and_then(|bank| syncer.sync(service, &bank));
            if result
                .as_ref()
                .is_ok_and(|r| r.created.is_some_and(|n| n > 0))
            {
                app.assistant.wake();
            }
            ok(result)
        }
        "renew_bank_consent" => arg(args, "consent").and_then(|c| ok(syncer.renew(service, &c))),
        "adopt_bank_consents" => {
            Err("Saved consents are taken over on the Mac, before the move.".to_owned())
        }
        "set_bank_credentials" => arg(args, "credentials")
            .and_then(|c| Credentials::store(&c).map_err(|e| e.to_string()))
            .map(|()| Value::Null),
        "forget_bank_credentials" => Credentials::forget()
            .map_err(|e| e.to_string())
            .map(|()| Value::Null),
        // The address to approve at; the server has no browser to open it.
        "bank_link_start" => arg(args, "start").and_then(|s| ok(syncer.link_start(&s))),
        "bank_link_finish" => arg::<String>(args.clone(), "bank").and_then(|bank| {
            let address = arg::<String>(args, "address")?;
            ok(syncer.link_finish(service, &bank, &address))
        }),
        "bank_link_confirm" => {
            arg(args, "confirm").and_then(|c| ok(syncer.link_confirm(service, &c)))
        }
        "email_status" => ok(service.email_status(password_set())),
        "save_email_settings" => {
            let saved = arg(args, "settings").and_then(|s| service.save_email_settings(s));
            ok(saved.and_then(|_| service.email_status(password_set())))
        }
        "set_smtp_password" => arg::<String>(args, "password").and_then(|p| {
            let password = Secret::new(p);
            let length = password.expose().chars().count();
            if length == 0 || length > 256 {
                return Err("The password must be 1 to 256 characters.".into());
            }
            this_is_giedrius_secrets::set(Item::SmtpPassword, &password)
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }),
        "forget_smtp_password" => this_is_giedrius_secrets::delete(Item::SmtpPassword)
            .map_err(|e| e.to_string())
            .map(|()| Value::Null),
        "send_test_email" => ok(send_test_email(app)),
        "mcp_access" => ok(mcp_access(None)),
        "mcp_new_token" => ok(new_token(Item::McpToken).and_then(|t| mcp_access(Some(t)))),
        "mcp_forget_token" => ok(this_is_giedrius_secrets::delete(Item::McpToken)
            .map_err(|e| e.to_string())
            .and_then(|()| mcp_access(None))),
        "push_status" => ok(push_status(app)),
        "push_subscribe" => arg::<PushSubscription>(args, "subscription").and_then(|s| {
            app.pusher
                .as_ref()
                .ok_or("Push is not set up on this server.")?;
            push::check_subscription(&s)?;
            service.save_push_subscription(&s)?;
            ok(push_status(app))
        }),
        "push_unsubscribe" => arg::<String>(args, "endpoint").and_then(|e| {
            service.forget_push_subscription(&e)?;
            ok(push_status(app))
        }),
        "push_test" => ok(push_test(app)),
        "brief_status" => ok(brief_status(app, true)),
        "save_brief_settings" => arg::<BriefSettings>(args, "settings").and_then(|s| {
            service.save_brief_settings(s)?;
            ok(brief_status(app, false))
        }),
        "brief_now" => ok(brief_now(app)),
        "set_telegram_token" => arg::<Persona>(args.clone(), "persona").and_then(|p| {
            arg::<String>(args, "token").and_then(|t| ok(set_telegram_token(app, p, t)))
        }),
        "forget_telegram_token" => arg::<Persona>(args, "persona").and_then(|p| {
            this_is_giedrius_secrets::delete(telegram_item(p)).map_err(|e| e.to_string())?;
            ok(brief_status(app, false))
        }),
        "set_giphy_key" => arg::<String>(args, "key").and_then(|k| ok(set_giphy_key(app, k))),
        "forget_giphy_key" => this_is_giedrius_secrets::delete(Item::GiphyApiKey)
            .map_err(|e| e.to_string())
            .and_then(|()| ok(brief_status(app, false))),
        "telegram_test" => arg::<Persona>(args, "persona").and_then(|p| ok(telegram_test(app, p))),
        "brief_preview" => {
            arg::<BriefSettings>(args, "settings").and_then(|s| ok(brief_preview(app, &s)))
        }
        "forecast_model_status" => {
            let available = this_is_giedrius_timesfm::is_complete(&app.model_dir);
            let run = service.forecast_model_status().unwrap_or_default();
            ok(Ok(this_is_giedrius_types::ForecastModelStatus {
                available,
                source: available.then(|| "server".to_owned()),
                download_bytes: FILES.iter().map(|f| f.bytes).sum(),
                downloading: None,
                running: run.running,
                last_run_seconds: run.last_seconds,
                error: run.error,
            }))
        }
        "download_forecast_model" => Err(format!(
            "Copy the model's files to {} on the server and restart it.",
            app.model_dir.display()
        )),
        "update_status" => ok(Ok(this_is_giedrius_types::UpdateStatus {
            current_version: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        })),
        "check_for_updates" | "install_update" | "set_release_token" | "forget_release_token" => {
            Err("The server is updated by deploying a new build.".to_owned())
        }
        _ => commands::run(service, &app.assistant, cmd, args)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}"))),
    }
}

/// The app's "Send test": today's email, marked as a test, sent now.
fn send_test_email(app: &App) -> Result<String, String> {
    let service = &app.service;
    let settings = service.email_settings()?;
    let settings = this_is_giedrius_core::spending_email::validate(EmailSettings {
        enabled: true,
        ..settings
    })
    .map_err(|e| e.to_string())?;
    let message =
        service.spending_email_test(jiff::Timestamp::now(), &settings, &writer(app), &|date| {
            email_news(app, date)
        })?;
    StoredMailer(smtp(app, &settings)).send(&message)?;
    Ok(format!("Test email sent to {}.", settings.recipient))
}

/// The server's VAPID key from the secret store, made on first start.
fn pusher() -> Option<Arc<Pusher<Http>>> {
    let vapid = match this_is_giedrius_secrets::get(Item::VapidKey) {
        Ok(Some(stored)) => Vapid::from_pkcs8(stored.expose()),
        Ok(None) => Vapid::generate().and_then(|(vapid, stored)| {
            this_is_giedrius_secrets::set(Item::VapidKey, &Secret::new(stored))
                .map_err(|e| e.to_string())?;
            Ok(vapid)
        }),
        Err(e) => Err(e.to_string()),
    };
    match vapid.and_then(|v| Ok(Pusher::new(v, Http::new()?))) {
        Ok(p) => Some(Arc::new(p)),
        Err(e) => {
            eprintln!("web push: off ({e})");
            None
        }
    }
}

fn forget_gone(app: &App, s: &PushSubscription) {
    eprintln!(
        "web push: forgetting a device at {}",
        this_is_giedrius_core::push::device_label(&s.endpoint)
    );
    let _ = app.service.forget_push_subscription(&s.endpoint);
}

/// Alerts go to every phone that turned on notifications, and by email when
/// "Email budget and goal alerts" is on. Every evaluation (after a bank
/// sync, after a refresh) records how delivery went.
fn register_alerts(app: &'static App) {
    let mut channels: Vec<Box<dyn this_is_giedrius_core::alerts::Notifier + Send + Sync>> =
        vec![Box::new(EmailAlerts::new(
            move || app.service.email_settings(),
            move |account: &Smtp, message: &Message| {
                let sent = StoredMailer(Smtp {
                    name: app.service.persona_name().into(),
                    ..account.clone()
                })
                .send(message);
                if let Err(e) = &sent {
                    eprintln!("alert email failed: {e}");
                }
                sent
            },
        ))];
    if let Some(pusher) = &app.pusher {
        channels.push(Box::new(PushAlerts::new(
            pusher.clone(),
            move || app.service.push_subscriptions(),
            move |s: &PushSubscription| forget_gone(app, s),
        )));
    }
    app.service.set_alert_notifier(Arc::new(Fanout(channels)));
}

/// The evening overspend summary: to every phone, and by email when "Email
/// budget and goal alerts" is on and today's risk email did not carry it.
fn deliver_summary(app: &App, summary: &DaySummary, now: jiff::Timestamp) -> bool {
    let (title, body) = this_is_giedrius_core::day_summary::push_text(summary);
    let mut sent = false;
    if let Some(pusher) = &app.pusher {
        let devices = app.service.push_subscriptions().unwrap_or_default();
        let message = PushMessage {
            title: title.clone(),
            body,
            url: "/#money".into(),
            tag: "day-summary".into(),
            urgent: false,
        };
        sent |= pusher.push_all(&devices, &message, now.as_second(), &|s| {
            forget_gone(app, s)
        }) == this_is_giedrius_core::alerts::Outcome::Delivered;
    }
    let emailed = app.service.email_settings().and_then(|settings| {
        if !settings.alerts || app.service.risk_email_sent_today(now)? {
            return Ok(false);
        }
        let settings =
            this_is_giedrius_core::spending_email::validate(settings).map_err(|e| e.to_string())?;
        let mut text = this_is_giedrius_core::day_summary::text_lines(summary).join("\n");
        text.push_str(&format!(
            "\n\nOpen your plan: {}\n",
            this_is_giedrius_core::spending_email::PLAN_LINK
        ));
        StoredMailer(smtp(app, &settings)).send(&Message {
            subject: title,
            body: text,
            html_body: None,
            images: Vec::new(),
            dark: false,
        })?;
        Ok(true)
    });
    match emailed {
        Ok(e) => sent |= e,
        Err(e) => eprintln!("day summary email failed: {e}"),
    }
    sent
}

/// The persona lays the daily email out on Mistral; without a key the
/// fixed layout stands in.
fn writer(app: &App) -> MistralEmail {
    MistralEmail {
        client: app.assistant.mistral(WRITE_TIMEOUT).ok(),
        model: chat_model(app),
    }
}

/// What Move and Learn tell the daily email on the evening of `date`:
/// their state as it stands, and their charts. Empty for an app that is
/// not open.
fn email_news(app: &App, date: &str) -> EmailNews {
    let mut news = EmailNews::default();
    if let Some(moves) = moves_now(app) {
        news.moves.habits = moves
            .habit_lines(date)
            .inspect_err(|why| eprintln!("daily email: no Move habits ({why})"))
            .unwrap_or_default();
        news.moves.state = moves
            .state(date)
            .inspect_err(|why| eprintln!("daily email: no Move state ({why})"))
            .unwrap_or_default()
            .into_iter()
            .map(|s| StateTopic {
                topic: s.heading,
                lines: s.lines,
            })
            .collect();
        news.charts
            .extend(this_is_giedrius_notify::daily::move_charts(moves, date));
    }
    if let Some(learn) = learn_now(app) {
        match learn.home(date) {
            Ok(home) => {
                news.learn = this_is_giedrius_notify::daily::learn_state(&home);
                news.charts
                    .extend(this_is_giedrius_notify::daily::learn_charts(&home));
            }
            Err(why) => eprintln!("daily email: no Learn ({why})"),
        }
    }
    news
}

/// The SMTP account, sending as the persona.
fn smtp(app: &App, settings: &EmailSettings) -> Smtp {
    Smtp {
        name: app.service.persona_name().into(),
        ..Smtp::from_settings(settings)
    }
}

fn chat_model(app: &App) -> String {
    app.service
        .ai_settings()
        .map(|s| s.mistral_model)
        .unwrap_or_else(|_| this_is_giedrius_types::ai::DEFAULT_MISTRAL_MODEL.into())
}

/// The brief's writer and voice (one client; speech gets the longer wait).
fn brief_maker(app: &App) -> MistralBrief {
    MistralBrief {
        client: app.assistant.mistral(SPEAK_TIMEOUT).ok(),
        model: chat_model(app),
    }
}

/// Mistral's voices (the owner's own first); empty without a key.
fn voices(app: &App) -> Vec<VoiceOption> {
    app.assistant
        .mistral(Duration::from_secs(10))
        .ok()
        .and_then(|m| m.attempts(1).voices().ok())
        .unwrap_or_default()
        .into_iter()
        .map(|v| VoiceOption {
            id: v.id,
            slug: v.slug,
            name: v.name,
            languages: v.languages,
            gender: v.gender,
            custom: v.custom,
        })
        .collect()
}

/// The brief to every phone, and on Telegram when that is on.
fn deliver_brief(app: &App, brief: &Brief, now: jiff::Timestamp) -> bool {
    let pushed = push_brief(app, brief, now);
    let sent = match telegram_brief(app, brief) {
        Ok(sent) => sent,
        Err(e) => {
            eprintln!("brief on telegram failed: {e}");
            false
        }
    };
    pushed || sent
}

/// The secret holding `persona`'s bot token.
fn telegram_item(persona: Persona) -> Item {
    match persona {
        Persona::Gisel => Item::TelegramGisel,
        Persona::Rafael => Item::TelegramRafael,
    }
}

/// The persona a brief was spoken by (its stored name).
fn persona_named(name: &str) -> Persona {
    if name == Persona::Rafael.name() {
        Persona::Rafael
    } else {
        Persona::Gisel
    }
}

/// The owner's chat with `bot`: the saved one, else the private chat that
/// last wrote to it (then saved).
fn telegram_chat(app: &App, bot: &Bot<'_, Https>) -> Result<String, String> {
    let saved = app.service.brief_settings()?.telegram_chat;
    if !saved.is_empty() {
        return Ok(saved);
    }
    let found = bot.find_owner()?.ok_or_else(|| {
        format!(
            "Open {} in Telegram and send it any message first, so it knows where to write.",
            bot.username().unwrap_or_else(|_| "the bot".into())
        )
    })?;
    app.service
        .save_telegram_chat(&found.chat, found.first_name.as_deref())?;
    Ok(found.chat)
}

/// `persona`'s bot, when its token is stored.
fn telegram_token(persona: Persona) -> Result<Secret, String> {
    this_is_giedrius_secrets::get(telegram_item(persona))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No Telegram bot token for {} yet.", persona.name()))
}

/// The day's brief from the speaking persona's bot: a voice message, or
/// text when there is no audio. `Ok(false)` when Telegram is off.
fn telegram_brief(app: &App, brief: &Brief) -> Result<bool, String> {
    if !app.service.brief_settings()?.telegram {
        return Ok(false);
    }
    let api = app.telegram.as_ref().ok_or("Telegram is not set up.")?;
    let who = if brief.persona.is_empty() {
        app.service.persona_name().to_owned()
    } else {
        brief.persona.clone()
    };
    let token = telegram_token(persona_named(&who))?;
    let bot = Bot { api, token: &token };
    let chat = telegram_chat(app, &bot)?;
    let audio = if brief.has_audio {
        app.service.brief_audio(&brief.date)?
    } else {
        None
    };
    let words = this_is_giedrius_types::notify::plain_script(&brief.script);
    bot.send_brief(&chat, &brief.title, &words, audio)?;
    if let Err(e) = send_gif(app, &bot, &chat, brief) {
        eprintln!("brief gif: {e}");
    }
    Ok(true)
}

/// The reaction GIF after the brief, when it is on, a key is stored and
/// the search finds one. A missing GIF never fails the brief.
fn send_gif(app: &App, bot: &Bot<'_, Https>, chat: &str, brief: &Brief) -> Result<(), String> {
    if !app.service.brief_settings()?.gif || brief.gif.is_empty() {
        return Ok(());
    }
    let Some(key) = this_is_giedrius_secrets::get(Item::GiphyApiKey).map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    let api = app.giphy.as_ref().ok_or("GIPHY is not set up.")?;
    let seed = jiff::Timestamp::now()
        .subsec_nanosecond()
        .unsigned_abs()
        .into();
    match api.pick(&key, &brief.gif, seed)? {
        Some(url) => bot.send_animation(chat, &url),
        None => Ok(()),
    }
}

/// Store the GIPHY key once a search with it works.
fn set_giphy_key(app: &App, key: String) -> Result<BriefStatus, String> {
    let key = Secret::new(key.trim().to_owned());
    if !giphy::valid_key(key.expose()) {
        return Err("That is not a GIPHY API key: it is letters and digits, from developers.giphy.com → Create an App → API.".into());
    }
    let api = app.giphy.as_ref().ok_or("GIPHY is not set up.")?;
    api.search(&key, "hello")?;
    this_is_giedrius_secrets::set(Item::GiphyApiKey, &key).map_err(|e| e.to_string())?;
    brief_status(app, false)
}

/// Store `persona`'s bot token once Telegram accepts it.
fn set_telegram_token(app: &App, persona: Persona, token: String) -> Result<BriefStatus, String> {
    let token = Secret::new(token.trim().to_owned());
    if !telegram::valid_token(token.expose()) {
        return Err(
            "That is not a bot token: @BotFather gives one like 123456789:AAH… (numbers, a colon, then letters)."
                .into(),
        );
    }
    let api = app.telegram.as_ref().ok_or("Telegram is not set up.")?;
    Bot { api, token: &token }.username()?;
    this_is_giedrius_secrets::set(telegram_item(persona), &token).map_err(|e| e.to_string())?;
    brief_status(app, false)
}

/// "Send a test" on Telegram: a hello from `persona`'s bot.
fn telegram_test(app: &App, persona: Persona) -> Result<String, String> {
    let api = app.telegram.as_ref().ok_or("Telegram is not set up.")?;
    let token = telegram_token(persona)?;
    let bot = Bot { api, token: &token };
    let name = bot.username()?;
    let chat = telegram_chat(app, &bot)?;
    let owner = app.service.brief_settings()?.owner_name;
    let hello = if owner.is_empty() {
        format!("Hola, soy {}.", persona.name())
    } else {
        format!("Hola {}, soy {}.", telegram::escape(&owner), persona.name())
    };
    bot.send_text(
        &chat,
        &format!("{hello} Your morning money brief will come here, no mercy."),
    )?;
    let hi = Brief {
        gif: "hey there wave".into(),
        ..Brief::default()
    };
    if let Err(e) = send_gif(app, &bot, &chat, &hi) {
        return Ok(format!("{name} sent you a test message, but no GIF: {e}"));
    }
    Ok(format!("{name} sent you a test message."))
}

/// The brief to every phone: tapping it opens Overview, where it plays.
fn push_brief(app: &App, brief: &Brief, now: jiff::Timestamp) -> bool {
    let Some(pusher) = &app.pusher else {
        return false;
    };
    let devices = app.service.push_subscriptions().unwrap_or_default();
    let words = this_is_giedrius_types::notify::plain_script(&brief.script);
    let mut body: String = words.chars().take(160).collect();
    if words.chars().count() > 160 {
        body.push('…');
    }
    let who = if brief.persona.is_empty() {
        app.service.persona_name().to_owned()
    } else {
        brief.persona.clone()
    };
    let message = PushMessage {
        title: format!("{who}: {}", brief.title),
        body: if brief.has_audio {
            format!("▶ Tap to hear {who}. {body}")
        } else {
            body
        },
        url: "/?brief=play#money".into(),
        tag: "brief".into(),
        urgent: false,
    };
    pusher.push_all(&devices, &message, now.as_second(), &|s| {
        forget_gone(app, s)
    }) == this_is_giedrius_core::alerts::Outcome::Delivered
}

/// The settings card and player; `voices` also asks Mistral for its
/// preset voices.
fn brief_status(app: &App, voices: bool) -> Result<BriefStatus, String> {
    let voices = if voices {
        self::voices(app)
    } else {
        Vec::new()
    };
    Ok(BriefStatus {
        settings: app.service.brief_settings()?,
        latest: app.service.latest_brief()?,
        voices,
        telegram_gisel: matches!(
            this_is_giedrius_secrets::get(Item::TelegramGisel),
            Ok(Some(_))
        ),
        telegram_rafael: matches!(
            this_is_giedrius_secrets::get(Item::TelegramRafael),
            Ok(Some(_))
        ),
        giphy: matches!(
            this_is_giedrius_secrets::get(Item::GiphyApiKey),
            Ok(Some(_))
        ),
    })
}

/// What Move tells the daily brief on the morning of `date`: how the habits
/// are going, and its state up to the day before. Empty when Move is not
/// open or has nothing to say.
fn move_news(app: &App, date: &str) -> MoveNews {
    let learn = learn_now(app)
        .and_then(|learn| {
            learn
                .home(date)
                .inspect_err(|why| eprintln!("brief: no Learn ({why})"))
                .ok()
        })
        .map(|home| this_is_giedrius_notify::daily::learn_state(&home))
        .unwrap_or_default();
    let Some(moves) = moves_now(app) else {
        return MoveNews {
            learn,
            ..MoveNews::default()
        };
    };
    let habits = moves
        .habit_lines(date)
        .inspect_err(|why| eprintln!("brief: no Move habits ({why})"))
        .unwrap_or_default();
    let state = date
        .parse::<jiff::civil::Date>()
        .and_then(|d| d.yesterday())
        .map_err(|e| e.to_string())
        .and_then(|d| moves.state(&d.to_string()))
        .inspect_err(|why| eprintln!("brief: no Move state ({why})"))
        .unwrap_or_default()
        .into_iter()
        .map(|s| StateTopic {
            topic: s.heading,
            lines: s.lines,
        })
        .collect();
    MoveNews {
        habits,
        state,
        learn,
    }
}

/// "Make today's brief now": written, spoken and pushed, outside the
/// schedule.
fn brief_now(app: &App) -> Result<BriefStatus, String> {
    let maker = brief_maker(app);
    let now = jiff::Timestamp::now();
    app.service.make_brief(
        now,
        &maker,
        &maker,
        &|| voices(app),
        &|d| move_news(app, d),
        &|b| deliver_brief(app, b, now),
    )?;
    brief_status(app, false)
}

/// "Preview" in the settings card: today's brief from the form as it
/// stands (unsaved), with its audio inline; nothing is saved or sent.
fn brief_preview(app: &App, settings: &BriefSettings) -> Result<BriefPreview, String> {
    let maker = brief_maker(app);
    let (brief, audio) = app.service.preview_brief(
        jiff::Timestamp::now(),
        settings,
        &maker,
        &maker,
        &|| voices(app),
        &|d| move_news(app, d),
    )?;
    Ok(BriefPreview {
        brief,
        audio: audio.map(|a| base64::engine::general_purpose::STANDARD.encode(a)),
    })
}

fn push_status(app: &App) -> Result<PushStatus, String> {
    Ok(PushStatus {
        public_key: app.pusher.as_ref().map(|p| p.public_key()),
        devices: app
            .service
            .push_subscriptions()?
            .iter()
            .map(|s| this_is_giedrius_core::push::device_label(&s.endpoint))
            .collect(),
    })
}

/// The card's "Send a test": one notification to every device.
fn push_test(app: &App) -> Result<String, String> {
    let pusher = app
        .pusher
        .as_ref()
        .ok_or("Push is not set up on this server.")?;
    let devices = app.service.push_subscriptions()?;
    if devices.is_empty() {
        return Err("Turn on notifications on a phone first.".into());
    }
    let (title, body) = this_is_giedrius_core::rafael::test_message();
    let message = PushMessage {
        title,
        body,
        url: "/".into(),
        tag: "test".into(),
        urgent: true,
    };
    let outcome = pusher.push_all(
        &devices,
        &message,
        jiff::Timestamp::now().as_second(),
        &|s| forget_gone(app, s),
    );
    match outcome {
        this_is_giedrius_core::alerts::Outcome::Delivered => Ok("Test notification sent.".into()),
        _ => Err("The push service did not take the test notification.".into()),
    }
}

/// "You have been 3 days off the gym. Do you want to go today?": to every
/// phone with notifications on, at most once a day (Move → Plan).
fn gym_reminder(app: &App) -> Result<(), String> {
    let (Some(moves), Some(pusher)) = (moves_now(app), &app.pusher) else {
        return Ok(());
    };
    let now = jiff::Timestamp::now();
    let Some((title, body)) = moves.reminder_due(now)? else {
        return Ok(());
    };
    let devices = app.service.push_subscriptions()?;
    if devices.is_empty() {
        return Ok(());
    }
    let message = PushMessage {
        title,
        body,
        url: "/#move".into(),
        tag: "gym-reminder".into(),
        urgent: false,
    };
    let outcome = pusher.push_all(&devices, &message, now.as_second(), &|s| {
        forget_gone(app, s)
    });
    if outcome == this_is_giedrius_core::alerts::Outcome::Delivered {
        moves.reminder_sent(now)?;
        eprintln!("gym reminder sent");
    }
    Ok(())
}

/// "Measuring day": what is due to be measured, to every phone with
/// notifications on, on the morning of the measuring day (Settings → Move).
fn measure_reminder(app: &App) -> Result<(), String> {
    let (Some(moves), Some(pusher)) = (moves_now(app), &app.pusher) else {
        return Ok(());
    };
    let now = jiff::Timestamp::now();
    let Some((title, body)) = moves.measure_reminder_due(now)? else {
        return Ok(());
    };
    let devices = app.service.push_subscriptions()?;
    if devices.is_empty() {
        return Ok(());
    }
    let message = PushMessage {
        title,
        body,
        url: "/#move".into(),
        tag: "measure-reminder".into(),
        urgent: false,
    };
    let outcome = pusher.push_all(&devices, &message, now.as_second(), &|s| {
        forget_gone(app, s)
    });
    if outcome == this_is_giedrius_core::alerts::Outcome::Delivered {
        moves.measure_reminder_sent(now)?;
        eprintln!("measuring reminder sent");
    }
    Ok(())
}

/// Where the weight is heading, once a day when it is turned on (Settings
/// → Move). The time-series model is loaded only when a forecast is
/// actually made, and only when its weights are on the server; without
/// them the fitted line answers alone.
fn weight_forecast(app: &App) -> Result<(), String> {
    let Some(moves) = &app.moves else {
        return Ok(());
    };
    let loaded: std::cell::OnceCell<Result<TimesFm, String>> = std::cell::OnceCell::new();
    let model = |series: &[f64], horizon: usize| -> Result<Vec<f64>, String> {
        if !this_is_giedrius_timesfm::is_complete(&app.model_dir) {
            return Err("the forecast model is not on the server".into());
        }
        let model = loaded
            .get_or_init(|| TimesFm::load(&app.model_dir).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(Clone::clone)?;
        let rows = model.quantiles(&[series.to_vec()], horizon, None)?;
        let days = rows.into_iter().next().unwrap_or_default();
        if days.len() < horizon {
            return Err("the forecast model answered too few days".into());
        }
        Ok(days.iter().map(|d| d[1]).collect())
    };
    match moves.forecast_weight(jiff::Timestamp::now(), NAME, &model)? {
        Some(Ok(f)) => eprintln!("weight forecast made by {}", f.method),
        Some(Err(why)) => eprintln!("weight forecast not made: {why}"),
        None => {}
    }
    Ok(())
}

/// Give the service the forecast model when its weights are on the server.
fn install_model(app: &'static App) {
    if !this_is_giedrius_timesfm::is_complete(&app.model_dir) {
        eprintln!(
            "forecast model: none at {}; simple forecasts only",
            app.model_dir.display()
        );
        return;
    }
    let dir = app.model_dir.clone();
    app.service.set_forecast_model(Some(ForecastModel {
        name: NAME.into(),
        supports_covariates: true,
        load: Box::new(move || {
            TimesFm::load(&dir)
                .map(|m| Box::new(m) as Box<dyn SeriesForecaster + Send>)
                .map_err(|e| e.to_string())
        }),
        on_done: Box::new(move |ready| {
            let seconds = app
                .service
                .forecast_model_status()
                .and_then(|s| s.last_seconds)
                .unwrap_or_default();
            eprintln!(
                "forecast model run {} in {seconds:.1}s",
                if ready { "ok" } else { "failed" }
            );
        }),
    }));
}

/// What the app does while its window is open, for as long as the server runs.
fn schedule(app: &'static App) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        loop {
            let results = app.syncer.sync_due(&app.service);
            for r in &results {
                eprintln!("scheduled sync {} {:?}", r.bank, r.status);
            }
            if results.iter().any(|r| r.created.is_some_and(|n| n > 0)) {
                app.assistant.wake();
            }
            if !results.is_empty() {
                // Due alerts go out by email when the owner turned that on.
                let _ = app.service.evaluate_alerts_now();
            }
            std::thread::sleep(BANK_EVERY);
        }
    });
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        loop {
            let outcome = app.service.email_settings().and_then(|settings| {
                let mailer = StoredMailer(smtp(app, &settings));
                app.service.run_spending_email(
                    jiff::Timestamp::now(),
                    &writer(app),
                    &mailer,
                    &|date| email_news(app, date),
                )
            });
            if let Err(e) = outcome {
                eprintln!("spending email failed: {e}");
            }
            let now = jiff::Timestamp::now();
            match app
                .service
                .run_day_summary(now, &|summary| deliver_summary(app, summary, now))
            {
                Ok(true) => eprintln!("day summary sent"),
                Ok(false) => {}
                Err(e) => eprintln!("day summary failed: {e}"),
            }
            let maker = brief_maker(app);
            match app.service.run_brief(
                now,
                &maker,
                &maker,
                &|| voices(app),
                &|d| move_news(app, d),
                &|b| deliver_brief(app, b, now),
            ) {
                Ok(true) => eprintln!("brief made"),
                Ok(false) => {}
                Err(e) => eprintln!("brief failed: {e}"),
            }
            std::thread::sleep(EMAIL_EVERY);
        }
    });
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        loop {
            if let Err(e) = gym_reminder(app) {
                eprintln!("gym reminder failed: {e}");
            }
            if let Err(e) = measure_reminder(app) {
                eprintln!("measuring reminder failed: {e}");
            }
            if let Err(e) = newsletter_tick(app) {
                eprintln!("move newsletter failed: {e}");
            }
            if let Err(e) = weight_forecast(app) {
                eprintln!("weight forecast failed: {e}");
            }
            std::thread::sleep(REMINDER_EVERY);
        }
    });
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        loop {
            // New or changed food tables are read first, so the pick
            // after already has them; without a Mistral key nothing could
            // pick, so nothing is searched.
            if let Ok(parts) = move_parts(app) {
                parts.tick();
            }
            std::thread::sleep(move_commands::MATCH_EVERY);
        }
    });
    std::thread::spawn(move || {
        // Only the server syncs Google Calendar; without its file, nothing.
        let Ok(parts) = calendar_parts(app) else {
            return;
        };
        // Once at start, so hand-made events get their entries even when
        // Google is never connected.
        reconcile(app);
        std::thread::sleep(FIRST);
        loop {
            // Only after a sync that went well, its lock released.
            if parts.tick() {
                reconcile(app);
            }
            std::thread::sleep(calendar_commands::SYNC_EVERY);
        }
    });
    std::thread::spawn(move || {
        app.assistant.wait(FIRST);
        loop {
            match app.assistant.tick(&app.service) {
                Ok(Some(run)) => eprintln!(
                    "ai pass suggested={} applied={} {}ms {}",
                    run.suggested,
                    run.applied,
                    run.millis,
                    if run.error.is_some() { "failed" } else { "ok" }
                ),
                Ok(None) => {}
                Err(_) => eprintln!("ai pass failed"),
            }
            app.assistant.wait(AI_EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::PathBuf;

    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

    /// A folder of its own under the system's temporary folder, removed
    /// when dropped.
    struct Temp(PathBuf);

    impl Temp {
        fn new(what: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "this-is-giedrius-server-{}-{what}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The server with its files in `temp`, nothing configured, and
    /// [`TOKEN`] as its token.
    fn app(temp: &Temp) -> App {
        let app = App {
            service: Service::new(temp.0.join("finance.sqlite3")),
            moves: None,
            learn: None,
            tutor_limit: learn_commands::Limiter::default(),
            calendar: calendar_core::Service::open(&temp.0.join("calendar.sqlite3"))
                .ok()
                .map(Arc::new),
            states: oauth::States::new(),
            syncer: Syncer::default(),
            assistant: Assistant::new(false),
            token: Secret::new(TOKEN.to_owned()),
            access: None,
            dist: temp.0.clone(),
            model_dir: temp.0.join("models"),
            pusher: None,
            telegram: None,
            giphy: None,
        };
        app.service.set_calendar(app.calendar.clone());
        app
    }

    /// `request` sent to `handle`, and its whole answer.
    fn ask(app: &'static App, request: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::scope(|s| {
            s.spawn(|| {
                let (mut stream, _) = listener.accept().unwrap();
                handle(&mut stream, app).unwrap();
            });
            let mut client = TcpStream::connect(address).unwrap();
            client.write_all(request.as_bytes()).unwrap();
            let mut answer = String::new();
            client.read_to_string(&mut answer).unwrap();
            answer
        })
    }

    #[test]
    fn the_google_callback_is_only_for_a_signed_in_browser() {
        let temp = Temp::new("callback");
        let app: &'static App = Box::leak(Box::new(app(&temp)));
        let get = "GET /google/callback?state=nope&code=x HTTP/1.1\r\nHost: s.test\r\n";

        let stranger = ask(app, &format!("{get}\r\n"));
        assert!(
            stranger.starts_with("HTTP/1.1 303 See Other\r\n")
                && stranger.contains("\r\nLocation: /login\r\n"),
            "{stranger}"
        );
        assert!(!stranger.contains("Sign in to Google"), "{stranger}");

        let owner = ask(app, &format!("{get}Authorization: Bearer {TOKEN}\r\n\r\n"));
        assert!(owner.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{owner}");
        assert!(owner.contains("text/html"), "{owner}");
        assert!(
            owner.contains("Sign in to Google again from Settings"),
            "{owner}"
        );
        assert!(
            !owner.contains("nope") && !owner.contains("code=x"),
            "{owner}"
        );
    }

    #[test]
    fn the_privacy_page_is_for_a_signed_in_browser() {
        let temp = Temp::new("privacy");
        let app: &'static App = Box::leak(Box::new(app(&temp)));
        let get = "GET /privacy HTTP/1.1\r\nHost: s.test\r\n";

        let stranger = ask(app, &format!("{get}\r\n"));
        assert!(
            stranger.starts_with("HTTP/1.1 303 See Other\r\n")
                && stranger.contains("\r\nLocation: /login\r\n"),
            "{stranger}"
        );

        let owner = ask(app, &format!("{get}Authorization: Bearer {TOKEN}\r\n\r\n"));
        assert!(owner.starts_with("HTTP/1.1 200 OK\r\n"), "{owner}");
        assert!(owner.contains("text/html"), "{owner}");
        assert!(owner.contains("Google Calendar"), "{owner}");
    }

    #[test]
    fn the_calendar_writes_reconcile_after() {
        // Only the owner's sync: a role change or a disconnect alone never
        // matches the events, the next sync that goes well does.
        assert!(reconciles_after("calendar_sync_now"));
        for c in [
            "calendar_set_role",
            "calendar_disconnect",
            "calendar_status",
            "calendar_entries",
            "calendar_connect",
            "calendar_save_client",
            "save_wish",
        ] {
            assert!(!reconciles_after(c), "{c}");
        }
    }

    #[test]
    fn a_reconcile_that_panics_does_not_stop_the_caller() {
        let mut ran = 0;
        for _ in 0..2 {
            reconcile_with(|| panic!("inside the reconcile"));
            ran += 1;
        }
        reconcile_with(|| Err("no".into()));
        reconcile_with(|| Ok(Reconciled::default()));
        assert_eq!(ran, 2, "the loop goes on after a panic");
    }

    /// Core's small test ledger in the app's file, so Money has data.
    fn with_ledger(temp: &Temp) {
        let store = this_is_giedrius_storage::Store::open(&temp.0.join("finance.sqlite3")).unwrap();
        store
            .connection()
            .execute_batch(include_str!(
                "../../../crates/core/src/writes/test_fixture.sql"
            ))
            .unwrap();
    }

    /// A hand-made event, saved while the calendar was not attached, so
    /// that it has no app entry yet.
    fn event_without_entry(app: &App) -> String {
        let start = jiff::Zoned::now().date() + jiff::Span::new().days(30);
        let end = start + jiff::Span::new().days(2);
        app.service.set_calendar(None);
        let draft = serde_json::json!({"draft": {
            "name": "Parents in NL",
            "amount": "400",
            "currency": {"code": "EUR", "minor_unit": 2},
            "due_on": start.to_string(),
            "source": {"kind": "card"},
            "event": {"starts_on": start.to_string(), "ends_on": end.to_string()},
        }});
        let saved = run(app, "save_wish", draft).unwrap();
        app.service.set_calendar(app.calendar.clone());
        saved["wish_id"].as_str().unwrap().to_owned()
    }

    fn entries(app: &App) -> usize {
        calendar(app).unwrap().all_entries().unwrap().len()
    }

    #[test]
    fn only_a_sync_that_answered_ok_matches_the_events() {
        let temp = Temp::new("after-sync");
        with_ledger(&temp);
        let app = app(&temp);
        event_without_entry(&app);
        assert_eq!(entries(&app), 0);

        // A failed sync matches nothing: here Google is not connected.
        let failed = run(&app, "calendar_sync_now", Value::Null);
        assert!(failed.is_err(), "{failed:?}");
        assert_eq!(entries(&app), 0);
        after_calendar(&app, "calendar_sync_now", &Err("HTTP 500".into()));
        assert_eq!(entries(&app), 0);

        // Another calendar command that answered Ok matches nothing.
        after_calendar(&app, "calendar_set_role", &Ok(Value::Null));
        assert_eq!(entries(&app), 0);

        // A sync that answered Ok does: the event gets its app entry.
        after_calendar(&app, "calendar_sync_now", &Ok(Value::Null));
        assert_eq!(entries(&app), 1);
    }

    #[test]
    fn money_answers_the_calendar_commands_of_its_events() {
        let temp = Temp::new("money-calendar");
        with_ledger(&temp);
        let app = app(&temp);
        let wish_id = event_without_entry(&app);
        assert_eq!(
            run(&app, "event_imports", Value::Null),
            Ok(serde_json::json!([]))
        );
        // The Service answers: a hand-made event has nothing to keep.
        let kept = run(&app, "keep_event", serde_json::json!({"wish_id": wish_id}));
        assert_eq!(
            kept,
            Err("this event was not removed from the calendar".to_owned())
        );
        assert!(run(&app, "keep_event", serde_json::json!({"wish_id": "nope"})).is_err());
        assert!(run(&app, "keep_event", Value::Null).is_err());
        assert!(
            run(
                &app,
                "link_calendar_event",
                serde_json::json!({"event_id": "nope", "into_id": wish_id})
            )
            .is_err()
        );
        assert!(
            run(
                &app,
                "link_calendar_event",
                serde_json::json!({"event_id": "nope"})
            )
            .is_err()
        );
    }

    #[test]
    fn money_runs_without_the_calendar() {
        let temp = Temp::new("no-calendar");
        with_ledger(&temp);
        let mut app = app(&temp);
        app.calendar = None;
        app.service.set_calendar(None);
        let wish_id = event_without_entry(&app);
        assert_eq!(
            run(&app, "event_imports", Value::Null),
            Ok(serde_json::json!([]))
        );
        let kept = run(&app, "keep_event", serde_json::json!({"wish_id": wish_id}));
        assert_eq!(
            kept,
            Err("this event was not removed from the calendar".to_owned())
        );
        assert_eq!(
            run(&app, "calendar_status", Value::Null),
            Err("Calendar's data could not be opened on the server.".to_owned())
        );
    }

    #[test]
    fn the_callback_page_escapes_the_error() {
        let page = callback_page("<b>\"x\" & 'y'</b>");
        assert!(
            page.contains("&lt;b&gt;&quot;x&quot; &amp; &#x27;y&#x27;&lt;/b&gt;"),
            "{page}"
        );
        assert!(page.contains("Sign in to Google again from Settings"));
    }
}
