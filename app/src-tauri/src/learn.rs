//! Learn in local mode: its commands answered here, against Learn's file
//! beside the ledger (`learn.sqlite3` in the app's data folder), with the
//! tutor on the model chosen in Settings and the tools that run a
//! milestone's check in the owner's own crate (`learn_commands::laptop`).
//! In server mode Learn is the server's, as every other command
//! (`remote.rs`), and nothing here runs.

use learn_commands::laptop::Local;
use serde_json::Value;
use tauri::Manager;
use tauri::ipc::{Invoke, InvokeBody};
use this_is_giedrius_ai::Assistant;
use this_is_giedrius_core::service::Service;

/// `cmd` is one of Learn's (`crates/learn-commands/src/names.rs`).
pub fn takes(cmd: &str) -> bool {
    learn_commands::is_learn(cmd)
}

/// Answer `invoke` from Learn's file. A model's answer and a run take a
/// while: the call runs on its own thread, never on the async runtime.
pub fn answer(local: &'static Local, invoke: Invoke) {
    let cmd = invoke.message.command().to_owned();
    let args = match invoke.message.payload() {
        InvokeBody::Json(value) => value.clone(),
        InvokeBody::Raw(_) => Value::Null,
    };
    let app = invoke.message.webview().app_handle().clone();
    let resolver = invoke.resolver;
    std::thread::spawn(move || {
        let result = local.answer_in_app(
            &cmd,
            args,
            &app.state::<Service>(),
            &app.state::<Assistant>(),
        );
        match crate::traced(&cmd, result) {
            Ok(value) => resolver.resolve(value),
            Err(error) => resolver.reject(error),
        }
    });
}
