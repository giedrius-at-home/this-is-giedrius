//! Settings → Connections → Claude: the way in for an AI assistant. The server
//! answers it at `/mcp`, to read and to save, with a token made here and shown once.

use leptos::prelude::*;
use this_is_giedrius_types::McpAccess;

use super::ui::{Messages, Ops};
use crate::api::{NoArgs, in_app, load};
use crate::browser as js;
use crate::ds::patterns::{ACTION_BAR, HINT, LIST_STACK, MUTED, STATUS_NOTE, SUBPANEL};
use crate::ds::{Button, Card, CardTitle, Eyebrow, Heading, Size, Variant};

const CODE: &str = "break-all rounded-lg border border-line px-3 py-2 text-sm";

/// The line that adds this server to Claude Code.
fn add_command(address: &str, token: &str) -> String {
    format!(
        "claude mcp add --transport http --scope user giedrius {address} --header \"Authorization: Bearer {token}\""
    )
}

#[component]
pub fn AssistantCard() -> impl IntoView {
    let ops = Ops::new();
    let busy = ops.busy;
    let status = load::<McpAccess, _>("mcp_access", || NoArgs {});
    // What the last button answered, over what was loaded.
    let changed = RwSignal::new(None::<McpAccess>);
    let copied = RwSignal::new(false);
    let ask = move |cmd: &'static str| {
        ops.run(cmd, NoArgs {}, move |now: McpAccess| {
            copied.set(false);
            changed.set(Some(now));
        });
    };
    let body = move |access: McpAccess| {
        let set = access.token_set;
        let made = access.token.map(|token| {
            let command = add_command(&access.address, &token);
            let shown = command.clone();
            view! {
                <div class="grid gap-1" role="status">
                    <p class=HINT>"Run this once in a terminal on a computer with Tailscale. The token in it is shown only now."</p>
                    <code class=CODE>{shown}</code>
                    <div class=ACTION_BAR>
                        <Button
                            size=Size::Sm
                            on_click=Callback::new(move |_| {
                                js::copy_text(&command);
                                copied.set(true);
                            })
                        >
                            {move || if copied.get() { "Copied" } else { "Copy the command" }}
                        </Button>
                    </div>
                </div>
            }
        });
        view! {
            <div class=SUBPANEL>
                <p class=MUTED>
                    "Lets Claude answer questions from Money, Move, Learn and Calendar. It can read and save what the screens save (budgets, wishes, food, sessions, answers and the rest), but it cannot send anything, and your progress pictures, keys and settings are out of reach. What it reads to answer you is sent to Anthropic."
                </p>
                <p class=HINT>
                    {if set { "A token exists. A new one stops the old one working." } else { "No token yet: nothing can be read until you make one." }}
                </p>
                {made}
                <div class=ACTION_BAR>
                    <Button
                        size=Size::Sm
                        variant=Variant::Secondary
                        disabled=Signal::derive(move || busy.get())
                        on_click=Callback::new(move |_| ask("mcp_new_token"))
                    >
                        {if set { "Make a new token" } else { "Make a token" }}
                    </Button>
                    {set.then(|| view! {
                        <Button
                            size=Size::Sm
                            variant=Variant::Ghost
                            disabled=Signal::derive(move || busy.get())
                            on_click=Callback::new(move |_| ask("mcp_forget_token"))
                        >
                            "Stop access"
                        </Button>
                    })}
                </div>
            </div>
        }
    };
    view! {
        <Card>
            <Eyebrow level=Heading::P>"ASSISTANT"</Eyebrow>
            <CardTitle level=Heading::H2 class="mt-1">"Claude"</CardTitle>
            <div class=LIST_STACK>
                <Messages ops=ops />
            </div>
            {move || {
                if in_app() {
                    return view! {
                        <p class=STATUS_NOTE>"Set this up in the browser, at giedriusathome.com: the server answers Claude, not this Mac."</p>
                    }
                        .into_any();
                }
                match changed.get().map(Ok).or_else(|| status.data.get()) {
                    None => view! { <p class=STATUS_NOTE>"Loading…"</p> }.into_any(),
                    Some(Err(e)) => view! { <p class=STATUS_NOTE>{format!("Not available ({e}).")}</p> }.into_any(),
                    Some(Ok(access)) => body(access).into_any(),
                }
            }}
        </Card>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_names_the_address_and_carries_the_token() {
        assert_eq!(
            add_command("http://100.64.0.1:8443/mcp", "abc"),
            "claude mcp add --transport http --scope user giedrius http://100.64.0.1:8443/mcp --header \"Authorization: Bearer abc\""
        );
    }
}
