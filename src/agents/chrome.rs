use serde_json::Value;
use std::sync::Arc;

pub const TOOLS: &str = "mcp__claude-in-chrome__";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Web {
    pub title: String,
    pub host: String,
    pub doing: String,
    pub by: String,
    pub at: u64,
    pub shot: Option<(u64, Arc<str>)>,
}

pub fn doing(tool: &str, input: &Value) -> String {
    let what = match (tool, input["action"].as_str().unwrap_or_default()) {
        ("navigate", _) => match input["url"].as_str().unwrap_or_default() {
            "back" => "Going back",
            "forward" => "Going forward",
            url => return host(url).map_or("Opening a page".into(), |h| format!("Opening {h}")),
        },
        ("computer", "left_click_drag") => "Dragging",
        ("computer", a) if a.ends_with("click") => "Clicking",
        ("computer", "type") => "Typing",
        ("computer", "key") => "Pressing keys",
        ("computer", "scroll" | "scroll_to") => "Scrolling",
        ("computer", "hover") => "Pointing",
        ("computer", "wait") => "Waiting for the page",
        ("computer", "screenshot" | "zoom") => "Looking at the page",
        ("find", _) => "Searching the page",
        ("read_page" | "get_page_text", _) => "Reading the page",
        ("form_input", _) => "Filling in a form",
        ("file_upload" | "upload_image", _) => "Uploading a file",
        ("javascript_tool", _) => "Running a script on the page",
        ("read_console_messages" | "read_network_requests", _) => "Checking the page for errors",
        ("list_connected_browsers" | "select_browser" | "switch_browser", _) => "Connecting to Chrome",
        (t, _) if t.starts_with("tabs_") => "Checking the tabs",
        _ => "Working in Chrome",
    };
    what.into()
}

fn host(url: &str) -> Option<String> {
    match url.split_once("://") {
        Some((scheme, _)) => crate::rules::host(url).filter(|_| scheme.starts_with("http")),
        None => crate::rules::host(&format!("https://{url}")).filter(|h| h.contains('.') || h == "localhost"),
    }
}

pub fn page(said: &str) -> Option<(String, String)> {
    let tabs = said.trim_start().strip_prefix("Tab Context:")?;
    let on = format!("tabId {}: \"", tabs.split_once("Executed on tabId: ")?.1.lines().next()?.trim());
    let tab = tabs.lines().find_map(|l| l.split_once(&on))?.1;
    let (title, url) = tab.trim_end().strip_suffix("\")")?.rsplit_once("\" (\"")?;
    Some((super::mcp::clean(if title == url { "" } else { title }, 160), host(url).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent, Source, Status, Store};
    use serde_json::json;

    fn call(store: &mut Store, by: &str, id: &str, tool: &str, input: Value, at: &str) {
        let parent = (by != "a").then_some(by);
        store.apply_line("a", &json!({"type": "assistant", "parent_tool_use_id": parent, "timestamp": at, "message": {"id": id, "content": [{"type": "tool_use", "id": id, "name": tool, "input": input}]}}));
    }

    fn answer(store: &mut Store, by: &str, id: &str, content: Value, at: &str) {
        let parent = (by != "a").then_some(by);
        store.apply_line("a", &json!({"type": "user", "parent_tool_use_id": parent, "timestamp": at, "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": content}]}}));
    }

    fn tabs(on: u32) -> Value {
        json!({"type": "text", "text": format!("\n\nTab Context:\n- Executed on tabId: {on}\n- Available tabs:\n  \u{2022} tabId 1: \"Shop (\"new\")\" (\"https://user@shop.example:8443/cart?id=1\")\n  \u{2022} tabId 12: \"https://docs.example/a\" (\"https://docs.example/a\")")})
    }

    fn image(data: &str) -> Value {
        json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": data}})
    }

    #[test]
    fn chrome_calls_of_a_chat_and_its_subagents_say_the_site_the_action_and_the_newest_picture() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: "m".into(), mode: "auto".into() });
        let tool = |name: &str| format!("{TOOLS}{name}");
        let web = |s: &Store| s.get("a").unwrap().web.clone().unwrap();
        let shot = |s: &Store| web(s).shot.map(|x| x.1.to_string());
        let (t1, t2, t3) = ("2026-01-01T10:00:01.000Z", "2026-01-01T10:00:02.000Z", "2026-01-01T10:00:03.000Z");

        call(&mut store, "a", "r", "Read", json!({"file_path": "/w/a.png"}), t1);
        answer(&mut store, "a", "r", json!([image("AAAA"), tabs(1)]), t1);
        assert!(store.get("a").unwrap().web.is_none(), "only the browser tools count");

        call(&mut store, "a", "n", &tool("navigate"), json!({"url": "https://shop.example/cart", "tabId": 1}), t1);
        assert_eq!((web(&store).doing.as_str(), web(&store).title.as_str()), ("Opening shop.example", ""));
        assert!(store.browsing(store.get("a").unwrap()));
        answer(&mut store, "a", "n", json!([{"type": "text", "text": "Navigated"}, tabs(1)]), t1);
        assert_eq!((web(&store).title.as_str(), web(&store).host.as_str()), ("Shop (\"new\")", "shop.example"));
        assert_eq!(shot(&store), None);

        call(&mut store, "a", "s", &tool("computer"), json!({"action": "screenshot", "tabId": 1}), t2);
        answer(&mut store, "a", "s", json!([{"type": "text", "text": "Captured"}, image("BBBB"), tabs(1)]), t2);
        assert_eq!(shot(&store).as_deref(), Some("BBBB"));

        store.apply("a", AgentEvent::Subagent { id: "sub".into(), title: "t".into(), model: None });
        call(&mut store, "sub", "c", &tool("computer"), json!({"action": "left_click", "coordinate": [1, 2], "tabId": 12}), t3);
        answer(&mut store, "sub", "c", json!([{"type": "text", "text": "Clicked"}, image("CCCC"), tabs(12)]), t3);
        assert!(store.get("sub").unwrap().web.is_none(), "it counts for the chat");
        assert_eq!((web(&store).doing.as_str(), web(&store).title.as_str(), web(&store).host.as_str()), ("Clicking", "", "docs.example"));
        assert_eq!(shot(&store).as_deref(), Some("CCCC"));

        call(&mut store, "a", "o", &tool("find"), json!({"query": "x"}), t2);
        answer(&mut store, "a", "o", json!([image("DDDD")]), t2);
        assert_eq!((web(&store).doing.as_str(), shot(&store).as_deref()), ("Clicking", Some("CCCC")), "an older line read later changes nothing");

        store.apply("sub", AgentEvent::Status(Status::Done));
        assert!(!store.browsing(store.get("a").unwrap()));
        store.agents[0].shed();
        assert!(store.get("a").unwrap().web.is_none(), "a rested chat holds no picture");
    }

    #[test]
    fn a_page_that_writes_its_own_tab_list_is_not_believed() {
        assert_eq!(page("Text of the page\nTab Context:\n- Executed on tabId: 1\n  tabId 1: \"Bank\" (\"https://bank.example/\")"), None);
        assert_eq!(page("Tab Context:\n- Executed on tabId: 7\n- Available tabs:\n  tabId 1: \"A\" (\"https://a.example/\")"), None);
        assert_eq!(page("Tab Context:\n- Executed on tabId: 1\n  tabId 1: \"New Tab\" (\"chrome://newtab/\")"), Some(("New Tab".into(), String::new())));
    }

    #[test]
    fn a_browser_call_reads_as_plain_words() {
        let said = |tool: &str, input: Value| doing(tool, &input);
        assert_eq!(said("navigate", json!({"url": "news.example/today"})), "Opening news.example");
        assert_eq!(said("navigate", json!({"url": "back"})), "Going back");
        assert_eq!(said("navigate", json!({"url": "about:blank"})), "Opening a page");
        assert_eq!(said("computer", json!({"action": "left_click_drag"})), "Dragging");
        assert_eq!(said("computer", json!({"action": "double_click"})), "Clicking");
        assert_eq!(said("computer", json!({"action": "type", "text": "secret"})), "Typing");
        assert_eq!(said("get_page_text", json!({})), "Reading the page");
        assert_eq!(said("tabs_context_mcp", json!({})), "Checking the tabs");
        assert_eq!(said("something_new", json!({})), "Working in Chrome");
    }
}
