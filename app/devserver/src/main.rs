//! Development only. Serves `app/ui/dist` and `POST /invoke/<command>` on
//! 127.0.0.1 so the UI can be exercised in a browser against the real local
//! database. Never shipped in the app bundle. The command table is the
//! server's (`this_is_giedrius_server::commands`); bank sync, email and updates are
//! refused here.

use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use serde_json::Value;
use this_is_giedrius_core::service::Service;
use this_is_giedrius_server::calendar_commands;
use this_is_giedrius_server::commands::{self, ok};
use this_is_giedrius_server::http::{self, respond};
use this_is_giedrius_server::learn_commands;
use this_is_giedrius_server::move_commands;

/// One AI runner for the server's lifetime, without secret store access.
static ASSISTANT: std::sync::LazyLock<this_is_giedrius_ai::Assistant> =
    std::sync::LazyLock::new(|| this_is_giedrius_ai::Assistant::new(false));

fn main() -> Result<()> {
    let dist = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "app/ui/dist".into()),
    );
    let port = std::env::args().nth(2).unwrap_or_else(|| "1430".into());
    // DEV_DB points at a copy of the data, e.g. the parity golden.
    let db = std::env::var_os("DEV_DB")
        .map(PathBuf::from)
        .unwrap_or(this_is_giedrius_storage::default_db_path()?);
    let store = Arc::new(Service::new(db));
    // Without Calendar's file, Money runs as before.
    store.set_calendar(CALENDAR.as_ref().ok().cloned());
    let dist = Arc::new(dist);
    let listener = TcpListener::bind(format!("127.0.0.1:{port}"))?;
    eprintln!("finance-devserver on http://127.0.0.1:{port}");
    for stream in listener.incoming() {
        let mut stream = stream?;
        let (store, dist, port) = (Arc::clone(&store), Arc::clone(&dist), port.clone());
        // One thread per connection, so an idle pre-connect cannot block others.
        std::thread::spawn(move || {
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            if let Err(e) = handle(&mut stream, &store, &dist, &port) {
                eprintln!("request failed: {e}");
            }
        });
    }
    Ok(())
}

fn handle(stream: &mut TcpStream, store: &Service, dist: &Path, port: &str) -> Result<()> {
    let Some(request) = http::read(stream)? else {
        return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
    };
    // Only this machine's own pages: other sites (or DNS rebinding) must
    // not drive writes against the real ledger.
    let local = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let host = request.header("host").unwrap_or("").to_ascii_lowercase();
    let trusted = local.contains(&host)
        && request.header("origin").is_none_or(|o| {
            o.to_ascii_lowercase()
                .strip_prefix("http://")
                .is_some_and(|o| local.iter().any(|l| l == o))
        });
    if !trusted {
        return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    if request.method == "POST"
        && let Some(cmd) = request.route().strip_prefix("/invoke/")
    {
        let args: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        return match run(store, cmd, args) {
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
    http::serve_file(stream, dist, request.route())
}

/// Move's data: `MOVE_DB`, or the real file beside the ledger.
static MOVES: std::sync::LazyLock<Result<move_core::Service, String>> =
    std::sync::LazyLock::new(|| {
        move_commands::db_path().and_then(|path| move_core::Service::open(&path))
    });

/// Learn's data: `LEARN_DB`, or the real file beside the ledger.
static LEARN: std::sync::LazyLock<Result<learn_core::Service, String>> =
    std::sync::LazyLock::new(|| {
        learn_commands::db_path().and_then(|path| learn_core::Service::open(&path))
    });

/// Calendar's data (see [`calendar_file`]). Shared with Money's Service,
/// which matches its events with the entries, so the panel shows what the
/// reconcile sees.
static CALENDAR: std::sync::LazyLock<Result<Arc<calendar_core::Service>, String>> =
    std::sync::LazyLock::new(|| {
        calendar_file(
            std::env::var_os("CALENDAR_DB").map(PathBuf::from),
            std::env::var_os("DEV_DB").map(PathBuf::from),
            calendar_commands::db_path,
        )
        .and_then(|path| calendar_core::Service::open(&path))
        .map(Arc::new)
    });

/// Calendar's file: `calendar_db` (`CALENDAR_DB`) when set; else, when the
/// ledger is a copy (`dev_db`, `DEV_DB`), `calendar.sqlite3` beside that
/// copy, never the real one; else `real` (the data folder's).
fn calendar_file(
    calendar_db: Option<PathBuf>,
    dev_db: Option<PathBuf>,
    real: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<PathBuf, String> {
    match (calendar_db, dev_db) {
        (Some(path), _) => Ok(path),
        (None, Some(ledger)) => Ok(ledger
            .parent()
            .unwrap_or(Path::new(""))
            .join("calendar.sqlite3")),
        (None, None) => real(),
    }
}

fn run(service: &Service, cmd: &str, args: Value) -> Result<Value, String> {
    if learn_commands::ASKS_A_MODEL.contains(&cmd) {
        return Err("The tutor is asked on the server only.".to_owned());
    }
    if cmd.starts_with("learn_") {
        let learn = LEARN.as_ref().map_err(Clone::clone)?;
        learn_commands::follow_events(learn, service);
        return learn_commands::run(learn, cmd, args)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}")));
    }
    if move_commands::ASKS_A_MODEL.contains(&cmd) || move_commands::SERVER_ONLY.contains(&cmd) {
        return Err("Mistral, the web and Telegram are asked on the server only.".to_owned());
    }
    // The Google secrets, the sign-in and the sync are the server's.
    if calendar_commands::SERVER_ONLY.contains(&cmd) {
        return Err(calendar_commands::NEEDS_SERVER.to_owned());
    }
    if cmd.starts_with("calendar_") {
        let today = jiff::Zoned::now().date().to_string();
        return calendar_commands::run(CALENDAR.as_ref().map_err(Clone::clone)?, cmd, args, &today)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}")));
    }
    if cmd.starts_with("move_") {
        let moves = MOVES.as_ref().map_err(Clone::clone)?;
        move_commands::follow_events(moves, service);
        return move_commands::run(moves, cmd, args)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}")));
    }
    match cmd {
        // Updates only exist in the app; show a plausible state for layout checks.
        "update_status" => {
            let available = std::env::var("DEV_FAKE_UPDATE").ok().map(|version| {
                this_is_giedrius_types::AvailableUpdate {
                    version,
                    notes: Some("Faster search and a calmer chart.".into()),
                    date: Some("2026-10-26".into()),
                }
            });
            serde_json::to_value(this_is_giedrius_types::UpdateStatus {
                current_version: "0.1.0".into(),
                token_set: available.is_some(),
                last_checked: Some("2026-10-26 21:00".into()),
                available,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
        }
        // The forecast model only exists in the app.
        "forecast_model_status" => {
            serde_json::to_value(this_is_giedrius_types::ForecastModelStatus {
                download_bytes: 1_322_900_097,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
        }
        // The secret store belongs to the app; here the Banks screen shows the
        // stored runs only and syncs are refused.
        "bank_sync_status" => ok(service.bank_sync_report(Default::default())),
        "sync_bank"
        | "renew_bank_consent"
        | "adopt_bank_consents"
        | "set_bank_credentials"
        | "forget_bank_credentials"
        | "bank_link_start"
        | "bank_link_finish"
        | "bank_link_confirm" => Err("Bank sync runs in the app only.".to_owned()),
        // The secret store and the mail server belong to the app: settings can
        // be edited here, but no password is stored and nothing is sent.
        "email_status" => ok(service.email_status(false)),
        "save_email_settings" => {
            let saved =
                commands::arg(args, "settings").and_then(|s| service.save_email_settings(s));
            ok(saved.and_then(|_| service.email_status(false)))
        }
        "set_smtp_password" | "forget_smtp_password" | "send_test_email" => {
            Err("Email runs in the app only.".to_owned())
        }
        _ => commands::run(service, &ASSISTANT, cmd, args)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Result<PathBuf, String> {
        Ok(PathBuf::from("/data/calendar.sqlite3"))
    }

    #[test]
    fn the_calendar_file_follows_the_ledger_copy() {
        let set = |p: &str| Some(PathBuf::from(p));
        assert_eq!(
            calendar_file(set("/c/cal.sqlite3"), set("/s/finance.sqlite3"), real),
            Ok(PathBuf::from("/c/cal.sqlite3"))
        );
        assert_eq!(
            calendar_file(None, set("/s/finance.sqlite3"), real),
            Ok(PathBuf::from("/s/calendar.sqlite3"))
        );
        assert_eq!(
            calendar_file(None, None, real),
            Ok(PathBuf::from("/data/calendar.sqlite3"))
        );
    }
}
