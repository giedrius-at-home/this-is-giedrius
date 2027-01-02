//! Calendar in local mode: its plain commands answered here, against
//! Calendar's file beside the ledger (`calendar.sqlite3` in the app's data
//! folder). The Google secrets, the sign-in and the sync are the server's
//! (`calendar_commands::SERVER_ONLY`): here they say so. In server mode
//! Calendar is the server's, as every other command (`remote.rs`), and
//! nothing here runs.

use std::sync::Arc;

use serde_json::Value;
use tauri::ipc::{Invoke, InvokeBody};

/// Calendar's file, or why it could not be opened.
pub struct Local(Result<Arc<calendar_core::Service>, String>);

impl Local {
    pub fn open() -> Self {
        Self(
            calendar_commands::db_path()
                .and_then(|path| calendar_core::Service::open(&path))
                .map(Arc::new),
        )
    }

    /// Calendar's file for Money's Service, which matches its events with
    /// the entries; `None` when it could not be opened.
    pub fn shared(&self) -> Option<Arc<calendar_core::Service>> {
        self.0.as_ref().ok().cloned()
    }

    fn answer(&self, cmd: &str, args: Value) -> Result<Value, String> {
        if calendar_commands::SERVER_ONLY.contains(&cmd) {
            return Err(calendar_commands::NEEDS_SERVER.to_owned());
        }
        let calendar = self
            .0
            .as_ref()
            .map_err(|e| format!("Calendar's data could not be opened: {e}"))?;
        let today = jiff::Zoned::now().date().to_string();
        calendar_commands::run(calendar, cmd, args, &today)
            .unwrap_or_else(|| Err(format!("unknown command {cmd}")))
    }
}

/// `cmd` is one of Calendar's (`crates/calendar-commands/src/names.rs`).
pub fn takes(cmd: &str) -> bool {
    calendar_commands::is_calendar(cmd)
}

/// Answer `invoke` from Calendar's file. The plain commands read it, or
/// save a short note, quickly: no thread of their own. The weather comes
/// from the web, so it has one.
pub fn answer(local: &'static Local, invoke: Invoke) {
    let cmd = invoke.message.command().to_owned();
    let args = match invoke.message.payload() {
        InvokeBody::Json(value) => value.clone(),
        InvokeBody::Raw(_) => Value::Null,
    };
    let resolver = invoke.resolver;
    let slow = calendar_commands::ASKS_THE_WEB.contains(&cmd.as_str());
    let work = move || match crate::traced(&cmd, local.answer(&cmd, args)) {
        Ok(value) => resolver.resolve(value),
        Err(error) => resolver.reject(error),
    };
    if slow {
        std::thread::spawn(work);
    } else {
        work();
    }
}
