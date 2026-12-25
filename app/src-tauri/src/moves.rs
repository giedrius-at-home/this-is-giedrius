//! Move in local mode: its commands answered here, against Move's file
//! beside the ledger (`move.sqlite3` in the app's data folder, with its
//! pictures in `move-photos/` and RIVM's tables in `food-tables/` beside
//! it), with the Mistral key saved in Settings and Money's own ledger for
//! the shops the owner pays at. The phone's health hook and the week on
//! Telegram need the server (`move_commands::SERVER_ONLY`): here they say
//! so. In server mode Move is the server's, as every other command
//! (`remote.rs`), and nothing here runs.

use std::time::Duration;

use serde_json::Value;
use tauri::ipc::{Invoke, InvokeBody};
use tauri::{AppHandle, Manager};
use this_is_giedrius_ai::Assistant;
use this_is_giedrius_core::service::Service;

/// Move's file, or why it could not be opened.
pub struct Local(Result<move_core::Service, String>);

impl Local {
    pub fn open() -> Self {
        Self(move_commands::db_path().and_then(|path| move_core::Service::open(&path)))
    }

    fn answer(&self, cmd: &str, args: Value, app: &AppHandle) -> Result<Value, String> {
        if move_commands::SERVER_ONLY.contains(&cmd) {
            return Err(
                "This needs the server: the phone's watch data and the week on Telegram go \
                 through it."
                    .to_owned(),
            );
        }
        let moves = self
            .0
            .as_ref()
            .map_err(|e| format!("Move's data could not be opened: {e}"))?;
        let finance = app.state::<Service>();
        move_commands::follow_events(moves, &finance);
        move_commands::Parts {
            moves,
            finance: &finance,
            assistant: &app.state::<Assistant>(),
        }
        .run(cmd, args)
        .unwrap_or_else(|| Err(format!("unknown command {cmd}")))
    }
}

/// `cmd` is one of Move's (`crates/move-commands/src/names.rs`). Money's
/// `move_wish` is not.
pub fn takes(cmd: &str) -> bool {
    move_commands::is_move(cmd)
}

/// Answer `invoke` from Move's file. Mistral and Open Food Facts take a
/// while: the call runs on its own thread, never on the async runtime.
pub fn answer(local: &'static Local, invoke: Invoke) {
    let cmd = invoke.message.command().to_owned();
    let args = match invoke.message.payload() {
        InvokeBody::Json(value) => value.clone(),
        InvokeBody::Raw(_) => Value::Null,
    };
    let app = invoke.message.webview().app_handle().clone();
    let resolver = invoke.resolver;
    std::thread::spawn(
        move || match crate::traced(&cmd, local.answer(&cmd, args, &app)) {
            Ok(value) => resolver.resolve(value),
            Err(error) => resolver.reject(error),
        },
    );
}

/// The waiting work, as the server does it: the food tables read when new
/// or changed, and (with a Mistral key) the foods named in English and
/// their products found, every [`move_commands::MATCH_EVERY`].
pub fn schedule(local: &'static Local, app: AppHandle) {
    let Ok(moves) = &local.0 else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            move_commands::Parts {
                moves,
                finance: &app.state::<Service>(),
                assistant: &app.state::<Assistant>(),
            }
            .tick();
            std::thread::sleep(move_commands::MATCH_EVERY);
        }
    });
}
