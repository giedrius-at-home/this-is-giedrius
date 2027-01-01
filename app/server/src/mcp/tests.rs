use std::cell::RefCell;

use serde_json::Map;

use super::tools::{Kind, Platform, READS, WRITES};
use super::*;

/// What the fake platform was asked.
type Asked = RefCell<Vec<(String, Value)>>;

fn post(headers: &[(&str, &str)], body: &Value) -> Request {
    let mut request = Request::with("POST", ROUTE, headers);
    request.body = body.to_string().into_bytes();
    request
}

fn with(request: &Request, command: &dyn Fn(&str, Value) -> Result<Value, String>) -> Reply {
    let now = "2026-12-16T21:30:00+01:00[Europe/Amsterdam]"
        .parse()
        .expect("a time");
    answer(request, &Platform { command, now })
}

/// The answer of a platform that has `data` behind every command.
fn ask(request: &Request, data: &Value, asked: &Asked) -> Reply {
    with(request, &|cmd, args| {
        asked.borrow_mut().push((cmd.to_owned(), args));
        Ok(data.clone())
    })
}

fn tool_call(name: &str, arguments: Value) -> Request {
    post(
        &[("mcp-protocol-version", "2025-11-25")],
        &json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": name, "arguments": arguments}}),
    )
}

/// The text of a tool's answer, and whether it is an error.
fn text(reply: &Reply) -> (String, bool) {
    let result = &reply.body.as_ref().expect("a body")["result"];
    (
        result["content"][0]["text"]
            .as_str()
            .expect("text")
            .to_owned(),
        result["isError"] == true,
    )
}

fn modern(method: &str, name: Option<&str>, version: &str) -> Request {
    let mut headers = vec![("mcp-protocol-version", version), ("mcp-method", method)];
    if let Some(name) = name {
        headers.push(("mcp-name", name));
    }
    post(
        &headers,
        &json!({"jsonrpc": "2.0", "id": "a", "method": method, "params": {
            "name": "money_wishes",
            "_meta": {VERSION_KEY: version, CAPABILITIES_KEY: {}},
        }}),
    )
}

fn code(reply: &Reply) -> i64 {
    reply.body.as_ref().expect("a body")["error"]["code"]
        .as_i64()
        .expect("a code")
}

#[test]
fn a_client_that_opens_with_initialize() {
    let asked = Asked::default();
    let hello = |version: &str| {
        let reply = ask(
            &post(
                &[],
                &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": version}}),
            ),
            &Value::Null,
            &asked,
        );
        assert_eq!(reply.status, OK);
        reply.body.expect("a body")["result"]["protocolVersion"].clone()
    };
    assert_eq!(hello("2025-06-18"), "2025-06-18");
    assert_eq!(hello("2024-11-05"), "2025-11-25");

    let initialized = post(
        &[],
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );
    let reply = ask(&initialized, &Value::Null, &asked);
    assert_eq!((reply.status, reply.body), ("202 Accepted", None));

    let list = post(
        &[("mcp-protocol-version", "2025-11-25")],
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    );
    let body = ask(&list, &Value::Null, &asked).body.expect("a body");
    assert_eq!(
        body["result"]["tools"].as_array().expect("tools").len(),
        tools::all().count()
    );
    assert!(body["result"].get("resultType").is_none());
    assert!(asked.borrow().is_empty(), "nothing was read for that");
}

#[test]
fn a_client_that_names_its_version_in_every_request() {
    let asked = Asked::default();
    let go = |request: &Request| ask(request, &json!({"a": 1}), &asked);

    let found = go(&modern("server/discover", None, MODERN));
    let result = &found.body.as_ref().expect("a body")["result"];
    assert_eq!(result["supportedVersions"][0], MODERN);
    assert_eq!(result["resultType"], "complete");

    let called = go(&modern("tools/call", Some("money_wishes"), MODERN));
    assert_eq!(text(&called), (r#"{"a":1}"#.to_owned(), false));
    // The same name, encoded as the transport allows.
    let encoded = "=?base64?bW9uZXlfd2lzaGVz?=";
    assert_eq!(go(&modern("tools/call", Some(encoded), MODERN)).status, OK);

    for wrong in [None, Some("move_body")] {
        let reply = go(&modern("tools/call", wrong, MODERN));
        assert_eq!((reply.status, code(&reply)), (BAD_REQUEST, HEADER_MISMATCH));
    }
    let future = go(&modern("tools/list", None, "2030-01-01"));
    assert_eq!(
        (future.status, code(&future)),
        (BAD_REQUEST, UNSUPPORTED_VERSION)
    );
    let unknown = go(&modern("prompts/list", None, MODERN));
    assert_eq!(
        (unknown.status, code(&unknown)),
        ("404 Not Found", METHOD_NOT_FOUND)
    );
    // The header without the `_meta` it must match.
    let bare = post(
        &[
            ("mcp-protocol-version", MODERN),
            ("mcp-method", "tools/list"),
        ],
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    );
    assert_eq!(code(&go(&bare)), INVALID_PARAMS);
}

#[test]
fn what_is_not_one_request_is_refused() {
    let asked = Asked::default();
    let get = Request::with("GET", ROUTE, &[]);
    assert_eq!(
        ask(&get, &Value::Null, &asked).status,
        "405 Method Not Allowed"
    );
    let mut junk = Request::with("POST", ROUTE, &[]);
    junk.body = b"{".to_vec();
    assert_eq!(code(&ask(&junk, &Value::Null, &asked)), PARSE_ERROR);
    let batch = post(
        &[],
        &json!([{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}]),
    );
    assert_eq!(code(&ask(&batch, &Value::Null, &asked)), INVALID_REQUEST);
}

/// Arguments enough for any tool to reach its command (the fake platform
/// takes anything).
fn enough() -> Value {
    json!({
        "id": "x", "month": "2026-11", "name": "Plank", "lesson": "l1", "spec": {},
        "request": {}, "plan": {}, "draft": {}, "settings": {}, "food": {}, "session": {},
        "scan": {}, "action": {}, "role": {}, "change": {}, "choice": {}, "details": {},
        "decisions": [], "items": [], "purchase": {}, "pick": "pick",
    })
}

/// The arguments of `tool` that `enough` has.
fn enough_for(tool: &tools::Tool) -> Value {
    let listed = tools::listed();
    let listed = listed
        .iter()
        .find(|t| t["name"] == tool.name)
        .expect("listed");
    let mut given = Map::new();
    for (name, value) in enough().as_object().expect("an object") {
        if listed["inputSchema"]["properties"].get(name).is_some() {
            given.insert(name.clone(), value.clone());
        }
    }
    Value::Object(given)
}

/// What each tool may do is what its kind says: a tool that reads reaches
/// only commands that read, one that writes only commands that write (and
/// reads). Nothing that sends or spends is within reach, and every command
/// on both lists is used.
#[test]
fn tools_reach_only_their_lists() {
    let mut used: Vec<String> = Vec::new();
    for tool in tools::all() {
        let asked = Asked::default();
        ask(&tool_call(tool.name, enough_for(tool)), &json!({}), &asked);
        for arguments in [json!({}), json!({"id": "x"}), json!({"month": "2026-11"})] {
            if tool.kind == Kind::Read {
                ask(&tool_call(tool.name, arguments), &json!({}), &asked);
            }
        }
        let asked = asked.into_inner();
        assert!(!asked.is_empty(), "{} reached nothing", tool.name);
        for (command, _) in asked {
            match tool.kind {
                Kind::Read => assert!(
                    READS.contains(&command.as_str()),
                    "{}: {command}",
                    tool.name
                ),
                Kind::Write | Kind::Delete => assert!(
                    WRITES.contains(&command.as_str()) || READS.contains(&command.as_str()),
                    "{}: {command}",
                    tool.name
                ),
            }
            used.push(command);
        }
    }
    used.sort();
    used.dedup();
    let mut both: Vec<String> = READS
        .iter()
        .chain(WRITES.iter())
        .map(|c| (*c).to_owned())
        .collect();
    both.sort();
    assert_eq!(used, both);
    for command in READS {
        for writes in [
            "save", "set", "delete", "new", "forget", "apply", "now", "log_", "photo",
        ] {
            assert!(
                !command.contains(writes) || command == "move_settings",
                "{command} looks like {writes}"
            );
        }
    }
    for command in WRITES {
        for never in [
            "key",
            "token",
            "password",
            "email",
            "push",
            "telegram",
            "brief",
            "photo",
            "bank",
            "csv",
            "settings_",
        ] {
            // A sync only fetches; linking a bank and its consent stay out.
            assert!(
                !command.contains(never) || command == "sync_bank",
                "{command} is not the assistant's"
            );
        }
    }
}

/// A read is never sent where a write is asked for, nor the other way.
#[test]
fn the_lists_keep_apart() {
    let fake = |_: &str, _: Value| Ok(Value::Null);
    let now = "2026-12-16T21:30:00+01:00[Europe/Amsterdam]"
        .parse()
        .expect("a time");
    let on = Platform {
        command: &fake,
        now,
    };
    assert!(on.read("save_wish", json!({})).is_err());
    assert!(on.write("dashboard", json!({})).is_err());
    assert!(on.write("set_mistral_key", json!({})).is_err());
    assert_eq!(on.write("drop_wish", json!({})), Ok(json!({"done": true})));
}

#[test]
fn a_write_goes_as_the_screens_send_it_with_today_filled_in() {
    let asked = Asked::default();
    let reply = ask(
        &tool_call(
            "money_record_wish_saved",
            json!({"wish_id": "w1", "saved": "120.50"}),
        ),
        &Value::Null,
        &asked,
    );
    assert_eq!(text(&reply), (r#"{"done":true}"#.to_owned(), false));
    ask(
        &tool_call("learn_answer", json!({"question": "q1", "correct": true})),
        &Value::Null,
        &asked,
    );
    ask(
        &tool_call(
            "learn_answer",
            json!({"question": "q1", "correct": false, "today": "2026-12-01"}),
        ),
        &Value::Null,
        &asked,
    );
    ask(
        &tool_call("move_save_scan", json!({"scan": {"date": "2026-12-01"}})),
        &Value::Null,
        &asked,
    );
    assert_eq!(
        asked.into_inner(),
        vec![
            (
                "record_wish_saved".to_owned(),
                json!({"wish_id": "w1", "saved": "120.50"})
            ),
            (
                "learn_answer".to_owned(),
                json!({"question": "q1", "correct": true, "today": "2026-12-16"})
            ),
            (
                "learn_answer".to_owned(),
                json!({"question": "q1", "correct": false, "today": "2026-12-01"})
            ),
            (
                "move_save_scan".to_owned(),
                json!({"scan": {"date": "2026-12-01"}, "sheet": null})
            ),
        ]
    );
}

/// Every `$ref` in a tool's schema names one of its `$defs`, and the client
/// is told which tools change something.
#[test]
fn schemas_are_whole_and_kinds_are_told() {
    fn refs(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(r)) = map.get("$ref") {
                    found.push(r.clone());
                }
                map.values().for_each(|v| refs(v, found));
            }
            Value::Array(items) => items.iter().for_each(|v| refs(v, found)),
            _ => {}
        }
    }
    for tool in tools::listed() {
        let name = tool["name"].as_str().expect("a name");
        let mut found = Vec::new();
        refs(&tool["inputSchema"], &mut found);
        for r in found {
            let def = r
                .strip_prefix("#/$defs/")
                .unwrap_or_else(|| panic!("{name}: {r}"));
            assert!(
                tool["inputSchema"]["$defs"].get(def).is_some(),
                "{name}: {r}"
            );
        }
        let found = tools::find(name).expect("found");
        assert_eq!(
            tool["annotations"]["readOnlyHint"],
            found.kind == Kind::Read,
            "{name}"
        );
        assert_eq!(
            tool["annotations"]["destructiveHint"],
            found.kind == Kind::Delete,
            "{name}"
        );
    }
    let wish = tools::listed()
        .into_iter()
        .find(|t| t["name"] == "money_save_wish")
        .expect("money_save_wish");
    let draft = &wish["inputSchema"]["$defs"]["WishDraft"]["properties"];
    for field in [
        "wish_id", "name", "amount", "currency", "due_on", "source", "event",
    ] {
        assert!(draft.get(field).is_some(), "WishDraft lacks {field}");
    }
}

#[test]
fn tool_lists_are_well_formed() {
    for (i, tool) in tools::listed().iter().enumerate() {
        let name = tool["name"].as_str().expect("a name");
        assert!(
            name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
            "{name}"
        );
        assert!(
            !tools::all().skip(i + 1).any(|t| t.name == name),
            "{name} twice"
        );
        for needed in tool["inputSchema"]["required"].as_array().expect("a list") {
            let needed = needed.as_str().expect("a name");
            assert!(
                tool["inputSchema"]["properties"].get(needed).is_some(),
                "{name}"
            );
        }
    }
}

#[test]
fn arguments_reach_the_commands_as_the_screens_send_them() {
    let asked = Asked::default();
    let sent = |name: &str, arguments: Value| {
        asked.borrow_mut().clear();
        let reply = ask(&tool_call(name, arguments), &json!({}), &asked);
        assert!(!text(&reply).1, "{:?}", reply.body);
        asked.borrow().clone()
    };
    let search = sent(
        "money_search_transactions",
        json!({"text": "albert", "min": 12.5, "from": "2026-11-01"}),
    );
    let query: this_is_giedrius_types::report::review::TransactionSearchQuery =
        serde_json::from_value(search[0].1["query"].clone()).expect("the command takes it");
    assert_eq!((query.q.as_str(), query.page_size), ("albert", 50));
    assert_eq!(query.min.map(|m| m.to_string()).as_deref(), Some("12.5"));

    // Every choice the analysis offers is one the plots take.
    let analysis = tools::listed()
        .into_iter()
        .find(|t| t["name"] == "money_analyse")
        .expect("listed");
    for field in ["measure", "by", "period", "split"] {
        let choices = &analysis["inputSchema"]["properties"][field]["enum"];
        for choice in choices.as_array().expect("choices") {
            let mut arguments = json!({"by": "day"});
            arguments[field] = choice.clone();
            let spec = sent("money_analyse", arguments)[0].1["spec"].clone();
            let spec: this_is_giedrius_types::plot::PlotSpec =
                serde_json::from_value(spec).expect("a spec");
            assert_eq!(spec.validate(), Ok(()), "{field} {choice}");
        }
    }
    let spec = &sent("money_analyse", json!({"from": "2026-01-01"}))[0].1["spec"];
    assert_eq!(
        spec["period"],
        json!({"between": {"from": "2026-01-01", "to": "2026-12-16"}})
    );

    assert_eq!(
        sent("move_day_so_far", json!({}))[0].1,
        json!({"date": "2026-12-16", "hour": 21})
    );
    assert_eq!(
        sent("money_month_closure", json!({"month": "2026-11"}))[0].1,
        json!({"month": "2026-11-01"})
    );
    let days = sent(
        "move_food_log",
        json!({"from": "2026-11-29", "to": "2026-12-01"}),
    );
    assert_eq!(days.len(), 3);
    assert_eq!(days[2].1, json!({"date": "2026-12-01"}));
}

#[test]
fn a_wrong_argument_is_said_and_never_dropped() {
    let asked = Asked::default();
    for (name, arguments, says) in [
        (
            "money_analyse",
            json!({"category": "Groceries"}),
            "categories",
        ),
        ("money_analyse", json!({"to": "2026-01-01"}), "from"),
        ("move_food_day", json!({"date": "yesterday"}), "YYYY-MM-DD"),
        ("money_month_closure", json!({}), "month is needed"),
        (
            "move_food_log",
            json!({"from": "2026-01-01", "to": "2026-03-01"}),
            "31 days",
        ),
        ("calendar_entries", json!([]), "an object"),
    ] {
        let (answer, is_error) = text(&ask(&tool_call(name, arguments), &json!({}), &asked));
        assert!(is_error && answer.contains(says), "{name}: {answer}");
    }
    assert!(asked.borrow().is_empty());
}

#[test]
fn a_long_answer_is_an_outline_and_its_lists_come_in_pages() {
    let row = "x".repeat(1000);
    let data = json!({"small": 3, "many/rows": vec![row; 200], "deep": {"one": [1, 2]}});
    let asked = Asked::default();
    let get = |arguments: Value| {
        let (answer, is_error) = text(&ask(&tool_call("money_overview", arguments), &data, &asked));
        assert!(!is_error, "{answer}");
        assert!(answer.len() < 61_000);
        serde_json::from_str::<Value>(&answer).expect("JSON")
    };
    let outline = get(json!({}));
    assert_eq!(outline["outline"]["small"], 3);
    let path = outline["outline"]["many/rows"]["path"].clone();
    assert_eq!(path, "/many~1rows");

    let (mut offset, mut seen) = (json!(0), 0);
    while !offset.is_null() {
        let page = get(json!({"path": path, "offset": offset}));
        assert_eq!(page["total"], 200);
        seen += page["items"].as_array().expect("items").len();
        offset = page["next_offset"].clone();
    }
    assert_eq!(seen, 200);

    assert_eq!(get(json!({"path": "/deep/one"})), json!([1, 2]));
    let (answer, is_error) = text(&ask(
        &tool_call("money_overview", json!({"path": "/nope"})),
        &data,
        &asked,
    ));
    assert!(is_error && answer.contains("/nope"));
}

/// One part that is off does not hide the others.
#[test]
fn status_answers_with_what_there_is() {
    let reply = with(&tool_call("platform_status", json!({})), &|cmd, _| {
        if cmd == "calendar_status" {
            Err("off".into())
        } else {
            Ok(json!({"transactions": 5}))
        }
    });
    let (answer, is_error) = text(&reply);
    assert!(!is_error);
    let answer: Value = serde_json::from_str(&answer).expect("JSON");
    assert_eq!(answer["now"], "2026-12-16 21:30 Wednesday");
    assert_eq!(answer["calendar"]["unavailable"], "off");
    assert_eq!(answer["money"]["transactions"], 5);
}
