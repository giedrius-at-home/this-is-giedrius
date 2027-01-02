/// Commands the UI may call; each needs an `allow-*` entry in a capability.
const COMMANDS: &[&str] = &[
    "dashboard",
    "day_summary",
    "avoidable_groups",
    "set_avoidable_group",
    "purchase_timing",
    "review",
    "search_transactions",
    "refresh",
    "save_budget_plan",
    "save_spending_group",
    "create_spending_group",
    "status",
    "update_status",
    "check_for_updates",
    "install_update",
    "set_release_token",
    "forget_release_token",
    "create_bill",
    "edit_bill",
    "archive_bill",
    "save_subscription_categories",
    "link_bill_payment",
    "decline_bill_match",
    "create_planned_payment",
    "archive_planned_payment",
    "tie_planned_payment",
    "closure",
    "closure_action",
    "wishes",
    "save_wish",
    "record_wish_saved",
    "drop_wish",
    "set_wish_must",
    "events",
    "plan_wish_as_event",
    "wish_back_from_event",
    "close_event",
    "keep_event",
    "link_calendar_event",
    "event_imports",
    "move_wish",
    "set_event_transaction",
    "mark_wish_bought",
    "start_wish",
    "save_wish_settings",
    "ui_layout",
    "save_ui_layout",
    "plot_query",
    "save_account_role",
    "save_keep_override",
    "unclassified_accounts",
    "manage_workspace",
    "banks",
    "preview_csv_import",
    "commit_csv_import",
    "preview_settings",
    "apply_settings",
    "rollback_settings",
    "personal_transactions",
    "save_personal_choice",
    "set_transaction_category",
    "review_decisions",
    "review_batch",
    "save_review_details",
    "audit_daily_review",
    "preview_consolidation",
    "apply_consolidation",
    "bank_sync_status",
    "sync_bank",
    "renew_bank_consent",
    "adopt_bank_consents",
    "set_bank_credentials",
    "forget_bank_credentials",
    "bank_link_start",
    "bank_link_finish",
    "bank_link_confirm",
    "reconcile_bank_account",
    "email_status",
    "save_email_settings",
    "set_smtp_password",
    "forget_smtp_password",
    "send_test_email",
    "forecast_model_status",
    "download_forecast_model",
    "ai_status",
    "save_ai_settings",
    "set_typesafe_key",
    "forget_typesafe_key",
    "set_mistral_key",
    "forget_mistral_key",
    "suggest_categories",
    "suggest_spending_group",
    "research_merchant",
];

// Learn's command names (`PLAIN`, `ASKS_A_MODEL`, `LAPTOP_ONLY`), from the
// one list the dispatcher answers.
include!("../../crates/learn-commands/src/names.rs");

/// Learn's commands, all of them.
fn learn() -> Vec<&'static str> {
    PLAIN
        .iter()
        .chain(ASKS_A_MODEL.iter())
        .chain(LAPTOP_ONLY.iter())
        .copied()
        .collect()
}

// Move's command names (`PLAIN`, `ASKS_A_MODEL`, `SERVER_ONLY`), in a
// module of their own: Learn's lists have some of the same names.
mod moves {
    include!("../../crates/move-commands/src/names.rs");
}

/// Move's commands, all of them: the server-only ones too, so that server
/// mode can forward them.
fn moves() -> Vec<&'static str> {
    moves::PLAIN
        .iter()
        .chain(moves::ASKS_A_MODEL.iter())
        .chain(moves::SERVER_ONLY.iter())
        .copied()
        .collect()
}

// Calendar's command names (`PLAIN`, `ASKS_THE_WEB`, `SERVER_ONLY`), in a
// module of their own, as Move's.
mod calendar {
    include!("../../crates/calendar-commands/src/names.rs");
}

/// Calendar's commands, all of them: the server-only ones too, so that
/// server mode can forward them.
fn calendar() -> Vec<&'static str> {
    calendar::PLAIN
        .iter()
        .chain(calendar::ASKS_THE_WEB.iter())
        .chain(calendar::SERVER_ONLY.iter())
        .copied()
        .collect()
}

/// The capability that lets the main window call one part's commands,
/// written from its names: `capabilities/<part>.json`. Rewritten only when
/// it changes, so it does not make the next build run again.
fn capability(part: &str, title: &str, source: &str, names: &[&str]) {
    let allows: Vec<String> = names
        .iter()
        .map(|n| format!("    \"allow-{}\"", n.replace('_', "-")))
        .collect();
    let json = format!(
        "{{\n  \"$schema\": \"../gen/schemas/desktop-schema.json\",\n  \"identifier\": \"{part}\",\n  \"description\": \"The main window may call {title}'s commands. Written by build.rs from {source}: do not edit.\",\n  \"windows\": [\n    \"main\"\n  ],\n  \"permissions\": [\n{}\n  ]\n}}\n",
        allows.join(",\n")
    );
    let path = format!("capabilities/{part}.json");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(json.as_str()) {
        std::fs::write(&path, json).expect("capability file");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=../../crates/learn-commands/src/names.rs");
    println!("cargo:rerun-if-changed=../../crates/move-commands/src/names.rs");
    println!("cargo:rerun-if-changed=../../crates/calendar-commands/src/names.rs");
    let learn = learn();
    capability(
        "learn",
        "Learn",
        "crates/learn-commands/src/names.rs",
        &learn,
    );
    let moves = moves();
    capability("move", "Move", "crates/move-commands/src/names.rs", &moves);
    let calendar = calendar();
    capability(
        "calendar",
        "Calendar",
        "crates/calendar-commands/src/names.rs",
        &calendar,
    );
    let commands: Vec<&'static str> = COMMANDS
        .iter()
        .copied()
        .chain(learn)
        .chain(moves)
        .chain(calendar)
        .collect();
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(Vec::leak(commands))),
    )
    .expect("failed to run tauri-build");
}
