use super::anim::{bezier, covered, stretched, Glide, Rubber, BASE, EASE, FAST, SLOW};
use super::ask::{self, Asked, Step};
use super::chrome_view;
use super::draft::{self, Draft, Outside};
use super::editor::{self, FileView};
use super::inspect::{self, Tip};
use super::{run_box, term_view};
use super::{ACTION_FILL, CLOSE_HOVER, DIM, Font, HOVER, KEY_HOVER, Key, LINE, Menu, PALETTE, RED, Rect, SELECTED, Scroll, TEXT, Ui, veil, blend, ease, CONTENT_W, ROUND, ROUND_CARD, ROUND_TIP, ROW, ROW_HEAD, ROW_LIST, S12, S16, S24, S32, S4, S8};
use accesskit::Role;
use crate::agents::diff::{self, Hunk};
use crate::agents::git::{self, Cache, Ci, DiffSource, Files, Refs};
use crate::agents::{Agent, Permission, Source, Status, Store, Touched, Usage, Window};
use crate::config::{Config, HOTKEYS, WORK_MODES};
use crate::platform::TrayEvent;
use crate::agents::acp::PROVIDERS;
use crate::agents::compact;
use crate::agents::limits::Limits;
use crate::agents::search;
use crate::agents::undo::Fate;
use std::borrow::Cow;
use std::collections::BTreeMap;
use crate::scene::live::{family_rgb, model_rgb};
use glam::Vec2;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use winit::keyboard::NamedKey;

#[path = "memory_card.rs"]
mod memory_card;
#[path = "skills_card.rs"]
mod skills;
#[path = "help_card.rs"]
mod help;
#[path = "import_card.rs"]
mod import_card;
#[path = "devices_card.rs"]
mod devices_card;
#[path = "dashboard_card.rs"]
pub mod dashboard;
#[path = "projects_card.rs"]
pub mod projects;
#[path = "role_menu.rs"]
mod role_menu;
#[path = "context_card.rs"]
mod context_card;
#[path = "files_card.rs"]
mod files_card;
#[path = "peek.rs"]
mod peek;
#[path = "context_tab.rs"]
mod context_tab;
#[path = "workflows_card.rs"]
mod workflows_card;
#[path = "share_row.rs"]
mod share_row;
#[path = "local_rows.rs"]
mod local_rows;
#[path = "remote_rows.rs"]
mod remote_rows;
#[path = "standard_rows.rs"]
mod standard_rows;
#[path = "voice_rows.rs"]
mod voice_rows;
#[path = "handoff_ui.rs"]
mod handoff_ui;
#[path = "rules_card.rs"]
mod rules_card;
#[path = "leave_card.rs"]
mod leave_card;
#[path = "artifacts_card.rs"]
mod artifacts_card;
#[path = "library_card.rs"]
mod library_card;
#[path = "system_card.rs"]
mod system_card;
#[path = "cloud_card.rs"]
mod cloud_card;
#[path = "source_card.rs"]
pub mod source_card;
#[path = "worktrees_card.rs"]
mod worktrees_card;

type Choices = [(&'static str, &'static str)];
const CLAUDE_MODELS: &Choices = &crate::config::CLAUDE_MODELS;
static MODEL_LIST: std::sync::RwLock<&'static Choices> = std::sync::RwLock::new(CLAUDE_MODELS);

fn models() -> &'static Choices {
    *MODEL_LIST.read().unwrap()
}

static PLAN: std::sync::RwLock<(Option<String>, Option<String>)> = std::sync::RwLock::new((None, None));

/// The signed-in Claude and Codex plans, which lock the models they lack; true when either changed.
pub fn set_plan(claude: Option<String>, codex: Option<String>) -> bool {
    let mut kept = PLAN.write().unwrap();
    let plan = (claude, codex);
    *kept != plan && {
        *kept = plan;
        true
    }
}

/// Why the plan cannot use `model`, or None when it can or the plan is not known.
pub fn locked(model: &str) -> Option<String> {
    let kept = PLAN.read().unwrap();
    let (plan, whose) = match crate::agents::acp::provider(model) {
        None if crate::local::is(model) => return None,
        Some(_) if crate::make::is(model) => return crate::make::plan_lacks(kept.1.as_deref(), model).then(|| "Not on your ChatGPT Free plan".into()),
        None => (kept.0.as_deref()?, "Claude"),
        Some((p, _)) if p.id == "codex" => (kept.1.as_deref()?, "ChatGPT"),
        Some(_) => return None,
    };
    (!crate::config::plan_allows(Some(plan), model)).then(|| format!("Not on your {whose} {} plan", crate::config::plan_name(plan)))
}

pub fn set_models(list: Vec<(String, String)>) {
    if list.iter().map(|m| (m.0.as_str(), m.1.as_str())).eq(models().iter().copied()) {
        return;
    }
    let kept: Vec<(&'static str, &'static str)> = list.into_iter().map(|(name, id)| (&*name.leak(), &*id.leak())).collect();
    *MODEL_LIST.write().unwrap() = kept.leak();
}
const EFFORTS: &Choices = &[("Low", "low"), ("Medium", "medium"), ("High", "high"), ("Extra high", "xhigh"), ("Max", "max")];
const MODES: &Choices = &[("Auto", "auto"), ("Manual", "manual"), ("Accept edits", "acceptEdits"), ("Plan", "plan")];
const TYPED_PER_SECOND: f32 = 45.0;
const FOLDER_ICON: &str = "\u{E8B7}";
const GEAR: &str = "\u{E713}";
const EXPORT: &str = "\u{E896}";
pub(super) const IMAGE: &str = "\u{EB9F}";
const MIC: &str = "\u{E720}";
const COMPOSE: &str = "\u{E70F}";
const ACTIVITY: &str = "\u{E9D9}";
pub(crate) const CLOCK: &str = "\u{E823}";
pub const CLOUD: &str = "\u{E753}";
const LOGIN: &str = "\u{E77B}";
const MORE: &str = "\u{E712}";
const MENU: &str = "\u{E700}";
const PLUG: &str = "\u{E71B}";
const RING: &str = "\u{EA3A}";
const CHART: &str = "\u{E9D2}";
const DOT: &str = "\u{EA3B}";
const CLAUDE_CONNECTORS: &str = "https://claude.ai/customize/connectors";
const REGISTRY: &str = "https://registry.modelcontextprotocol.io/v0/servers?limit=20&version=latest&search=";
/// Remote servers whose URL and add command were checked against their own docs: name, what it reaches, URL, extra flags, a page to open instead of adding.
const KNOWN: [(&str, &str, &str, &[&str], Option<&str>); 8] = [
    ("GitHub", "Needs a personal access token: see GitHub's guide", "https://api.githubcopilot.com/mcp", &[], Some("https://github.com/github/github-mcp-server/blob/main/docs/installation-guides/install-claude.md")),
    ("Slack", "Channels, messages and search", "https://mcp.slack.com/mcp", &["--client-id", "1601185624273.8899143856786", "--callback-port", "3118"], None),
    ("Notion", "Pages and databases", "https://mcp.notion.com/mcp", &[], None),
    ("Linear", "Issues, projects and cycles", "https://mcp.linear.app/mcp", &[], None),
    ("Sentry", "Errors and performance issues", "https://mcp.sentry.dev/mcp", &[], None),
    ("Gmail", "Turned on at claude.ai", "https://gmailmcp.googleapis.com/mcp/v1", &[], Some(CLAUDE_CONNECTORS)),
    ("Google Drive", "Turned on at claude.ai", "https://drivemcp.googleapis.com/mcp/v1", &[], Some(CLAUDE_CONNECTORS)),
    ("Google Calendar", "Turned on at claude.ai", "https://calendarmcp.googleapis.com/mcp/v1", &[], Some(CLAUDE_CONNECTORS)),
];
const FIX_CI: &str = "CI is failing on this branch's pull request. Run `gh pr checks`, read the failing logs with `gh run view --log-failed`, fix the cause, check it locally where you can, then commit and push the fix.";
const COMMIT: &str = "Commit all current changes with a short, clear commit message. Do not push.";
const NEW_BRANCH: &str = "Create and switch to a new git branch with a short descriptive name for this work, keeping the current changes.";
const CREATE_PR: &str = "Push this branch and open a pull request with `gh pr create`, with a short title and a summary of the changes.";
const MODE_ICONS: [&str; 5] = [BOLT, PERSIST, LEAF, super::FEATHER, BRANCH];
const ULTRA_TIP: &str = "For very large or complex tasks. Uses many agents and far more tokens. Works best in a project's coordinator (Alt+L), which can run the work as threads you can review.";
pub const ULTRA_WARN: &str = "Ultracode uses many agents and many more tokens";
pub const AUTO_ULTRA: &str = "This task looks large, so it runs in ultracode: many agents and many more tokens";

pub fn mode_icon(mode: &str) -> &'static str {
    crate::config::WORK_MODES.iter().position(|m| m.1 == mode).map_or("", |i| MODE_ICONS[i])
}
const PERSIST: &str = "\u{E895}";
const LEAF: &str = "\u{E8BE}";
const NEEDS: &str = "\u{EA8F}";
const FEEDBACK: &str = "\u{ED15}";
pub(super) const CROSS: &str = "\u{E711}";
pub(super) const STOP_ICON: &str = "\u{E71A}";
const RECHECK_SECS: f32 = 3.0;
const NOTICE_SECS: f32 = 3.0;
const NOTICE_FADE: f32 = 0.4;
const PROMPTS: usize = 100;
const DRAFT_SECS: f32 = 1.0;
const TURNED: usize = 16;
const FILES: usize = 20_000;
const MENU_FILES: usize = 40;
const SHELL_CHARS: usize = 8_000;
const FIND: &str = "\u{E721}";
const REFS_EVERY: Duration = Duration::from_secs(30);
const MAX_WARNING: &str = "\u{E7BA}";
const MAX_TIP: &str = "Max effort can take longer and use up to 3.5x the tokens of Medium";
const EDITING: [&str; 5] = ["Ctrl+A", "Ctrl+C", "Ctrl+R", "Ctrl+V", "Ctrl+X"];
#[cfg(windows)]
const TOGGLES: [(&str, TrayEvent); 37] = [
    ("Reduce motion", TrayEvent::ReduceMotion),
    ("Frame rate", TrayEvent::FrameRate),
    ("Notifications", TrayEvent::Notifications),
    ("Permission requests", TrayEvent::AlertPermission),
    ("Questions", TrayEvent::AlertQuestion),
    ("Plans ready for review", TrayEvent::AlertPlan),
    ("Finished chats", TrayEvent::AlertFinished),
    ("Chats stopped by an error", TrayEvent::AlertFailed),
    ("Usage alerts at 60%, 75% and 90%", TrayEvent::UsageAlerts),
    ("Usage limit reached or reset", TrayEvent::AlertLimit),
    ("Nova updates", TrayEvent::AlertUpdates),
    ("Nova still running in the tray, the first time you close it", TrayEvent::AlertRunning),
    ("Notifications from subagents", TrayEvent::AlertSubagents),
    ("Notifications from agents you did not start", TrayEvent::AlertScripted),
    ("Alert sound", TrayEvent::AlertSound),
    ("Hold notifications while an app is full screen", TrayEvent::QuietFullscreen),
    ("Quiet hours", TrayEvent::QuietHours),
    ("Hover tooltips", TrayEvent::HoverTips),
    ("Empty scene hint", TrayEvent::EmptyHint),
    ("Cursor trail", TrayEvent::CursorTrail),
    ("Bend space under the pointer", TrayEvent::BendSpace),
    ("Bend strands under the pointer", TrayEvent::BendStrands),
    ("Blinking stars", TrayEvent::BlinkingStars),
    ("Star density", TrayEvent::StarDensity),
    ("Usage numbers on the bar", TrayEvent::UsageNumbers),
    ("Provider letters on the bar", TrayEvent::UsageLetters),
    ("Auto update", TrayEvent::AutoUpdate),
    ("Install updates automatically", TrayEvent::InstallUpdates),
    ("Launch at login", TrayEvent::Login),
    ("Vim keys in the message box", TrayEvent::VimKeys),
    ("Tool calls in the Messages tab", TrayEvent::ToolsInMessages),
    ("Open a new chat's card when you send it", TrayEvent::OpenOnSend),
    ("Open web links in Nova's preview", TrayEvent::LinksInPreview),
    ("Keep the PC awake while agents work", TrayEvent::KeepAwake),
    ("Console layout", TrayEvent::Console),
    ("Theme", TrayEvent::Theme),
    ("Zoom", TrayEvent::Zoom),
];
// no Launch at login: it starts Nova in the tray, which only Windows has
#[cfg(unix)]
const TOGGLES: [(&str, TrayEvent); 32] = [
    ("Reduce motion", TrayEvent::ReduceMotion),
    ("Frame rate", TrayEvent::FrameRate),
    ("Notifications", TrayEvent::Notifications),
    ("Permission requests", TrayEvent::AlertPermission),
    ("Questions", TrayEvent::AlertQuestion),
    ("Plans ready for review", TrayEvent::AlertPlan),
    ("Finished chats", TrayEvent::AlertFinished),
    ("Chats stopped by an error", TrayEvent::AlertFailed),
    ("Usage alerts at 60%, 75% and 90%", TrayEvent::UsageAlerts),
    ("Usage limit reached or reset", TrayEvent::AlertLimit),
    ("Nova updates", TrayEvent::AlertUpdates),
    ("Notifications from subagents", TrayEvent::AlertSubagents),
    ("Notifications from agents you did not start", TrayEvent::AlertScripted),
    ("Alert sound", TrayEvent::AlertSound),
    ("Quiet hours", TrayEvent::QuietHours),
    ("Hover tooltips", TrayEvent::HoverTips),
    ("Empty scene hint", TrayEvent::EmptyHint),
    ("Cursor trail", TrayEvent::CursorTrail),
    ("Bend space under the pointer", TrayEvent::BendSpace),
    ("Bend strands under the pointer", TrayEvent::BendStrands),
    ("Blinking stars", TrayEvent::BlinkingStars),
    ("Star density", TrayEvent::StarDensity),
    ("Usage numbers on the bar", TrayEvent::UsageNumbers),
    ("Provider letters on the bar", TrayEvent::UsageLetters),
    ("Auto update", TrayEvent::AutoUpdate),
    ("Vim keys in the message box", TrayEvent::VimKeys),
    ("Tool calls in the Messages tab", TrayEvent::ToolsInMessages),
    ("Open a new chat's card when you send it", TrayEvent::OpenOnSend),
    ("Keep the computer awake while agents work", TrayEvent::KeepAwake),
    ("Console layout", TrayEvent::Console),
    ("Theme", TrayEvent::Theme),
    ("Zoom", TrayEvent::Zoom),
];
const LAUNCH: [(&str, &str); 20] = [
    ("Thinking lines", "New agents show a summary of their thinking in the chat"),
    ("Worktree per session", "New agents in a git folder work in their own git worktree"),
    ("1M context on Sonnet", "Sonnet agents start with the 1M token context window"),
    ("Run missed schedules", "A scheduled prompt whose time passed while Nova was closed runs once when Nova opens"),
    ("Claude in Chrome", "New agents can use Chrome or Edge through the Claude in Chrome extension; off keeps it off even when /chrome turned it on"),
    ("Auto-fix CI", "New chats send a fix prompt when their pull request's checks fail, up to 3 times"),
    ("Auto-merge when green", "New chats merge their pull request with gh once checks pass and reviews allow it"),
    ("Auto-send review comments", "New chats get new review comments on their pull request as they arrive"),
    ("Merge method", "How auto-merge merges a pull request"),
    ("Next prompt suggestions", "After each turn Claude Code guesses your next message and it shows dimmed in the empty message box; Tab or Right takes it. Claude Code spends a few tokens on each guess"),
    ("Chats can call other chats", "New chats get tools to start up to 20 chats on any account, provider or model, message them and read their replies, and are told when one finishes, fails or needs you; a called chat cannot call further. A project's coordinator always has them. Chats already running keep what they started with"),
    ("Shared memory for a chat and its subagents", "New chats write their goal, decisions, facts, failed attempts, tests and blockers to .nova/context in their folder, with tools to search them, and share them with their subagents and with chats that carry them on. A chat that starts a subagent gets a Context tab. Applies to new chats"),
    ("One instructions file for every CLI (NOVA.md)", "Memory shows NOVA.md: one file Nova copies into CLAUDE.md, AGENTS.md, GEMINI.md and every other CLI's own file when you save it. Off leaves those files as they are"),
    ("Share MCP servers and skills with every CLI", "The Connectors and Skills cards get a Share chip that copies a user server or skill into each provider CLI that is on, and takes it back. Off reads and writes nothing; what was shared stays"),
    ("Continue a chat when its usage limit resets", "A chat that stopped on a usage limit is told to carry on about a minute after the limit resets, if it is still open in this run of Nova and has not moved to another provider. Off leaves it waiting for you"),
    ("Compact at 40% of a 1M context", "Older messages are summed up once a chat is about 40% full (400K tokens in Claude Code), so long chats cost less; it can lose details. Codex, Grok and Antigravity are told at launch, and opencode, Copilot and Kiro get a compact command after a turn. Gemini and Qwen keep a limit you set yourself. Off lets Claude chats fill the whole window and leaves every other CLI to its own limit. Applies to new and resumed chats"),
    ("Claude Artifacts", "Claude can publish pages to claude.ai, private to you, and asks first. The tools add about 13K tokens to each chat and need a paid Claude plan. Applies to new and resumed Claude chats"),
    ("Computer use", "New chats get tools to see your main screen and to click, type, press keys and scroll in your apps, and ask before each kind of action. Press Esc twice anywhere to stop them. Rules such as Computer(app:chrome) set what they may touch. Off stops every chat at once. Windows only"),
    ("Plan timeline", "New Claude chats write a plan for any task of more than two steps and keep it current, and the chat shows it as a row of dots above its stats. Off leaves it to the agent; one that keeps a todo list on its own still shows it"),
    ("Time estimates", "The agent now and then says how much working time it still needs, and the chat shows it after the time of its last message, like ~25m left. A chat that started others adds what they still need. Applies to new and resumed chats"),
];
const AUTO_ULTRA_ROW: [&str; 2] = ["Auto ultracode", "A new chat whose task looks large, such as an audit, a migration or a prompt of many pages, starts in ultracode, and a notice says so. Only when no other mode is on"];
const NUMBERS: [[&str; 2]; 10] = [
    ["Finished strands fade after", "Type minutes; 0 means never"],
    ["Most strands in the scene", "Type a number; 0 means no limit"],
    ["Most turns for one message", "New agents stop after this many turns; 0 means no limit"],
    ["Spend cap for each agent", "New agents stop after spending this many dollars; 0 means no cap"],
    ["Added to the system prompt", "Text every new agent gets after Claude Code's own instructions"],
    ["Quiet hours", "Notifications wait during these hours, then arrive as one. Type them like 22-7 or 22:30-07:00; nothing turns them off"],
    ["Run size", "The most agents an ultracode chat runs at once; 0 leaves only Nova's limit of 20 chats"],
    ["Zoom", "The size of everything in the Console layout, from 50 to 200 percent. Orbit keeps its own size"],
    ["Idle CPU target", "The most processor an app agents build may use while nothing happens, as a percent of the whole computer; 0 means they only measure it"],
    ["Memory target", "The most memory in MB an app agents build may use, child processes included; 0 means they only measure it"],
];
fn subheading(i: usize, fade_row: usize, colors: usize, [launch, limits, rules]: [usize; 3], providers: [usize; 5]) -> Option<&'static str> {
    if let Some(h) = HOTKEYS.get(i) {
        return match h.0 {
            "allow" => Some("Chat"),
            "messages" => Some("Chat card"),
            "next_agent" => Some("Scene"),
            "model" => Some("New agents"),
            "settings" => Some("Nova"),
            "auto_fix" => Some("Pull requests"),
            "editor" => Some("Message box"),
            _ => None,
        };
    }
    match i.checked_sub(HOTKEYS.len() + 1).and_then(|t| TOGGLES.get(t)).map(|t| t.1) {
        Some(TrayEvent::ReduceMotion) => Some("Display"),
        Some(TrayEvent::Console) => Some("Layout"),
        Some(TrayEvent::AlertPermission) => Some("What to tell you"),
        Some(TrayEvent::AlertSubagents) => Some("Which agents"),
        Some(TrayEvent::AlertSound) => Some("Sound and quiet times"),
        Some(TrayEvent::HoverTips) => Some("Scene and bar"),
        Some(TrayEvent::AutoUpdate) => Some("App"),
        Some(_) => None,
        None if i == fade_row => Some("Strands"),
        None if i == fade_row + 3 => Some("Terminal and editor"),
        None if i == fade_row + 5 && !voice_rows::ROWS.is_empty() => Some("Listening"),
        None if i == fade_row + 7 && !voice_rows::ROWS.is_empty() => Some("Reading aloud"),
        None if i == colors && colors < launch => Some("Strand colours"),
        None if launch == 0 => None,
        None if i == launch => Some("Agents"),
        None if i == launch + MERGE_ROW - 3 => Some("Pull requests"),
        None if i == launch + MERGE_ROW + 1 => Some("Chats"),
        None if i == launch + MERGE_ROW + 3 => Some("Unified agents"),
        None if i == launch + LAUNCH.len() => Some("Folders and environment"),
        None if i == limits => Some("Limits and prompt"),
        None if i == limits + 3 => Some("Ultracode"),
        None if i == limits + 5 => Some("Machines"),
        None if i == limits + 6 => Some("Remote control"),
        None if i == rules => Some(standard_rows::HEADING),
        None if i == providers[0] => Some("Providers"),
        None if i == providers[1] => Some("Usage on the bar"),
        None if i == providers[2] => Some("When one runs out"),
        None if i == providers[3] => Some("Models"),
        None if i == providers[4] => Some(local_rows::HEAD),
        None => None,
    }
}

fn alert_kind(e: TrayEvent) -> bool {
    use TrayEvent::*;
    matches!(e, AlertPermission | AlertQuestion | AlertPlan | AlertFinished | AlertFailed | UsageAlerts | AlertLimit | AlertUpdates | AlertRunning)
}

fn alert_row(e: TrayEvent) -> bool {
    use TrayEvent::*;
    alert_kind(e) || matches!(e, Notifications | AlertSubagents | AlertScripted | AlertSound | QuietFullscreen | QuietHours)
}

const THREAD_DIFFS: usize = 6;
const PALETTE_SESSIONS: usize = 8;
const PALETTE_HITS: usize = 50;
const PALETTE_RECENT: usize = 5;
const PALETTE_SAID: usize = 20;
const LOOSE: u8 = 4;
pub(super) const CARD_GLASS: f32 = 10.0;
const WIDE_CARD: [f32; 2] = [760.0, 452.0];
pub(super) const RAIL_W: f32 = 164.0;
const PR_SWITCHES: [(&str, &str); 3] = [("Auto-fix CI", "auto_fix"), ("Auto-merge when green", "auto_merge"), ("Auto-send review comments", "auto_comments")];
const MERGE_ROW: usize = 8;
const COMPACT_ROW: usize = 15;
const STEP_ROW: [&str; 2] = ["Current step line shows", "The line above a collapsed chat's stats"];
const STEP_TEXTS: &Choices = &[("Task in progress, else latest tool", "auto"), ("Latest tool", "tool"), ("Latest file read or edited", "file"), ("Latest words", "text"), ("Latest error", "error"), ("Nothing", "off")];
const SHELL_ROW: [&str; 2] = ["Terminal shell", "The shell the Terminal tab starts. A terminal already open keeps its shell: type exit, then press Enter for the new one"];
const EDITOR_ROW: [&str; 2] = ["Editor for file links", "The editor a file link in a chat opens in, at the linked line. System default uses VISUAL or EDITOR when it is VS Code or a fork of it, else the file's default app"];
const RATE_ROW: [&str; 2] = ["Frame rate", "How often Nova draws. Adaptive draws less while nothing moves and at the display's rate while you work or zoom in close"];
const DENSITY_ROW: [&str; 2] = ["Star density", "How many stars the background shows"];
const THEME_ROW: [&str; 2] = ["Theme", "The colours of the Console layout. Orbit is always dark"];
const CONSOLE_ONLY: &str = "Console only";
const LEAST_ROOM: Vec2 = Vec2::new(640.0, 420.0);
const REVEAL: f32 = 0.45;
const REVEAL_EASE: [f32; 4] = [0.4, 0.0, 0.2, 1.0];
const RINGS_ROW: [&str; 2] = ["Usage rings on the bar", "Claude's rings are always there. A provider switched on above gets its own rings when it reports usage (Codex and Kiro do)"];
const RINGS: &Choices = &[("Side by side", "side"), ("One set, click for the next", "cycle")];
const FILE_TOOLS: [&str; 5] = ["Read", "Edit", "Write", "MultiEdit", "NotebookEdit"];
const ENV_FILE_HEAD: &str = "# One KEY=value per line, set for every agent Nova starts\n";
pub(super) const CHEVRON_UP: &str = "\u{E70E}";
pub(super) const CHEVRON_DOWN: &str = "\u{E70D}";
const CHEVRON_RIGHT: &str = "\u{E76C}";
const CHEVRON_LEFT: &str = "\u{E76B}";
const REOPEN: &str = "\u{E7A7}";
const TRAIL: usize = 50;
const SHUT: usize = 20;
const LOCK: &str = "\u{E72E}";
const LOG: &str = "\u{E8A5}";
const TO_TOP: &str = "\u{E898}";
const TO_BOTTOM: &str = "\u{E896}";
const PROMPT_LINES: usize = 6;
const PRESS_SECONDS: f32 = 0.22;
const MINIMIZE: &str = "\u{E921}";
const MAXIMIZE: &str = "\u{E922}";
const RESTORE: &str = "\u{E923}";
const CLOSE: &str = "\u{E8BB}";
pub(super) const PIN: &str = "\u{E718}";
pub(super) const PINNED: &str = "\u{E842}";
const FOLDER: usize = 10;
const SECRET: usize = 11;
const PICKS: [Pick; 4] = [Pick::Folder, Pick::Model, Pick::Effort, Pick::Mode];
const TAB_KEYS: [&str; 7] = ["messages", "tools", "files", "diff", "terminal", "preview", "context"];
const TERMINAL: &str = "\u{E756}";
const TERMINAL_TAB: usize = 4;
const PREVIEW_TAB: usize = 5;
const NOT_IN_CARD_MENU: [&str; 4] = ["preview", "review", "security", "coordinator"];
const SIDE_LEAST: f32 = 260.0;
const SIDE_GAP: f32 = 40.0;
const SIDE_ROOM: [f32; 2] = [560.0, 160.0];
const SETTINGS_TABS: &[&str] = if voice_rows::ROWS.is_empty() { ALL_SETTINGS.split_at(ALL_SETTINGS.len() - 1).0 } else { &ALL_SETTINGS };
const ALL_SETTINGS: [&str; 9] = ["General", "Visual", "New agents", "Behaviour", "Hotkeys", "Accounts", "Providers", "Notifications", "Voice"];
const SETTINGS_ICONS: [&str; 9] = [GEAR, VIEW, rules_card::ADD, REPAIR, TERMINAL, LOGIN, CLOUD, NEEDS, MIC];
const LIBRARY: usize = 0;
const MANAGE: usize = 1;
const CODING: usize = 2;
const GROUPS: [Group; 3] = [
    Group {
        id: "library",
        icon: skills::PUZZLE,
        name: "Library",
        tabs: &[("artifacts", LOG, "Artifacts"), ("skills", skills::PUZZLE, "Skills"), ("plugins", BOLT, "Plugins"), ("connectors", PLUG, "Connectors"), ("rules", SHIELD, "Permission rules"), ("claude", CODE, "Claude Code settings")],
    },
    Group {
        id: "manage",
        icon: ACTIVITY,
        name: "Manage",
        tabs: &[
            ("tasks", ACTIVITY, "Background tasks"),
            ("schedules", CLOCK, "Scheduled prompts"),
            ("history", CHART, "Usage history"),
            ("system", help::HEALTH, "System"),
            ("setup", EXPORT, "Installation"),
            ("devices", PHONE, "Devices"),
        ],
    },
    Group {
        id: "code",
        icon: CODE,
        name: "Code",
        tabs: &[
            ("projects", projects::PROJECTS, "Projects"),
            ("source", HANDOFF, "Source control"),
            ("worktrees", RESTORE, "Worktrees"),
            ("workflows", BRANCH, "Workflows"),
            ("memory", memory_card::NOTES, "Memory"),
            ("cloud", CLOUD, "Cloud session"),
            ("import", CHATS, "Import sessions"),
        ],
    },
];
const CLAUDE_PAGES: [&str; 4] = ["General", "Permissions", "Environment", "Subagents"];
const PLAN_PAGE: &str = "https://claude.ai/settings/billing";
const CODEX_PLAN_PAGE: &str = "https://chatgpt.com/pricing";
const CHANGE_PLAN: &str = "Change Claude plan…";
const ACCOUNT_ADDS: [(&str, &str); 5] = [
    ("Add a Claude login…", "A separate Claude sign-in with its own folder; the sign-in opens next"),
    ("Add an API key…", if cfg!(windows) { "Windows asks for the key and keeps it in Credential Manager" } else if cfg!(target_os = "macos") { "macOS asks for the key and keeps it in the Keychain" } else { "zenity asks for the key and secret-tool keeps it in the system keyring" }),
    ("Add a Bedrock profile…", "Opens its file to set the AWS region and profile"),
    ("Add a Vertex profile…", "Opens its file to set the region and project"),
    (CHANGE_PLAN, "Opens your plan and billing page on claude.ai in your browser"),
];
const CHECK: &str = "\u{E73E}";
pub(super) const CONFIRM_SECS: f32 = 4.0;

/// The open colour picker of one strand colour row in Settings.
#[derive(Default)]
struct Picker {
    key: String,
    name: String,
    hsv: [f32; 3],
    start: u32,
    anchor: Rect,
    rect: Rect,
    /// What the pointer holds: the hue bar when true, the colour field when false.
    drag: Option<bool>,
    seen: bool,
    closing: bool,
    t: f32,
}

struct SettingRows {
    fade_row: usize,
    step_row: usize,
    shell_row: usize,
    editor_row: usize,
    voice_row: usize,
    rate_row: usize,
    density_row: usize,
    quiet_row: usize,
    theme_row: usize,
    zoom_row: usize,
    colors: usize,
    color_rows: Vec<(String, String)>,
    launch: usize,
    dirs: usize,
    limits: usize,
    away: Vec<remote_rows::Row>,
    rules: Vec<standard_rows::Row>,
    items: usize,
    known: usize,
    logins: Vec<usize>,
    accounts_end: usize,
    rings_row: usize,
    switch_row: usize,
    ranks: Vec<String>,
    models_at: usize,
    servers_at: usize,
    model_rows: Vec<(String, String, bool)>,
    sections: [Vec<usize>; 9],
}

#[derive(Clone)]
enum Run {
    More(&'static str),
    Card(usize),
    Key(&'static str),
    Setting(usize, String),
    Chat(String),
    Said(String, String),
}

#[derive(Clone)]
struct Command {
    text: String,
    key: String,
    id: String,
    run: Option<Run>,
    off: bool,
}

fn rank(name: &str, about: &str, q: &str) -> Option<u8> {
    let (name, q) = (name.to_lowercase(), q.trim().to_lowercase());
    if name.starts_with(&q) {
        return Some(0);
    }
    let starts: Vec<usize> = name.char_indices().filter(|&(i, _)| !name[..i].ends_with(char::is_alphanumeric)).map(|(i, _)| i).collect();
    if starts.iter().any(|&i| name[i..].starts_with(&q)) {
        return Some(1);
    }
    let mut rest = q.chars().filter(|c| !c.is_whitespace()).peekable();
    let mut leads = true;
    for (i, c) in name.char_indices() {
        if rest.next_if_eq(&c).is_some() {
            leads &= starts.contains(&i);
        }
    }
    match (rest.peek().is_none(), leads) {
        (true, true) => Some(2),
        _ if name.contains(&q) => Some(3),
        (true, false) => Some(4),
        _ => about.to_lowercase().contains(&q).then_some(5),
    }
}

fn to_hsv(rgb: u32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|s| ((rgb >> s) & 0xFF) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let turn = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [turn / 6.0, if max == 0.0 { 0.0 } else { d / max }, max]
}

fn from_hsv([h, s, v]: [f32; 3]) -> u32 {
    let part = |n: f32| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32
    };
    part(5.0) << 16 | part(3.0) << 8 | part(1.0)
}

fn nudge([h, s, v]: [f32; 3], hue: bool, x: f32, y: f32) -> [f32; 3] {
    if hue { [(h + x + y).clamp(0.0, 0.999), s, v] } else { [h, (s + x).clamp(0.0, 1.0), (v + y).clamp(0.05, 1.0)] }
}
const CODE: &str = "\u{E943}";
const JSON_MODES: &Choices = &[("Auto", "auto"), ("Manual", "default"), ("Accept edits", "acceptEdits"), ("Plan", "plan")];
const SECRET_WORDS: [&str; 4] = ["KEY", "TOKEN", "SECRET", "PASSWORD"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Folder,
    Model,
    Effort,
    Mode,
}

impl Pick {
    fn makers(self) -> Option<usize> {
        self.choices().iter().position(|c| self == Pick::Model && crate::make::is(c.1))
    }

    fn row(self, i: usize) -> usize {
        i + self.makers().is_some_and(|m| i >= m) as usize
    }

    fn at(self, row: usize) -> usize {
        row - self.makers().is_some_and(|m| row > m) as usize
    }

    fn choices(self) -> &'static Choices {
        match self {
            Pick::Model => models(),
            Pick::Effort => EFFORTS,
            _ => MODES,
        }
    }
}

/// The CLI reports Manual as `default`.
fn mode_id(mode: &str) -> &str {
    if mode == "default" { "manual" } else { mode }
}

pub enum Action {
    Launch(String),
    Send(String, String),
    Work(String, String, crate::workflows::Act),
    Answer(String, bool, Option<Value>),
    Change(String, Pick, String),
    Tray(TrayEvent),
    Leave(bool),
    Respond(String, Value),
    Stop(String),
    Rewind(String, String, bool, Option<String>),
    Undone(String, Vec<String>, Vec<PathBuf>, bool),
    Export(String, String),
    Remote(String),
    Chrome(String),
    Teleport(String),
    Handoff(String, Option<crate::agents::handoff::Dest>),
    Provider(&'static str),
    SignIn(&'static str),
    ChooseFolder,
    AddDir,
    AddRemoteFolder,
    AddProject,
    ProjectParent,
    ProjectFolder(PathBuf),
    Coordinate(PathBuf),
    Lead(PathBuf, String),
    Promote(String),
    Pause(PathBuf),
    Resolve(String, bool),
    PinFile(PathBuf),
    Slash(Option<String>, String, String),
    TaskOutput(String, String),
    ContextUse(String),
    StopTask(String, String),
    RemoveWorktree(String, PathBuf, PathBuf),
    Rename(String, String),
    Delete(Vec<String>),
    Hidden,
    Import(crate::agents::import::Old),
    ImportSome(Vec<crate::agents::import::Old>),
    Minimize,
    Maximize,
    Close,
    Dirs(String, Vec<PathBuf>),
    Open(String),
    Interrupted(bool),
    Older(String, usize),
    Trim(String),
    Unmode(String),
}

pub struct View<'a> {
    pub store: &'a Store,
    pub now: u64,
    pub hover: Option<(&'a str, Vec2)>,
    pub live: &'a dyn Fn(&str) -> bool,
    pub tips: Vec<Tip<'a>>,
    pub folders: Vec<(Vec2, String)>,
    pub maximized: bool,
    /// The nucleus's centre and radius on screen, while the scene has no strands.
    pub nucleus: Option<(Vec2, f32)>,
}

type Undone = (crate::agents::undo::Saved, Vec<PathBuf>, String);

pub struct Shell {
    pub config: Config,
    pub commands: HashMap<PathBuf, Vec<(String, String)>>,
    pub latest_commands: Vec<(String, String)>,
    pub want: Option<PathBuf>,
    pub notice: Option<String>,
    pub notice_ok: bool,
    pub resume_offer: Option<String>,
    pub handoff: Option<String>,
    pub unrouted: bool,
    skip_rule: Option<String>,
    pub handoffs: crate::agents::handoff::Handoffs,
    pub dictation: Option<(usize, crate::voice::Dictation)>,
    ending: Vec<(usize, crate::voice::Dictation)>,
    talk: Option<Talk>,
    notice_at: (String, f32),
    usage_open: bool,
    choice: usize,
    span: f32,
    bar_total: f32,
    veil: f32,
    compose: bool,
    greeted: usize,
    field: Option<(Rect, Rect, f32)>,
    field_h: f32,
    bar_mark: usize,
    widths: [f32; 2],
    stack: Vec<(&'static str, f32)>,
    stack_cells: Vec<Rect>,
    stack_room: usize,
    stack_back: bool,
    cramped: bool,
    shares: Vec<(f32, Vec<f32>)>,
    sash: Option<((u8, usize, usize), Vec2, [f32; 2])>,
    lift: Option<(String, Vec2)>,
    divide: Option<(String, f32, f32)>,
    lane: Option<[f32; 2]>,
    usage_at: &'static str,
    usage_card: Option<(Rect, String, Vec2, f32)>,
    usage_quiet: bool,
    bar_w: [Glide; 5],
    bar_slots: Vec<(&'static str, Glide)>,
    undo: Option<(String, Undo)>,
    transcripts: HashMap<String, (bool, f32)>,
    statuslines: crate::agents::statusline::Statuslines,
    pub repos: crate::agents::git::Repos,
    git_menu: Option<(String, Rect, Menu)>,
    handoff_menu: Option<(String, Rect, Menu, String)>,
    card_menu: Option<(String, Rect, Menu)>,
    /// The bar's ⋯ menu: Claude Code settings, Background tasks and Connectors.
    more: Option<Menu>,
    /// The bar's bolt menu: fast mode and persistent mode for new agents.
    speed: Option<Menu>,
    bar_at: (Rect, Rect, Rect, usize),
    bar_stops: Vec<String>,
    palette: Option<Menu>,
    leave: Option<leave_card::Leave>,
    palette_input: usize,
    palette_recent: Vec<String>,
    pub replay: Option<String>,
    /// The list of older sessions to import, under the More button, with what the search found so far.
    import: Option<crate::agents::import::Found>,
    devices: crate::devices::Hub,
    importing: (Vec<crate::agents::import::Old>, usize, bool),
    group_at: [usize; GROUPS.len()],
    pub code: source_card::Code,
    turn_to: Option<&'static str>,
    went: Option<dashboard::Go>,
    usage_read: f32,
    made: (f32, Vec<artifacts_card::Made>),
    library: library_card::Library,
    reveal: Option<(String, Option<PathBuf>)>,
    /// Every Claude config folder, where transcripts are looked up.
    pub roots: Vec<PathBuf>,
    settings_tab: usize,
    notes: inspect::Notes,
    pub task_output: HashMap<String, String>,
    pub moded: HashMap<String, String>,
    pub roled: HashMap<String, (String, String)>,
    pub next_role: String,
    roles_menu: Option<Menu>,
    wearer: role_menu::Wearer,
    pub context_use: HashMap<String, Result<crate::agents::slash::ContextUse, String>>,
    context_card: Option<context_card::ContextCard>,
    files_card: Option<files_card::FilesCard>,
    peeked: Option<peek::Peek>,
    palette_chats: Option<((String, usize), f32, Vec<Command>)>,
    palette_said: Option<(String, Vec<search::Hit>, Arc<Mutex<search::Found>>)>,
    pub fly: Option<(String, Instant)>,
    task_asked: f32,
    settings_pill: Rubber,
    /// The Claude Code settings card's page: General, Permissions, Environment or Subagents.
    claude_page: usize,
    claude_pill: Rubber,
    terms: HashMap<String, Result<crate::term::Term, String>>,
    shelved: HashMap<String, Vec<crate::term::Term>>,
    pub previews: crate::preview::Previews,
    pub apps: crate::apps::Apps,
    files: HashMap<PathBuf, Vec<String>>,
    shelled: Arc<Mutex<Vec<(Option<String>, String)>>>,
    env_seen: (f32, usize),
    standards_seen: (f32, [bool; 4]),
    own_compact: (f32, compact::Own),
    sessions: super::sessions::Sessions,
    pub card: Option<Rect>,
    tip_card: Option<(String, Vec2, f32)>,
    pub resize: Vec2,
    pressed: Option<(String, bool, f32)>,
    always: bool,
    ran: Arc<Mutex<Vec<Result<String, String>>>>,
    ran_at: f32,
    catalog: Arc<Mutex<Option<Catalog>>>,
    catalog_asked: bool,
    plugins_found: Vec<(String, String)>,
    panels: Vec<Panel>,
    spare: Vec<usize>,
    open: bool,
    pick: Option<(Pick, Rect, Menu)>,
    focus: Option<usize>,
    zoom: Option<Zoom>,
    zoom_t: f32,
    console_t: f32,
    pub system_light: bool,
    pub adapter: String,
    room: Vec2,
    pub lit: bool,
    turning: bool,
    wipe: Option<(Vec2, f32)>,
    wipe_from: Option<Vec2>,
    was_console: bool,
    grid: Vec<Vec<String>>,
    grid_loaded: bool,
    restore: Vec<String>,
    away: Vec<(String, bool)>,
    sown: f32,
    grid_wait: f32,
    adopt: bool,
    regain: Option<String>,
    trail: Vec<String>,
    trail_at: usize,
    shut: Vec<String>,
    pane: Option<String>,
    low_h: f32,
    berths: HashMap<String, Berth>,
    aimed: Option<(String, Vec2)>,
    ghost: Option<Rect>,
    ghost_at: Rect,
    shift: f32,
    column: Option<Rect>,
    main: Option<Rect>,
    complete: Menu,
    shown: Vec<String>,
    queued: HashMap<String, String>,
    drafts: HashMap<String, Draft>,
    drafts_file: Option<PathBuf>,
    drafts_saved: Vec<(String, Draft)>,
    drafts_checked: f32,
    drafts_job: Option<std::thread::JoinHandle<()>>,
    sessions_top: bool,
    prompts: Vec<String>,
    labels: Vec<(Rect, String)>,
    drop: Option<bool>,
    binding: Option<&'static str>,
    flash: Option<(&'static str, f32)>,
    row: Option<usize>,
    review: Option<Review>,
    asked: Asked,
    picker: Option<Picker>,
    git_diffs: Cache<(PathBuf, DiffSource), Arc<Result<Files, String>>>,
    git_refs: Cache<PathBuf, Arc<Option<Refs>>>,
    diff_menu: Option<DiffMenu>,
    find_input: usize,
    search_input: usize,
    other_input: usize,
    claude_for: Option<PathBuf>,
    rewind_menu: Option<(String, String, Rect, Menu, Option<String>, Option<crate::agents::undo::Plan>)>,
    turned: Vec<(String, String, PathBuf, Vec<String>, crate::agents::undo::Saved, Vec<PathBuf>)>,
    accounts: (bool, Vec<crate::accounts::Account>),
    account_slot: Arc<Mutex<Option<(Vec<crate::accounts::Account>, Option<PathBuf>)>>>,
    clis: (f32, [bool; PROVIDERS.len()]),
    signed: (f32, Arc<Mutex<[bool; PROVIDERS.len()]>>),
    versions: (bool, Arc<Mutex<[(Option<String>, Option<String>); PROVIDERS.len()]>>),
    pub cli_jobs: crate::setup::Clis,
    removing: Option<(String, f32)>,
    config_dir: Option<PathBuf>,
    sample: Option<crate::voice::Speech>,
    prompted: Arc<Mutex<Option<Result<Option<String>, String>>>>,
    connectors: Arc<Mutex<Connectors>>,
    pub setup: crate::setup::Hub,
    pub dispatch: Vec<crate::dispatch::Hub>,
    serving: Option<Vec<PathBuf>>,
    setup_auto: bool,
    remote_for: Option<usize>,
    remote_draft: Option<(Option<usize>, crate::remote::Host)>,
    remote_hubs: HashMap<String, crate::setup::Hub>,
    remote_watch: Option<PathBuf>,
    want_remotes: bool,
    secret: String,
    distros: Arc<Mutex<Vec<String>>>,
    memory: crate::memory::Shared,
    memory_at: f32,
    transcript_paths: Cache<String, Option<PathBuf>>,
    planning: Option<(String, String, std::sync::mpsc::Receiver<Option<crate::agents::undo::Plan>>)>,
    undoing: Option<(String, PathBuf, Vec<String>, bool, std::sync::mpsc::Receiver<Undone>)>,
    pub pilot: crate::pr::Pilot,
    skills: Arc<Mutex<skills::Hub>>,
    share: Arc<Mutex<share_row::Hub>>,
    pub history: super::history::Card,
    pub system: system_card::Card,
    stashes: HashMap<String, Draft>,
    doctor: crate::doctor::Hub,
    release: crate::notes::Hub,
    find: Option<(String, String)>,
    reopen: Option<(Vec<String>, f32)>,
    pub rules: Vec<crate::rules::Rule>,
}

enum Undo {
    Settings(PathBuf, Value),
    Schedule(usize, crate::schedule::Schedule),
    Folder(usize, PathBuf),
    RemoteFolder(usize, PathBuf),
    Remote(usize, crate::remote::Host),
    Connector(String, String, Value, Option<PathBuf>),
    Turn(String),
    Project(usize, crate::config::Project),
    Workflow(usize, crate::workflows::Rule),
    Rule(usize, crate::rules::Rule),
}

/// What the Connectors card shows, filled by worker threads that run the claude CLI or ask the MCP registry.
#[derive(Default)]
struct Connectors {
    folder: Option<PathBuf>,
    servers: Option<Result<Vec<crate::agents::settings::Server>, String>>,
    busy: HashMap<String, &'static str>,
    failed: HashMap<String, String>,
    found: Option<Result<Vec<crate::agents::settings::Found>, String>>,
    searching: bool,
    open: Option<String>,
    tools: Option<Result<crate::agents::mcp::Status, String>>,
    looking: bool,
    rules: crate::agents::mcp::Rules,
    logs: Option<String>,
    log: Option<Result<Vec<(bool, String)>, String>>,
    log_at: f32,
    log_busy: bool,
    removed: Option<(String, Undo)>,
}

struct Review {
    request: String,
    path: String,
    hunks: Vec<Hunk>,
    old: String,
    new: String,
    accepted: Vec<bool>,
}

fn review(p: &Permission) -> Option<Review> {
    let path = p.input["file_path"].as_str()?.to_string();
    let disk = std::fs::read_to_string(&path).unwrap_or_default();
    let (old, new, offset) = match p.tool.as_str() {
        "Edit" => {
            let old = p.input["old_string"].as_str()?;
            let at = disk.find(old).map_or(0, |i| disk[..i].matches('\n').count() as u32);
            (old.to_string(), p.input["new_string"].as_str()?.to_string(), at)
        }
        "Write" => (disk, p.input["content"].as_str()?.to_string(), 0),
        _ => return None,
    };
    let mut hunks = diff::hunks(&old, &new);
    for h in &mut hunks {
        (h.old_start, h.new_start) = (h.old_start + offset, h.new_start + offset);
    }
    Some(Review { request: p.request_id.clone(), path, accepted: vec![true; hunks.len()], hunks, old, new })
}

type Catalog = Arc<Vec<(String, String, String)>>;

#[derive(Clone, Default)]
struct Extras {
    styles: Vec<String>,
    plugins: Vec<String>,
    agents: Vec<crate::agents::settings::Subagent>,
    installs: Vec<crate::agents::skills::Install>,
    skills: Vec<crate::agents::skills::Skill>,
    have: Vec<String>,
    under: Vec<Value>,
}

const SIDEBAR: f32 = 288.0;
const COLUMN: f32 = 480.0;
const SIDES: usize = SIDE_KINDS.len();
pub(super) const SIDE_KINDS: [&str; 2] = ["notes", "dashboard"];
const SIDE_LOW: f32 = 220.0;
const GRID: [usize; 2] = [3, 2];
pub(super) const FRESH: &str = "new-chat";
const SOWN: f32 = 30.0;
const LEAD_GREETING: &str = "What should we coordinate?";
const GREETINGS: [&str; 8] = [
    "What are we building?",
    "What's next?",
    "Where should we start?",
    "What needs fixing?",
    "Got an idea?",
    "What are we shipping today?",
    "What's on your mind?",
    "Ready when you are",
];

#[derive(Clone, Copy)]
struct Berth {
    cell: Rect,
    slot: Option<Rect>,
    rest: f32,
}

fn place(grid: &mut Vec<Vec<String>>, id: String) -> Option<String> {
    if grid.len() < GRID[0] {
        grid.push(vec![id]);
        return None;
    }
    if let Some(c) = grid.iter_mut().find(|c| c.len() < GRID[1]) {
        c.push(id);
        return None;
    }
    Some(std::mem::replace(grid.last_mut()?.last_mut()?, id))
}

fn moved(open: &[Vec<String>], id: &str, target: &str, z: Vec2) -> Result<Vec<Vec<String>>, String> {
    let mut grid: Vec<Vec<String>> = open.iter().map(|col| col.iter().filter(|x| *x != id).cloned().collect()).filter(|col: &Vec<String>| !col.is_empty()).collect();
    let (ci, ri) = grid.iter().enumerate().find_map(|(ci, col)| Some((ci, col.iter().position(|x| x == target)?))).ok_or(String::new())?;
    if z == Vec2::ZERO && open.iter().flatten().any(|x| x == id) {
        let swap = |x: &String| if x == id { target.into() } else if x == target { id.into() } else { x.clone() };
        return Ok(open.iter().map(|col| col.iter().map(swap).collect()).collect());
    } else if z == Vec2::ZERO {
        grid[ci][ri] = id.into();
    } else if z.x != 0.0 && grid.len() >= GRID[0] {
        return Err(format!("Split view holds {} columns", GRID[0]));
    } else if z.x != 0.0 {
        grid.insert(ci + (z.x > 0.0) as usize, vec![id.into()]);
    } else if grid[ci].len() >= GRID[1] {
        return Err(format!("A column holds {} chats", GRID[1]));
    } else {
        grid[ci].insert(ri + (z.y > 0.0) as usize, id.into());
    }
    Ok(grid)
}

fn zone_at(cell: Rect, c: Vec2) -> Vec2 {
    let f = Vec2::new((c.x - cell.x) / cell.w.max(1.0), (c.y - cell.y) / cell.h.max(1.0)) - 0.5;
    if f.abs().max_element() < 0.25 {
        Vec2::ZERO
    } else if f.x.abs() >= f.y.abs() {
        Vec2::new(f.x.signum(), 0.0)
    } else {
        Vec2::new(0.0, f.y.signum())
    }
}

struct Group {
    id: &'static str,
    icon: &'static str,
    name: &'static str,
    tabs: &'static [(&'static str, &'static str, &'static str)],
}

#[derive(Default)]
struct Panel {
    aim: Option<String>,
    lead: Option<PathBuf>,
    slotted: bool,
    greeting: usize,
    dock_t: f32,
    berth: Option<Berth>,
    seat: Option<Rect>,
    seated: bool,
    text_w: f32,
    aside_t: f32,
    turned: bool,
    low: Rect,
    send: Rect,
    settings: bool,
    input: usize,
    closing: bool,
    pinned: bool,
    open_t: f32,
    expanded: bool,
    expand_t: f32,
    list_h: f32,
    fit_h: f32,
    tab: usize,
    tab_pos: [f32; 2],
    tab_glide: Rubber,
    scroll: Scroll,
    offset: Vec2,
    grab: Option<Vec2>,
    grow: Vec2,
    resize: Option<(Vec2, Vec2, Vec2, Vec2)>,
    handle: Rect,
    ring: Rect,
    rect: Rect,
    beam: f32,
    recall: Option<usize>,
    search: String,
    thoughts: std::collections::HashSet<u64>,
    copied: Option<(u64, f32)>,
    images: Vec<PathBuf>,
    strip: Scroll,
    comment_on: Option<(String, u32, char)>,
    tasks: bool,
    schedules: bool,
    connectors: bool,
    setup: bool,
    remotes: bool,
    task: Option<(String, String)>,
    diff_file: Option<String>,
    tree_scroll: Scroll,
    diff_source: DiffSource,
    unfolded: HashSet<(String, u32)>,
    texts: HashMap<String, Vec<String>>,
    file_t: f32,
    finding: bool,
    timeline_off: bool,
    jump: Option<usize>,
    find_sel: usize,
    find_jump: bool,
    older: Option<Older>,
    claude: bool,
    folder: Option<PathBuf>,
    doc: Option<(PathBuf, Result<Value, String>, f32)>,
    adding: Option<usize>,
    extras: Option<(PathBuf, f32, Extras)>,
    sub: Option<String>,
    /// The settings row whose number is being typed.
    typing: Option<usize>,
    row: Option<usize>,
    menu: Option<(usize, Rect, Menu)>,
    file: Option<FileView>,
    kept: Vec<FileView>,
    memory: bool,
    editing: Option<(String, String, Rect)>,
    skills: bool,
    section: usize,
    section_glide: Rubber,
    history: bool,
    system: bool,
    pastes: Vec<String>,
    outside: Option<Outside>,
    doctor: bool,
    about: bool,
    report: Option<help::Report>,
    notes: bool,
    projects: bool,
    dashboard: bool,
    arranging: bool,
    asked: Asked,
    other: Option<usize>,
    reveal: bool,
    imports: bool,
    devices: bool,
    workflows: bool,
    rule: Option<usize>,
    rules: bool,
    sent: bool,
    goto: Option<(String, u32)>,
    back: Option<Scroll>,
    artifacts: bool,
    plugins: bool,
    cloud: bool,
    source: bool,
    worktrees: bool,
    parked: Vec<Panel>,
    rail: Rubber,
    from: Option<String>,
}

struct Zoom {
    id: String,
    expanded: bool,
    offset: Vec2,
    sessions: bool,
    leaving: bool,
}

impl Panel {
    fn fresh(&self) -> bool {
        self.aim.is_none() && !self.card()
    }

    fn spot(&self) -> Option<&str> {
        self.aim.as_deref().or((self.slotted && self.fresh() && !self.sent).then_some(FRESH))
    }

    fn show(&mut self, tab: usize) {
        (self.expanded, self.turned, self.tab, self.scroll, self.back) = (true, true, tab, Scroll::default(), None);
    }

    fn flip_preview(&mut self, previews: &mut crate::preview::Previews) {
        let Some(id) = &self.aim else { return };
        let open = !(self.expanded && previews.shows(id));
        previews.page(id).open = open;
        self.expanded |= open;
    }

    fn draft_key(&self) -> Option<String> {
        self.aim.clone().or_else(|| (self.fresh() && !self.sent).then(String::new)).or_else(|| self.cloud.then(|| CLOUD_DRAFT.into()))
    }

    fn kind(&self) -> &'static str {
        let kinds = [
            (self.settings, "settings"),
            (self.artifacts, "artifacts"),
            (self.skills, "skills"),
            (self.plugins, "plugins"),
            (self.connectors, "connectors"),
            (self.rules, "rules"),
            (self.claude, "claude"),
            (self.setup, "setup"),
            (self.imports, "import"),
            (self.devices, "devices"),
            (self.memory, "memory"),
            (self.tasks, "tasks"),
            (self.schedules, "schedules"),
            (self.cloud, "cloud"),
            (self.projects, "projects"),
            (self.workflows, "workflows"),
            (self.source, "source"),
            (self.worktrees, "worktrees"),
            (self.remotes, "remotes"),
            (self.history, "history"),
            (self.system, "system"),
            (self.doctor, "doctor"),
            (self.about, "about"),
            (self.report.is_some(), "report"),
            (self.notes, "notes"),
            (self.dashboard, "dashboard"),
        ];
        kinds.into_iter().find(|k| k.0).map_or("", |k| k.1)
    }

    fn group(&self) -> Option<(usize, usize)> {
        let kind = self.kind();
        GROUPS.iter().enumerate().find_map(|(g, group)| Some((g, group.tabs.iter().position(|t| t.0 == kind)?)))
    }

    fn card(&self) -> bool {
        !self.kind().is_empty()
    }

    fn side(&self) -> bool {
        self.notes || self.dashboard
    }

    fn sized(&self) -> bool {
        self.settings || self.notes || self.dashboard || self.group().is_some()
    }

    fn same(&self, new: &Panel) -> bool {
        match new.kind() {
            "" => (new.aim.is_some() && self.aim == new.aim) || (new.fresh() && self.fresh() && !self.sent),
            kind => self.kind() == kind && (self.folder == new.folder || !matches!(kind, "setup" | "claude")),
        }
    }

    fn all(&self) -> impl Iterator<Item = &Panel> {
        std::iter::once(self).chain(&self.parked)
    }

    fn turn(&mut self, to: Panel) {
        let to = Panel {
            dock_t: self.dock_t,
            closing: self.closing,
            pinned: self.pinned,
            open_t: self.open_t,
            expanded: self.expanded,
            expand_t: self.expand_t,
            list_h: self.list_h,
            offset: self.offset,
            grab: self.grab,
            grow: self.grow,
            resize: self.resize,
            handle: self.handle,
            rect: self.rect,
            rail: self.rail,
            parked: std::mem::take(&mut self.parked),
            from: self.from.take(),
            ..to
        };
        let old = std::mem::replace(self, to);
        self.parked.push(old);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Chip {
    Source,
    Mode,
    Base,
    Head,
    Commit,
}

struct DiffMenu {
    aim: String,
    chip: Chip,
    anchor: Rect,
    menu: Menu,
}

fn elicit(p: &Permission, a: &Asked) -> Result<Value, String> {
    let answer = ask::elicited(p, a)?;
    if let Some(url) = p.input["url"].as_str().filter(|u| answer["action"] == "accept" && (u.starts_with("https://") || u.starts_with("http://"))) {
        crate::platform::browse(url);
    }
    Ok(answer)
}

fn label(choices: &[(&str, &str)], id: &str) -> String {
    choices.iter().find(|c| c.1 == id).map_or(id, |c| c.0).to_string()
}

pub fn new_agent(c: &Config) -> (String, String) {
    let place = c.folder.as_ref().and_then(|f| f.file_name()).map_or("a scratch folder".into(), |n| n.to_string_lossy().into_owned());
    (format!("New agent in {place}"), format!("{} · {} · {}", label(models(), &c.model), label(EFFORTS, &c.effort), label(MODES, &c.mode)))
}

fn shrink(a: f32, b: f32, over: f32) -> f32 {
    let (hi, lo) = (a.max(b), a.min(b));
    if hi - over >= lo { hi - over } else { (hi + lo - over) * 0.5 }
}

pub fn model_label(id: &str) -> String {
    // a model the plan hides still has its name on an old chat
    let named = |id: &str| if models().iter().any(|c| c.1 == id) { label(models(), id) } else { label(CLAUDE_MODELS, id) };
    if let Some(own) = crate::local::label(id).or_else(|| crate::make::label(id)).filter(|_| !models().iter().any(|c| c.1 == id)) {
        return own;
    }
    match id.strip_suffix("[1m]") {
        Some(base) => format!("{} 1M", named(base)),
        None => named(id),
    }
}

pub fn effort_label(id: &str) -> String {
    label(EFFORTS, id)
}

pub fn remaining(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    match (d, h) {
        (0, 0) => format!("{m}m"),
        (0, _) => format!("{h}h{m:02}m"),
        _ => format!("{d}d{h}h"),
    }
}

const REFRESH: &str = "\u{E72C}";
const BRANCH: &str = "\u{F003}";
const BOLT: &str = "\u{E945}";
const CHATS: &str = "\u{E8F2}";
pub(crate) const REPAIR: &str = "\u{E90F}";
const PHONE: &str = "\u{E8EA}";
const GLOBE: &str = "\u{E774}";
const NEW_FOLDER: &str = "\u{E8F4}";
const REMOVE: &str = "\u{E738}";
const COMMENTS: &str = "\u{E90A}";
const VIEW: &str = "\u{E890}";
const SHIELD: &str = "\u{EA18}";
const HANDOFF: &str = "\u{E8AB}";

fn usage_text(name: &str, window: Option<Window>, now: u64) -> String {
    match window {
        Some(w) if w.resets_at == 0 => format!("{name}\t{:.0}%", w.used * 100.0),
        Some(w) => format!("{name}\t{:.0}%\t{REFRESH}{}", w.used * 100.0, remaining(w.resets_at.saturating_sub(now))),
        None => format!("{name}\t–"),
    }
}

fn credits_text(c: crate::agents::Credits) -> String {
    let money = |v: f64| if c.usd { format!("${v:.2}") } else { format!("{v:.2}") };
    match c.limit {
        Some(limit) => format!("Credits\t{} / {}", money(c.used), money(limit).trim_end_matches(".00")),
        None => format!("Credits\t{}", money(c.used)),
    }
}

fn spoken(lines: &str) -> String {
    lines.replace('\t', " ").replace(REFRESH, "resets in ").replace('\n', ", ")
}

/// Neutral, then yellow past 60%, amber past 75% and red past 90%.
fn usage_color(used: f64) -> [u8; 4] {
    let pct = (used * 100.0).round();
    [(90.0, RED), (75.0, super::AMBER), (60.0, super::CAUTION)].into_iter().find(|t| pct > t.0).map_or(DIM, |t| t.1)
}

/// One line per limit, its cells split by tabs: 5h, 7d, then Fable and usage credits when the account has them.
fn usage_lines(usage: Option<Usage>, now: u64) -> String {
    let Some(u) = usage else { return "Usage: not known yet".into() };
    let mut lines = vec![usage_text("5h", Some(u.five_hour), now), usage_text("7d", Some(u.seven_day), now)];
    lines.extend(u.fable.map(|f| usage_text("Fable", Some(f), now)));
    lines.extend(u.credits.map(credits_text));
    lines.join("\n")
}

const CYCLE_TIP: &str = "Click for the next provider, Shift+click keeps this open";

type RingSet = (&'static str, &'static str, Vec<Window>, String);

fn ring_sets(on: &[String], usage: Option<Usage>, limits: &BTreeMap<String, Limits>, now: u64) -> Vec<RingSet> {
    let zero = Window { used: 0.0, resets_at: 0 };
    let claude = ("claude", "Claude", vec![usage.map_or(zero, |u| u.seven_day), usage.map_or(zero, |u| u.five_hour)], usage_lines(usage, now));
    let others = PROVIDERS.iter().filter(|p| on.iter().any(|x| x == p.id)).map(|p| match limits.get(p.id).filter(|l| !l.is_empty()) {
        Some(l) => (p.id, p.name, l.iter().map(|w| w.1).collect(), l.iter().map(|w| usage_text(&w.0, Some(w.1), now)).collect::<Vec<_>>().join("\n")),
        None => (p.id, p.name, vec![zero], String::new()),
    });
    let mut sets: Vec<RingSet> = std::iter::once(claude).chain(others).collect();
    if sets.len() > 1 {
        sets.iter_mut().for_each(|s| s.3 = [s.1, s.3.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"));
    }
    sets
}

fn needing(store: &Store) -> Vec<(String, String)> {
    store
        .agents
        .iter()
        .filter(|a| a.parent.is_none())
        .filter_map(|a| {
            let why = match (a.status, &a.pending_permission) {
                (Status::NeedsPermission, Some(p)) => match p.tool.as_str() {
                    "ExitPlanMode" => "a plan to approve".to_string(),
                    "AskUserQuestion" | "Elicitation" => "a question".to_string(),
                    tool => format!("permission for {tool}"),
                },
                (Status::NeedsPermission, None) => "permission".to_string(),
                _ => return None,
            };
            let title = if a.title.is_empty() { crate::config::folder_name(&a.home).unwrap_or_default() } else { a.title.clone() };
            Some((a.id.clone(), format!("{title}: {why}")))
        })
        .collect()
}

fn next_ring(sets: &[RingSet], shown: usize) -> &'static str {
    sets[(shown + 1) % sets.len()].0
}

type RingNumber = (String, [u8; 4], f32);

fn usage_rings(ui: &mut Ui, (id, name, windows, tip): &RingSet, (first, mark, cycle, squeeze): (bool, f32, bool, f32), number: Option<&RingNumber>, at: Rect) {
    let shown = number.map_or(0.0, |n| n.2);
    let centre = Vec2::new(at.x + mark + (at.w - mark - shown) * 0.5, at.y + at.h * 0.5);
    let (outer, thick) = (ui.px(11.0) * squeeze, ui.px(2.5).max(2.0) * squeeze);
    for (k, w) in windows.iter().enumerate() {
        ui.arc(centre, outer - k as f32 * (thick + ui.px(2.0) * squeeze), thick, w.used as f32, inspect::linear(usage_color(w.used)), super::RING_TRACK);
    }
    if let Some((text, color, w)) = number {
        let size = ui.px(12.0);
        ui.text_in(text, Rect { x: at.x + at.w - w, ..at }, size, *color, Font::Label, None);
    }
    if mark > 0.0 {
        let (letter, size) = (name[..1].to_uppercase(), ui.px(11.0));
        let w = ui.measure(&letter, size, Font::Label);
        ui.text_in(&letter, Rect { x: (at.x + (mark + ui.px(5.0) - w) * 0.5).round(), w, ..at }, size, DIM, Font::Label, None);
    }
    let tip = if cycle { format!("{tip}\n{CYCLE_TIP}") } else { tip.clone() };
    ui.describe(if first { "usage:rings".to_string() } else { format!("usage:rings:{id}") }, Role::Button, spoken(&tip), at);
}

/// Menu rows `/name\tdescription` for the commands whose name, or the part after a plugin's `:`, starts with what was typed.
fn matches(commands: &[(String, String)], text: &str) -> Vec<String> {
    let Some(q) = text.strip_prefix('/').filter(|q| !q.contains(char::is_whitespace)) else { return Vec::new() };
    let hit = |name: &str| name.starts_with(q) || name.rsplit(':').next().is_some_and(|short| short.starts_with(q));
    let native = crate::agents::slash::NATIVE.iter().copied();
    // a full command name is run by Enter, so no longer name may take its place
    if native.clone().map(|n| n.0).chain(commands.iter().map(|c| c.0.as_str())).any(|n| n == q) {
        return Vec::new();
    }
    let theirs = commands.iter().map(|(n, about)| (n.as_str(), about.as_str())).filter(|c| !crate::agents::slash::NATIVE.iter().any(|n| n.0 == c.0));
    native.chain(theirs).filter(|c| hit(c.0)).map(|(name, about)| format!("/{name}\t{about}")).collect()
}

const IMAGE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

pub(super) fn take_images(text: &str) -> (String, Vec<PathBuf>) {
    let image = |s: &str| {
        let drive = s.strip_prefix("/mnt/").filter(|r| cfg!(windows) && r.as_bytes().get(1) == Some(&b'/'));
        let p = drive.map_or_else(|| PathBuf::from(s), |r| PathBuf::from(format!("{}:\\{}", r[..1].to_ascii_uppercase(), r[2..].replace('/', "\\"))));
        (p.is_absolute() && p.extension().is_some_and(|e| IMAGE_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x))) && p.is_file()).then_some(p)
    };
    let (mut out, mut found, mut i) = (String::new(), Vec::new(), 0);
    while let Some(c) = text[i..].chars().next() {
        if c.is_whitespace() {
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        let (token, inner, end) = match (c, text[i + c.len_utf8()..].find('"')) {
            ('"', Some(j)) => (&text[i..i + j + 2], &text[i + 1..i + 1 + j], i + j + 2),
            _ => {
                let end = text[i..].find(char::is_whitespace).map_or(text.len(), |j| i + j);
                (&text[i..end], &text[i..end], end)
            }
        };
        i = end;
        if let Some(p) = image(inner) {
            found.push(p);
            i += text[i..].starts_with(' ') as usize;
        } else {
            out.push_str(token);
        }
    }
    (out, found)
}

fn attach(text: &str, images: &[PathBuf], folder: &Path) -> String {
    let paths: String = images.iter().filter_map(|p| crate::remote::seen(folder, p)).map(|p| super::input::path_text(&p)).collect();
    format!("{text} {paths}").trim().to_string()
}

fn update_offer() -> Option<(String, bool)> {
    match crate::update::state() {
        crate::update::State::Found { version, .. } | crate::update::State::Ready(version) => Some((version, false)),
        crate::update::State::Downloading(version) => Some((version, true)),
        _ => None,
    }
}

enum Talk {
    Listening,
    Thinking(bool),
    Speaking(crate::voice::Speech),
}

impl Talk {
    fn state(&self) -> &'static str {
        match self {
            Talk::Listening => "listening",
            Talk::Thinking(_) => "thinking",
            Talk::Speaking(_) => "speaking",
        }
    }
}

fn reply(a: &Agent) -> String {
    let last = a.messages.iter().rposition(|m| m.user).map_or(0, |i| i + 1);
    a.messages.iter().skip(last).filter(|m| !m.thinking && !m.marker).map(|m| crate::voice::prose(&m.text)).collect::<Vec<_>>().join("\n")
}

fn hint(agent: Option<&Agent>, typed: &str) -> String {
    let said: Vec<&str> = agent.map_or(Vec::new(), |a| a.messages.iter().filter(|m| !m.thinking).map(|m| m.text.as_str()).collect());
    crate::voice::context(typed, &said[said.len().saturating_sub(6)..])
}

fn icon_menu(ui: &mut Ui, m: &mut Menu, anchor: Rect, items: &[(&str, &str, &str, Option<bool>)]) -> Option<usize> {
    let (cell, pad, size) = (ui.px(ROW), ui.px(S8), ui.px(16.0));
    let live = !m.closing;
    m.t = (m.t + ui.motion_dt() / if live { super::anim::BASE } else { -super::anim::FAST }).clamp(0.0, 1.0);
    let (w, full) = (cell * items.len() as f32 + pad * 2.0, cell + pad * 2.0);
    let h = (full * super::anim::bezier(super::anim::EASE, m.t)).round();
    let x = (anchor.x + (anchor.w - w) * 0.5).min(ui.size.x - w - pad).max(pad).round();
    let panel = Rect::new(x, anchor.y - ui.px(8.0) - h, w, h);
    m.rect = if h < 2.0 { Rect::default() } else { panel };
    if h < 2.0 {
        return None;
    }
    ui.popup(panel, ui.px(ROUND_CARD), m.t);
    ui.occlude(Rect { h: panel.h + ui.px(8.0), ..panel });
    ui.menus.push(panel);
    let n = items.len();
    if live && ui.key(NamedKey::ArrowRight) {
        m.sel = (m.sel + 1) % n;
    }
    if live && ui.key(NamedKey::ArrowLeft) {
        m.sel = (m.sel + n - 1) % n;
    }
    let mut picked = (live && ui.key(NamedKey::Enter)).then_some(m.sel);
    let spot = |i: usize| Rect::new(x + pad + cell * i as f32, panel.y + pad, cell, cell);
    let over = (0..n).find(|&i| live && ui.input.moved && ui.hovered(spot(i).intersect(&panel)));
    m.sel = over.unwrap_or(m.sel);
    let lit = m.glide(cell * m.sel as f32, over.is_some(), ui.motion_dt());
    ui.fill(Rect { x: x + pad + lit, ..spot(0) }.intersect(&panel), ui.px(ROUND_CARD) - pad, super::HOVER);
    for (i, &(icon, name, about, on)) in items.iter().enumerate() {
        let r = spot(i);
        let seen = r.intersect(&panel);
        if live && ui.hovered(seen) {
            if ui.input.pressed {
                picked = Some(i);
            }
        }
        let off = m.locked.contains(&i);
        let color = if !off && (on == Some(true) || i == m.sel) { TEXT } else { DIM };
        let mark = ui.measure(icon, size, Font::Icon);
        ui.text_in(icon, Rect { x: (r.x + (cell - mark) * 0.5).round(), ..r }, size, [color[0], color[1], color[2], (color[3] as f32 * m.t * if off { 0.4 } else { 1.0 }) as u8], Font::Icon, Some(seen));
        if live {
            let state = on.map_or("", |on| if on { "on" } else { "off" });
            let [spoken, shown] = if state.is_empty() { [String::new(), String::new()] } else { [format!(", {state}"), format!(": {state}")] };
            ui.describe(format!("menu:{i}:{name}"), Role::MenuItem, format!("{name}{spoken}, {about}"), seen);
            ui.hint(r, &format!("{name}{shown}\n{about}"));
        }
    }
    picked.filter(|i| !m.locked.contains(i))
}

fn strayed(ui: &Ui, menu: &Menu, anchor: Rect) -> bool {
    ui.input.pressed && !ui.input.cursor.is_some_and(|p| menu.rect.contains(p) || anchor.contains(p))
}

fn walk(root: &Path) -> Vec<String> {
    let (mut out, mut dirs) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || matches!(name.as_str(), "target" | "node_modules") {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(e.path()),
                Ok(_) => out.extend(e.path().strip_prefix(root).ok().map(|p| p.to_string_lossy().replace('\\', "/"))),
                Err(_) => {}
            }
            if out.len() >= FILES {
                return out;
            }
        }
    }
    out
}

fn fuzzy(files: &[String], q: &str) -> Vec<String> {
    let q = q.to_lowercase();
    let fits = |path: &str| {
        let mut rest = q.chars().peekable();
        path.to_lowercase().chars().for_each(|c| _ = rest.next_if_eq(&c));
        rest.peek().is_none()
    };
    let mut hits: Vec<&String> = files.iter().filter(|f| fits(f)).collect();
    hits.sort_by_key(|f| (!f.rsplit('/').next().unwrap_or(f).to_lowercase().contains(&q), f.len()));
    hits.into_iter().take(MENU_FILES).map(|f| format!("@{f}")).collect()
}

fn arrow(ui: &Ui, key: &Key) -> Option<String> {
    let name = match key {
        Key::Named(NamedKey::ArrowLeft) => "Left",
        Key::Named(NamedKey::ArrowRight) => "Right",
        Key::Named(NamedKey::ArrowUp) => "Up",
        Key::Named(NamedKey::ArrowDown) => "Down",
        _ => return None,
    };
    let mods = ui.input.mods;
    (mods.control_key() || mods.alt_key()).then(|| super::chord(mods, name))
}

pub(super) fn shortcut(ui: &mut Ui, c: &str) -> bool {
    let found = ui.input.keys.iter().position(|k| *k == Key::Shortcut(c.into()) || (!ui.wrote && arrow(ui, k).is_some_and(|a| a == c)));
    found.map(|i| ui.input.keys.remove(i)).is_some()
}

pub(super) fn edge_at(ui: &Ui, r: Rect, c: Vec2) -> Vec2 {
    let (e, arm, round) = (ui.px(6.0), ui.px(24.0), ui.px(16.0));
    let side = |v: f32, lo: f32, len: f32, m: f32| if v < lo + m { -1.0 } else if v > lo + len - m { 1.0 } else { 0.0 };
    let within = |m: f32| Vec2::new(side(c.x, r.x, r.w, m), side(c.y, r.y, r.h, m));
    let (edge, wide) = (within(e), within(arm));
    // a corner takes hold along both edges that meet there and a little way in, not only at its tip
    let tip = Vec2::new(if wide.x < 0.0 { r.x } else { r.x + r.w }, if wide.y < 0.0 { r.y } else { r.y + r.h });
    if wide.x != 0.0 && wide.y != 0.0 && (edge != Vec2::ZERO || c.distance(tip) < round) { wide } else { edge }
}

fn claude_dir(config: &Config) -> Option<PathBuf> {
    config.agent_env().into_iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v))
}

fn cycle(at: usize, step: isize, len: usize) -> usize {
    (at as isize + step).rem_euclid(len as isize) as usize
}

fn item_key(i: usize, colors: usize) -> String {
    match HOTKEYS.get(i) {
        Some(h) => format!("hotkey:{}", h.0),
        None if i == HOTKEYS.len() => "restore".into(),
        None if i == HOTKEYS.len() + 1 + TOGGLES.len() => "fade".into(),
        None if i == HOTKEYS.len() + 2 + TOGGLES.len() => "strands".into(),
        None if i == HOTKEYS.len() + 3 + TOGGLES.len() => "step".into(),
        None if i == HOTKEYS.len() + 4 + TOGGLES.len() => "shell".into(),
        None if i == HOTKEYS.len() + 5 + TOGGLES.len() => "file-editor".into(),
        None if i > HOTKEYS.len() + 5 + TOGGLES.len() + voice_rows::ROWS.len() + colors => format!("launch:{}", i - HOTKEYS.len() - 6 - TOGGLES.len() - voice_rows::ROWS.len() - colors),
        None if i > HOTKEYS.len() + 5 + TOGGLES.len() + voice_rows::ROWS.len() => format!("color:{}", i - HOTKEYS.len() - 6 - TOGGLES.len() - voice_rows::ROWS.len()),
        None => format!("toggle:{}", i - HOTKEYS.len() - 1),
    }
}

/// The Diff tab's file tree, or while searching a field with the matching files below it; returns a picked file.
fn finds(folder: &Path, path: &str, query: &str) -> bool {
    Path::new(path).strip_prefix(folder).map_or(path.to_string(), |r| r.display().to_string()).to_lowercase().contains(query.trim())
}

fn find_files(ui: &mut Ui, p: &mut Panel, input: usize, folder: &Path, all: &[(&str, &[Hunk])], whose: &dyn Fn(&str) -> Option<String>, tree: Rect) -> Option<Option<String>> {
    let (size, row, pad) = (ui.px(12.5), ui.px(ROW_LIST), ui.px(S8));
    let head = Rect { x: tree.x - pad, w: tree.w + pad * 2.0, h: row, ..tree };
    let rest = Rect { y: tree.y + row + ui.px(S4), h: (tree.h - row - ui.px(S4)).max(0.0), ..tree };
    let rel = |path: &str| Path::new(path).strip_prefix(folder).map_or(path.to_string(), |r| r.display().to_string());
    let iw = ui.measure(FIND, size, Font::Icon);
    if !p.finding {
        let icon = Rect::new(head.x + head.w - row, head.y, row, row);
        if ui.button(icon) {
            (p.finding, p.find_sel) = (true, 0);
            ui.set_input(input, "");
        }
        ui.text_in(FIND, Rect { x: icon.x + (row - iw) * 0.5, ..icon }, size, DIM, Font::Icon, None);
        ui.hint(icon, "Search the changed files");
        ui.describe("find-files", Role::Button, "Search the changed files", icon);
        ui.text_in("Changed files", Rect { x: head.x + pad, w: head.w - row - pad, ..head }, size, DIM, Font::Text, Some(head));
        return inspect::file_tree(ui, all, whose, folder, p.diff_file.as_deref(), &mut p.tree_scroll, rest);
    }
    let query = ui.inputs[input].text().to_lowercase();
    let mut paths: Vec<&str> = all.iter().map(|f| f.0).collect();
    paths.dedup();
    let found: Vec<&str> = paths.into_iter().filter(|f| finds(folder, f, &query)).collect();
    p.find_sel = p.find_sel.min(found.len().saturating_sub(1));
    let mut picked = None;
    if ui.key(NamedKey::ArrowDown) {
        p.find_sel = (p.find_sel + 1).min(found.len().saturating_sub(1));
    }
    if ui.key(NamedKey::ArrowUp) {
        p.find_sel = p.find_sel.saturating_sub(1);
    }
    if ui.key(NamedKey::Enter) {
        picked = found.get(p.find_sel).copied();
    }
    if ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.hovered(tree)) {
        p.finding = false;
    }
    ui.fill(head, ui.px(ROUND), HOVER);
    ui.text_in(FIND, Rect { x: head.x + pad, ..head }, size, DIM, Font::Icon, Some(head));
    let field = Rect::new(head.x + pad * 2.0 + iw, head.y + ((row - (size * LINE).round()) * 0.5).round(), head.w - pad * 2.0 - iw - row, (size * LINE).round());
    ui.input_field(input, field, size);
    if !query.is_empty() {
        let clear = Rect::new(head.x + head.w - row, head.y, row, row);
        if ui.button(clear) {
            ui.set_input(input, "");
        }
        let w = ui.measure(CROSS, size, Font::Icon);
        ui.text_in(CROSS, Rect { x: (clear.x + (row - w) * 0.5).round(), ..clear }, size, DIM, Font::Icon, Some(head));
        ui.hint(clear, "Clear the search");
        ui.describe("find-clear", Role::Button, "Clear the search", clear);
    }
    if query.is_empty() {
        ui.text_in("Search files", Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(head));
    }
    let node = ui.access.len();
    ui.describe("find-field", Role::SearchInput, "Search the changed files", head);
    ui.access[node].value = Some(query.clone());
    let view = ui.well(rest);
    if found.is_empty() {
        ui.text_in("No files match", Rect { x: view.x + pad, h: row, ..view }, size, DIM, Font::Text, Some(view));
    }
    for (i, path) in found.iter().enumerate() {
        let r = Rect::new(view.x, view.y + i as f32 * row, view.w, row);
        let shown = r.intersect(&view);
        if shown.h < 1.0 {
            break;
        }
        if i == p.find_sel || ui.hovered(shown) {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        let name = Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().into_owned());
        let at = Rect { x: r.x + pad, w: r.w - pad * 2.0, ..r };
        let nw = ui.text_in(&name, at, size, TEXT, Font::Text, Some(shown));
        let dir = Path::new(&rel(path)).parent().map(|d| d.display().to_string()).unwrap_or_default();
        let dw = ui.text_in(&dir, Rect { x: at.x + nw + pad, w: (at.w - nw - pad).max(0.0), ..at }, ui.px(11.5), DIM, Font::Text, Some(shown));
        let by = whose(path);
        if let Some(by) = &by {
            ui.text_in(inspect::SHARED, Rect { x: at.x + nw + dw + pad * if dw > 0.0 { 2.0 } else { 1.0 }, ..at }, ui.px(12.0), DIM, Font::Icon, Some(shown));
            ui.hint(shown, by);
        }
        ui.describe(format!("found:{i}"), Role::ListItem, by.map_or(rel(path), |by| format!("{}, {by}", rel(path))), shown);
        if ui.clicked(shown) {
            picked = Some(path);
        }
    }
    let picked = picked?;
    p.finding = false;
    Some(Some(picked.to_string()))
}

/// The find bar of a chat; returns the message and the match in it to mark, whether to scroll to it, and how many older messages to load first.
fn find_chat(ui: &mut Ui, p: &mut Panel, input: usize, a: &Agent, bar: Rect) -> (Option<(usize, usize, bool)>, Option<usize>) {
    let (size, pad, row) = (ui.px(12.5), ui.px(8.0), bar.h);
    let close = Rect::new(bar.x + bar.w - row, bar.y, row, row);
    if ui.key(NamedKey::Escape) || ui.button(close) {
        p.finding = false;
        return (None, None);
    }
    let older = if ui.input.mods.shift_key() { -1 } else { 1 };
    let step = if ui.key(NamedKey::Enter) { older } else { ui.key(NamedKey::ArrowUp) as i32 - ui.key(NamedKey::ArrowDown) as i32 };
    let before = ui.inputs[input].text();
    ui.fill(bar, ui.px(ROUND), HOVER);
    let iw = ui.text_in(FIND, Rect { x: bar.x + pad, ..bar }, size, DIM, Font::Icon, Some(bar));
    let line = (size * LINE).round();
    let field = Rect::new(bar.x + pad * 2.0 + iw, bar.y + ((row - line) * 0.5).round(), bar.w - pad * 3.0 - iw - row - ui.px(90.0), line);
    ui.input_field(input, field, size);
    let typed = ui.inputs[input].text();
    let query = typed.trim().to_lowercase();
    if typed.is_empty() {
        ui.text_in("Search this chat", Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(bar));
    }
    ui.find = query.clone();
    let mut found = Vec::new();
    let pins = ui.pins.clone();
    for (i, m) in a.messages.iter().enumerate().rev().filter(|m| !query.is_empty() && !m.1.marker) {
        let text = inspect::shown_text(m, &pins);
        let sent = if m.user { ui.attached(text) } else { None };
        let n = ui.occurrences(sent.as_ref().map_or(text, |s| &s.0), !m.user && !m.thinking);
        found.extend((0..n).rev().map(|k| (false, i, k)));
    }
    earlier(p, a, &query);
    found.extend(p.older.iter().flat_map(|o| o.hits.iter().map(|&(j, k)| (true, j, k))));
    p.find_sel = if typed == before { (p.find_sel as i32 + step).rem_euclid(found.len().max(1) as i32) as usize } else { 0 };
    let count = match (query.is_empty(), found.len()) {
        (true, _) => String::new(),
        (false, 0) => "No matches".into(),
        (false, n) => format!("{} of {n}", p.find_sel + 1),
    };
    let cw = ui.measure(&count, size, Font::Text);
    ui.text_in(&count, Rect { x: close.x - cw - pad * 0.5, ..bar }, size, DIM, Font::Text, Some(bar));
    let w = ui.measure(CROSS, size, Font::Icon);
    ui.text_in(CROSS, Rect { x: (close.x + (row - w) * 0.5).round(), ..close }, size, DIM, Font::Icon, Some(bar));
    ui.hint(close, "Close the search (Esc)");
    ui.describe("find-close", Role::Button, "Close the search", close);
    let node = ui.access.len();
    ui.describe("find-field", Role::SearchInput, "Search this chat, Enter for the match before, Shift+Enter for the one after", Rect { w: bar.w - row, ..bar });
    ui.access[node].value = Some(if count.is_empty() { typed.clone() } else { format!("{typed}, {count}") });
    let moved = typed != before || step != 0 || (!a.lean && std::mem::take(&mut p.find_jump));
    match found.get(p.find_sel) {
        Some(&(false, i, k)) => (Some((i, k, moved)), None),
        Some(&(true, j, _)) if moved => {
            p.find_jump = true;
            (None, Some(a.past.len() - j.saturating_sub(OLDER_AROUND)))
        }
        _ => (None, None),
    }
}

struct Older {
    id: String,
    query: String,
    past: usize,
    hits: Vec<(usize, usize)>,
}

const CLOUD_DRAFT: &str = "/cloud";
const OLDER_AROUND: usize = 6;
const OLDER_PART: usize = 16;
const LOADED_MOST: usize = 4 * crate::agents::MESSAGES;

fn earlier(p: &mut Panel, a: &Agent, query: &str) {
    if p.older.as_ref().is_some_and(|o| o.id == a.id && o.query == query && o.past == a.past.len()) {
        return;
    }
    let counts = a.past.iter().enumerate().rev().filter(|(_, m)| !query.is_empty() && !m.marker).map(|(j, m)| (j, m.text.to_lowercase().matches(query).count()));
    let hits = counts.flat_map(|(j, n)| (0..n).rev().map(move |k| (j, k))).collect();
    p.older = Some(Older { id: a.id.clone(), query: query.into(), past: a.past.len(), hits });
}

/// Pill tabs along the top of `view`; returns a clicked tab other than `at`.
pub(super) fn pills(ui: &mut Ui, names: &[&str], at: usize, pos: [f32; 2], view: Rect, key: &str, tips: &[String]) -> Option<usize> {
    pills_in(ui, names, at, pos, view, view, key, tips)
}

pub(super) fn pills_in(ui: &mut Ui, names: &[&str], at: usize, pos: [f32; 2], view: Rect, clip: Rect, key: &str, tips: &[String]) -> Option<usize> {
    let (h, size) = (ui.px(ROW_LIST), ui.px(13.0));
    let mut spans = Vec::with_capacity(names.len());
    let mut tx = view.x;
    let widths: Vec<f32> = names.iter().map(|name| ui.measure(name, size, Font::Text)).collect();
    let n = names.len().max(1) as f32;
    let pad = ((view.w - widths.iter().sum::<f32>() - ui.px(2.0) * (n - 1.0)) / n).clamp(ui.px(S8), ui.px(S24));
    for w in widths {
        spans.push(Rect::new(tx, view.y, w + pad, h));
        tx += w + pad + ui.px(2.0);
    }
    let track = Rect::new(view.x, view.y, tx - view.x - ui.px(2.0), h);
    ui.fill(track.intersect(&clip), ui.px(ROUND), HOVER);
    if at < names.len() {
        tab_mark(ui, stretched(&spans, pos), clip);
    }
    let mut picked = None;
    for (i, (span, name)) in spans.into_iter().zip(names).enumerate() {
        let hit = ui.reach(span).intersect(&clip);
        if ui.clicked(hit) && i != at {
            picked = Some(i);
        }
        let near = if at < names.len() { covered(pos, i) } else { 0.0 };
        let node = ui.access.len();
        ui.describe(format!("{key}:{name}"), Role::Tab, tips[i].clone(), hit);
        ui.access[node].value = (i == at).then(|| "selected".into());
        ui.text_in(name, Rect { x: span.x + pad / 2.0, ..span }, size, blend(DIM, TEXT, near), Font::Text, Some(clip));
    }
    picked
}

pub(super) fn tab_mark(ui: &mut Ui, tab: Rect, clip: Rect) {
    ui.fill(tab.intersect(&clip), ui.px(ROUND), super::TAB);
    let (inset, thick) = (ui.px(8.0).min(tab.w * 0.25), ui.px(2.0));
    ui.fill(Rect::new(tab.x + inset, tab.y + tab.h - thick, (tab.w - inset * 2.0).max(0.0), thick).intersect(&clip), thick * 0.5, super::TAB_MARK);
}

pub(super) struct RailRow {
    pub icon: &'static str,
    pub name: String,
    pub tag: String,
    pub key: String,
    pub tip: String,
}

pub(super) fn rail_step(ui: &Ui) -> f32 {
    ui.px(ROW)
}

fn rail_fit(ui: &Ui, room: f32, rows: usize) -> f32 {
    (room / rows as f32).floor().clamp(ui.px(22.0), rail_step(ui))
}

pub(super) fn rail(ui: &mut Ui, rows: &[RailRow], at: usize, [l, r]: [f32; 2], (top, step): (f32, f32), view: Rect) -> Option<usize> {
    let (h, size, small, pad) = (step, ui.px(13.0), ui.px(11.0), ui.px(S12));
    if at < rows.len() {
        let pill = Rect::new(view.x, top + l * step, view.w, (r - l) * step + h);
        ui.fill(pill.intersect(&view), ui.px(ROUND), SELECTED);
    }
    let mut picked = None;
    for (i, row) in rows.iter().enumerate() {
        let span = Rect::new(view.x, top + i as f32 * step, view.w, h);
        let shown = span.intersect(&view);
        if shown.h < 1.0 {
            continue;
        }
        if ui.hovered(shown) && i != at {
            ui.fill(shown, ui.px(ROUND), HOVER);
        }
        if ui.clicked(shown) {
            picked = Some(i);
        }
        let near = if at < rows.len() { covered([l, r], i) } else { 0.0 };
        let color = blend(DIM, TEXT, near);
        let mut x = span.x + pad;
        if !row.icon.is_empty() {
            ui.text_in(row.icon, Rect { x, ..span }, size, color, Font::Icon, Some(view));
            x += ui.px(24.0);
        }
        let tag_w = if row.tag.is_empty() { 0.0 } else { ui.measure(&row.tag, small, Font::Text) };
        ui.text_in(&row.tag, Rect { x: span.x + span.w - pad - tag_w, w: tag_w, ..span }, small, DIM, Font::Text, Some(view));
        let name = ui.fit(&row.name, size, Font::Text, span.x + span.w - pad * 1.5 - tag_w - x);
        ui.text_in(&name, Rect { x, ..span }, size, color, Font::Text, Some(view));
        let node = ui.access.len();
        ui.describe(row.key.clone(), Role::Tab, row.tip.clone(), shown);
        ui.access[node].value = (i == at).then(|| "selected".into());
    }
    picked
}

pub(super) fn search_bar(ui: &mut Ui, input: usize, field: Rect, typing: bool, ghost: &str, tip: &str, key: &str) {
    let (size, small) = (ui.px(14.0), ui.px(12.0));
    let query = ui.inputs[input].text();
    ui.fill(field, ui.px(ROUND), if typing { HOVER } else { super::KEY });
    let icon_w = ui.measure(FIND, small, Font::Icon) + ui.px(8.0);
    ui.text_in(FIND, Rect { x: field.x + ui.px(S8), ..field }, small, DIM, Font::Icon, Some(field));
    let line = (size * LINE).round();
    let text = Rect::new(field.x + ui.px(S8) + icon_w, field.y + ((field.h - line) * 0.5).round(), field.w - icon_w - ui.px(S8) - field.h, line);
    if !query.is_empty() {
        let clear = Rect::new(field.x + field.w - field.h, field.y, field.h, field.h);
        if ui.button(clear) {
            ui.set_input(input, "");
        }
        let w = ui.measure(CROSS, small, Font::Icon);
        ui.text_in(CROSS, Rect { x: (clear.x + (clear.w - w) * 0.5).round(), ..clear }, small, DIM, Font::Icon, Some(field));
        ui.hint(clear, "Clear the search");
        ui.describe(format!("{key}-clear"), Role::Button, "Clear the search", clear);
    }
    if typing {
        ui.input_field(input, text, size);
    } else {
        ui.input_text(input, text);
    }
    let query = ui.inputs[input].text();
    if query.is_empty() {
        ui.text_in(ghost, Rect { x: text.x + ui.caret_room(), ..text }, size, DIM, Font::Text, Some(field));
        ui.hint(text, tip);
    }
    let n = ui.access.len();
    ui.describe(format!("{key}-search"), Role::SearchInput, format!("{ghost}, Ctrl+F"), field);
    ui.access[n].value = Some(query);
}

/// Where each row of a list starts and how much of it shows when a run of rows folding open or shut shows `open` of its height, and the list's whole height.
pub(super) fn fold_tops(open: &[f32], row: f32) -> (Vec<(f32, f32)>, f32) {
    let (mut y, mut tops) = (0.0, Vec::with_capacity(open.len()));
    while tops.len() < open.len() {
        let e = open[tops.len()];
        let n = if e < 1.0 { open[tops.len()..].iter().take_while(|&&f| f == e).count() } else { 1 };
        let h = (row * n as f32 * e).round();
        tops.extend((0..n).map(|k| (y + k as f32 * row, (h - k as f32 * row).clamp(0.0, row))));
        y += h;
    }
    (tops, y)
}

fn current_step(a: &Agent, kind: &str) -> Option<String> {
    let call = |s: &crate::agents::Step| format!("{} {}", s.tool, s.arg);
    let text = match kind {
        "off" => None,
        "tool" => a.steps.back().map(call),
        "file" => a.steps.iter().rev().find(|s| FILE_TOOLS.contains(&s.tool.as_str())).map(call),
        "text" => a.messages.iter().rev().find(|m| !m.user && !m.thinking).and_then(|m| super::markdown::plain(&m.text).lines().rev().find(|l| !l.trim().is_empty()).map(String::from)),
        "error" => a.error.clone(),
        _ => {
            let todo = a.todos.iter().find(|t| t.status == "in_progress").map(|t| if t.active.is_empty() { &t.text } else { &t.active }).cloned();
            todo.or_else(|| a.steps.back().map(call))
        }
    }?;
    Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty())
}

fn choice_chip(ui: &mut Ui, value: &str, label: Rect, r: Rect, view: Rect) -> Rect {
    let small = ui.px(12.0);
    let cw = ui.measure(value, small, Font::Text) + ui.px(S8 * 3.0 + 10.0);
    let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, r.h - ui.px(S8));
    ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
    ui.text_in(value, Rect { x: key.x + ui.px(S8), ..key }, small, TEXT, Font::Text, Some(view));
    ui.text_in(CHEVRON_DOWN, Rect { x: key.x + key.w - ui.px(S8 + 10.0), y: key.y + ui.px(1.0), ..key }, ui.px(10.0), DIM, Font::Icon, Some(view));
    key
}

fn icon_chip(ui: &mut Ui, key: &str, icon: &str, right: f32, r: Rect, view: Rect) -> Rect {
    let w = ui.px(30.0);
    let chip = Rect::new(right - w, r.y + ui.px(S4), w, r.h - ui.px(S8));
    ui.fill(chip.intersect(&view), ui.px(ROUND), if ui.hovered(chip) { KEY_HOVER } else { super::KEY });
    let size = ui.px(13.0) * ui.squeeze(key, chip);
    let iw = ui.measure(icon, size, Font::Icon);
    ui.text_in(icon, Rect { x: chip.x + (w - iw) * 0.5, ..chip }, size, TEXT, Font::Icon, Some(view));
    chip
}

fn plugin_on(own: &Value, under: &[Value], id: &str) -> bool {
    under.iter().chain([own]).rev().find_map(|v| v["enabledPlugins"][id].as_bool()).unwrap_or(false)
}

pub(super) fn switch_track(ui: &Ui, right: f32, r: Rect) -> Rect {
    let (w, h) = (ui.px(30.0), ui.px(16.0));
    Rect::new(right - w, r.y + ((r.h - h) * 0.5).round(), w, h)
}

pub(super) fn word_chip(ui: &mut Ui, word: &str, right: f32, r: Rect, view: Rect) -> Rect {
    let small = ui.px(12.0);
    let w = ui.measure(word, small, Font::Text) + ui.px(S16);
    let key = Rect::new(right - w, r.y + ui.px(S4), w, r.h - ui.px(S8));
    ui.fill(key.intersect(&view), ui.px(ROUND), if ui.hovered(key) { KEY_HOVER } else { super::KEY });
    ui.text_in(word, Rect { x: key.x + ui.px(S8), ..key }, small, TEXT, Font::Text, Some(view));
    key
}

fn known_id(k: usize) -> String {
    KNOWN[k].0.to_lowercase().replace(' ', "-")
}

fn has_known(list: &[crate::agents::settings::Server], k: usize) -> bool {
    list.iter().any(|s| s.target.trim_end_matches('/') == KNOWN[k].2 || s.name == known_id(k) || s.name == format!("claude.ai {}", KNOWN[k].0))
}

fn known_word(k: usize) -> &'static str {
    match KNOWN[k].4 {
        Some(CLAUDE_CONNECTORS) => "Open claude.ai",
        Some(_) => "Guide",
        None => "Add",
    }
}

fn known_tip(k: usize) -> String {
    KNOWN[k].4.map_or("Adds it for every folder; sign in once it is listed under Active".into(), |page| format!("Opens {page}"))
}

fn connector_field(ui: &mut Ui, input: usize, (area, r, view): (Rect, Rect, Rect), focused: bool, ghost: &str, (key, what): (&str, &str)) {
    let size = ui.px(13.0);
    let h = (size * LINE).round();
    let field = Rect::new(area.x, r.y + ((r.h - h) * 0.5).round(), area.w, h);
    let text = ui.inputs[input].text();
    if text.is_empty() {
        ui.text_in(ghost, Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(view));
    }
    ui.describe(key, Role::TextInput, what, r.intersect(&view));
    let node = ui.access.len() - 1;
    ui.access[node].value = Some(text);
    if focused {
        ui.input_field(input, field, size);
    } else {
        ui.input_text(input, field);
    }
}

fn below_line(ui: &Ui, r: Rect) -> Rect {
    let gap = ui.px(S12);
    Rect { y: r.y + gap, h: (r.h - gap).max(0.0), ..r }
}

fn split_lines(ui: &mut Ui, card: Rect, top: f32, content: f32) {
    let one = ui.px(1.0).round().max(1.0);
    ui.fill(Rect::new(card.x, top.round(), card.w, one), 0.0, super::HAIR);
    let y = top.round() + one;
    ui.fill(Rect::new((content - ui.px(S24)).round(), y, one, (card.y + card.h - y).max(0.0)), 0.0, super::HAIR);
}

fn pins_row(pin: &str, row: &str) -> bool {
    pin == row || GROUPS.iter().any(|g| g.id == row && g.tabs.iter().any(|t| t.0 == pin))
}

fn counts_tasks(id: &str) -> bool {
    id == "tasks" || id == GROUPS[MANAGE].id
}

pub(super) fn stoppable(v: &View, a: &Agent) -> bool {
    let mut root = a;
    while let Some(p) = root.parent.as_deref().and_then(|p| v.store.get(p)) {
        root = p;
    }
    a.busy() && (v.live)(&root.id)
}

fn look_up_versions(out: &Mutex<[(Option<String>, Option<String>); PROVIDERS.len()]>, which: [bool; PROVIDERS.len()]) {
    for (k, p) in PROVIDERS.iter().enumerate().filter(|(k, _)| which[*k]) {
        let found = crate::agents::acp::versions(p);
        out.lock().unwrap()[k] = found;
    }
}

impl Shell {
    pub fn new(ui: &mut Ui, config: Config) -> Self {
        let sessions = super::sessions::Sessions::new(ui);
        let (moded, roled) = (sessions.modes(), sessions.roles());
        let (accounts, config_dir) = (crate::accounts::list(), claude_dir(&config));
        let console_t = (config.layout == "console") as u8 as f32;
        let lit = config.light(false);
        Shell {
            want: Some(config.folder.clone().unwrap_or_default()),
            config,
            commands: HashMap::new(),
            latest_commands: Vec::new(),
            notice: None,
            notice_ok: false,
            resume_offer: None,
            handoff: None,
            unrouted: false,
            skip_rule: None,
            handoffs: Default::default(),
            dictation: None,
            ending: Vec::new(),
            talk: None,
            notice_at: (String::new(), 0.0),
            usage_open: false,
            choice: 0,
            span: 0.0,
            bar_total: 0.0,
            veil: 0.0,
            compose: false,
            greeted: crate::context::now() as usize,
            field: None,
            field_h: 0.0,
            bar_mark: 0,
            widths: [SIDEBAR, COLUMN],
            stack: Vec::new(),
            stack_cells: Vec::new(),
            stack_room: SIDES,
            stack_back: true,
            cramped: false,
            shares: Vec::new(),
            sash: None,
            lift: None,
            divide: None,
            lane: None,
            usage_at: "claude",
            usage_card: None,
            usage_quiet: false,
            bar_w: Default::default(),
            bar_slots: Vec::new(),
            undo: None,
            transcripts: HashMap::new(),
            files: HashMap::new(),
            shelled: Arc::default(),
            env_seen: (f32::MIN, 0),
            standards_seen: (f32::MIN, [false; 4]),
            own_compact: (f32::MIN, compact::Own::default()),
            sessions,
            repos: Default::default(),
            git_menu: None,
            handoff_menu: None,
            card_menu: None,
            more: None,
            speed: None,
            bar_at: Default::default(),
            bar_stops: Vec::new(),
            palette: None,
            leave: None,
            palette_input: ui.new_input(),
            palette_recent: Vec::new(),
            replay: None,
            import: None,
            devices: Default::default(),
            importing: (Vec::new(), 0, false),
            group_at: [0; GROUPS.len()],
            code: source_card::Code::default(),
            turn_to: None,
            went: None,
            usage_read: f32::MIN,
            made: (f32::MIN, Vec::new()),
            library: library_card::Library::new(ui.new_input()),
            reveal: None,
            roots: Vec::new(),
            settings_tab: 0,
            notes: inspect::load_notes(),
            task_output: HashMap::new(),
            moded,
            roled,
            next_role: String::new(),
            roles_menu: None,
            wearer: Default::default(),
            context_use: HashMap::new(),
            context_card: None,
            files_card: None,
            peeked: None,
            palette_chats: None,
            palette_said: None,
            fly: None,
            task_asked: f32::MIN,
            settings_pill: Rubber::default(),
            claude_page: 0,
            claude_pill: Rubber::default(),
            terms: HashMap::new(),
            shelved: HashMap::new(),
            previews: Default::default(),
            apps: Default::default(),
            statuslines: if cfg!(test) { Default::default() } else { crate::agents::statusline::Statuslines::new(&std::env::home_dir().unwrap_or_default()) },
            card: None,
            tip_card: None,
            resize: Vec2::ZERO,
            pressed: None,
            panels: Vec::new(),
            spare: vec![ui.new_input()],
            open: false,
            pick: None,
            focus: None,
            zoom: None,
            zoom_t: 0.0,
            console_t,
            system_light: false,
            room: Vec2::INFINITY,
            lit,
            turning: false,
            wipe: None,
            wipe_from: None,
            was_console: false,
            grid: Vec::new(),
            grid_loaded: false,
            restore: Vec::new(),
            away: Vec::new(),
            sown: 0.0,
            grid_wait: 0.0,
            adopt: false,
            regain: None,
            trail: Vec::new(),
            trail_at: 0,
            shut: Vec::new(),
            pane: None,
            low_h: 0.0,
            berths: HashMap::new(),
            aimed: None,
            ghost: None,
            ghost_at: Rect::default(),
            shift: 0.0,
            column: None,
            main: None,
            complete: Menu::default(),
            shown: Vec::new(),
            queued: HashMap::new(),
            drafts: HashMap::new(),
            drafts_file: None,
            drafts_saved: Vec::new(),
            drafts_checked: 0.0,
            drafts_job: None,
            sessions_top: false,
            prompts: crate::config::prompts_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
            labels: Vec::new(),
            drop: None,
            binding: None,
            flash: None,
            row: None,
            review: None,
            asked: Asked::default(),
            picker: None,
            git_diffs: Cache::default(),
            git_refs: Cache::default(),
            diff_menu: None,
            find_input: ui.new_input(),
            search_input: ui.new_input(),
            other_input: ui.new_input(),
            claude_for: None,
            rewind_menu: None,
            turned: Vec::new(),
            accounts: (false, accounts),
            account_slot: Arc::default(),
            sample: None,
            clis: (f32::MIN, [false; PROVIDERS.len()]),
            signed: (f32::MIN, Arc::default()),
            versions: (false, Arc::default()),
            cli_jobs: Default::default(),
            removing: None,
            always: false,
            ran: Arc::default(),
            ran_at: 0.0,
            catalog: Arc::default(),
            catalog_asked: false,
            plugins_found: Vec::new(),
            config_dir,
            prompted: Arc::default(),
            connectors: Arc::default(),
            setup: Arc::default(),
            dispatch: Vec::new(),
            serving: None,
            setup_auto: true,
            remote_for: None,
            remote_draft: None,
            remote_hubs: HashMap::new(),
            remote_watch: None,
            want_remotes: false,
            secret: String::new(),
            distros: Arc::default(),
            memory: Arc::default(),
            memory_at: 0.0,
            transcript_paths: Cache::default(),
            planning: None,
            undoing: None,
            pilot: crate::pr::Pilot::default(),
            skills: Arc::default(),
            share: Arc::default(),
            history: Default::default(),
            system: Default::default(),
            stashes: HashMap::new(),
            doctor: Arc::default(),
            adapter: String::new(),
            release: Arc::default(),
            find: None,
            reopen: None,
            rules: Vec::new(),
        }
    }

    fn pressing(&self, id: &str) -> Option<(bool, f32)> {
        self.pressed.as_ref().filter(|p| p.0 == id).map(|p| (p.1, p.2))
    }

    pub fn prompt_open(&self) -> bool {
        self.open
    }

    pub fn wants_keys(&self) -> bool {
        self.open || self.sessions.searching() || self.focus.is_some() || self.blocks_hover()
    }

    pub fn blocks_hover(&self) -> bool {
        self.config.first_run || self.leaving() || self.usage_open || self.bar_menu().is_some()
            || [self.more.as_ref(), self.speed.as_ref(), self.roles_menu.as_ref(), self.palette.as_ref()].into_iter().flatten().any(|m| !m.closing)
    }

    pub fn keep_mode(&mut self, id: &str, mode: &str) {
        if self.moded.insert(id.into(), mode.into()).as_deref() != Some(mode) {
            self.sessions.keep_mode(id, mode);
        }
    }

    pub fn lists_sessions(&self) -> bool {
        self.sessions.open
    }

    pub fn pinned_chats(&self) -> Vec<String> {
        self.sessions.pinned_chats()
    }

    pub fn hidden_sessions(&self) -> Vec<String> {
        self.sessions.hidden(&self.config)
    }

    pub fn console(&self) -> bool {
        self.config.layout == "console"
    }

    pub fn flat(&self) -> bool {
        self.console() && self.console_t >= 1.0
    }

    pub fn zoom_for(&mut self, logical: Vec2) -> f32 {
        self.room = logical;
        let fits = ((logical.x / LEAST_ROOM.x).min(logical.y / LEAST_ROOM.y) * 10.0 + 0.01).floor() / 10.0;
        if self.console() { (self.config.zoom as f32 / 100.0).min(fits.max(1.0)) } else { 1.0 }
    }

    fn set_zoom(&mut self, percent: i64) {
        self.config.set_zoom(percent);
        self.config.save();
        let (zoom, now) = (self.config.zoom, (self.zoom_for(self.room) * 100.0).round() as u32);
        let said = if self.console() && now < zoom { format!("Zoom {zoom}%, shown at {now}% until the window is bigger") } else { format!("Zoom {zoom}%") };
        (self.notice_ok, self.notice) = (true, Some(said));
    }

    fn turn(&mut self, ui: &mut Ui) {
        (ui.snap, ui.wipe) = (false, None);
        if let Some((at, t)) = self.wipe.take() {
            let t = t + ui.dt / REVEAL;
            self.wipe = (t < 1.0).then_some((at, t));
        }
        let want = self.config.light(self.system_light);
        if want != self.lit && self.wipe.is_none() {
            let staged = std::mem::take(&mut self.turning);
            if !staged && self.flat() && !ui.reduced {
                (self.turning, ui.snap) = (true, true);
            } else {
                self.lit = want;
                let from = self.wipe_from.take().unwrap_or(ui.size * 0.5);
                self.wipe = staged.then_some((from, 0.0));
            }
        }
        ui.wipe = self.wipe.map(|(at, t)| (at, bezier(REVEAL_EASE, t)));
        let t = ((ui.flat - 0.1) / 0.25).clamp(0.0, 1.0);
        ui.light = if self.lit { t * t * (3.0 - 2.0 * t) } else { 0.0 };
    }

    pub fn covers_scene(&self) -> bool {
        self.zoomed() || self.flat()
    }

    pub fn zoomed(&self) -> bool {
        self.zoom.as_ref().is_some_and(|z| !z.leaving) && self.zoom_t >= 1.0
    }

    fn toggle_zoom(&mut self) {
        if let Some(z) = self.zoom.as_mut().filter(|z| !z.leaving) {
            z.leaving = true;
            let back = (z.expanded, z.offset);
            if let Some(p) = self.panels.iter_mut().find(|p| p.aim.as_deref() == Some(z.id.as_str())) {
                (p.expanded, p.offset) = back;
            }
            return;
        }
        let chat = self.panels.last().filter(|p| self.open && !p.closing && !p.card()).and_then(|p| p.aim.clone());
        let Some(id) = chat else {
            (self.notice_ok, self.notice) = (false, Some("Open a chat first".into()));
            return;
        };
        if self.zoom.as_ref().is_some_and(|z| z.id != id) {
            self.unzoom();
        }
        let p = self.panels.last_mut().expect("the chat to focus");
        match &mut self.zoom {
            Some(z) => {
                z.leaving = false;
                (z.expanded, z.offset) = (p.expanded, p.offset);
            }
            None => self.zoom = Some(Zoom { id, expanded: p.expanded, offset: p.offset, sessions: self.sessions.open, leaving: false }),
        }
        p.expanded = true;
        (self.sessions.open, self.sessions.searching, self.sessions.rect, self.sessions_top) = (false, false, None, false);
    }

    fn unzoom(&mut self) {
        let Some(z) = self.zoom.take() else { return };
        if let Some(p) = self.panels.iter_mut().find(|p| p.aim.as_deref() == Some(z.id.as_str())) {
            (p.expanded, p.offset) = (z.expanded, z.offset);
        }
        self.sessions.open |= z.sessions;
        self.zoom_t = 0.0;
    }

    fn zoom_step(&mut self, ui: &mut Ui) {
        if self.sessions.open && self.zoom.as_ref().is_some_and(|z| !z.leaving) {
            self.toggle_zoom();
        }
        if shortcut(ui, self.config.key("focus")) {
            self.toggle_zoom();
        }
        let top = self.panels.last().filter(|p| self.open && !p.closing).and_then(|p| p.aim.as_deref());
        if self.zoom.as_ref().is_some_and(|z| !z.leaving && top != Some(z.id.as_str())) {
            self.toggle_zoom();
        }
        let Some(z) = &self.zoom else { return };
        let step = ui.motion_dt() / BASE;
        self.zoom_t = (self.zoom_t + if z.leaving { -step } else { step }).clamp(0.0, 1.0);
        if z.leaving && self.zoom_t <= 0.0 {
            self.unzoom();
        }
    }

    pub fn focus_bar(&mut self) {
        self.focus = Some(2);
    }

    pub fn focus_key(&self) -> Option<String> {
        if self.open {
            return Some(match self.panels.last() {
                Some(p) if p.settings && p.adding.is_some() => "account-field".into(),
                Some(p) if p.settings && p.typing.is_some() => "number-field".into(),
                Some(p) if p.settings && p.finding => "settings-search".into(),
                Some(p) if self.library.typing && p.group().is_some_and(|g| g.0 == library_card::LIBRARY) => "library-search".into(),
                Some(p) if p.notes && p.finding => "notes-search".into(),
                Some(p) if p.settings => item_key(self.row.unwrap_or(0), self.color_rows().len()),
                Some(p) if p.claude && p.adding.is_some() => "claude-field".into(),
                Some(p) if p.claude => format!("claude:{}", p.row.unwrap_or(0)),
                _ => "prompt".into(),
            });
        }
        self.focus.and_then(|i| self.bar_stops.get(i)).cloned()
    }

    pub fn holds_clicks(&self) -> bool {
        let pinned = if self.open { self.panels.last().is_some_and(|p| p.pinned) } else { self.sessions.searching() && self.sessions.pinned };
        self.wants_keys() && !pinned
    }

    fn dismiss(&mut self) {
        let console = self.console();
        for p in self.panels.iter_mut().filter(|p| !p.closing && !p.pinned && !(console && (p.spot().is_some() || p.side()))) {
            p.closing = true;
            self.away.extend(p.aim.clone().filter(|id| self.grid.iter().flatten().any(|x| x == id)).map(|id| (id, false)));
        }
    }

    fn settle(&mut self, ui: &mut Ui, store: &Store) {
        if !std::mem::replace(&mut self.grid_loaded, true) {
            self.grid = self.sessions.grid();
            self.widths = self.sessions.widths().unwrap_or(self.widths);
            self.restore = self.grid.iter().flatten().cloned().collect();
            self.grid_wait = 30.0;
        }
        self.grid_wait -= ui.dt;
        let chats = |s: &Shell| -> Vec<String> { s.panels.iter().filter(|p| !p.closing && !p.card()).filter_map(|p| p.spot().map(String::from)).collect() };
        let open = chats(self);
        self.sown -= ui.dt;
        if self.panels.iter().any(|p| p.slotted && p.sent && p.closing) && self.grid.iter().flatten().any(|x| x == FRESH) {
            self.sown = SOWN;
        }
        if self.sown > 0.0 && !open.iter().any(|id| id == FRESH) {
            let made = open.iter().find(|id| !self.grid.iter().flatten().any(|x| x == *id));
            if let Some((seat, id)) = self.grid.iter_mut().flatten().find(|x| *x == FRESH).zip(made) {
                (*seat, self.sown) = (id.clone(), 0.0);
            }
        }
        for id in std::mem::take(&mut self.restore) {
            if open.contains(&id) {
            } else if store.get(&id).is_some() {
                self.open_aimed(ui, id);
            } else if self.grid_wait > 0.0 {
                self.restore.push(id);
            }
        }
        let (open, waiting) = (chats(self), self.restore.clone());
        let sown = self.sown > 0.0;
        for id in self.grid.iter().flatten().filter(|id| *id != FRESH && !open.contains(id) && !waiting.contains(id)) {
            self.shut.retain(|x| x != id);
            self.shut.push(id.clone());
        }
        self.shut.drain(..self.shut.len().saturating_sub(SHUT));
        self.grid.iter_mut().for_each(|c| c.retain(|id| open.contains(id) || waiting.contains(id) || (sown && id == FRESH)));
        self.grid.retain(|c| !c.is_empty());
        let known: Vec<String> = self.grid.iter().flatten().cloned().collect();
        let adopt = std::mem::take(&mut self.adopt);
        for id in open.iter().filter(|id| !known.contains(id)) {
            let adopt = adopt || self.regain.take_if(|r| r == id).is_some();
            let seat = self.pane.clone().filter(|_| !adopt).and_then(|a| self.grid.iter().enumerate().find_map(|(c, col)| Some((c, col.iter().position(|x| *x == a)?))));
            let out = match seat {
                Some((c, r)) => Some(std::mem::replace(&mut self.grid[c][r], id.clone())),
                None => place(&mut self.grid, id.clone()),
            };
            if let Some(p) = out.and_then(|gone| self.panels.iter_mut().find(|p| p.spot() == Some(gone.as_str()))) {
                p.closing = true;
                self.away.extend(p.aim.clone().filter(|_| p.pinned).map(|id| (id, true)));
            }
        }
        let ids: Vec<String> = self.grid.iter().flatten().cloned().collect();
        self.pane = self.panels.iter().rev().filter(|p| !p.closing && !p.card()).filter_map(|p| p.spot().map(String::from)).find(|id| ids.contains(id));
        if let Some(id) = self.pane.clone().filter(|id| id != FRESH && self.restore.is_empty() && self.trail.get(self.trail_at) != Some(id)) {
            self.trail.truncate(self.trail_at + 1);
            self.trail.push(id);
            self.trail.drain(..self.trail.len().saturating_sub(TRAIL));
            self.trail_at = self.trail.len() - 1;
        }
        let chats: Vec<Vec<String>> = self.grid.iter().map(|c| c.iter().filter(|id| *id != FRESH).cloned().collect()).filter(|c: &Vec<String>| !c.is_empty()).collect();
        self.sessions.keep_grid(&chats);
        if self.console_t >= 1.0 && self.restore.is_empty() && !self.config.first_run && self.panels.iter().all(|p| p.closing || (p.side() && !self.cramped)) {
            self.open_prompt(ui, "");
        }
        if !self.open {
            if let Some(i) = self.panels.iter().rposition(|p| !p.closing) {
                let top = self.panels.remove(i);
                self.panels.push(top);
                self.open = true;
            }
        }
    }

    fn pages(&self, back: bool) -> Vec<usize> {
        let here = self.pane.as_ref() == self.trail.get(self.trail_at);
        let all: Vec<usize> = if back { (0..self.trail.len().min(self.trail_at + !here as usize)).rev().collect() } else { (self.trail_at + 1..self.trail.len()).collect() };
        all.into_iter().filter(|&i| self.pane.as_ref() != Some(&self.trail[i])).collect()
    }

    fn page(&mut self, ui: &mut Ui, store: &Store, back: bool) -> Option<Action> {
        let to = self.pages(back).into_iter().find(|&i| self.kept(store, &self.trail[i]))?;
        self.trail_at = to;
        self.bring(ui, store, self.trail[to].clone())
    }

    fn reopen(&mut self, ui: &mut Ui, store: &Store) -> Option<Action> {
        while let Some(id) = self.shut.pop() {
            if !self.grid.iter().flatten().any(|x| *x == id) && self.kept(store, &id) {
                self.regain = self.pane.as_ref().filter(|p| *p != FRESH).map(|_| id.clone());
                return self.bring(ui, store, id);
            }
        }
        None
    }

    fn kept(&self, store: &Store, id: &str) -> bool {
        store.get(id).is_some() || (!self.pilot.demo && crate::agents::chats::get(id).is_some())
    }

    fn bring(&mut self, ui: &mut Ui, store: &Store, id: String) -> Option<Action> {
        if store.get(&id).is_none() {
            return Some(Action::Open(id));
        }
        self.open_aimed(ui, id);
        None
    }

    fn dock(&mut self, ui: &mut Ui, store: &Store) {
        if let Some((f, to, _)) = self.field.filter(|_| self.compose && ui.input.pressed && self.shown.is_empty()) {
            let own = Rect::new(f.x.min(to.x), f.y - ui.px(24.0), f.w.max(to.w), f.h + ui.px(24.0));
            self.compose = ui.input.cursor.is_none_or(|c| own.contains(c));
        }
        self.berths.clear();
        (self.aimed, self.ghost) = (None, None);
        if self.divide.is_some() && !ui.input.down {
            self.divide = None;
            self.config.save();
        }
        if let Some((id, from)) = self.lift.clone() {
            if !ui.input.down {
                self.lift = None;
                self.sessions.dropped = self.sessions.drag.take();
            } else if ui.input.cursor.is_some_and(|c| c.distance(from) > ui.px(8.0)) {
                self.sessions.drag = Some(id);
            }
        }
        let held = self.sessions.drag.clone().or_else(|| self.sessions.dropped.clone());
        self.shift = if held.is_some() { 0.5 } else { (self.shift - ui.dt).max(0.0) };
        (self.column, self.main, self.sessions.dock, self.span) = (None, None, None, ui.size.x);
        let console = self.console();
        if console != self.was_console {
            self.was_console = console;
            (self.adopt, self.sessions.open) = (console, console || self.sessions.pinned);
            self.panels.iter_mut().for_each(|p| p.slotted &= console);
            let away = std::mem::take(&mut self.away);
            if console {
                self.restore.extend(away.into_iter().map(|a| a.0));
                (self.grid_wait, self.stack_back) = (30.0, true);
            } else {
                self.trim_sides(1, "");
                let back = away.into_iter().filter(|a| a.1).map(|a| a.0);
                self.reopen = Some((self.reopen.take().map_or(Vec::new(), |r| r.0).into_iter().chain(back).collect(), 30.0));
            }
        }
        if !console && self.console_t <= 0.0 {
            return;
        }
        let (gap, edge, top, bottom) = (ui.px(8.0), ui.px(12.0), ui.px(super::CAPTION), ui.size.y - ui.px(64.0));
        let side = Rect::new(edge, top, ui.px(self.widths[0]).min(ui.size.x * 0.45).max(ui.px(200.0)).round(), ui.size.y - top - edge);
        let left = ((side.w + gap) * self.sessions.shown).round();
        let beside = ui.size.x - edge * 2.0 - left >= self.bar_total;
        let side = if beside { side } else { Rect { h: bottom - top, ..side } };
        self.sessions.dock = Some(side);
        self.span = ui.size.x + if beside { left * ui.flat } else { 0.0 };
        let mut main = Rect::new(edge + left, top, ui.size.x - edge * 2.0 - left, bottom - top);
        if console {
            self.stack_sides(ui, if beside { side.h } else { main.h });
        }
        let swap = self.panels.iter().any(|p| p.side() && p.closing) && self.panels.iter().any(|p| p.side() && !p.closing);
        let column = if swap { 1.0 } else { self.panels.iter().filter(|p| p.side()).map(|p| p.open_t).fold(0.0, f32::max) };
        let mut sashes = Vec::new();
        let mut rest = ui.size.x - edge * 2.0 - if self.sessions.open { (side.w + gap).round() } else { 0.0 };
        let taken = (ui.px(self.widths[1]).min(rest * 0.6).max(ui.px(300.0)).round() + gap).round();
        self.cramped = rest - taken < ui.px(300.0);
        if self.panels.iter().any(|p| p.side() && !p.closing) {
            rest -= taken;
        }
        if self.sessions.shown >= 1.0 {
            sashes.push(((0, 0, 0), Rect::new(side.x + side.w - ui.px(3.0), side.y, gap + ui.px(6.0), side.h), [self.widths[0], 0.0]));
        }
        if column > 0.0 {
            let w = ui.px(self.widths[1]).min(main.w * 0.6).max(ui.px(300.0)).round();
            let drop = beside && main.w - w - gap >= self.bar_total;
            let cell = Rect::new(main.x + main.w - (w * column).round(), main.y, w, if drop { ui.size.y - top - edge } else { main.h });
            self.column = Some(cell);
            main.w -= ((w + gap) * column).round();
            if drop {
                self.span -= (w + gap) * column * ui.flat;
            }
            if column >= 0.99 {
                sashes.push(((1, 0, 0), Rect::new(cell.x - gap - ui.px(3.0), cell.y, gap + ui.px(6.0), cell.h), [self.widths[1], 0.0]));
            }
            if !self.stack.is_empty() {
                let (down, all) = (cell.h - gap * (self.stack.len() - 1) as f32, self.stack.iter().map(|s| s.1).sum::<f32>());
                let mut y = cell.y;
                self.stack_cells = self.stack.iter().map(|s| {
                    let (h, at) = (down * s.1 / all, y);
                    y += h + gap;
                    Rect { y: at.round(), h: h.round(), ..cell }
                }).collect();
                for (i, pair) in self.stack_cells.windows(2).enumerate() {
                    sashes.push(((4, i, 0), Rect::new(cell.x, pair[0].y + pair[0].h - ui.px(3.0), cell.w, gap + ui.px(6.0)), [down * self.stack[i].1 / all, down * self.stack[i + 1].1 / all]));
                }
            }
        }
        self.main = Some(main);
        if console {
            self.settle(ui, store);
        }
        let open: Vec<&str> = self.panels.iter().filter(|p| !p.closing && !p.card()).filter_map(|p| p.spot()).chain((self.sown > 0.0).then_some(FRESH)).collect();
        let cols: Vec<Vec<String>> = self.grid.iter().map(|c| c.iter().filter(|id| open.contains(&id.as_str())).cloned().collect::<Vec<_>>()).filter(|c| !c.is_empty()).collect();
        if cols.is_empty() || self.pane.as_deref().is_none_or(|id| id == FRESH) {
            self.low_h = 0.0;
        }
        if self.shares.len() != cols.len() || self.shares.iter().zip(&cols).any(|(s, c)| s.1.len() != c.len()) {
            self.shares = cols.iter().map(|c| (1.0, vec![1.0; c.len()])).collect();
        }
        let low = self.low_h;
        let [lane_x, lane_w] = self.lane.unwrap_or([main.x, main.w]);
        let wide = lane_w.min(ui.px(inspect::READING + (S24 - CARD_GLASS) * 2.0));
        let slot = Rect::new((lane_x + (lane_w - wide) * 0.5).round(), main.y + main.h - low, wide, low);
        let area = Rect { h: main.h - low - gap, ..main };
        let across = area.w - gap * cols.len().saturating_sub(1) as f32;
        let sum: f32 = self.shares.iter().map(|s| s.0).sum();
        let grip = ui.px(3.0);
        let lay = |area: Rect, cols: &[Vec<String>], shares: &[(f32, Vec<f32>)]| {
            let (mut cells, mut sashes) = (Vec::new(), Vec::new());
            let across = area.w - gap * cols.len().saturating_sub(1) as f32;
            let sum: f32 = shares.iter().map(|s| s.0).sum();
            let mut x = area.x;
            for (c, col) in cols.iter().enumerate() {
                let cw = across * shares[c].0 / sum;
                let down = area.h - gap * (col.len() - 1) as f32;
                let rows: f32 = shares[c].1.iter().sum();
                let mut y = area.y;
                for (r, id) in col.iter().enumerate() {
                    let ch = down * shares[c].1[r] / rows;
                    let cell = Rect::new(x.round(), y.round(), cw.round(), ch.round());
                    cells.push((id.clone(), cell));
                    if r + 1 < col.len() {
                        sashes.push(((3, c, r), Rect::new(cell.x, cell.y + cell.h - grip, cell.w, gap + grip * 2.0), [ch, down * shares[c].1[r + 1] / rows]));
                    }
                    y += ch + gap;
                }
                if c + 1 < cols.len() {
                    sashes.push(((2, c, 0), Rect::new(x + cw - grip, area.y, gap + grip * 2.0, area.h), [cw, across * shares[c + 1].0 / sum]));
                }
                x += cw + gap;
            }
            (cells, sashes)
        };
        let (cells, between) = lay(area, &cols, &self.shares);
        let still = lay(Rect { w: rest, ..area }, &cols, &self.shares).0;
        sashes.extend(between);
        for ((id, cell), (_, goal)) in cells.into_iter().zip(still) {
            let slot = (id != FRESH && self.pane.as_deref() == Some(id.as_str())).then_some(slot);
            self.berths.insert(id, Berth { cell, slot, rest: goal.w });
        }
        if let Some((id, c)) = held.zip(ui.input.cursor).filter(|_| console) {
            let over = self.berths.iter().find(|(k, b)| b.cell.contains(c) && **k != id).map(|(k, b)| (k.clone(), b.cell, zone_at(b.cell, c)));
            if let Some((_, cell, z)) = over.as_ref().filter(|_| self.ghost_at.w == 0.0) {
                self.ghost_at = Rect::new(cell.x + (cell.w - 1.0) * z.x.max(0.0), cell.y + (cell.h - 1.0) * z.y.max(0.0), if z.x == 0.0 { cell.w } else { 1.0 }, if z.y == 0.0 { cell.h } else { 1.0 });
            }
            self.aimed = over.map(|(k, _, z)| (k, z));
            if let Some(Ok(grid)) = self.aimed.as_ref().map(|(target, z)| moved(&cols, &id, target, *z)) {
                let even: Vec<(f32, Vec<f32>)> = grid.iter().map(|c| (1.0, vec![1.0; c.len()])).collect();
                let same = self.shares.len() == grid.len() && self.shares.iter().zip(&grid).all(|(s, c)| s.1.len() == c.len());
                for (k, cell) in lay(area, &grid, if same { &self.shares } else { &even }).0 {
                    if k == id {
                        self.ghost = Some(cell);
                    }
                    if let Some(b) = self.berths.get_mut(&k) {
                        (b.cell, b.rest) = (cell, cell.w);
                    }
                }
            }
        }
        if self.veil > 0.5 {
            sashes.retain(|s| s.0.0 < 2 || s.0.0 == 4);
        }
        let busy = ui.flat < 1.0 || self.zoomed() || self.config.first_run || self.sessions.drag.is_some() || self.panels.iter().any(|p| p.card() && !p.side() && !p.closing);
        let Some(at) = ui.input.cursor.filter(|_| !busy) else {
            self.sash = None;
            return;
        };
        if self.sash.is_some() && !ui.input.down {
            self.sash = None;
            self.sessions.keep_widths(self.widths);
            self.sessions.keep_sides(&self.stack);
        }
        if self.sash.is_none() && ui.input.pressed {
            if let Some((key, _, from)) = sashes.iter().find(|s| s.1.contains(at)) {
                self.sash = Some((*key, at, *from));
                ui.input.pressed = false;
                if key.0 == 2 {
                    self.shares.iter_mut().for_each(|s| s.0 *= across / sum);
                } else if key.0 == 3 {
                    let down = area.h - gap * (cols[key.1].len() - 1) as f32;
                    let rows: f32 = self.shares[key.1].1.iter().sum();
                    self.shares[key.1].1.iter_mut().for_each(|s| *s *= down / rows);
                } else if key.0 == 4 {
                    let scale = from[0] / self.stack[key.1].1;
                    self.stack.iter_mut().for_each(|s| s.1 *= scale);
                }
            }
        }
        let held = self.sash.map(|s| s.0);
        if let Some(((kind, c, r), from, [a, b])) = self.sash {
            let moved = at - from;
            let between = |d: f32, least: f32| (a + d).clamp(least.min(a), (a + b - least).max(a));
            match kind {
                0 => self.widths[0] = (a + moved.x / ui.scale).clamp(200.0, (ui.size.x * 0.45 / ui.scale).max(200.0)),
                1 => self.widths[1] = (a - moved.x / ui.scale).clamp(300.0, ((main.w + ui.px(self.widths[1])) * 0.6 / ui.scale).max(300.0)),
                2 => {
                    let w = between(moved.x, ui.px(240.0));
                    (self.shares[c].0, self.shares[c + 1].0) = (w, a + b - w);
                }
                4 if c + 1 < self.stack.len() => {
                    let h = between(moved.y, ui.px(140.0));
                    (self.stack[c].1, self.stack[c + 1].1) = (h, a + b - h);
                }
                4 => {}
                _ => {
                    let h = between(moved.y, ui.px(140.0));
                    (self.shares[c].1[r], self.shares[c].1[r + 1]) = (h, a + b - h);
                }
            }
        }
        if let Some((key, r, _)) = sashes.iter().find(|s| held.map_or(s.1.contains(at), |h| h == s.0)) {
            self.sash_line(ui, *r, key.0 < 3, held.is_some());
        }
    }

    fn trim_sides(&mut self, room: usize, but: &str) {
        let mut open: Vec<usize> = (0..self.panels.len()).filter(|&i| self.panels[i].side() && !self.panels[i].closing && self.panels[i].kind() != but).collect();
        open.sort_by_key(|&i| self.stack.iter().position(|s| s.0 == self.panels[i].kind()).unwrap_or(SIDES));
        while open.len() > room {
            let out = open.remove(open.iter().position(|&i| !self.panels[i].pinned).unwrap_or(0));
            self.panels[out].closing = true;
            self.open &= out + 1 != self.panels.len();
        }
    }

    fn stack_sides(&mut self, ui: &mut Ui, tall: f32) {
        let gap = ui.px(8.0);
        self.stack_room = (((tall + gap) / (ui.px(SIDE_LOW) + gap)) as usize).clamp(1, SIDES);
        if std::mem::take(&mut self.stack_back) {
            let (closing, open) = (self.panels.iter().map(|p| p.closing).collect::<Vec<_>>(), self.open);
            self.stack = self.sessions.sides();
            for (kind, _) in self.stack.clone() {
                if !self.panels.iter().any(|p| p.kind() == kind && !p.closing) {
                    match kind {
                        "dashboard" => self.toggle_dashboard(ui),
                        _ => self.open_notes(ui),
                    }
                }
            }
            self.panels.iter_mut().zip(&closing).filter(|(p, _)| !p.side()).for_each(|(p, c)| p.closing = *c);
            if !closing.is_empty() {
                self.panels.rotate_left(closing.len());
                self.open = open;
            }
        }
        self.trim_sides(self.stack_room, "");
        let was: Vec<&str> = self.stack.iter().map(|s| s.0).collect();
        let open: Vec<&'static str> = self.panels.iter().filter(|p| p.side() && !p.closing).map(|p| p.kind()).collect();
        let mut stack = self.stack.clone();
        stack.retain(|s| open.contains(&s.0));
        for kind in open {
            if !stack.iter().any(|s| s.0 == kind) {
                let share = if stack.is_empty() { 1.0 } else { stack.iter().map(|s| s.1).sum::<f32>() / stack.len() as f32 };
                stack.push((kind, share));
            }
        }
        if !was.iter().eq(stack.iter().map(|s| &s.0)) {
            if !was.is_empty() && !stack.is_empty() {
                self.shift = 0.5;
            }
            self.sash = self.sash.take().filter(|s| s.0.0 != 4);
            self.stack = stack;
            self.sessions.keep_sides(&self.stack);
        }
    }

    fn side_cell(&self, kind: &str) -> Option<Rect> {
        self.stack.iter().position(|s| s.0 == kind).and_then(|i| self.stack_cells.get(i)).copied()
    }

    fn sash_line(&mut self, ui: &mut Ui, r: Rect, upright: bool, held: bool) {
        let unit = ui.px(1.0);
        self.resize = if upright { Vec2::X } else { Vec2::Y };
        let line = if upright { Rect::new((r.x + r.w * 0.5 - unit).round(), r.y + ui.px(S12), unit * 2.0, r.h - ui.px(S24)) } else { Rect::new(r.x + ui.px(S12), (r.y + r.h * 0.5 - unit).round(), r.w - ui.px(S24), unit * 2.0) };
        ui.fill(line, unit, if held { super::SASH_HELD } else { super::SASH });
    }

    fn aside(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, a: &Agent, touched: &Touched, mut view: Rect, focused: bool) -> Option<Action> {
        let side = chrome_view::switch(ui, self.previews.pages.entry(a.id.clone()).or_default(), a.web.is_some(), &self.previews.phones, &mut view);
        match (side, &a.web) {
            (chrome_view::Show::Chrome, Some(web)) => return self.chrome_side(ui, v, a, web, view),
            (chrome_view::Show::Simulator, _) => {
                self.simulator_side(ui, a, view);
                return None;
            }
            _ => {}
        }
        let mut action = None;
        let fresh = !self.previews.page(&a.id).started;
        let boxed = ui.runs.iter().filter(|b| fresh && b.chat == a.id).map(run_box::RunBox::text);
        let term = self.terms.get(&a.id).and_then(|t| t.as_ref().ok()).filter(|_| fresh).map(crate::term::Term::text).into_iter().chain(boxed).reduce(|a, b| a + "\n" + &b);
        let shells: Vec<&crate::agents::Task> = a.tasks.iter().filter(|t| t.kind.contains("bash") || t.kind.contains("shell")).collect();
        let found = term.as_deref().and_then(crate::preview::dev_url).or_else(|| shells.iter().rev().find_map(|t| self.task_output.get(&t.id).and_then(|o| crate::preview::dev_url(o)))).or_else(|| a.served.clone()).filter(|_| fresh);
        let page = self.previews.page(&a.id);
        if found.is_none() && fresh && !shells.is_empty() && ui.time - page.asked > 2.0 {
            page.asked = ui.time;
            action = Some(Action::TaskOutput(a.id.clone(), shells[(ui.time as usize / 2) % shells.len()].id.clone()));
        }
        let (mut said, close) = (None, format!("Close the preview ({})", self.config.key("preview")));
        let source = super::preview_tab::tab(ui, &mut self.previews, a, touched, view, focused, found, &close, &mut said);
        if let Some((ok, text)) = said {
            (self.notice_ok, self.notice) = (ok, Some(text));
        }
        if let Some(path) = source {
            p.show(2);
            self.show_file(ui, p, &a.folder, Some(path));
        }
        action
    }

    fn split(&mut self, ui: &mut Ui, store: &Store) {
        let dropped = self.sessions.dropped.take();
        let folder = dropped.as_ref().and_then(|_| self.sessions.plus.take());
        let (Some(id), Some(c)) = (self.sessions.drag.clone().or(dropped.clone()), ui.input.cursor) else {
            self.ghost_at = Rect::default();
            return;
        };
        if !self.console() {
            return;
        }
        let title = match store.get(&id) {
            Some(a) => a.title.clone(),
            None if id == FRESH => self.sessions.plus.as_ref().or(folder.as_ref()).and_then(|f| crate::config::folder_name(f)).map_or("New chat".into(), |f| format!("New chat in {f}")),
            None => String::new(),
        };
        let title = ui.fit(if title.is_empty() { "Untitled session" } else { &title }, ui.px(12.0), Font::Text, ui.px(220.0));
        let wide = ui.measure(&title, ui.px(12.0), Font::Text) + ui.px(S16);
        let chip = Rect::new((c.x + ui.px(S16)).min(ui.size.x - wide - ui.px(8.0)), c.y + ui.px(S12), wide, ui.px(ROW_LIST));
        let hit = self.aimed.clone().or_else(|| self.berths.iter().find(|(k, b)| b.cell.contains(c) && **k != id).map(|(k, b)| (k.clone(), zone_at(b.cell, c))));
        let empty = self.main.filter(|m| self.berths.is_empty() && m.contains(c));
        match self.ghost.or(empty) {
            Some(to) => {
                self.ghost_at = if self.ghost_at.w == 0.0 { to } else { self.ghost_at.toward(&to, 1.0 - (-18.0 * ui.motion_dt()).exp()) };
                let [r, g, b] = super::RAISED;
                ui.fill(self.ghost_at, ui.px(12.0), [r, g, b, 0.6]);
                ui.outline(self.ghost_at, ui.px(ROUND_CARD), super::DROP);
            }
            None => self.ghost_at = Rect::default(),
        }
        ui.popup(chip, ui.px(8.0), 1.0);
        ui.occlude(chip);
        ui.text_in(&title, Rect { x: chip.x + ui.px(S8), ..chip }, ui.px(12.0), TEXT, Font::Text, None);
        if dropped.is_none() {
            return;
        }
        let Some((target, z)) = hit else {
            if empty.is_some() && id == FRESH {
                self.sessions.fresh = folder;
            } else if empty.is_some() {
                self.open_aimed(ui, id);
            }
            return;
        };
        let shown: Vec<Vec<String>> = self.grid.iter().map(|c| c.iter().filter(|x| !self.restore.contains(x)).cloned().collect()).collect();
        let full = moved(&self.grid, &id, &target, z).is_err();
        match moved(if full { &shown } else { &self.grid }, &id, &target, z) {
            Ok(grid) => {
                self.grid = grid;
                if full {
                    self.restore.clear();
                }
            }
            Err(e) => {
                if !e.is_empty() {
                    (self.notice_ok, self.notice) = (false, Some(e));
                }
                return;
            }
        }
        if let Some(p) = self.panels.iter_mut().find(|p| z == Vec2::ZERO && p.spot() == Some(target.as_str()) && !self.grid.iter().flatten().any(|x| *x == target)) {
            p.closing = true;
        }
        if id == FRESH {
            if let Some(f) = folder {
                self.config.set_folder(Some(f).filter(|f| !f.as_os_str().is_empty()));
                self.config.save();
            }
            self.open_prompt(ui, "");
            self.panels.last_mut().expect("the prompt just opened").slotted = true;
            self.veil = 0.0;
        } else if !self.panels.iter().any(|p| !p.closing && p.aim.as_deref() == Some(id.as_str())) {
            self.open_aimed(ui, id);
        }
    }

    fn welcome(&mut self, ui: &mut Ui) {
        const LAYOUTS: [(&str, &str, &str); 2] = [("orbit", "Orbit", "Agents as strands of light in space"), ("console", "Console", "A flat window with a sidebar and panes")];
        if ui.key(NamedKey::ArrowLeft) || ui.key(NamedKey::ArrowRight) || ui.key(NamedKey::Tab) {
            self.choice ^= 1;
        }
        let mut done = ui.key(NamedKey::Enter);
        ui.input.keys.clear();
        let all = Rect::new(0.0, 0.0, ui.size.x, ui.size.y);
        ui.fill(all, 0.0, veil(super::SCRIM, 0.5));
        let (w, h, pad) = (ui.px(640.0).min(ui.size.x - ui.px(24.0)), ui.px(392.0), ui.px(S24));
        let card = Rect::new(((ui.size.x - w) * 0.5).round(), ((ui.size.y - h) * 0.5).round(), w, h);
        ui.popup(card, ui.px(ROUND_CARD), 1.0);
        ui.occlude(card);
        ui.hits.push(all);
        ui.text("Choose a layout", Vec2::new(card.x + pad, card.y + ui.px(24.0)), ui.px(20.0), TEXT, Font::Title, None);
        ui.text("Both have every feature. You can change this in Settings > Visual.", Vec2::new(card.x + pad, card.y + ui.px(58.0)), ui.px(13.0), DIM, Font::Text, Some(card));
        let (gap, small) = (ui.px(16.0), ui.px(12.0));
        let tw = ((w - pad * 2.0 - gap) * 0.5).round();
        for (i, (_, name, about)) in LAYOUTS.into_iter().enumerate() {
            let t = Rect::new(card.x + pad + (tw + gap) * i as f32, card.y + ui.px(96.0), tw, ui.px(168.0));
            let reach = Rect { h: t.h + ui.px(56.0), ..t };
            if ui.clicked(reach) {
                self.choice = i;
            }
            let dot = |ui: &mut Ui, x: f32, y: f32, r: f32, c: [f32; 4]| ui.fill(Rect::new(t.x + t.w * x - r, t.y + t.h * y - r, r * 2.0, r * 2.0), r, c);
            let bar = |ui: &mut Ui, x: f32, y: f32, w: f32, h: f32, c: [f32; 4]| ui.fill(Rect::new((t.x + t.w * x).round(), (t.y + t.h * y).round(), (t.w * w).round(), (t.h * h).round()), (t.h * h * 0.5).min(ui.px(5.0)), c);
            if i == 0 {
                ui.fill(t, ui.px(10.0), super::ORBIT_SKY);
                for k in 0..22 {
                    let (x, y) = ((k as f32 * 0.6180).fract(), (k as f32 * 0.3819 + 0.11).fract());
                    dot(ui, 0.04 + x * 0.92, 0.06 + y * 0.8, ui.px(0.8), super::ORBIT_STAR);
                }
                for (k, tint) in super::ORBIT_STRANDS.into_iter().enumerate() {
                    let turn = k as f32 * 1.3 + 0.4;
                    let reach = 0.2 + (k % 3) as f32 * 0.07;
                    for s in 1..=16 {
                        let f = s as f32 / 16.0;
                        let a = turn + f * 0.5;
                        dot(ui, 0.5 + a.cos() * reach * f * t.h / t.w, 0.44 + a.sin() * reach * f, ui.px(if s == 16 { 2.2 } else { 1.0 }), veil(tint, 0.25 + 0.75 * f));
                    }
                }
                dot(ui, 0.5, 0.44, ui.px(11.0), super::ORBIT_GLOW);
                dot(ui, 0.5, 0.44, ui.px(4.5), super::ORBIT_CORE);
                bar(ui, 0.3, 0.86, 0.4, 0.07, veil(super::SKETCH, 0.07));
            } else {
                let [r, g, b] = super::GROUND;
                ui.fill(t, ui.px(10.0), [r, g, b, 1.0]);
                let [r, g, b] = super::RAISED;
                for (k, wide) in [0.16, 0.2, 0.13, 0.18, 0.15, 0.2, 0.12].into_iter().enumerate() {
                    bar(ui, 0.05, 0.1 + k as f32 * 0.085, wide, 0.035, veil(super::SKETCH, if k % 3 == 0 { 0.07 } else { 0.16 }));
                }
                bar(ui, 0.31, 0.07, 0.64, 0.6, [r, g, b, 1.0]);
                for (k, wide) in [0.4, 0.52, 0.3, 0.46].into_iter().enumerate() {
                    bar(ui, 0.36, 0.15 + k as f32 * 0.1, wide, 0.035, veil(super::SKETCH, 0.14));
                }
                bar(ui, 0.31, 0.72, 0.64, 0.1, [r * 1.6, g * 1.6, b * 1.6, 1.0]);
                bar(ui, 0.3, 0.88, 0.4, 0.06, veil(super::SKETCH, 0.07));
            }
            let on = self.choice == i;
            let edge = Rect::new(t.x - ui.px(3.0), t.y - ui.px(3.0), t.w + ui.px(6.0), t.h + ui.px(6.0));
            if on {
                ui.outline(edge, ui.px(13.0), super::RING);
            } else if ui.hovered(reach) {
                ui.outline(edge, ui.px(13.0), super::EDGE_HOVER);
            }
            let y = t.y + t.h + ui.px(12.0);
            let named = ui.text(name, Vec2::new(t.x, y), ui.px(14.0), TEXT, Font::Text, None);
            if i == 0 {
                let chip = Rect::new(t.x + named + ui.px(8.0), y - ui.px(1.0), ui.measure("Recommended", ui.px(11.0), Font::Text) + ui.px(S16), ui.px(20.0));
                ui.fill(chip, ui.px(10.0), super::KEY);
                ui.text_in("Recommended", Rect { x: chip.x + ui.px(S8), ..chip }, ui.px(11.0), DIM, Font::Text, None);
            }
            ui.text(about, Vec2::new(t.x, y + ui.px(S24)), small, DIM, Font::Text, Some(card));
            ui.describe(format!("layout:{}", LAYOUTS[i].0), Role::Button, format!("{name} layout{}: {about}{}", if i == 0 { ", recommended" } else { "" }, if on { ", selected" } else { "" }), reach);
        }
        let label = format!("Continue with {}", LAYOUTS[self.choice].1);
        let bw = ui.measure(&label, ui.px(13.0), Font::Text) + ui.px(S32);
        let button = Rect::new(card.x + card.w - pad - bw, card.y + card.h - ui.px(S24) - ui.px(32.0), bw, ui.px(32.0));
        ui.fill(button, ui.px(ROUND), ACTION_FILL);
        done |= ui.button(button);
        ui.text_in(&label, Rect { x: button.x + ui.px(S16), ..button }, ui.px(13.0), TEXT, Font::Text, None);
        ui.text_in("Arrow keys choose, Enter continues", Rect { x: card.x + pad, ..button }, small, DIM, Font::Text, None);
        ui.describe("layout-continue", Role::Button, format!("{label}, Enter"), button);
        self.config.layout = LAYOUTS[self.choice].0.into();
        if done {
            self.config.first_run = false;
            self.config.save();
        }
    }

    fn card_menus(&mut self) -> Vec<(&str, &mut Menu)> {
        let mut all = Vec::new();
        all.extend(self.card_menu.as_mut().map(|m| (m.0.as_str(), &mut m.2)));
        all.extend(self.git_menu.as_mut().map(|m| (m.0.as_str(), &mut m.2)));
        all.extend(self.handoff_menu.as_mut().map(|m| (m.0.as_str(), &mut m.2)));
        all.extend(self.rewind_menu.as_mut().map(|m| (m.0.as_str(), &mut m.3)));
        all.extend(self.diff_menu.as_mut().map(|m| (m.aim.as_str(), &mut m.menu)));
        all.extend(self.context_card.as_mut().map(|c| (c.id.as_str(), &mut c.menu)));
        all.extend(self.files_card.as_mut().map(|c| (c.id.as_str(), &mut c.menu)));
        all
    }

    fn seat(&mut self, ui: &mut Ui, text: &str, new: Panel) -> Panel {
        let input = self.spare.pop().unwrap_or_else(|| ui.new_input());
        self.dictation.take_if(|d| d.0 == input);
        self.ending.retain(|d| d.0 != input);
        let draft = new.draft_key().and_then(|id| self.drafts.remove(&id)).filter(|_| text.is_empty()).unwrap_or_default();
        ui.set_input(input, if text.is_empty() { &draft.text } else { text });
        Panel { input, pastes: draft.pastes, images: draft.images, ..new }
    }

    fn focus_on(&mut self, ui: &mut Ui, text: &str, new: Panel) {
        let from = self.panels.last().filter(|_| self.open).and_then(|p| p.aim.clone().or(p.from.clone()));
        let beside = self.panels.iter().position(|p| new.side() && !self.cramped && self.console() && self.grid.is_empty() && p.fresh() && !p.sent && !p.closing);
        self.dismiss();
        if let Some(i) = beside {
            self.panels[i].closing = false;
        }
        self.away.retain(|a| new.aim.as_ref() != Some(&a.0));
        if new.side() {
            self.trim_sides(if self.console() { self.stack_room - 1 } else { 0 }, new.kind());
        }
        (self.open, self.pick, self.notice, self.focus, self.sessions_top) = (true, None, None, None, false);
        (self.complete, self.shown, self.accounts.0) = (Menu::default(), Vec::new(), true);
        let group = new.group();
        match self.panels.iter().position(|p| p.same(&new) || (group.is_some() && p.group().map(|g| g.0) == group.map(|g| g.0))) {
            Some(i) => {
                let mut top = self.panels.remove(i);
                if !top.same(&new) {
                    let kind = new.kind();
                    let back = top.parked.iter().position(|p| p.kind() == kind).map(|i| top.parked.remove(i));
                    let next = match back {
                        Some(p) if p.same(&new) => p,
                        other => {
                            self.spare.extend(other.map(|p| p.input));
                            self.seat(ui, text, new)
                        }
                    };
                    top.turn(next);
                    top.expanded = true;
                    if let Some(i) = top.parked.iter().position(|p| p.kind() == kind) {
                        self.spare.push(top.parked.remove(i).input);
                    }
                }
                let from = from.or(top.from.take());
                self.panels.push(Panel { closing: false, from, ..top });
            }
            None => {
                if group.is_some_and(|g| g.0 == library_card::LIBRARY) {
                    self.library = library_card::Library::new(self.library.input);
                    ui.set_input(self.library.input, "");
                }
                let new = self.seat(ui, text, new);
                let stacked = self.panels.iter().filter(|p| !p.closing).count() as f32;
                let grow = if new.sized() { let [w, h] = if new.dashboard { [COLUMN, WIDE_CARD[1]] } else { WIDE_CARD }; Vec2::new(ui.px(w - 640.0), ui.px(h - 240.0)) } else if new.card() { Vec2::new(-ui.px(160.0), f32::INFINITY) } else { new.aim.as_deref().map_or(Vec2::ZERO, |id| self.sessions.chat_size(id)) };
                self.panels.push(Panel { dock_t: self.console_t.round(), expanded: new.expanded || new.card(), grow, offset: Vec2::splat(ui.px(28.0) * stacked), rail: Rubber::new(group.map_or(0, |g| g.1) as f32), from, ..new });
            }
        }
        ui.input.pressed = false;
    }

    pub fn open_prompt(&mut self, ui: &mut Ui, text: &str) {
        self.greeted += 1;
        self.focus_on(ui, "", Panel { greeting: self.greeted, ..Panel::default() });
        self.panels.iter_mut().for_each(|p| p.lead = None);
        let Some(p) = self.panels.last_mut().filter(|_| !text.is_empty()) else { return };
        let draft = Draft { text: ui.inputs[p.input].text(), pastes: p.pastes.clone(), images: p.images.clone() };
        if draft.is_empty() || !text.starts_with('/') {
            ui.set_input(p.input, &format!("{}{text}", draft.text));
        } else if !self.stashes.contains_key("") {
            (p.pastes, p.images) = (Vec::new(), Vec::new());
            ui.set_input(p.input, text);
            self.stashes.insert(String::new(), draft);
        }
    }

    pub fn open_lead(&mut self, ui: &mut Ui, folder: &Path, text: &str) {
        self.open_prompt(ui, text);
        if let Some(p) = self.panels.last_mut() {
            p.lead = Some(folder.into());
        }
    }

    pub fn cloud_prompt(&mut self, ui: &mut Ui) {
        let typed = self.panels.last().filter(|p| self.open && p.fresh()).map(|p| p.input).filter(|&i| !ui.inputs[i].text().is_empty());
        if let Some(input) = typed {
            if !ui.inputs[input].text().starts_with("/cloud ") {
                ui.set_input(input, &format!("/cloud {}", ui.inputs[input].text()));
            }
        } else if let Some(p) = self.panels.last_mut().filter(|p| p.cloud && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.focus_on(ui, "", Panel { cloud: true, ..Panel::default() });
        }
    }

    fn turn_tab(&mut self, ui: &mut Ui, v: &View, id: &'static str) -> Option<Action> {
        let p = self.panels.last_mut().filter(|p| self.open && p.group().is_some_and(|(g, _)| GROUPS[g].tabs.iter().any(|t| t.0 == id)))?;
        let Some(i) = p.parked.iter().position(|p| p.kind() == id) else {
            let from = p.from.as_deref().and_then(|id| v.store.get(id)).filter(|a| a.parent.is_none() && (v.live)(&a.id));
            return self.more_run(ui, id, from);
        };
        let next = p.parked.remove(i);
        p.turn(next);
        let folder = p.folder.clone();
        if let Some(roots) = self.memory_roots(folder.as_deref()).filter(|_| id == "memory") {
            crate::memory::refresh(&self.memory, roots);
        }
        None
    }

    fn group_rail(&mut self, ui: &mut Ui, p: &mut Panel, (g, at): (usize, usize), area: Rect, tasks: usize, focused: bool) -> Rect {
        let tabs = GROUPS[g].tabs;
        self.group_at[g] = at;
        let row = |(&(id, icon, name), key): (&(&'static str, &'static str, &'static str), &str)| {
            let count = tasks.to_string();
            let (tag, said) = if id == "tasks" && tasks > 0 { (count.clone(), format!("{name}, {count} running")) } else { (String::new(), name.to_string()) };
            RailRow { icon, name: name.into(), tag, key: format!("group-tab:{id}"), tip: format!("{said}, {}", self.config.key(key)) }
        };
        let rows: Vec<RailRow> = tabs.iter().zip(TAB_KEYS).map(row).collect();
        let widest = tabs.iter().map(|t| ui.measure(t.2, ui.px(13.0), Font::Text)).fold(0.0, f32::max) + ui.px(S24 + S32);
        let side = Rect { w: widest.max(ui.px(RAIL_W)).min(area.w * 0.4).round(), ..area };
        let pill = p.rail.toward(at as f32, ui.motion_dt());
        let sought = g == library_card::LIBRARY && !self.library_query(ui).is_empty();
        let step = rail_fit(ui, side.h, rows.len());
        let mut to = rail(ui, &rows, if sought && !self.library.here { usize::MAX } else { at }, pill, (side.y, step), side).filter(|_| p.menu.is_none());
        if let Some(i) = to.filter(|_| sought) {
            self.library.here = true;
            if i >= library_card::SEARCHED {
                ui.set_input(self.library.input, "");
            }
        }
        for (i, key) in TAB_KEYS.iter().take(tabs.len()).enumerate() {
            if focused && shortcut(ui, self.config.key(key)) {
                to = Some(i);
            }
        }
        self.turn_to = to.filter(|&i| i != at).map(|i| tabs[i].0).or(self.turn_to);
        let x = side.x + side.w + ui.px(S32);
        Rect { x, w: area.x + area.w - x, ..area }
    }

    pub fn open_aimed(&mut self, ui: &mut Ui, id: String) {
        let find = self.find.take_if(|f| f.0 == id).map(|f| f.1);
        self.focus_on(ui, "", Panel { aim: Some(id), ..Panel::default() });
        if let (Some(query), Some(p)) = (find, self.panels.last_mut()) {
            (p.expanded, p.finding, p.find_sel, p.find_jump) = (true, true, 0, true);
            ui.set_input(self.find_input, &query);
        }
    }

    /// A chat with `text` waiting in its prompt and its history open.
    pub fn open_aimed_with(&mut self, ui: &mut Ui, id: String, text: &str) {
        self.focus_on(ui, text, Panel { aim: Some(id), expanded: true, ..Panel::default() });
    }

    pub fn aims(&self) -> Vec<String> {
        self.panels.iter().filter(|p| !p.closing).filter_map(|p| p.aim.clone()).collect()
    }

    pub fn diffed_threads(&self) -> Vec<String> {
        let leads = self.panels.iter().filter(|p| !p.closing && p.tab == 3).filter_map(|p| p.aim.as_deref());
        let mut threads: Vec<&crate::config::Thread> = leads.flat_map(|id| self.config.threads_of(id)).collect();
        threads.sort_by_key(|t| t.resolved);
        threads.iter().take(THREAD_DIFFS).map(|t| t.id.clone()).collect()
    }

    pub fn showing(&self) -> Option<&str> {
        self.panels.last().filter(|_| self.open).and_then(|p| p.aim.as_deref())
    }

    pub fn unsaved(&self) -> bool {
        self.panels.iter().flat_map(Panel::all).any(|p| p.file.iter().chain(&p.kept).any(|f| f.edited))
    }

    pub fn terminal_busy(&self) -> bool {
        self.terms.values().any(|t| t.as_ref().is_ok_and(crate::term::Term::busy))
    }

    /// The settings.json card for a project folder, on its User tab or, for a folder, its Project tab.
    pub fn open_claude(&mut self, ui: &mut Ui, folder: Option<PathBuf>, project: bool) {
        let tab = (project && folder.is_some()) as usize;
        self.focus_on(ui, "", Panel { claude: true, folder, tab, tab_pos: [tab as f32; 2], tab_glide: Rubber::new(tab as f32), ..Panel::default() });
    }

    fn answer(&self, v: &View, id: String, allow: bool, always: bool) -> Option<Action> {
        let p = v.store.get(&id).and_then(|a| a.pending_permission.as_ref());
        let asked = self.panels.iter().find(|p| p.other.is_some() && p.aim.as_deref() == Some(id.as_str())).map_or(&self.asked, |p| &p.asked);
        match (p, allow) {
            (Some(p), true) if p.tool == "ExitPlanMode" => return Some(Action::Respond(id, ask::approve(p, "default"))),
            (Some(p), false) if p.tool == "ExitPlanMode" => return Some(Action::Respond(id, ask::deny("Keep planning."))),
            (Some(p), true) if p.tool == "AskUserQuestion" => return ask::answers(p, asked).map(|r| Action::Respond(id, r)),
            (Some(p), true) if p.tool == "Elicitation" => return elicit(p, asked).ok().map(|r| Action::Respond(id, r)),
            (Some(p), false) if p.tool == "Elicitation" => return Some(Action::Respond(id, ask::declined())),
            _ => {}
        }
        if let (Some(r), Some(a)) = (self.review.as_ref().filter(|r| p.is_some_and(|p| p.request_id == r.request)), v.store.get(&id)) {
            let said: Vec<&str> = r.accepted.iter().map(|&on| if on && allow { "accept" } else { "reject" }).collect();
            crate::usage::outcomes::record(&a.model, "hunk", &said);
        }
        Some(match (self.edited(p, id, allow), p.and_then(|p| Some((p, p.standing()?))).filter(|_| always)) {
            (Action::Answer(id, true, input), Some((p, rules))) => {
                Action::Respond(id, serde_json::json!({"behavior": "allow", "updatedInput": input.unwrap_or_else(|| p.input.clone()), "updatedPermissions": rules}))
            }
            (answer, _) => answer,
        })
    }

    fn edited(&self, p: Option<&Permission>, id: String, allow: bool) -> Action {
        let partial = self.review.as_ref().filter(|r| p.is_some_and(|p| p.request_id == r.request) && r.accepted.contains(&false));
        let (Some(r), Some(p), true) = (partial, p, allow) else { return Action::Answer(id, allow, None) };
        if !r.accepted.contains(&true) {
            return Action::Answer(id, false, None);
        }
        let mut input = p.input.clone();
        input[if p.tool == "Edit" { "new_string" } else { "content" }] = diff::apply(&r.old, &r.new, &r.accepted).into();
        Action::Answer(id, true, Some(input))
    }

    fn step(&mut self, ui: &mut Ui, input: usize, p: &Permission, id: &str, s: Step, typed: &str) -> Option<Action> {
        let other = self.other_input;
        let a = &mut self.asked;
        match s {
            Step::Approve(mode) => Some(Action::Respond(id.into(), ask::approve(p, mode))),
            Step::Keep => {
                ui.set_input(input, "");
                let feedback = if typed.trim().is_empty() { "Keep planning." } else { typed.trim() };
                Some(Action::Respond(id.into(), ask::deny(feedback)))
            }
            Step::Back | Step::Next => {
                a.page = if s == Step::Back { a.page.saturating_sub(1) } else { a.page + 1 };
                a.typing = false;
                ui.set_input(other, a.other.get(a.page).map_or("", String::as_str));
                None
            }
            Step::Submit if p.tool == "Elicitation" => match elicit(p, a) {
                Ok(r) => Some(Action::Respond(id.into(), r)),
                Err(e) => {
                    (self.notice_ok, self.notice) = (false, Some(e));
                    None
                }
            },
            Step::Submit => ask::answers(p, a).map(|r| Action::Respond(id.into(), r)),
            Step::Decline => Some(Action::Respond(id.into(), ask::declined())),
        }
    }

    pub fn has_queued(&self, id: &str) -> bool {
        self.queued.contains_key(id)
    }

    pub fn toggle_settings(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.settings && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.row = None;
            crate::local::refresh();
            crate::voice::look();
            ui.set_input(self.search_input, "");
            self.focus_on(ui, "", Panel { settings: true, ..Panel::default() });
        }
    }

    /// +1 or -1 when the next or previous tab hotkey was pressed.
    fn tab_step(&self, ui: &mut Ui) -> Option<isize> {
        if shortcut(ui, self.config.key("next_tab")) {
            Some(1)
        } else if shortcut(ui, self.config.key("prev_tab")) {
            Some(-1)
        } else {
            None
        }
    }

    pub fn toggle_tasks(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.tasks && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.focus_on(ui, "", Panel { tasks: true, ..Panel::default() });
        }
    }

    pub fn toggle_schedules(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.schedules && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.focus_on(ui, "", Panel { schedules: true, ..Panel::default() });
        }
    }

    pub fn toggle_connectors(&mut self, ui: &mut Ui, folder: Option<PathBuf>) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.connectors && self.open) {
            (p.closing, self.open) = (true, false);
            return;
        }
        self.focus_on(ui, "", Panel { connectors: true, ..Panel::default() });
        if let Some(p) = self.panels.last_mut() {
            p.folder = folder.clone();
        }
        self.load_connectors(folder);
    }

    fn load_connectors(&mut self, folder: Option<PathBuf>) {
        let demo = self.repos.demo.is_some();
        {
            let mut c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
            if c.folder != folder || demo {
                (c.folder, c.servers, c.failed) = (folder.clone(), demo.then(|| Ok(crate::agents::demo::servers())), HashMap::new());
                (c.tools, c.rules) = (None, Default::default());
            }
            (c.open, c.logs) = (None, None);
        }
        self.mcp_job(folder, None, |_| Ok(()));
    }

    pub fn toggle_setup(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.setup && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.open_setup(ui);
        }
    }

    pub fn open_remotes(&mut self, ui: &mut Ui) {
        self.focus_on(ui, "", Panel { remotes: true, ..Panel::default() });
    }

    // asks the remote for its claude off the UI thread; the Setup card for it opens if claude is missing or signed out
    pub fn check_remote(&mut self, folder: PathBuf) {
        let Some(h) = crate::remote::host(&folder) else { return };
        crate::remote::check(self.remote_hubs.entry(h.remote.target().into()).or_default(), folder.clone());
        self.remote_watch = Some(folder);
    }

    fn pick_remote(&mut self, ui: &mut Ui, i: usize) {
        (self.remote_draft, self.remote_for) = (None, None);
        self.open_remotes(ui);
        if let (Some(p), Some(h)) = (self.panels.last_mut(), self.config.remotes.get(i)) {
            let last = self.config.recent.iter().find_map(|r| crate::remote::split(r).filter(|s| s.0 == h.remote).map(|s| s.1));
            ui.set_input(p.input, &last.unwrap_or(h.folder.clone()));
            (p.adding, p.row, self.remote_for) = (Some(FOLDER), Some(0), Some(i));
        }
    }

    pub fn open_setup(&mut self, ui: &mut Ui) {
        self.setup_auto = false;
        self.focus_on(ui, "", Panel { setup: true, ..Panel::default() });
    }

    pub fn check_cli(&mut self) {
        (self.versions.0, self.clis.0) = (false, f32::MIN);
        if self.repos.demo.is_none() {
            crate::setup::check(&self.setup, self.config.agent_env());
        }
    }

    pub fn toggle_dispatch(&mut self) {
        let say = |s: &mut Shell, ok: bool, text: String| (s.notice_ok, s.notice) = (ok, Some(text));
        if self.config.dispatch.take().is_some() {
            self.stop_phone();
            self.config.save();
            return say(self, true, "Dispatch from phone is off".into());
        }
        let listed = || self.projects().into_iter().next().filter(|_| self.config.dispatch_all);
        match self.config.folder.clone().or_else(listed) {
            Some(f) if !self.config.dispatch_all && crate::remote::split(&f).is_some() => say(self, false, "Dispatch from phone runs in a folder on this computer, not over SSH or WSL".into()),
            None => say(self, false, "Choose a folder on the bar first: agents you start from your phone run there".into()),
            Some(f) => {
                self.config.dispatch = Some(f);
                self.config.save();
                self.serve_phone(true);
                let name = match self.config.dispatch_all {
                    true => inspect::plural(self.dispatch.len(), "project"),
                    false => self.config.dispatch.as_deref().and_then(crate::config::folder_name).unwrap_or_default(),
                };
                say(self, true, format!("Starting Dispatch from phone in {name}…"));
            }
        }
    }

    fn stop_phone(&mut self) {
        self.dispatch.drain(..).for_each(|d| crate::dispatch::stop(&d));
        self.serving = None;
    }

    pub fn serve_phone(&mut self, loud: bool) {
        self.stop_phone();
        let Some(folder) = self.config.dispatch.clone() else { return };
        if self.config.dispatch_all {
            self.serving = Some(Vec::new());
            return self.serve_projects();
        }
        self.serve_in(folder, loud);
    }

    fn serve_in(&mut self, folder: PathBuf, loud: bool) {
        let hub = crate::dispatch::Hub::default();
        crate::dispatch::start(&hub, folder, &self.config.mode, self.config.agent_env(), self.repos.demo.is_some(), loud);
        self.dispatch.push(hub);
    }

    fn serve_projects(&mut self) {
        let Some(seen) = &self.serving else { return };
        let wanted = self.projects();
        if *seen == wanted {
            return;
        }
        let here = self.repos.demo.is_some() || cfg!(test);
        for f in wanted.iter().filter(|f| crate::remote::split(f).is_none() && (here || f.is_dir())) {
            let running = self.dispatch.iter().any(|d| crate::dispatch::lock(d).folder.as_ref() == Some(f));
            if !running && self.dispatch.len() < remote_rows::MOST_SERVED {
                self.serve_in(f.clone(), false);
            }
        }
        self.serving = Some(wanted);
    }

    pub fn setup_job(&mut self, job: crate::setup::Job) {
        if self.repos.demo.is_some() {
            return (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        }
        crate::setup::start(&self.setup, job, self.config.agent_env());
    }

    pub fn demo_paste(&mut self, ui: &mut Ui, lines: usize) {
        let Some(p) = self.panels.last_mut() else { return };
        let text: String = (1..=lines).map(|i| format!("log line {i}\n")).collect();
        let token = draft::fold(&mut p.pastes, text.trim_end());
        let now = ui.inputs[p.input].text();
        ui.edit_input(p.input, &format!("{now}{token}"));
    }

    pub fn demo_setup(&mut self, ui: &mut Ui, name: &str) {
        if let (Some(state), Some(h)) = (name.strip_prefix("remote-"), self.config.remotes.first().filter(|_| self.repos.demo.is_some()).cloned()) {
            let folder = h.remote.path("/home/dev/tide-cli");
            if let Some(s) = crate::setup::demo(state) {
                *crate::setup::lock(self.remote_hubs.entry(h.remote.target().into()).or_default()) = s;
                self.focus_on(ui, "", Panel { setup: true, folder: Some(folder), ..Panel::default() });
            }
            return;
        }
        if let Some(s) = crate::setup::demo(name).filter(|_| self.repos.demo.is_some()) {
            *crate::setup::lock(&self.setup) = s;
            self.open_setup(ui);
        }
    }

    pub fn toggle_history(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.history && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.open_history(ui);
        }
    }

    pub fn open_history(&mut self, ui: &mut Ui) {
        self.focus_on(ui, "", Panel { history: true, ..Panel::default() });
        self.read_usage();
    }

    fn read_usage(&self) {
        if self.repos.demo.is_none() {
            let roots = self.roots.iter().cloned().chain(crate::usage::codex_home()).collect();
            return crate::usage::refresh(&self.history.hub, roots, std::env::home_dir(), crate::usage::cache_path());
        }
        crate::usage::show_demo(&self.history.hub);
    }

    pub fn insights(&mut self, folder: Option<PathBuf>) {
        if self.repos.demo.is_some() {
            return (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        }
        match folder.or_else(|| self.config.folder.clone()).filter(|f| crate::remote::split(f).is_none()).map_or_else(crate::config::scratch_dir, Ok) {
            Ok(folder) => crate::usage::insights(&self.history.hub, folder, self.config.agent_env()),
            Err(e) => (self.notice_ok, self.notice) = (false, Some(format!("Could not make a folder for /insights: {e}"))),
        }
    }

    /// Runs `job` with the agent environment on a thread, then lists the servers again; `task` is the row's name, what it shows meanwhile and the notice once done.
    fn mcp_job(&mut self, folder: Option<PathBuf>, task: Option<(String, &'static str, String)>, job: impl FnOnce(&[(String, String)]) -> Result<(), String> + Send + 'static) {
        if self.repos.demo.is_some() {
            if task.is_some() {
                (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
            }
            return;
        }
        let (hub, ran, env) = (self.connectors.clone(), self.ran.clone(), self.config.agent_env());
        if let Some((name, doing, _)) = &task {
            hub.lock().unwrap_or_else(|e| e.into_inner()).busy.insert(name.clone(), doing);
        }
        std::thread::spawn(move || {
            use crate::agents::{settings, slash};
            let done = job(&env);
            let user = env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v));
            let listed = slash::cli(&["mcp".into(), "list".into()], folder.as_deref(), &env).map(|out| settings::mcp_list(&out, folder.as_deref(), user.as_deref()));
            let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((name, _, said)) = task {
                c.busy.remove(&name);
                match &done {
                    Ok(()) => c.failed.remove(&name),
                    Err(e) => c.failed.insert(name, e.clone()),
                };
                ran.lock().unwrap_or_else(|e| e.into_inner()).push(done.map(|()| said));
            }
            if c.folder == folder {
                c.servers = Some(listed);
            }
        });
    }

    /// Signs in to an MCP server with no console window; the browser opens and the row shows the outcome.
    pub fn mcp_login(&mut self, name: &str, folder: Option<PathBuf>) {
        let (server, here) = (name.to_string(), folder.clone());
        (self.notice_ok, self.notice) = (true, Some(format!("Signing in to {name} in your browser…")));
        self.mcp_job(folder, Some((name.into(), "Signing in…", format!("Signed in to {name}"))), move |env| crate::agents::slash::mcp_login(&server, here.as_deref(), env));
    }

    fn mcp_toggle(&mut self, name: &str, on: bool, folder: Option<PathBuf>) {
        let (server, here) = (name.to_string(), folder.clone());
        let said = format!("Turned {name} {} in this folder", if on { "on" } else { "off" });
        self.mcp_job(folder, Some((name.into(), if on { "Turning on…" } else { "Turning off…" }, said)), move |env| {
            let ask = serde_json::json!({"subtype": "mcp_toggle", "serverName": server, "enabled": on});
            let reply = crate::agents::driver::fresh(here.as_deref(), env, &crate::agents::driver::uuid(), &[serde_json::json!({"subtype": "initialize"}), ask]).ok_or("claude did not answer")?;
            // turning on reconnects it, and a server that wants a sign-in reports that as an error although it was turned on
            match reply["response"]["error"].as_str().filter(|e| reply["response"]["subtype"] == "error" && !e.starts_with("Server status")) {
                Some(e) => Err(e.to_string()),
                None => Ok(()),
            }
        });
    }

    fn mcp_cli(&mut self, name: &str, args: Vec<String>, doing: &'static str, said: String, folder: Option<PathBuf>) {
        let here = folder.clone();
        self.mcp_job(folder, Some((name.into(), doing, said)), move |env| crate::agents::slash::cli(&args, here.as_deref(), env).map(drop));
    }

    fn mcp_open(&mut self, name: Option<String>, folder: Option<PathBuf>) {
        use crate::agents::{demo, mcp};
        let (hub, env) = (self.connectors.clone(), self.config.agent_env());
        let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
        c.open = name;
        if c.open.is_none() || c.looking {
            return;
        }
        let user = mcp::config_dir(&env);
        let far = folder.as_deref().is_some_and(|f| crate::remote::split(f).is_some());
        match (self.repos.demo.is_some(), c.tools.is_some()) {
            (true, _) => (c.tools, c.rules) = (Some(Ok(demo::mcp_tools())), demo::mcp_rules()),
            // shortcut: switches write this computer's settings, which a remote claude does not read; go through crate::remote when someone needs it
            (false, _) if far => c.tools = Some(Err("tool switches work for folders on this computer only".into())),
            (false, true) => c.rules = mcp::rules(folder.as_deref(), user.as_deref()),
            (false, false) => {
                c.looking = true;
                let hub = hub.clone();
                std::thread::spawn(move || {
                    let rules = mcp::rules(folder.as_deref(), user.as_deref());
                    let found = mcp::look_up(folder.as_deref(), &env);
                    let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
                    if c.folder == folder {
                        (c.rules, c.tools) = (rules, Some(found));
                    }
                    c.looking = false;
                });
            }
        }
    }

    fn tool_switch(&mut self, server: &str, known: &[String], tool: Option<&str>, on: bool, folder: Option<&Path>) {
        use crate::agents::{mcp, settings as cs};
        if self.repos.demo.is_some() {
            return (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        }
        let user = mcp::config_dir(&self.config.agent_env());
        let Some(path) = cs::path(0, folder, user.as_deref()) else { return };
        let saved = cs::load(&path).and_then(|mut v| {
            mcp::switch(&mut v, server, known, tool, on);
            cs::save(&path, &v).map(|()| cs::entries(&v, 2))
        });
        let what = tool.map_or(format!("every {server} tool"), |t| t.to_string());
        (self.notice_ok, self.notice) = match saved {
            Ok(deny) => {
                self.connectors.lock().unwrap_or_else(|e| e.into_inner()).rules.user = deny;
                (true, Some(format!("Turned {what} {} for new chats; restart a running chat to use it", if on { "on" } else { "off" })))
            }
            Err(e) => (false, Some(e)),
        };
    }

    fn mcp_log(&mut self, time: f32, server: &str, folder: Option<PathBuf>) {
        let hub = self.connectors.clone();
        let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
        if c.log_busy || time - c.log_at < 1.0 {
            return;
        }
        c.log_at = time;
        if self.repos.demo.is_some() {
            return c.log = Some(Ok(crate::agents::demo::mcp_log()));
        }
        c.log_busy = true;
        let (hub, server) = (hub.clone(), server.to_string());
        std::thread::spawn(move || {
            let dir = crate::agents::mcp::log_dir(folder.as_deref(), &server).ok_or("No logs on this computer for this folder".to_string());
            let got = dir.and_then(|d| crate::agents::mcp::tail(&d, 64 * 1024, 400));
            let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
            if c.logs.as_deref() == Some(server.as_str()) {
                c.log = Some(got);
            }
            c.log_busy = false;
        });
    }

    fn mcp_remove(&mut self, name: &str, scope: &str, folder: Option<PathBuf>) {
        let (hub, server, scope, here, said) = (self.connectors.clone(), name.to_string(), scope.to_string(), folder.clone(), format!("Removed {name}"));
        let note = said.clone();
        self.mcp_job(folder, Some((name.into(), "Removing…", said)), move |env| {
            let user = env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v));
            let kept = crate::agents::settings::mcp_config(&scope, &server, here.as_deref(), user.as_deref());
            crate::agents::slash::cli(&["mcp".into(), "remove".into(), "--scope".into(), scope.clone(), server.clone()], here.as_deref(), env)?;
            hub.lock().unwrap_or_else(|e| e.into_inner()).removed = kept.map(|v| (note, Undo::Connector(server, scope, v, here)));
            Ok(())
        });
    }

    fn removed(&mut self, said: String, undo: Undo) {
        (self.notice_ok, self.notice, self.notice_at.0) = (true, Some(said.clone()), String::new());
        self.undo = Some((said, undo));
    }

    fn take_back(&mut self, ui: &mut Ui) -> Option<Action> {
        let (_, undo) = self.undo.take()?;
        let c = &mut self.config;
        let said = match undo {
            Undo::Settings(path, before) => {
                let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                if let Err(e) = if self.repos.demo.is_some() { Ok(()) } else { crate::agents::settings::save(&path, &before) } {
                    (self.notice_ok, self.notice) = (false, Some(e));
                    return None;
                }
                for p in self.panels.iter_mut().filter(|p| p.doc.as_ref().is_some_and(|d| d.0 == path)) {
                    p.doc = Some((path.clone(), Ok(before.clone()), ui.time));
                }
                format!("Put back {name}")
            }
            Undo::Schedule(i, s) => {
                c.schedules.insert(i.min(c.schedules.len()), s);
                "Put back the schedule".into()
            }
            Undo::Folder(i, d) => {
                c.add_dirs.insert(i.min(c.add_dirs.len()), d);
                "Put back the extra folder".into()
            }
            Undo::RemoteFolder(i, d) => {
                c.remote_folders.insert(i.min(c.remote_folders.len()), d);
                "Put back the folder on the Remote control list".into()
            }
            Undo::Remote(i, h) => {
                c.remotes.insert(i.min(c.remotes.len()), h);
                crate::remote::set_hosts(&c.remotes);
                "Put back the remote".into()
            }
            Undo::Connector(name, scope, config, folder) => {
                let args = ["mcp".into(), "add-json".into(), "--scope".into(), scope, name.clone(), config.to_string()];
                self.mcp_cli(&name, args.to_vec(), "Putting back…", format!("Put back {name}"), folder);
                return None;
            }
            Undo::Turn(key) => return self.redo_turn(&key),
            Undo::Project(i, p) => {
                c.projects.insert(i.min(c.projects.len()), p);
                "Put back the project".into()
            }
            Undo::Workflow(i, r) => {
                c.workflows.insert(i.min(c.workflows.len()), r);
                "Put back the rule".into()
            }
            Undo::Rule(i, r) => {
                self.rules.insert(i.min(self.rules.len()), r);
                crate::rules::save(&self.rules);
                "Put back the rule".into()
            }
        };
        self.config.save();
        (self.notice_ok, self.notice, self.notice_at.0) = (true, Some(said), String::new());
        None
    }

    fn redo_turn(&mut self, key: &str) -> Option<Action> {
        if self.undoing.is_some() {
            return self.still_undoing();
        }
        let (_, id, folder, turns, saved, paths) = self.turned.remove(self.turned.iter().position(|t| t.0 == key)?);
        self.undo = None;
        if self.repos.demo.is_some() {
            let said = crate::agents::undo::back_said(paths.len(), 0);
            return Some(self.undone(id, folder, turns, true, (saved, paths, said)));
        }
        self.write_turn(id, folder, turns, true, move || {
            let (done, said) = crate::agents::undo::put_back(&saved);
            (saved, done, said)
        })
    }

    fn still_undoing(&mut self) -> Option<Action> {
        (self.notice_ok, self.notice) = (false, Some("Still writing the last turn's files".into()));
        None
    }

    fn write_turn(&mut self, id: String, folder: PathBuf, turns: Vec<String>, back: bool, write: impl FnOnce() -> Undone + Send + 'static) -> Option<Action> {
        let Some(name) = crate::remote::name(&folder) else {
            let done = write();
            return Some(self.undone(id, folder, turns, back, done));
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || _ = tx.send(write()));
        self.undoing = Some((id, folder, turns, back, rx));
        (self.notice_ok, self.notice) = (true, Some(format!("Writing this turn's files on {name}…")));
        None
    }

    fn undo_done(&mut self) -> Option<Action> {
        let done = self.undoing.as_ref()?.4.try_recv().ok()?;
        let (id, folder, turns, back, _) = self.undoing.take()?;
        Some(self.undone(id, folder, turns, back, done))
    }

    fn undone(&mut self, id: String, folder: PathBuf, turns: Vec<String>, back: bool, (saved, done, said): Undone) -> Action {
        self.disk_changed(&id, &folder);
        (self.notice_ok, self.notice, self.notice_at.0) = (!done.is_empty(), Some(said.clone()), String::new());
        if !back && !done.is_empty() {
            let key = format!("{id}:{}", turns[0]);
            self.turned.retain(|t| t.0 != key);
            self.turned.push((key.clone(), id.clone(), folder, turns.clone(), saved, done.clone()));
            self.turned.drain(..self.turned.len().saturating_sub(TURNED));
            self.undo = Some((said, Undo::Turn(key)));
        }
        Action::Undone(id, turns, done, back)
    }

    fn disk_changed(&mut self, id: &str, folder: &Path) {
        for p in self.panels.iter_mut().filter(|p| p.aim.as_deref() == Some(id)) {
            self.git_diffs.forget(&(folder.to_path_buf(), p.diff_source.clone()));
            (p.texts, p.unfolded) = Default::default();
        }
    }

    fn get_known(&mut self, k: usize, folder: Option<PathBuf>) {
        let (name, _, url, extra, page) = KNOWN[k];
        match page {
            Some(page) if self.repos.demo.is_none() => crate::platform::browse(page),
            Some(_) => {}
            None => {
                let id = known_id(k);
                let mut args: Vec<String> = ["mcp", "add", "--scope", "user", "--transport", "http"].iter().chain(extra).map(|a| a.to_string()).collect();
                args.extend([id.clone(), url.to_string()]);
                self.mcp_cli(&id, args, "Adding…", format!("Added {name}: sign in to it under Active"), folder);
            }
        }
    }

    fn keep_settings(&mut self, path: &Path, before: Option<Value>, v: &Value) -> bool {
        let saved = if self.repos.demo.is_some() { Ok(()) } else { crate::agents::settings::save(path, v) };
        match &saved {
            Ok(()) => {
                let said = format!("Saved {}", path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()));
                (self.notice_ok, self.notice, self.notice_at.0) = (true, Some(said.clone()), String::new());
                self.undo = before.map(|b| (said, Undo::Settings(path.to_path_buf(), b)));
            }
            Err(e) => (self.notice_ok, self.notice) = (false, Some(e.clone())),
        }
        saved.is_ok()
    }

    fn registry_search(&mut self, query: &str) {
        let hub = self.connectors.clone();
        if self.repos.demo.is_some() {
            hub.lock().unwrap_or_else(|e| e.into_inner()).found = Some(Err("The demo searches nothing".into()));
            return;
        }
        let q: String = query.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        hub.lock().unwrap_or_else(|e| e.into_inner()).searching = true;
        std::thread::spawn(move || {
            let url = format!("{REGISTRY}{q}");
            let got = crate::update::curl(&["--max-time", "20", "-H", "User-Agent: nova", &url]).ok_or("Could not reach the MCP registry".to_string());
            let found = got.and_then(|b| crate::agents::settings::registry(&String::from_utf8_lossy(&b)));
            let mut c = hub.lock().unwrap_or_else(|e| e.into_inner());
            (c.found, c.searching) = (Some(found), false);
        });
    }

    fn raise(&mut self, c: Vec2, dismiss: bool) {
        let last = self.panels.len().saturating_sub(1);
        let hit = self.panels.iter().rposition(|p| !p.closing && (p.rect.contains(c) || p.low.contains(c)));
        if hit.is_some() {
            self.sessions_top = false;
        }
        if let Some(i) = hit.filter(|i| *i != last || !self.open) {
            let top = self.panels.remove(i);
            if dismiss {
                let beside = self.panels.iter().position(|p| top.side() && self.console() && p.fresh() && !p.sent && !p.closing);
                self.dismiss();
                if let Some(i) = beside {
                    self.panels[i].closing = false;
                }
            }
            self.panels.push(top);
            (self.open, self.complete, self.shown) = (true, Menu::default(), Vec::new());
        }
    }

    /// Files are held over the window: the chat under them, or a new prompt, shows where they will land.
    pub fn drag_over(&mut self, ui: &mut Ui, at: Option<Vec2>) {
        if let Some(c) = at {
            self.raise(c, false);
        }
        let opened = !self.open || self.panels.last().is_some_and(Panel::card);
        if opened {
            self.open_prompt(ui, "");
        }
        self.drop = Some(self.drop.unwrap_or(opened));
    }

    pub fn drag_end(&mut self, dropped: bool) {
        if let (Some(true), false, Some(p)) = (self.drop.take(), dropped, self.panels.last_mut().filter(|p| p.aim.is_none() && !p.card())) {
            (p.closing, self.open) = (true, false);
        }
    }

    pub fn drop_text(&self, ui: &Ui, path: &Path) -> String {
        let typed = self.panels.last().map_or(String::new(), |p| ui.inputs[p.input].text());
        let glued = !typed.is_empty() && !typed.ends_with(char::is_whitespace);
        format!("{}{}", if glued { " " } else { "" }, super::input::path_text(path))
    }

    pub fn load_drafts(&mut self, file: Option<PathBuf>) {
        if let Some(file) = &file {
            self.drafts_saved = draft::read(file);
            self.drafts.extend(self.drafts_saved.iter().cloned());
        }
        self.drafts_file = file;
    }

    fn drafts_now(&self, ui: &Ui) -> Vec<(String, Draft)> {
        let closed = self.drafts.iter().filter_map(|(id, d)| draft::kept(id, d.text.clone(), d.pastes.clone()));
        let open = self.panels.iter().flat_map(Panel::all).filter_map(|p| p.draft_key().and_then(|id| draft::kept(&id, ui.inputs[p.input].text(), p.pastes.clone())));
        closed.chain(open).collect()
    }

    fn keep_drafts(&mut self, ui: &Ui) {
        if self.drafts_file.is_none() || ui.time - self.drafts_checked < DRAFT_SECS || self.drafts_job.as_ref().is_some_and(|j| !j.is_finished()) {
            return;
        }
        self.drafts_checked = ui.time;
        let next = draft::merge(&self.drafts_saved, self.drafts_now(ui));
        if let Some(file) = self.drafts_file.clone().filter(|_| next != self.drafts_saved) {
            let list = next.clone();
            self.drafts_job = Some(std::thread::spawn(move || _ = draft::write(&file, &list)));
            self.drafts_saved = next;
        }
    }

    pub fn save_drafts(&mut self, ui: &Ui) {
        let Some(file) = self.drafts_file.clone() else { return };
        if let Some(job) = self.drafts_job.take() {
            _ = job.join();
        }
        let next = draft::merge(&self.drafts_saved, self.drafts_now(ui));
        if next != self.drafts_saved {
            _ = draft::write(&file, &next);
            self.drafts_saved = next;
        }
    }

    pub fn set_draft(&mut self, ui: &mut Ui, id: String, text: &str) {
        match self.panels.iter().find(|p| p.aim.as_ref() == Some(&id)) {
            Some(p) => ui.set_input(p.input, text),
            None => _ = self.drafts.insert(id, Draft { text: text.into(), ..Draft::default() }),
        }
    }

    pub fn suggest(&mut self, ui: &mut Ui, id: &str, text: &str) {
        if let Some(p) = self.panels.iter().find(|p| p.aim.as_deref() == Some(id)).filter(|p| ui.inputs[p.input].text().trim().is_empty()) {
            ui.set_input(p.input, text);
        }
    }

    pub fn aim_at(&mut self, from: &str, to: &str) {
        self.panels.iter_mut().filter(|p| p.aim.as_deref() == Some(from)).for_each(|p| p.aim = Some(to.into()));
        self.grid.iter_mut().flatten().chain(&mut self.restore).filter(|id| *id == from).for_each(|id| *id = to.into());
    }

    pub fn unsown(&mut self) {
        self.sown = 0.0;
        self.grid.iter_mut().for_each(|c| c.retain(|id| id != FRESH));
        self.grid.retain(|c| !c.is_empty());
    }

    pub fn follow(&mut self, ui: &mut Ui, from: &str, to: &str) {
        if self.showing() == Some(from) {
            self.open_aimed(ui, to.into());
        } else {
            self.aim_at(from, to);
        }
    }

    fn setting(&self, what: Pick, target: Option<&Agent>) -> String {
        let c = &self.config;
        match (what, target) {
            (Pick::Model, Some(a)) => a.model.clone(),
            (Pick::Effort, Some(a)) => a.effort.clone().unwrap_or_default(),
            (Pick::Mode, Some(a)) => mode_id(&a.mode).into(),
            (Pick::Model, None) => c.model.clone(),
            (Pick::Effort, None) => c.effort.clone(),
            (Pick::Mode, None) => c.mode.clone(),
            (Pick::Folder, _) => String::new(),
        }
    }

    fn choose(&mut self, what: Pick, value: &str, target: Option<&Agent>) -> Option<Action> {
        if let Some(a) = target {
            return Some(Action::Change(a.id.clone(), what, value.into()));
        }
        let c = &mut self.config;
        match what {
            Pick::Model => c.model = value.into(),
            Pick::Effort => c.effort = value.into(),
            Pick::Mode => c.mode = value.into(),
            Pick::Folder => return None,
        }
        c.save();
        None
    }

    fn bar_menu(&self) -> Option<&Menu> {
        self.pick.as_ref().map(|p| &p.2).into_iter().chain(&self.speed).chain(&self.roles_menu).chain(&self.more).find(|m| !m.closing)
    }

    fn keep_for_menu(&mut self, ui: &mut Ui) -> Option<(Vec<Key>, Option<(Vec2, bool, f32)>)> {
        if self.leaving() || self.palette.as_ref().is_some_and(|m| !m.closing) {
            return None;
        }
        let menu = self.bar_menu()?;
        let (sideways, pins) = (self.speed.is_some() || self.roles_menu.is_some(), !menu.pins.is_empty());
        let own = |k: &Key| match k {
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => sideways,
            Key::Text(t) => pins && t.eq_ignore_ascii_case("p"),
            k => matches!(k, Key::Named(NamedKey::Enter | NamedKey::Escape | NamedKey::ArrowUp | NamedKey::ArrowDown)),
        };
        let (keys, rest) = std::mem::take(&mut ui.input.keys).into_iter().partition(own);
        ui.input.keys = rest;
        let over = ui.input.cursor.filter(|c| menu.rect.contains(*c)).map(|c| {
            ui.input.cursor = None;
            (c, std::mem::take(&mut ui.input.pressed), std::mem::take(&mut ui.input.scroll))
        });
        Some((keys, over))
    }

    pub fn build(&mut self, ui: &mut Ui, mut v: View) -> Option<Action> {
        let mut action = None;
        let asked = (self.config.first_run || ui.viewer.is_some()).then(|| (std::mem::take(&mut ui.input.keys), ui.input.cursor.take(), std::mem::take(&mut ui.input.pressed)));
        if let Some((id, allow, t)) = self.pressed.take() {
            let t = t + ui.dt / PRESS_SECONDS;
            if t >= 1.0 {
                let always = std::mem::take(&mut self.always);
                action = self.answer(&v, id, allow, always);
            } else {
                self.pressed = Some((id, allow, t));
            }
        }
        let (mut wait, left) = self.reopen.take().unwrap_or_else(|| (self.sessions.pinned_chats(), 30.0));
        for id in std::mem::take(&mut wait) {
            if let Some(p) = self.panels.iter_mut().find(|p| p.aim.as_deref() == Some(&id)) {
                p.pinned = true;
            } else if v.store.get(&id).is_some() {
                let busy = self.open;
                self.open_aimed(ui, id);
                let mut p = self.panels.pop().unwrap();
                p.pinned = true;
                self.panels.insert(if busy { 0 } else { self.panels.len() }, p);
                self.open = busy;
            } else if left > 0.0 {
                wait.push(id);
            }
        }
        let pinned: Vec<&str> = self.panels.iter().filter(|p| p.pinned && !p.closing).filter_map(|p| p.aim.as_deref()).chain(wait.iter().chain(self.away.iter().filter(|a| a.1).map(|a| &a.0)).map(String::as_str)).collect();
        self.sessions.keep_pinned(&pinned);
        self.reopen = Some((wait, left - ui.dt));
        let tip = self.card.take();
        self.resize = Vec2::ZERO;
        let kept = self.keep_for_menu(ui);
        // the card under an open card menu would take the wheel before the menu is drawn
        let wheel = self.card_menus().iter().any(|m| ui.input.cursor.is_some_and(|c| m.1.rect.contains(c))).then(|| std::mem::take(&mut ui.input.scroll));
        if let Some(url) = ui.link.take() {
            match (url.strip_prefix(super::markdown::LOCAL), self.repos.demo.is_some()) {
                (Some(_), true) => (self.notice_ok, self.notice) = (true, Some("The demo opens nothing".into())),
                (Some(file), false) => {
                    if let editor::Event::Notice(ok, said) = editor::open_at(file) {
                        (self.notice_ok, self.notice) = (ok, Some(said));
                    }
                }
                (None, false) => crate::platform::browse(&url),
                (None, true) => {}
            }
        }
        self.serve_projects();
        self.note_code(ui.time, v.store);
        let news = self.dispatch.iter().find_map(|d| {
            let mut d = crate::dispatch::lock(d);
            d.news.take().map(|n| (n, d.url.clone().filter(|_| d.up())))
        });
        if let Some(((ok, text), url)) = news {
            if let Some(url) = url.filter(|_| ok && self.repos.demo.is_none()) {
                Ui::copy(url);
            }
            (self.notice_ok, self.notice) = (ok, Some(text));
        }
        let (keep, gone): (Vec<Panel>, Vec<Panel>) = std::mem::take(&mut self.panels)
            .into_iter()
            .partition(|p| !(p.closing && p.open_t < 0.02) && p.aim.as_deref().is_none_or(|id| v.store.get(id).is_some()));
        for p in gone.iter().flat_map(Panel::all) {
            if let Some(f) = p.file.iter().chain(&p.kept).find(|f| f.edited) {
                (self.notice_ok, self.notice) = (false, Some(format!("Closed without saving {}", f.name())));
            }
            if let Some(id) = p.draft_key() {
                let kept = Draft { text: ui.inputs[p.input].text(), pastes: p.pastes.clone(), images: p.images.clone() };
                if kept.is_empty() || (p.fresh() && kept.text.trim() == "/") {
                    self.drafts.remove(&id);
                } else {
                    self.drafts.insert(id, kept);
                }
            }
        }
        self.spare.extend(gone.iter().flat_map(Panel::all).flat_map(|p| [p.input].into_iter().chain(p.file.iter().chain(&p.kept).map(|f| f.input))));
        self.panels = keep;
        self.keep_drafts(ui);
        if let Some(c) = ui.input.cursor.filter(|c| ui.input.pressed && !tip.is_some_and(|t| t.contains(*c))) {
            let under = self.panels.iter().any(|p| !p.closing && p.rect.contains(c));
            if self.sessions.rect.is_some_and(|r| r.contains(c)) && (self.sessions_top || !under) {
                self.sessions_top = true;
            } else {
                self.raise(c, true);
                if under && !self.console() {
                    self.sessions.dismiss();
                }
            }
        }
        self.open &= self.panels.last().is_some_and(|p| !p.closing);
        ui.runs.retain(|b| v.store.get(&b.chat).is_some());
        if self.card_menus().iter().any(|m| !m.1.closing) && ui.key(NamedKey::Escape) {
            self.card_menus().into_iter().for_each(|m| m.1.closing = true);
        }
        ui.cover = self.panels.iter().map(|p| p.rect).collect();
        if !(self.open && self.panels.last().is_some_and(|p| p.settings)) {
            self.binding = None;
        }
        if let Some(f) = &mut self.flash {
            f.1 -= ui.dt * 1.5;
        }
        self.flash = self.flash.filter(|f| f.1 > 0.0);
        if let Some(id) = self.binding {
            let typed = ui.input.keys.iter().position(|k| matches!(k, Key::Shortcut(_)) || arrow(ui, k).is_some()).map(|i| ui.input.keys.remove(i));
            let typed = typed.map(|k| arrow(ui, &k).map_or(k, Key::Shortcut));
            match typed {
                Some(Key::Shortcut(chord)) if EDITING.contains(&chord.as_str()) => self.notice = Some(format!("{chord} stays for editing text")),
                Some(Key::Shortcut(chord)) => {
                    self.flash = self.config.bind(id, &chord).map(|other| (other, 1.0));
                    self.config.save();
                    self.binding = None;
                }
                _ if ui.key(NamedKey::Escape) => self.binding = None,
                _ => {}
            }
        }
        let terminal = self.panels.last().is_some_and(|p| self.open && !p.closing && p.aim.is_some() && p.expanded && (p.tab == TERMINAL_TAB || ui.typing.is_some()));
        if !terminal && !self.leaving() && self.palette.as_ref().is_none_or(|m| m.closing) && shortcut(ui, self.config.key("palette")) {
            self.open_palette(ui);
        }
        if self.console() && !terminal && !self.leaving() && !self.config.first_run && self.palette.as_ref().is_none_or(|m| m.closing) {
            for back in [true, false] {
                if shortcut(ui, self.config.key(if back { "back" } else { "forward" })) {
                    action = self.page(ui, v.store, back).or(action);
                }
            }
            if shortcut(ui, self.config.key("reopen")) {
                action = self.reopen(ui, v.store).or(action);
            }
        }
        if !self.leaving() && self.binding.is_none() && !self.config.first_run && self.palette.as_ref().is_none_or(|m| m.closing) {
            if shortcut(ui, self.config.key("close_all")) {
                self.panels.iter_mut().for_each(|p| p.closing = true);
                self.open = false;
            } else if !terminal && shortcut(ui, self.config.key("close")) {
                if let Some(p) = self.panels.iter_mut().rev().find(|p| !p.closing) {
                    (p.closing, self.open) = (true, false);
                }
            }
        }
        let held = (self.leaving() || self.palette.as_ref().is_some_and(|m| !m.closing)).then(|| (std::mem::take(&mut ui.input.keys), ui.input.cursor.take(), std::mem::take(&mut ui.input.pressed), std::mem::take(&mut ui.input.scroll)));
        let focus = if self.open { self.panels.last().and_then(|p| p.aim.as_deref()) } else { v.hover.map(|h| h.0) }.and_then(|id| v.store.get(id));
        let target = self.panels.last().filter(|_| self.open).and_then(|p| p.aim.as_deref()).and_then(|id| v.store.get(id));
        let ran = target.and_then(|a| Some((self.moded.get(a.parent.as_ref().unwrap_or(&a.id))?.clone(), a.model.clone())));
        let target = target.filter(|a| a.parent.is_none() && (v.live)(&a.id));
        let asking = focus.filter(|a| a.pending_permission.is_some()).or_else(|| v.store.agents.iter().find(|a| a.pending_permission.is_some()));
        let typing = self.panels.last().filter(|_| self.open).map(|p| p.file.as_ref().filter(|f| f.focus).map_or(p.input, |f| f.input));
        if self.undo.as_ref().is_some_and(|u| self.notice.as_ref() == Some(&u.0)) && !typing.is_some_and(|i| ui.can_undo(i)) && shortcut(ui, "Ctrl+Z") {
            action = self.take_back(ui).or(action);
        }
        let redo = typing.is_some_and(|i| ui.can_redo(i));
        for (key, allow) in [(self.config.key("allow"), true), (self.config.key("deny"), false)] {
            let redoes = redo && ["Ctrl+Y", "Ctrl+Shift+Z"].contains(&key);
            if let (true, None, Some(a)) = (asking.is_some() && !redoes && shortcut(ui, key), &self.pressed, asking) {
                self.pressed = Some((a.id.clone(), allow, 0.0));
            }
        }
        if let (true, Some(a)) = (shortcut(ui, self.config.key("stop")), focus.filter(|a| stoppable(&v, a))) {
            action = Some(Action::Stop(a.id.clone()));
        }
        if let (true, Some(a)) = (shortcut(ui, self.config.key("remote")), target.filter(|a| crate::local::claude(&a.model))) {
            action = Some(Action::Remote(a.id.clone()));
        }
        if let (true, Some(a)) = (shortcut(ui, self.config.key("teleport")), focus.filter(|a| a.cloud.is_some())) {
            action = Some(Action::Teleport(a.id.clone()));
        }
        if shortcut(ui, self.config.key("handoff")) {
            let chat = self.panels.last().filter(|_| self.open).and_then(|p| p.aim.as_deref()).and_then(|id| v.store.get(id));
            match chat.filter(|a| a.parent.is_none() && a.cloud.is_none()) {
                Some(a) if (v.live)(&a.id) || self.repos.demo.is_some() => self.open_handoff(a, Rect::default()),
                Some(_) => (self.notice_ok, self.notice) = (false, Some("Send this chat a message first: a handoff needs the chat running in Nova".into())),
                None => {}
            }
        }
        if shortcut(ui, self.config.key("cloud")) {
            self.cloud_prompt(ui);
        }
        if shortcut(ui, self.config.key("coordinate")) {
            action = self.new_coordinator(&v).or(action);
        }
        if shortcut(ui, self.config.key("dispatch")) {
            self.toggle_dispatch();
        }
        if shortcut(ui, self.config.key("chrome")) {
            match target {
                Some(a) if crate::agents::acp::provider(&a.model).is_none() => action = Some(Action::Chrome(a.id.clone())),
                Some(_) => {}
                None => {
                    self.config.chrome ^= true;
                    self.config.save();
                    (self.notice_ok, self.notice) = (true, Some(format!("Claude in Chrome {} for new agents", if self.config.chrome { "on" } else { "off" })));
                }
            }
        }
        let chat = self.panels.last().filter(|_| self.open).and_then(|p| p.aim.as_deref()).and_then(|id| v.store.get(id));
        let chat = chat.filter(|a| a.parent.is_none() && ((v.live)(&a.id) || self.repos.demo.is_some()) && crate::agents::acp::provider(&a.model).is_none());
        for what in ["auto_fix", "auto_merge", "auto_comments", "comments", "review", "security"] {
            if !shortcut(ui, self.config.key(what)) {
                continue;
            }
            match (chat, PR_SWITCHES.iter().position(|s| s.1 == what)) {
                (Some(a), _) => action = self.pr_do(a, what).or(action),
                (None, Some(k)) => {
                    let c = &mut self.config;
                    let on = match k {
                        0 => &mut c.auto_fix,
                        1 => &mut c.auto_merge,
                        _ => &mut c.auto_comments,
                    };
                    *on ^= true;
                    let said = format!("{} {} for new chats", PR_SWITCHES[k].0, if *on { "on" } else { "off" });
                    c.save();
                    (self.notice_ok, self.notice) = (true, Some(said));
                }
                (None, None) => (self.notice_ok, self.notice) = (false, Some("Open a chat first".into())),
            }
        }
        if shortcut(ui, self.config.key("settings")) {
            self.toggle_settings(ui);
        }
        if shortcut(ui, self.config.key("tasks")) {
            self.toggle_tasks(ui);
        }
        if shortcut(ui, self.config.key("tips")) {
            (self.notice_ok, self.notice) = (true, Some(format!("Hover tooltips {}", if self.config.hover_tips { "off" } else { "on" })));
            action = Some(Action::Tray(TrayEvent::HoverTips));
        }
        for (what, hotkey) in [(Pick::Model, "model"), (Pick::Effort, "effort"), (Pick::Mode, "mode")] {
            if shortcut(ui, self.config.key(hotkey)) {
                let (list, now) = (what.choices(), self.setting(what, target));
                let at = list.iter().position(|c| c.1 == now).map_or(list.len() - 1, |i| i);
                let next = (1..=list.len()).map(|k| (at + k) % list.len()).find(|&i| what != Pick::Model || locked(list[i].1).is_none()).unwrap_or(at);
                action = self.choose(what, list[next].1, target).or(action);
            }
        }
        if shortcut(ui, self.config.key("folder")) && target.is_none() {
            let c = &mut self.config;
            let next = c.folder.as_ref().and_then(|f| c.recent.iter().position(|r| r == f)).map_or(0, |i| (i + 1) % c.recent.len());
            if let Some(f) = c.recent.get(next).cloned() {
                c.folder = Some(f);
                c.save();
            }
        }
        if shortcut(ui, self.config.key("layout")) {
            action = Some(Action::Tray(TrayEvent::Console));
        }
        if shortcut(ui, self.config.key("theme")) {
            let light = self.config.light(self.system_light);
            self.config.theme = if light { "dark" } else { "light" }.into();
            self.config.save();
            self.wipe_from = None;
            if !self.console() {
                (self.notice_ok, self.notice) = (true, Some(format!("Console is {} now; Orbit is always dark", self.config.theme)));
            }
        }
        if self.console() {
            let to = self.config.zoom as i64;
            for (key, to) in [("zoom_in", to + 10), ("zoom_out", to - 10), ("zoom_reset", 100)] {
                if shortcut(ui, self.config.key(key)) {
                    self.set_zoom(to);
                }
            }
        }
        let step = ui.motion_dt() / SLOW;
        self.console_t = (self.console_t + if self.console() { step } else { -step }).clamp(0.0, 1.0);
        ui.flat = bezier(EASE, self.console_t);
        self.turn(ui);
        if ui.flat > 0.0 {
            ui.ground(ui.flat);
        }
        self.dock(ui, v.store);
        self.zoom_step(ui);
        if self.zoom_t > 0.0 {
            let [r, g, b] = super::GROUND.map(|c| c * ui.flat);
            ui.fill(Rect::new(0.0, 0.0, ui.size.x, ui.size.y), 0.0, [r, g, b, bezier(EASE, self.zoom_t)]);
        }
        action = self.chrome(ui, v.store, v.maximized).or(action);
        let listed = self.sessions.open;
        let roots = if self.pilot.demo { Vec::new() } else { self.roots.clone() };
        if shortcut(ui, self.config.key("sessions")) {
            self.sessions.toggle(ui);
            self.sessions_top |= self.sessions.open;
        }
        let free = self.pick.as_ref().is_none_or(|p| p.2.closing) && self.focus.is_none() && !self.usage_open;
        if self.sessions.open && (self.sessions_top || !self.open) && free && ui.key(NamedKey::Escape) {
            self.sessions.escape(ui);
        }
        self.sessions.searching &= self.sessions_top || !self.open;
        if !self.sessions_top && self.zoom.is_none() {
            let rects: Vec<Rect> = self.panels.iter().map(|p| p.rect).collect();
            if let Some(id) = self.sessions.build(ui, v.store, &rects, &mut self.config, &roots) {
                self.open_aimed(ui, id);
            }
            action = self.sessions.did.take().map(super::sessions::Did::action).or(action);
            if self.sessions.pull != Vec2::ZERO {
                self.resize = self.sessions.pull;
            }
        }
        if std::mem::take(&mut self.want_remotes) || (!cfg!(test) && crate::remote::question().is_some() && !self.panels.iter().any(|p| p.remotes && !p.closing)) {
            self.open_remotes(ui);
        }
        let watched = self.remote_watch.clone().and_then(|f| Some((self.remote_hubs.get(crate::remote::host(&f)?.remote.target())?.clone(), f)));
        if let Some((hub, folder)) = watched {
            let s = crate::setup::lock(&hub).clone();
            if s.checked && !s.checking {
                self.remote_watch = None;
                if s.step() < 2 || s.failed.is_some() {
                    self.focus_on(ui, "", Panel { setup: true, folder: Some(folder), ..Panel::default() });
                }
            }
        }
        if self.setup_auto && self.panels.iter().all(|p| p.closing) {
            let s = crate::setup::lock(&self.setup);
            let (checked, step) = (s.checked, s.step());
            drop(s);
            match (checked, step) {
                (false, _) => {}
                (true, 2) => self.setup_auto = false,
                _ => self.open_setup(ui),
            }
        }
        let tasks = v.store.agents.iter().map(|a| a.tasks.len()).sum();
        let needs = needing(v.store);
        if shortcut(ui, self.config.key("needs")) {
            self.next_needing(ui, &needs);
        }
        let (alpha, cursor) = (ui.alpha, ui.input.cursor);
        let mute = self.pane.as_deref().and_then(|id| v.store.get(id)).is_some_and(|a| a.cloud.is_some() || (a.parent.is_some() && crate::agents::relay::able(v.store, a).is_err()));
        self.seat_role(v.store);
        action = self.bar(ui, (v.store.usage, &v.store.limits), v.now, (target, ran, mute), v.store.signed_out, tasks, &needs).or(action);
        self.lane = None;
        (ui.alpha, ui.input.cursor) = (alpha, cursor);
        if self.field.is_some_and(|f| f.2 > 0.5) {
            ui.access.truncate(self.bar_mark);
        }
        if let Some(id) = self.turn_to.take() {
            self.library.here |= !self.library_query(ui).is_empty();
            action = self.turn_tab(ui, &v, id).or(action);
            if let Some(to) = self.library.jump.take()
                && let Some(mut p) = self.panels.pop_if(|p| p.kind() == id)
            {
                self.library_land(ui, &mut p, to);
                self.panels.push(p);
            }
        }
        if let Some((id, path)) = self.reveal.take().filter(|r| v.store.get(&r.0).is_some()) {
            self.open_aimed(ui, id.clone());
            if let (Some(path), Some(p)) = (path, self.panels.last_mut()) {
                p.expanded = true;
                self.previews.open_file(&id, &path, 0);
                self.previews.page(&id).chrome.on = Some(chrome_view::Show::Page);
            }
        }
        if std::mem::take(&mut self.importing.2) {
            self.toggle_imports(ui, v.store);
        }
        if let Some(p) = self.pick.as_mut().filter(|_| self.sessions.open && !listed) {
            p.2.closing = true;
        }
        self.sessions_top |= self.sessions.open && !listed;
        let menu_keys = self.handoff_keys(ui);
        if self.config.switch_on_limit {
            self.refresh_providers(ui);
        }
        let over = self.sessions.rect.filter(|_| self.sessions_top);
        let alone = self.zoomed().then(|| self.panels.len().saturating_sub(1));
        self.veil = self.panels.iter().filter(|p| p.fresh() && !p.slotted).map(|p| p.open_t).fold(0.0, f32::max) * ui.flat;
        for i in 0..self.panels.len() {
            if alone.is_some_and(|k| k != i) {
                continue;
            }
            let mut p = std::mem::take(&mut self.panels[i]);
            let focused = self.open && i + 1 == self.panels.len() && !(over.is_some() && self.sessions.searching());
            let popup = self.context_card.as_ref().filter(|c| !c.menu.closing).map(|c| c.menu.rect);
            let files = self.files_card.as_ref().filter(|c| !c.menu.closing).map(|c| c.menu.rect);
            ui.cover = self.panels[i + 1..].iter().map(|q| q.rect).chain(over).chain(popup).chain(files).chain(tip).collect();
            let cursor = ui.input.cursor;
            let veiled = self.veil > 0.5 && p.aim.is_some() && !p.card();
            if p.closing || veiled || cursor.is_some_and(|c| ui.cover.iter().any(|r| r.contains(c))) {
                ui.input.cursor = None;
            }
            let first = ui.access.len();
            if p.other.is_none() && p.aim.as_deref().and_then(|id| v.store.get(id)).and_then(|a| a.pending_permission.as_ref()).is_some_and(ask::is_card) {
                p.other = Some(ui.new_input());
            }
            let own = p.other.is_some();
            if let Some(other) = p.other.as_mut() {
                std::mem::swap(&mut self.asked, &mut p.asked);
                std::mem::swap(&mut self.other_input, other);
            }
            if ui.flat > 0.0 && p.card() && !p.side() {
                ui.fill(Rect::new(0.0, 0.0, ui.size.x, ui.size.y), 0.0, veil(super::SCRIM, 0.4 * (1.0 - 0.45 * ui.light) * p.open_t * ui.flat));
                ui.raw();
            }
            action = self.panel(ui, &v, &mut p, focused).or(action);
            if let Some(other) = p.other.as_mut().filter(|_| own) {
                std::mem::swap(&mut self.asked, &mut p.asked);
                std::mem::swap(&mut self.other_input, other);
            }
            ui.input.cursor = cursor;
            if p.closing || veiled {
                ui.access.truncate(first);
            } else if focused {
                ui.scope(first, false);
            } else {
                let aim = p.aim.as_deref().unwrap_or_default();
                ui.access[first..].iter_mut().for_each(|a| a.key = format!("{}@{aim}", a.key));
            }
            self.panels[i] = p;
        }
        let shown = |id: &str| self.panels.iter().any(|p| !p.closing && p.aim.as_deref() == Some(id));
        let live = v.hover.filter(|h| !shown(h.0) && self.config.hover_tips && self.peeking().is_none()).and_then(|(id, at)| Some((v.store.get(id)?, at)));
        match (live, &mut self.tip_card) {
            (Some((a, at)), Some(c)) => (c.0, c.1) = (a.id.clone(), at),
            (Some((a, at)), None) => self.tip_card = Some((a.id.clone(), at, 0.0)),
            _ => {}
        }
        if let Some((id, anchor, t)) = self.tip_card.take() {
            let t = (t + ui.motion_dt() / if live.is_some() { FAST } else { -FAST }).clamp(0.0, 1.0);
            if let Some(a) = v.store.get(&id).filter(|_| t > 0.0) {
                let subagents = v.store.agents.iter().filter(|s| s.parent.as_deref() == Some(a.id.as_str())).count();
                let (cursor, first) = (ui.input.cursor, ui.access.len());
                let over = self.sessions.rect.filter(|_| self.sessions_top);
                if live.is_none() || cursor.is_some_and(|c| over.is_some_and(|r| r.contains(c))) {
                    ui.input.cursor = None;
                }
                ui.alpha = t;
                ui.cover = self.panels.iter().map(|p| p.rect).collect();
                let (rect, answer) = inspect::card(ui, a, &v.store.touched(a, self.config.threads_of(&a.id)), subagents, anchor, self.pressing(&a.id), [self.config.key("allow"), self.config.key("deny")], &mut self.always);
                (ui.alpha, ui.input.cursor) = (1.0, cursor);
                if live.is_some() {
                    self.card = Some(rect);
                    self.pressed = answer.map(|allow| (a.id.clone(), allow, 0.0)).or(self.pressed.take());
                } else {
                    ui.access.truncate(first);
                }
                self.tip_card = Some((id, anchor, t));
            }
        }
        ui.cover.clear();
        action = self.notices(ui).or(action);
        self.split(ui, v.store);
        if let Some(to) = self.went.take() {
            action = self.go(ui, &v, to).or(action);
        }
        let chat = self.panels.last().filter(|p| self.open && !p.closing && !p.card()).map(|p| p.input);
        if self.dictation.as_ref().is_some_and(|d| Some(d.0) != chat) {
            self.stop_dictation();
        }
        if self.dictation.is_none() {
            self.talk = None;
        }
        if self.sessions_top && self.zoom.is_none() {
            if let Some(id) = self.sessions.build(ui, v.store, &[], &mut self.config, &roots) {
                self.open_aimed(ui, id);
            }
            action = self.sessions.did.take().map(super::sessions::Did::action).or(action);
            if self.sessions.pull != Vec2::ZERO {
                self.resize = self.sessions.pull;
            }
            self.sessions.searching |= self.sessions.open && !listed;
        }
        if let Some((id, at)) = self.sessions.menu.take() {
            self.card_menu = Some((id, at, Menu { tips: true, free: true, rows: 14, ..Menu::default() }));
        }
        if let Some(folder) = self.sessions.fresh.take() {
            self.config.set_folder(Some(folder).filter(|f| !f.as_os_str().is_empty()));
            self.config.save();
            self.open_prompt(ui, "");
        }
        if let Some(found) = self.sessions.find.take() {
            action = Some(Action::Open(found.0.clone()));
            self.find = Some(found);
        }
        if let Some(old) = self.sessions.import.take() {
            action = Some(Action::Import(old));
        }
        match self.sessions.relay.take().map(|(sub, said)| crate::agents::relay::send(v.store, &sub, &said)) {
            Some(Ok((root, prompt))) => action = Some(Action::Send(root, prompt)),
            Some(Err(e)) => (self.notice_ok, self.notice) = (false, Some(e)),
            None => {}
        }
        let owner =self.panels.last().filter(|p| self.open && !p.closing).and_then(|p| p.aim.clone());
        let files = self.files_card.take();
        self.card_menus().into_iter().filter(|m| Some(m.0) != owner.as_deref() && !m.1.free).for_each(|m| m.1.closing = true);
        self.files_card = files;
        let prompted = self.prompted.lock().unwrap().take();
        match prompted {
            Some(Ok(Some(name))) => self.use_account(Some(name)),
            Some(Err(e)) => (self.notice_ok, self.notice) = (false, Some(e)),
            _ => {}
        }
        if let Some(folder) = self.claude_for.take() {
            self.open_claude(ui, Some(folder), true);
        }
        if let Some(wheel) = wheel {
            ui.input.scroll = wheel;
        }
        action = self.card_menu(ui, &v).or(action);
        action = self.git_menu(ui, &v).or(action);
        ui.input.keys.extend(menu_keys);
        action = self.handoff_menu(ui, &v).or(action);
        action = self.rewind_menu(ui, &v).or(action);
        if action.is_none() {
            action = self.undo_done();
        }
        self.diff_menu(ui, &v);
        self.context_card(ui, &v);
        self.files_card(ui, &v);
        if let Some((keys, at)) = kept {
            ui.input.keys.extend(keys);
            if let Some((cursor, pressed, scroll)) = at {
                (ui.input.cursor, ui.input.pressed, ui.input.scroll) = (Some(cursor), pressed, scroll);
            }
        }
        action = self.bar_menus(ui, target, tasks).or(action);
        if ui.input.pressed && !ui.input.cursor.is_some_and(|p| ui.over_ui(p)) {
            (self.open, self.focus) = (false, None);
            self.dismiss();
            if !self.console() {
                self.sessions.dismiss();
            }
            if let Some(p) = &mut self.pick {
                p.2.closing = true;
            }
        }
        if let Some(done) = self.ran.lock().unwrap_or_else(|e| e.into_inner()).pop() {
            self.ran_at = ui.time;
            (self.notice_ok, self.notice) = match done {
                Ok(said) => (true, Some(said)),
                Err(e) => (false, Some(e)),
            };
        }
        if let Some(gone) = self.connectors.lock().unwrap_or_else(|e| e.into_inner()).removed.take() {
            self.undo = Some(gone);
        }
        for (target, said) in std::mem::take(&mut *self.shelled.lock().unwrap()) {
            match target {
                Some(id) => {
                    crate::agents::relay::enqueue(self.queued.entry(id).or_default(), &said);
                }
                None => action = action.or(Some(Action::Launch(said))),
            }
        }
        let due = self.queued.keys().find(|id| v.store.get(id).is_none_or(|a| !a.busy())).cloned();
        if let Some((id, text)) = due.filter(|_| action.is_none()).and_then(|id| self.queued.remove_entry(&id)) {
            let (first, rest) = crate::agents::relay::dequeue(&text);
            if !rest.is_empty() && v.store.get(&id).is_some() {
                self.queued.insert(id.clone(), rest.into());
            }
            action = v.store.get(&id).map(|_| Action::Send(id, first.into()));
        }
        if let Some((centre, radius)) = v.nucleus.filter(|_| self.panels.is_empty() && self.config.empty_hint && !self.console()) {
            let (text, size) = ("Type to start an agent", ui.px(13.0));
            let w = ui.measure(text, size, Font::Text);
            let at = Rect::new((centre.x - w * 0.5).round(), (centre.y + radius + ui.px(S16)).round(), w, (size * LINE).round());
            ui.text(text, Vec2::new(at.x, at.y), size, DIM, Font::Text, None);
            ui.describe("empty-hint", Role::Label, text, at);
        }
        ui.alpha = 1.0 - ui.flat;
        self.labels = if self.zoom.is_some() || self.flat() { Vec::new() } else { inspect::labels(ui, std::mem::take(&mut v.tips), std::mem::take(&mut v.folders)) };
        ui.alpha = 1.0;
        if let Some((r, text, at, open)) = self.usage_card.take() {
            ui.popup(r, ui.px(ROUND_CARD), open);
            ui.occlude(r);
            let alpha = std::mem::replace(&mut ui.alpha, open);
            ui.columns(&text, Some(at), ui.px(13.0), Some(r));
            ui.alpha = alpha;
        }
        self.peek_card(ui, &v);
        let leaving = self.leaving();
        if leaving {
            action = self.palette(ui, &v, target, tasks).or(action);
        }
        if let Some((keys, cursor, pressed, scroll)) = held {
            (ui.input.keys, ui.input.cursor, ui.input.pressed, ui.input.scroll) = (keys, cursor, pressed, scroll);
        }
        if !leaving {
            action = self.palette(ui, &v, target, tasks).or(action);
        }
        action = self.leave_card(ui, &v).or(action);
        if let Some((keys, cursor, pressed)) = asked {
            (ui.input.keys, ui.input.cursor, ui.input.pressed) = (keys, cursor, pressed);
            if self.config.first_run {
                self.welcome(ui);
            } else {
                ui.viewer();
            }
        }
        ui.hints();
        if self.config.cursor_trail && !self.console() {
            ui.stardust();
        } else {
            ui.motes.clear();
        }
        action.or_else(|| std::mem::take(&mut self.sessions.restage).then_some(Action::Hidden)).or_else(|| self.import_chunk())
    }

    fn show_file(&mut self, ui: &mut Ui, p: &mut Panel, folder: &Path, key: Option<String>) {
        if let Some(f) = p.file.take() {
            if f.edited { p.kept.push(f) } else { self.spare.push(f.input) }
        }
        let Some(key) = key else { return };
        if let Some(i) = p.kept.iter().position(|f| f.key == key) {
            p.file = Some(p.kept.remove(i));
            return;
        }
        let rel = Path::new(&key);
        let path = match &self.repos.demo {
            _ if rel.components().any(|c| c == std::path::Component::ParentDir) => None,
            Some(_) => crate::agents::demo::fixture(folder, rel),
            None => Some(crate::remote::locate(folder, &key).unwrap_or_else(|| folder.join(rel))),
        };
        let Some(path) = path else {
            (self.notice_ok, self.notice) = (false, Some("Nova opens only the files this tab lists".into()));
            return;
        };
        let input = self.spare.pop().unwrap_or_else(|| ui.new_input());
        p.file = Some(FileView::open(ui, input, key, path));
    }

    fn file_tab(&mut self, ui: &mut Ui, p: &mut Panel, a: &Agent, t: &Touched, view: Rect, focused: bool) {
        if p.file.as_ref().is_some_and(|f| !t.files.contains_key(f.key.as_str())) {
            return self.show_file(ui, p, &a.folder, None);
        }
        let tree_w = if view.w < ui.px(480.0) { 0.0 } else { (view.w * 0.28).clamp(ui.px(150.0), ui.px(240.0)) };
        if tree_w > 0.0 {
            let files: Vec<(&str, &[Hunk])> = t.files.keys().map(|k| (*k, &[][..])).collect();
            let open = p.file.as_ref().map(|f| f.key.clone());
            if let Some(pick) = inspect::file_tree(ui, &files, &|f| t.whose(a, f), &a.folder, open.as_deref(), &mut p.tree_scroll, Rect { w: tree_w, ..view }) {
                return self.show_file(ui, p, &a.folder, pick);
            }
        }
        let Some(f) = p.file.as_mut() else { return };
        let gap = if tree_w > 0.0 { ui.px(S8 + S32) } else { 0.0 };
        let mut area = Rect { x: view.x + tree_w + gap, w: view.w - tree_w - gap, ..view };
        if cfg!(windows) && matches!(crate::artifacts::kind(&f.key), Some("html" | "htm")) {
            if super::artifacts::choice(ui, Rect { h: ui.px(ROW_LIST), ..area }, false, "file-view") == Some(true) {
                ui.preview = Some((PathBuf::from(&f.key), 0));
            }
            area = Rect { y: area.y + ui.px(ROW_LIST + S8), h: (area.h - ui.px(ROW_LIST + S8)).max(0.0), ..area };
        }
        let title = Path::new(&f.key).strip_prefix(&a.folder).map_or(f.key.clone(), |r| r.display().to_string());
        match f.draw(ui, area, &title, focused, self.config.key("save"), self.config.vim, self.repos.demo.is_some()) {
            Some(editor::Event::Close) => {
                self.show_file(ui, p, &a.folder, None);
                if let Some(back) = p.back.take() {
                    p.show(0);
                    p.scroll = back;
                }
            }
            Some(editor::Event::Notice(ok, said)) => (self.notice_ok, self.notice) = (ok, Some(said)),
            None => {}
        }
    }

    fn run_events(&mut self, ui: &mut Ui, p: &mut Panel, a: &Agent) {
        let (ask, wish) = (ui.run.take(), ui.wish.take());
        if ask.is_none() && wish.is_none() {
            return;
        }
        let demo = self.repos.demo.is_some();
        let folder = if demo { crate::agents::demo::folder(&a.folder).unwrap_or_default() } else { a.folder.clone() };
        let there = folder.is_dir() || (!demo && crate::remote::split(&folder).is_some());
        let place = if there { Ok(folder.as_path()) } else if demo { Err("The demo starts no shell".to_string()) } else { Err(format!("{} was not found, so nothing ran", a.folder.display())) };
        let shell = &self.config.terminal_shell;
        if let Some(ask) = ask {
            ui.open_run(&a.id, &ask, place.clone(), shell);
        }
        match wish {
            Some(run_box::Wish::Again(id)) => ui.run_again(id, place, shell),
            Some(run_box::Wish::Open(id)) => {
                if let Some(t) = ui.take_run(id) {
                    if let Some(Ok(old)) = self.terms.insert(a.id.clone(), Ok(t)).filter(|o| o.as_ref().is_ok_and(crate::term::Term::alive)) {
                        self.shelved.entry(a.id.clone()).or_default().push(old);
                    }
                    p.show(TERMINAL_TAB);
                }
            }
            None => {}
        }
    }

    fn terminal(&mut self, ui: &mut Ui, a: &Agent, view: Rect, focused: bool, scroll: &mut Scroll) {
        let (size, pad) = (ui.px(12.5), ui.px(S8));
        let (cw, lh) = (ui.measure("M", size, Font::Mono).max(1.0), (size * LINE).round());
        let mut view = ui.well(view);
        if self.repos.demo.is_some() && !self.terms.contains_key(&a.id) {
            ui.text_in("The demo starts no shell", Rect { x: view.x + pad, h: lh, ..view }, size, DIM, Font::Text, Some(view));
            return;
        }
        if self.repos.demo.is_none() && !a.folder.is_dir() && crate::remote::split(&a.folder).is_none() {
            let name = a.folder.file_name().map_or(a.folder.display().to_string(), |n| n.to_string_lossy().into_owned());
            let cwd = std::env::current_dir().map_or(String::new(), |d| d.display().to_string());
            ui.text_in(&format!("{name} was not found, so this shell started in {cwd}"), Rect { x: view.x + pad, h: lh, ..view }, size, super::AMBER, Font::Text, Some(view));
            view = Rect { y: view.y + lh, h: (view.h - lh).max(0.0), ..view };
        }
        let (cols, rows) = (((view.w - pad * 2.0) / cw).floor().max(10.0) as usize, (view.h / lh).floor().max(2.0) as usize);
        let restart = focused && self.terms.get(&a.id).is_some_and(|t| t.as_ref().is_ok_and(|t| !t.alive()) || t.is_err()) && ui.key(NamedKey::Enter);
        let mut before = self.shelved.remove(&a.id).unwrap_or_default();
        if restart {
            self.terms.remove(&a.id);
            if let Some(t) = before.pop() {
                self.terms.insert(a.id.clone(), Ok(t));
            }
        }
        let under = !before.is_empty();
        if under {
            self.shelved.insert(a.id.clone(), before);
        }
        let entry = self.terms.entry(a.id.clone()).or_insert_with(|| if cfg!(test) { Err("no terminal in tests".into()) } else { crate::term::Term::spawn(&a.folder, cols, rows, &self.config.terminal_shell).map_err(|e| e.to_string()) });
        let t = match entry {
            Ok(t) => t,
            Err(e) => {
                let said = format!("Could not start a terminal: {e}. Press Enter to try again.");
                ui.text_in(&said, Rect { x: view.x + pad, h: lh, ..view }, size, RED, Font::Text, Some(view));
                return;
            }
        };
        let fits = t.screen.lock().is_ok_and(|s| (s.cols, s.rows) == (cols, rows));
        if !fits {
            t.resize(cols, rows);
        }
        let alive = t.alive();
        let screen = t.screen.clone();
        let top = {
            let lines = screen.lock().unwrap().lines.len();
            ui.scroll(scroll, view, lines as f32 * lh + pad)
        };
        let key = format!("term:{}", a.id);
        ui.grid_select(&key, view, Vec2::new(view.x + pad, top), Vec2::new(cw, lh));
        if focused {
            term_view::copied(ui, &key, &screen);
            if alive && term_view::typed(ui, t) {
                *scroll = Scroll::default();
            }
        }
        let s = screen.lock().unwrap();
        term_view::paint(ui, &key, &s, view, view, top, &term_view::Look { size, cell: Vec2::new(cw, lh), pad, rows, lit: alive && focused });
        ui.describe("terminal", Role::Terminal, term_view::tail(&s, rows), view);
        drop(s);
        if !alive {
            let note = if under { "The command ended. Press Enter to go back to the shell." } else { "The shell exited. Press Enter to start a new one." };
            ui.text_in(note, Rect { x: view.x + pad, y: view.y + view.h - lh - pad, h: lh, ..view }, size, DIM, Font::Text, Some(view));
        }
    }

    fn tasks_card(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, area: Rect) -> Option<Action> {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let running: Vec<(&Agent, &crate::agents::Task)> = v.store.agents.iter().flat_map(|a| a.tasks.iter().map(move |t| (a, t))).collect();
        if p.task.as_ref().is_some_and(|(_, id)| !running.iter().any(|(_, t)| t.id == *id)) {
            p.task = None;
        }
        if p.task.is_none() {
            p.task = running.first().map(|(a, t)| (a.id.clone(), t.id.clone()));
        }
        let view = ui.well(area);
        if running.is_empty() {
            ui.text_in("No background tasks running", Rect { x: area.x, w: area.w, h: row, ..view }, size, DIM, Font::Text, Some(view));
            p.scroll.content = row;
            return None;
        }
        let list_h = (running.len() as f32 * row).min(view.h * 0.45);
        let list = Rect { h: list_h, ..view };
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let mut action = None;
        let mut y = ui.scroll_top(&mut p.scroll, list, running.len() as f32 * row);
        for (a, t) in &running {
            let r = Rect::new(list.x, y, list.w, row);
            y += row;
            let shown = r.intersect(&list);
            if shown.h < 1.0 {
                continue;
            }
            let chosen = p.task.as_ref().is_some_and(|(_, id)| *id == t.id);
            if chosen || ui.hovered(shown) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let kill = Rect::new(r.x + r.w - ui.px(30.0), r.y + ui.px(4.0), ui.px(26.0), row - ui.px(8.0));
            let icon = if t.kind.contains("bash") || t.kind.contains("shell") { TERMINAL } else { ACTIVITY };
            let at = Rect { x: r.x + ui.px(8.0), w: r.w - ui.px(46.0), ..r };
            ui.text_in(icon, at, small, DIM, Font::Icon, Some(shown));
            let elapsed = inspect::duration(now_ms.saturating_sub(t.started_ms));
            let (owner, mut cut) = (inspect::short(&a.title, 28), a.title.clone());
            let mut side = format!("{owner} · {elapsed}");
            while ui.measure(&side, small, Font::Text) > at.w * 0.45 && cut.pop().is_some() {
                side = format!("{}… · {elapsed}", cut.trim_end());
            }
            let sw = ui.measure(&side, small, Font::Text).min(at.w * 0.45);
            let name = Rect { x: at.x + ui.px(S24), w: at.w - ui.px(S32) - sw, ..at };
            let fitted = ui.fit(&t.description, size, Font::Text, name.w.max(0.0));
            ui.text_in(&fitted, name, size, TEXT, Font::Text, Some(name.intersect(&shown)));
            let tail = Rect { x: at.x + at.w - sw, w: sw, ..at };
            ui.text_in(&side, tail, small, DIM, Font::Text, Some(tail.intersect(&shown)));
            let what = if icon == TERMINAL { "Shell" } else { "Agent" };
            let whole: String = t.description.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
            ui.hint(Rect { w: kill.x - shown.x, ..shown }, &format!("{whole}\n{what} started by {}, running {elapsed}", inspect::short(&a.title, 80)));
            ui.describe(format!("task:{}", t.id), Role::Button, format!("{}, from {owner}, running {elapsed}", t.description), shown);
            ui.button(kill);
            if ui.clicked(ui.reach(kill)) {
                action = Some(Action::StopTask(a.id.clone(), t.id.clone()));
            } else if ui.clicked(shown) {
                p.task = Some((a.id.clone(), t.id.clone()));
                self.task_asked = f32::MIN;
            }
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: kill.x + (kill.w - w) * 0.5, ..kill }, small, DIM, Font::Icon, Some(shown));
            ui.hint(ui.reach(kill), "Stop this task");
            ui.describe(format!("stop-task:{}", t.id), Role::Button, format!("Stop {}", t.description), ui.reach(kill));
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, list);
        let Some((agent, task)) = p.task.clone() else { return action };
        if action.is_none() && ui.time - self.task_asked > 1.0 {
            self.task_asked = ui.time;
            action = Some(Action::TaskOutput(agent, task.clone()));
        }
        let out = Rect { y: list.y + list.h + ui.px(8.0), h: (view.h - list.h - ui.px(8.0)).max(0.0), ..view };
        ui.fill(out, ui.px(ROUND), super::BUBBLE);
        let inner = Rect::new(out.x + ui.px(S12), out.y + ui.px(8.0), out.w - ui.px(S24), (out.h - ui.px(16.0)).max(0.0));
        let text = self.task_output.get(&task).map_or("Waiting for output…", String::as_str);
        let lh = (small * LINE).round();
        let lines: Vec<&str> = text.lines().collect();
        let fit = (inner.h / lh).floor().max(1.0) as usize;
        for (i, l) in lines.iter().skip(lines.len().saturating_sub(fit)).enumerate() {
            if !self.task_output.contains_key(&task) {
                ui.loading(l, Rect::new(inner.x, inner.y, inner.w, lh), small, DIM, Some(inner));
                continue;
            }
            ui.text(l, Vec2::new(inner.x, inner.y + i as f32 * lh), small, TEXT, Font::Mono, Some(inner));
        }
        ui.describe("task-output", Role::Terminal, lines.iter().rev().take(fit).rev().copied().collect::<Vec<_>>().join("\n"), out);
        action
    }

    fn schedules_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect) {
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let view = ui.well(area);
        if self.config.schedules.is_empty() {
            let none = "Nothing scheduled. Type /schedule every 30m PROMPT or /schedule daily 09:00 PROMPT";
            let inset = ui.px(8.0);
            let h = ui.wrapped_height(none, size, view.w - inset * 2.0) + inset * 2.0;
            ui.wrapped(none, Vec2::new(view.x + inset, view.y + inset), size, DIM, Font::Text, view.w - inset * 2.0, Some(view));
            ui.describe("schedules-none", Role::Label, none, Rect { h, ..view }.intersect(&view));
            p.scroll.content = h;
            return;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut soonest: Vec<usize> = (0..self.config.schedules.len()).collect();
        soonest.sort_by_key(|&i| self.config.schedules[i].next);
        let mut removed = None;
        let mut y = ui.scroll_top(&mut p.scroll, view, soonest.len() as f32 * row);
        for i in soonest {
            let s = &self.config.schedules[i];
            let r = Rect::new(view.x, y, view.w, row);
            y += row;
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if ui.hovered(shown) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let kill = Rect::new(r.x + r.w - ui.px(30.0), r.y + ui.px(4.0), ui.px(26.0), row - ui.px(8.0));
            let at = Rect { x: r.x + ui.px(8.0), w: r.w - ui.px(46.0), ..r };
            ui.text_in(CLOCK, at, small, DIM, Font::Icon, Some(shown));
            let (prompt, left) = (inspect::short(&s.prompt, 200), inspect::ago(s.next.saturating_sub(now)));
            let side = format!("{} · in {left}", s.when.label());
            let side = ui.fit(&side, small, Font::Text, at.w * 0.45);
            let sw = ui.measure(&side, small, Font::Text);
            let name = Rect { x: at.x + ui.px(S24), w: (at.w - ui.px(S32) - sw).max(0.0), ..at };
            let fitted = ui.fit(&prompt, size, Font::Text, name.w);
            ui.text_in(&fitted, name, size, TEXT, Font::Text, Some(name.intersect(&shown)));
            let tail = Rect { x: at.x + at.w - sw, w: sw, ..at };
            ui.text_in(&side, tail, small, DIM, Font::Text, Some(tail.intersect(&shown)));
            let place = s.folder.as_deref().and_then(crate::config::folder_name).unwrap_or("a scratch folder".into());
            let about = format!("{prompt}, {}, next run in {left}, in {place} with {}", s.when.label(), model_label(&s.model));
            let whole: String = s.prompt.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
            ui.hint(Rect { w: kill.x - shown.x, ..shown }, &format!("{whole}\n{}, next run in {left}, in {place} with {}", s.when.label(), model_label(&s.model)));
            ui.describe(format!("schedule:{i}"), Role::Label, about, shown);
            ui.button(kill);
            if ui.clicked(ui.reach(kill)) {
                removed = Some(i);
            }
            let w = ui.measure(CROSS, small, Font::Icon);
            ui.text_in(CROSS, Rect { x: kill.x + (kill.w - w) * 0.5, ..kill }, small, DIM, Font::Icon, Some(shown));
            ui.hint(ui.reach(kill), "Remove this schedule");
            ui.describe(format!("remove-schedule:{i}"), Role::Button, format!("Remove the schedule: {prompt}"), ui.reach(kill));
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        if let Some(i) = removed {
            let s = self.config.schedules.remove(i);
            self.config.save();
            self.removed(format!("Removed the schedule: {}", inspect::short(&s.prompt.replace('\n', " "), 40)), Undo::Schedule(i, s));
        }
    }

    fn refresh_providers(&mut self, ui: &Ui) {
        if ui.time - self.clis.0 > RECHECK_SECS {
            let found = PROVIDERS.each_ref().map(|p| crate::agents::acp::find(p.cmd).is_some());
            let fresh: [bool; PROVIDERS.len()] = std::array::from_fn(|k| found[k] && !self.clis.1[k]);
            self.clis = (ui.time, found);
            (0..PROVIDERS.len()).filter(|&k| fresh[k]).for_each(|k| _ = crate::setup::clis(&self.cli_jobs).remove(PROVIDERS[k].id));
            if self.versions.0 && fresh.contains(&true) && self.repos.demo.is_none() && !cfg!(test) {
                let out = self.versions.1.clone();
                std::thread::spawn(move || look_up_versions(&out, fresh));
            }
        }
        if ui.time - self.signed.0 > RECHECK_SECS * 4.0 && self.repos.demo.is_none() && !cfg!(test) {
            let (out, installed, home) = (self.signed.1.clone(), self.clis.1, std::env::home_dir());
            self.signed.0 = ui.time;
            std::thread::spawn(move || {
                let signed: [bool; PROVIDERS.len()] = std::array::from_fn(|k| installed[k] && home.as_deref().is_some_and(|h| crate::agents::acp::signed_in(&PROVIDERS[k], h)));
                crate::workflows::signed(PROVIDERS.iter().zip(signed).filter(|p| !p.1).map(|p| p.0.id).collect());
                *out.lock().unwrap() = signed;
            });
        }
        if !self.versions.0 && self.repos.demo.is_none() && !cfg!(test) {
            self.versions.0 = true;
            let (out, on) = (self.versions.1.clone(), PROVIDERS.each_ref().map(|p| self.config.providers.iter().any(|x| x == p.id)));
            std::thread::spawn(move || look_up_versions(&out, on));
        }
    }

    fn update_cli(&mut self, id: &str) {
        let Some(k) = PROVIDERS.iter().position(|p| p.id == id) else { return };
        let (have, newest) = self.versions.1.lock().unwrap()[k].clone();
        let newer = newest.filter(|n| have.as_ref().is_some_and(|h| crate::update::numbers(n) > crate::update::numbers(h)));
        let out = self.versions.1.clone();
        let look = move || {
            let found = crate::agents::acp::versions(&PROVIDERS[k]);
            out.lock().unwrap()[k] = found.clone();
            found.0
        };
        crate::setup::update_cli(&self.cli_jobs, PROVIDERS[k].id, crate::agents::acp::update_line(&PROVIDERS[k]), self.config.agent_env(), crate::agents::acp::shares_npm(&PROVIDERS[k]), have, newer, look);
    }

    fn setup_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) -> Option<Action> {
        use crate::setup::{self, Job};
        #[derive(Clone, Copy, PartialEq)]
        enum Do {
            Run(Job),
            Update(&'static str),
            UpdateAll,
            Get(&'static str),
            SignIn(&'static str),
            Check,
            Open,
            Paste,
            Plan(&'static str),
        }
        #[derive(Default)]
        struct Row {
            key: String,
            icon: Option<(&'static str, [u8; 4])>,
            text: String,
            side: String,
            tone: [u8; 4],
            mono: bool,
            chip: Option<(&'static str, Do, &'static str)>,
        }
        let (size, small, row, lh) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        let view = ui.well(area);
        let demo = self.repos.demo.is_some();
        let far = p.folder.clone().and_then(|f| Some((crate::remote::host(&f)?, f)));
        let hub = far.as_ref().map_or(self.setup.clone(), |(h, _)| self.remote_hubs.entry(h.remote.target().into()).or_default().clone());
        let mut s = setup::lock(&hub).clone();
        if far.is_some() {
            s.newest = setup::lock(&self.setup).newest.clone();
        }
        let step = s.step();
        let line = |key: &str, text: &str, tone: [u8; 4], chip: Option<(&'static str, Do, &'static str)>| Row { key: key.into(), text: text.into(), tone, chip, ..Row::default() };
        let mut rows: Vec<Row> = ["Install Claude Code", "Sign in", "Done"]
            .iter()
            .enumerate()
            .map(|(i, title)| {
                let (icon, tone, state) = match () {
                    _ if !s.checked => (RING, DIM, "waiting"),
                    _ if s.job.is_some_and(|j| j as usize == i) => (inspect::status_icon(crate::agents::Status::Working), TEXT, "running"),
                    _ if s.failed.as_ref().is_some_and(|f| f.0 as usize == i) => (inspect::status_icon(crate::agents::Status::Error), RED, "failed"),
                    _ if i < step || step == 2 => (inspect::status_icon(crate::agents::Status::Done), TEXT, "done"),
                    _ if i == step => (DOT, TEXT, "current"),
                    _ => (RING, DIM, "waiting"),
                };
                let side = [s.version.as_ref().map(|v| format!("Claude CLI {v}")), s.account.clone().filter(|_| s.signed_in), None][i].clone().unwrap_or_default();
                Row { key: format!("setup-step:{i}:{state}"), icon: Some((icon, tone)), text: title.to_string(), side, tone: if state == "waiting" { DIM } else { TEXT }, ..Row::default() }
            })
            .collect();
        let tail_of = |lines: &[String], n: usize| lines.iter().rev().take(n).rev().enumerate().map(|(k, l)| Row { key: format!("setup-out:{k}"), text: l.clone(), tone: DIM, mono: true, ..Row::default() }).collect::<Vec<_>>();
        let out = |n: usize| tail_of(&s.lines, n);
        if !s.checked {
            rows.push(Row { icon: Some(("", DIM)), ..line("setup-note", "Checking the Claude CLI…", DIM, None) });
        } else if let Some(j) = s.job {
            let open = (j == Job::SignIn && s.url.is_some()).then_some(("Open the page", Do::Open, "Opens the sign-in page, if your browser did not open by itself"));
            rows.push(Row { icon: Some(("", DIM)), ..line("setup-doing", j.doing(), DIM, open) });
            if j == Job::SignIn {
                rows.push(line("setup-code", "Paste the code here if the page shows one…", TEXT, Some((if p.adding.is_some() { "Send" } else { "Paste" }, Do::Paste, "Sends the code the sign-in page shows to Claude Code"))));
            } else {
                rows.extend(out(6));
            }
        } else {
            if let Some((j, e)) = s.failed.as_ref() {
                rows.push(line("setup-failed", e, RED, Some(("Retry", Do::Run(*j), "Run it again"))));
                rows.extend(out(3).into_iter().filter(|r| r.text != *e));
            }
            if p.sub.as_deref() == Some(help::SIGN_OUT) && s.signed_in && far.is_none() {
                rows.push(line("setup-sign-out", "Sign out of Claude on this PC?", TEXT, Some(("Sign out", Do::Run(Job::SignOut), "Runs claude auth logout with no console window; agents cannot run until you sign in again"))));
            }
            match step {
                _ if step < 2 && s.failed.as_ref().is_some_and(|f| f.0 as usize == step) => {}
                0 if far.is_some() => rows.push(line("setup-install", &format!("Claude Code is not on {} yet", far.as_ref().map_or(String::new(), |f| f.0.name.clone())), TEXT, Some(("Install", Do::Run(Job::Install), "Runs curl -fsSL https://claude.ai/install.sh | bash on the remote, only when you click")))),
                1 if far.is_some() => rows.push(line("setup-sign-in", "Sign in there: Nova opens the link here and you paste the code back", TEXT, Some(("Sign in", Do::Run(Job::SignIn), "Runs claude auth login on the remote")))),
                0 => rows.push(line("setup-install", "Install it with Anthropic's script in a hidden PowerShell", TEXT, Some(("Install", Do::Run(Job::Install), "Runs irm https://claude.ai/install.ps1 | iex with no window")))),
                1 => rows.push(line("setup-sign-in", "Sign in to your Claude account in your browser", TEXT, Some(("Sign in", Do::Run(Job::SignIn), "Runs claude auth login with no console window")))),
                _ => {
                    let checking = s.checking.then_some("Checking…").unwrap_or_default();
                    let now = s.version.as_deref().map_or(String::new(), |v| format!("Claude Code {v} is installed"));
                    rows.push(Row { side: checking.into(), icon: s.checking.then_some(("", DIM)), ..line("setup-version", &now, TEXT, (!s.checking).then_some(("Check again", Do::Check, "Looks up the installed and the newest versions again, for Claude Code and for the providers below"))) });
                    if let Some(said) = &s.updated {
                        rows.push(line("setup-updated", said, TEXT, None));
                    }
                    let plan = s.plan.as_deref().map_or("Claude plan not known".into(), |x| format!("Claude plan: {}", crate::config::plan_name(x)));
                    rows.push(line("setup-plan", &plan, TEXT, Some(("Change plan", Do::Plan(PLAN_PAGE), "Opens your plan and billing page on claude.ai in your browser"))));
                    if let Some(x) = s.codex_plan.as_deref().filter(|_| self.config.providers.iter().any(|x| x == "codex")) {
                        rows.push(line("setup-codex-plan", &format!("Codex plan: {}", crate::config::plan_name(x)), TEXT, Some(("Change plan", Do::Plan(CODEX_PLAN_PAGE), "Opens ChatGPT's plans in your browser"))));
                    }
                    rows.push(match (s.update(), &s.newest) {
                        (Some(n), _) => line("setup-newest", &format!("Version {n} is out"), TEXT, Some(("Update", Do::Run(Job::Update), "Runs claude update with no window"))),
                        (None, Some(_)) => line("setup-newest", "Up to date", DIM, None),
                        (None, None) => line("setup-newest", "Could not look up the newest version", DIM, None),
                    });
                }
            }
        }
        let mut all: Vec<&'static str> = Vec::new();
        if far.is_none() {
            self.refresh_providers(ui);
            let (signed, versions, jobs) = (*self.signed.1.lock().unwrap(), self.versions.1.lock().unwrap().clone(), setup::clis(&self.cli_jobs).clone());
            let (at, mut ready) = (rows.len(), Vec::new());
            for (k, pr) in PROVIDERS.iter().enumerate().filter(|(_, pr)| self.config.providers.iter().any(|x| x == pr.id)) {
                let (have, newest) = &versions[k];
                let newer = newest.as_ref().filter(|n| have.as_ref().is_some_and(|h| crate::update::numbers(n) > crate::update::numbers(h)));
                let job = jobs.get(pr.id);
                let update = match (newer, crate::agents::acp::checks_itself(pr)) {
                    (Some(_), _) => Some(("Update", Do::Update(pr.id), "Runs its own update command with no window")),
                    (None, true) if have.is_some() => Some(("Update", Do::Update(pr.id), "Runs its own update command with no window; it looks for a newer version itself")),
                    _ => None,
                };
                let download = if pr.install.starts_with("http") { "Opens its download page in your browser; click Check again once it is installed" } else { "Runs its installer in a console window; click Check again once it is installed" };
                let (state, icon, tone, chip) = match (self.clis.1[k], signed[k]) {
                    (false, _) => ("not installed", RING, DIM, Some(("Download", Do::Get(pr.id), download))),
                    (true, false) => ("installed", DOT, TEXT, Some(("Sign in", Do::SignIn(pr.id), "Opens its own sign-in in a console window"))),
                    (true, true) => ("signed in", inspect::status_icon(crate::agents::Status::Done), TEXT, update),
                };
                if newer.is_some() && chip.is_some_and(|c| matches!(c.1, Do::Update(_))) && !job.is_some_and(|j| matches!(j.phase, setup::Phase::Waiting | setup::Phase::Running)) {
                    ready.push(pr.id);
                }
                let side = [Some(state.to_string()), have.clone().filter(|_| self.clis.1[k]), newer.map(|n| format!("{n} is out"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                let key = format!("setup-provider:{}", pr.id);
                match job.map(|j| (&j.phase, &j.lines)) {
                    Some((setup::Phase::Waiting, _)) => rows.push(Row { key, icon: Some(("", DIM)), text: pr.name.into(), side: "Waiting for another update…".into(), tone: TEXT, ..Row::default() }),
                    Some((setup::Phase::Running, lines)) => {
                        rows.push(Row { key, icon: Some(("", DIM)), text: pr.name.into(), side: "Updating…".into(), tone: TEXT, ..Row::default() });
                        rows.extend(tail_of(lines, 6));
                    }
                    done => {
                        rows.push(Row { key, icon: Some((icon, tone)), text: pr.name.into(), side, tone: TEXT, chip, ..Row::default() });
                        match done {
                            Some((setup::Phase::Failed(e), lines)) => {
                                rows.push(line(&format!("setup-failed:{}", pr.id), &format!("The {} update failed: {e}", pr.name), RED, None));
                                rows.extend(tail_of(lines, 3).into_iter().filter(|r| !e.contains(&r.text)));
                            }
                            Some((setup::Phase::Done(said), _)) => rows.push(line(&format!("setup-updated:{}", pr.id), &format!("{}: {said}", pr.name), TEXT, None)),
                            _ => {}
                        }
                    }
                }
            }
            if ready.len() > 1 {
                rows.insert(at, line("setup-update-all", &format!("{} updates are out", ready.len()), TEXT, Some(("Update all", Do::UpdateAll, "Updates each of them at the same time; CLIs that install through npm go one after another"))));
            }
            all = ready;
        }
        let keyed = focused && p.adding.is_none();
        let usable: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].chip.is_some()).collect();
        let step_by = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step_by != 0 && !usable.is_empty() {
            let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
            let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
            p.row = Some(usable[next]);
        }
        let activate = keyed && ui.key(NamedKey::Enter);
        let mut did = None;
        if p.adding.is_some() && focused {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                did = Some(Do::Paste);
            }
        }
        let heights: Vec<f32> = rows.iter().map(|r| if r.mono { lh } else { row }).collect();
        let mut y = ui.scroll_top(&mut p.scroll, view, heights.iter().sum());
        for (i, (r, h)) in rows.iter().zip(heights).enumerate() {
            let at = Rect::new(view.x, y, view.w, h);
            y += h;
            let shown = at.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if r.chip.is_some() && (ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let inset = ui.px(8.0);
            let mut label = Rect { x: at.x + inset, w: at.w - inset * 2.0, ..at };
            let mut right = label.x + label.w;
            if let Some((word, act, tip)) = r.chip {
                let icon = match word {
                    "Sign in" => LOGIN,
                    "Check again" | "Retry" => REFRESH,
                    "Open the page" | "Change plan" => GLOBE,
                    "Paste" => inspect::EDIT,
                    "Send" => CHECK,
                    "Sign out" => CROSS,
                    _ => TO_BOTTOM,
                };
                let c = icon_chip(ui, &format!("{}-button", r.key), icon, right, at, view);
                right = c.x - ui.px(8.0);
                ui.hint(c, &format!("{word}\n{tip}"));
                ui.describe(format!("{}-button", r.key), Role::Button, format!("{word}: {}", r.text), c);
                if ui.clicked(c) || (activate && p.row == Some(i)) {
                    did = Some(act);
                }
            }
            if let Some((icon, tone)) = r.icon {
                match icon.is_empty() {
                    true => _ = ui.row_orb(label, Some(view)),
                    false => _ = ui.text_in(icon, label, small, tone, Font::Icon, Some(view)),
                }
                (label.x, label.w) = (label.x + ui.px(S24), label.w - ui.px(S24));
            }
            if !r.side.is_empty() {
                let side = ui.fit(&r.side, small, Font::Text, (right - label.x) * 0.5);
                let sw = ui.measure(&side, small, Font::Text);
                ui.text_in(&side, Rect { x: right - sw, w: sw, ..label }, small, DIM, Font::Text, Some(view));
                right -= sw + ui.px(S12);
            }
            let text = Rect { w: (right - label.x).max(0.0), ..label };
            let spoken = if r.side.is_empty() { r.text.clone() } else { format!("{}, {}", r.text, r.side) };
            if r.key == "setup-code" && p.adding.is_some() {
                connector_field(ui, p.input, (text, at, view), focused, "The code from the sign-in page", ("setup-code-field", "The code from the sign-in page, Enter sends it, Esc cancels"));
                continue;
            }
            let (font, tsize) = if r.mono { (Font::Mono, small) } else { (Font::Text, size) };
            let fitted = ui.fit(&r.text, tsize, font, text.w);
            ui.text_in(&fitted, text, tsize, r.tone, font, Some(view));
            if fitted != r.text {
                ui.hint(text.intersect(&view), &r.text);
            }
            ui.describe(r.key.clone(), if r.tone == RED { Role::Alert } else { Role::Label }, spoken, shown);
            if r.key == "setup-code" && ui.clicked(Rect { w: (right - shown.x).max(0.0), ..shown }) {
                did = Some(Do::Paste);
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        match did {
            Some(Do::Run(job)) if !demo && far.is_some() => crate::remote::start(&hub, job, far.map(|f| f.1).unwrap_or_default()),
            Some(Do::Check) if !demo && far.is_some() => crate::remote::check(&hub, far.map(|f| f.1).unwrap_or_default()),
            Some(Do::Run(job)) if far.is_none() => {
                p.sub = None;
                self.setup_job(job);
            }
            Some(Do::Check) if !demo => self.check_cli(),
            Some(Do::Get(id)) if !demo => return Some(Action::Provider(id)),
            Some(Do::Update(id)) if !demo => self.update_cli(id),
            Some(Do::UpdateAll) if !demo => all.into_iter().for_each(|id| self.update_cli(id)),
            Some(Do::SignIn(id)) if !demo => return Some(Action::SignIn(id)),
            Some(Do::Plan(url)) => self.plan_page(url),
            Some(Do::Open) if !demo => _ = s.url.as_deref().map(crate::platform::browse),
            Some(Do::Paste) if p.adding.is_none() => {
                p.adding = Some(0);
                p.row = rows.iter().position(|r| r.key == "setup-code");
                ui.set_input_in(p.input, "", Font::Mono);
            }
            Some(Do::Paste) => {
                let code = ui.inputs[p.input].text();
                let (ok, said) = match () {
                    _ if demo => (true, "The demo changes nothing"),
                    _ if setup::paste(&hub, &code) => (true, "Sent the code to Claude Code"),
                    _ => (false, "Paste the code the sign-in page shows"),
                };
                (self.notice_ok, self.notice) = (ok, Some(said.into()));
                p.adding = None;
                ui.set_input(p.input, "");
            }
            Some(_) => (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into())),
            None => {}
        }
        None
    }

    fn remotes_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        use crate::remote::{self, Host, Remote};
        #[derive(Clone, Copy, PartialEq)]
        enum Do {
            Add,
            Edit(usize),
            Remove(usize),
            Use(usize),
            Type(usize),
            Kind,
            Distro,
            Password,
            Keep,
            Drop,
            Open,
            Send(u64),
            Refuse(u64),
        }
        #[derive(Default)]
        struct Row {
            key: String,
            text: String,
            side: String,
            tone: [u8; 4],
            mono: bool,
            chips: Vec<(&'static str, Option<Do>, String)>,
            field: Option<usize>,
        }
        let (size, small, row, lh) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        let view = ui.well(area);
        let demo = self.repos.demo.is_some();
        let line = |key: &str, text: &str, tone: [u8; 4], chips: Vec<(&'static str, Option<Do>, String)>| Row { key: key.into(), text: text.into(), tone, chips, ..Row::default() };
        let mut rows: Vec<Row> = Vec::new();
        let question = remote::question();
        if let Some(q) = &question {
            let name = self.config.remotes.iter().find(|h| h.remote.target() == q.target).map_or(q.target.clone(), |h| h.name.clone());
            rows.push(line("ask-head", &format!("{name} ({}) asks:", q.target), TEXT, Vec::new()));
            let (width, mut lines) = (view.w - ui.px(16.0), Vec::new());
            // wrapped at spaces, never cut, so the whole fingerprint shows
            for l in q.prompt.lines().filter(|l| !l.trim().is_empty()) {
                let mut cur = String::new();
                for w in l.split(' ') {
                    let next = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
                    match !cur.is_empty() && ui.measure(&next, small, Font::Mono) > width {
                        true => lines.push(std::mem::replace(&mut cur, w.to_string())),
                        false => cur = next,
                    }
                }
                lines.push(cur);
            }
            rows.extend(lines.iter().enumerate().map(|(k, l)| Row { mono: true, ..line(&format!("ask-line:{k}"), l, DIM, Vec::new()) }));
            if q.refused {
                rows.push(line("ask-refused", "The last password was refused, so Nova asks instead of trying it again", super::AMBER, Vec::new()));
            }
            rows.push(match q.secret {
                true => Row { field: Some(SECRET), ..line("ask-secret", "Type it here", TEXT, vec![("Send", Some(Do::Send(q.id)), "Nova keeps it in memory until it quits and never saves it".into()), ("Cancel", Some(Do::Refuse(q.id)), "Stops asking for this remote until you reconnect".into())]) },
                false => line("ask-trust", "Trust it only if the fingerprint matches", TEXT, vec![("Trust", Some(Do::Send(q.id)), "Answers yes: ssh remembers the key in known_hosts".into()), ("Don't trust", Some(Do::Refuse(q.id)), "Answers no: ssh stops and nothing is saved".into())]),
            });
        } else if let Some(h) = self.remote_for.and_then(|i| self.config.remotes.get(i)) {
            rows.push(Row { field: Some(FOLDER), ..line("remote-folder", &format!("Folder on {}", h.name), TEXT, vec![("Open", Some(Do::Open), format!("New agents start in this folder on {}", h.remote.label()))]) });
            rows.push(line("remote-folder-note", "A path there, like ~/project. Enter opens it, Esc goes back", DIM, Vec::new()));
        } else if let Some((_, d)) = &self.remote_draft {
            let tip = |t: &str| t.to_string();
            rows.push(Row { field: Some(0), side: d.name.clone(), ..line("draft-name", "Name", TEXT, Vec::new()) });
            let kind = if matches!(d.remote, Remote::Ssh { .. }) { "SSH" } else { "WSL" };
            rows.push(Row { side: kind.into(), ..line("draft-kind", "Kind", TEXT, vec![("Switch", Some(Do::Kind), tip("SSH reaches another machine, WSL a Linux distro on this PC"))]) });
            match &d.remote {
                Remote::Ssh { target, port } => {
                    rows.push(Row { field: Some(1), side: target.clone(), ..line("draft-target", "Target, user@host", TEXT, Vec::new()) });
                    rows.push(Row { field: Some(2), side: port.map_or("22".into(), |p| p.to_string()), ..line("draft-port", "Port", TEXT, Vec::new()) });
                    let on = if d.password { "on" } else { "off: keys only" };
                    rows.push(Row { side: on.into(), ..line("draft-password", "Ask for a password", TEXT, vec![("Switch", Some(Do::Password), tip("Keys are the recommended way. With this on, Nova asks once per run and never saves the password"))]) });
                }
                Remote::Wsl { distro } => rows.push(Row { field: Some(1), side: distro.clone(), ..line("draft-target", "Distro", TEXT, vec![("Next", Some(Do::Distro), tip("Picks the next distro wsl.exe lists"))]) }),
            }
            rows.push(Row { field: Some(3), side: d.folder.clone(), ..line("draft-folder", "Default folder", TEXT, Vec::new()) });
            rows.push(line("draft-save", "Click a row to change it", DIM, vec![("Save", Some(Do::Keep), tip("Keeps this remote in config.toml, with no password")), ("Cancel", Some(Do::Drop), tip("Drops the changes"))]));
        } else {
            for (i, h) in self.config.remotes.iter().enumerate() {
                let chips = vec![("Use", Some(Do::Use(i)), format!("Pick a folder on {} for new agents", h.name)), ("Edit", Some(Do::Edit(i)), "Change this remote".into()), ("Remove", Some(Do::Remove(i)), "Forget this remote".into())];
                rows.push(Row { side: format!("{} · {}{}", h.remote.label(), h.folder, if h.password { " · password" } else { "" }), ..line(&format!("remote:{i}"), &h.name, TEXT, chips) });
            }
            if rows.is_empty() {
                rows.push(line("remotes-none", "No remotes yet. Agents, git, the terminal and files then run on that machine", DIM, Vec::new()));
            }
            rows.push(line("remote-add", "Add an SSH machine or a WSL distro", TEXT, vec![("Add", Some(Do::Add), "Name it, then give its address or distro and a default folder".into())]));
        }
        let keyed = focused && p.adding.is_none();
        let secret = question.as_ref().is_some_and(|q| q.secret) && focused;
        let mut did = None;
        if secret {
            for k in std::mem::take(&mut ui.input.keys) {
                match k {
                    Key::Text(t) => self.secret.extend(t.chars().filter(|c| !c.is_control())),
                    Key::Named(NamedKey::Backspace) => _ = self.secret.pop(),
                    Key::Named(NamedKey::Enter) => did = question.as_ref().map(|q| Do::Send(q.id)),
                    Key::Named(NamedKey::Escape) => did = question.as_ref().map(|q| Do::Refuse(q.id)),
                    Key::Shortcut(c) if c == "Ctrl+V" => self.secret.extend(arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default().chars().filter(|c| !c.is_control())),
                    other => ui.input.keys.push(other),
                }
            }
        }
        let usable: Vec<usize> = (0..rows.len()).filter(|&i| !rows[i].chips.is_empty() || rows[i].field.is_some()).collect();
        let step_by = if keyed && !secret { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step_by != 0 && !usable.is_empty() {
            let at = p.row.and_then(|r| usable.iter().position(|&u| u == r));
            let next = at.map_or(if step_by > 0 { 0 } else { usable.len() - 1 }, |k| (k as i32 + step_by).clamp(0, usable.len() as i32 - 1) as usize);
            p.row = Some(usable[next]);
        }
        let activate = keyed && !secret && ui.key(NamedKey::Enter);
        let mut typed = None;
        if let Some(code) = p.adding.filter(|_| focused) {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
                if code == FOLDER {
                    self.remote_for = None;
                }
            } else if ui.key(NamedKey::Enter) {
                typed = Some((code, ui.inputs[p.input].text().trim().to_string()));
            }
        } else if keyed && !secret && ui.key(NamedKey::Escape) && (self.remote_draft.is_some() || self.remote_for.is_some()) {
            (self.remote_draft, self.remote_for) = (None, None);
        }
        let heights: Vec<f32> = rows.iter().map(|r| if r.mono { lh } else { row }).collect();
        let mut y = ui.scroll_top(&mut p.scroll, view, heights.iter().sum());
        for (i, (r, h)) in rows.iter().zip(heights).enumerate() {
            let at = Rect::new(view.x, y, view.w, h);
            y += h;
            let shown = at.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            if (!r.chips.is_empty() || r.field.is_some()) && (ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let inset = ui.px(8.0);
            let label = Rect { x: at.x + inset, w: at.w - inset * 2.0, ..at };
            let mut right = label.x + label.w;
            for (k, (word, act, tip)) in r.chips.iter().enumerate().rev() {
                let c = word_chip(ui, word, right, at, view);
                right = c.x - ui.px(S8);
                ui.hint(c, tip);
                ui.describe(format!("{}-{}", r.key, word.to_lowercase().replace(' ', "-")), Role::Button, format!("{word}: {}", r.text), c);
                if ui.clicked(c) || (activate && p.row == Some(i) && k == 0) {
                    did = *act;
                }
            }
            let typing = r.field.is_some() && p.adding == r.field;
            let cut = if typing || r.field == Some(SECRET) { ui.measure(&r.text, size, Font::Text).min((right - label.x) * 0.4) + ui.px(12.0) } else { 0.0 };
            if !r.side.is_empty() && !typing {
                let side = ui.fit(&r.side, small, Font::Text, (right - label.x) * 0.55);
                let sw = ui.measure(&side, small, Font::Text);
                ui.text_in(&side, Rect { x: right - sw, w: sw, ..label }, small, DIM, Font::Text, Some(view));
                right -= sw + ui.px(S12);
            }
            let text = Rect { w: (right - label.x).max(0.0), ..label };
            if r.field != Some(SECRET) || cut > 0.0 {
                let (font, tsize) = if r.mono { (Font::Mono, small) } else { (Font::Text, size) };
                let room = if cut > 0.0 { cut - ui.px(12.0) } else { text.w };
                let fitted = ui.fit(&r.text, tsize, font, room);
                ui.text_in(&fitted, text, tsize, r.tone, font, Some(view));
                if fitted != r.text {
                    ui.hint(text.intersect(&view), &r.text);
                }
            }
            let rest = Rect { x: text.x + cut, w: (text.w - cut).max(0.0), ..text };
            if r.field == Some(SECRET) {
                let dots = "•".repeat(self.secret.chars().count());
                ui.text_in(if dots.is_empty() { "Type, then press Enter" } else { &dots }, rest, size, if dots.is_empty() { DIM } else { TEXT }, Font::Text, Some(view));
                let node = ui.access.len();
                ui.describe("ask-secret-field", Role::PasswordInput, "Password, Enter sends it, Esc cancels", shown);
                ui.access[node].value = Some(super::inspect::plural(self.secret.chars().count(), "character"));
            } else if typing {
                connector_field(ui, p.input, (rest, at, view), focused, "", (&format!("{}-field", r.key), &format!("{}, Enter keeps it, Esc cancels", r.text)));
            } else {
                let spoken = if r.side.is_empty() { r.text.clone() } else { format!("{}, {}", r.text, r.side) };
                ui.describe(r.key.clone(), if r.field.is_some() { Role::Button } else { Role::Label }, spoken, shown);
                let hit = ui.clicked(Rect { w: (right - shown.x).max(0.0), ..shown }) || (activate && p.row == Some(i) && r.chips.is_empty());
                if let (Some(f), true) = (r.field, hit) {
                    did = Some(Do::Type(f));
                }
            }
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        let notice = |s: &mut Self, ok: bool, said: &str| (s.notice_ok, s.notice) = (ok, Some(said.to_string()));
        if let Some((code, text)) = typed {
            match (code, &mut self.remote_draft) {
                (FOLDER, _) => did = Some(Do::Open),
                (0, Some((_, d))) if !text.is_empty() => d.name = text.chars().filter(|c| !c.is_control()).take(40).collect(),
                (1, Some((_, d))) => match &mut d.remote {
                    Remote::Ssh { target, .. } if remote::valid_target(&text) => *target = text,
                    Remote::Wsl { distro } if remote::valid_distro(&text) => *distro = text,
                    _ => notice(self, false, "Use user@host or a host name from your ssh config, with letters, digits, dots, dashes and one @"),
                },
                (2, Some((_, d))) => match (&mut d.remote, text.parse::<u16>()) {
                    (Remote::Ssh { port, .. }, Ok(n)) if n > 0 => *port = (n != 22).then_some(n),
                    (Remote::Ssh { port, .. }, _) if text.is_empty() => *port = None,
                    _ => notice(self, false, "A port is a number from 1 to 65535"),
                },
                (3, Some((_, d))) if remote::valid_folder(&text) => d.folder = text,
                (3, Some(_)) => notice(self, false, "A folder starts with / or ~/"),
                _ => {}
            }
            if code != FOLDER {
                p.adding = None;
            }
        }
        match did {
            Some(Do::Add) => self.remote_draft = Some((None, Host { name: format!("Remote {}", self.config.remotes.len() + 1), remote: Remote::Ssh { target: String::new(), port: None }, folder: "~".into(), password: false })),
            Some(Do::Edit(i)) => self.remote_draft = self.config.remotes.get(i).map(|h| (Some(i), h.clone())),
            Some(Do::Remove(i)) => {
                let h = self.config.remotes.remove(i);
                self.config.save();
                remote::set_hosts(&self.config.remotes);
                self.removed(format!("Removed {}", h.name), Undo::Remote(i, h));
            }
            Some(Do::Use(i)) => {
                self.remote_for = Some(i);
                let h = &self.config.remotes[i];
                let last = self.config.recent.iter().find_map(|r| remote::split(r).filter(|s| s.0 == h.remote).map(|s| s.1));
                ui.set_input(p.input, &last.unwrap_or(h.folder.clone()));
                (p.adding, p.row) = (Some(FOLDER), Some(0));
            }
            Some(Do::Type(f)) => {
                let d = self.remote_draft.as_ref().map(|d| &d.1);
                let now = match (f, d) {
                    (0, Some(d)) => d.name.clone(),
                    (1, Some(d)) => d.remote.target().to_string(),
                    (2, Some(Host { remote: Remote::Ssh { port, .. }, .. })) => port.map_or(String::new(), |p| p.to_string()),
                    (3, Some(d)) => d.folder.clone(),
                    _ => ui.inputs[p.input].text(),
                };
                ui.set_input(p.input, &now);
                p.adding = Some(f);
            }
            Some(Do::Kind) => {
                self.load_distros(demo);
                if let Some((_, d)) = &mut self.remote_draft {
                    d.remote = match d.remote {
                        Remote::Ssh { .. } => Remote::Wsl { distro: self.distros.lock().unwrap().first().cloned().unwrap_or("Ubuntu".into()) },
                        Remote::Wsl { .. } => Remote::Ssh { target: String::new(), port: None },
                    };
                }
            }
            Some(Do::Distro) => {
                let list = self.distros.lock().unwrap().clone();
                if let Some((_, Host { remote: Remote::Wsl { distro }, .. })) = &mut self.remote_draft {
                    let at = list.iter().position(|d| d == distro).map_or(0, |k| (k + 1) % list.len().max(1));
                    match list.get(at) {
                        Some(next) => *distro = next.clone(),
                        None => notice(self, false, "wsl.exe lists no distro: type its name instead"),
                    }
                }
            }
            Some(Do::Password) => _ = self.remote_draft.as_mut().map(|d| d.1.password ^= true),
            Some(Do::Keep) => match self.remote_draft.take() {
                Some((_, d)) if !remote::valid_target(d.remote.target()) && matches!(d.remote, Remote::Ssh { .. }) => {
                    notice(self, false, "Give the target as user@host first");
                    self.remote_draft = Some((None, d));
                }
                Some((at, d)) => {
                    match at.filter(|&i| i < self.config.remotes.len()) {
                        Some(i) => self.config.remotes[i] = d,
                        None => self.config.remotes.push(d),
                    }
                    self.config.save();
                    remote::set_hosts(&self.config.remotes);
                }
                None => {}
            },
            Some(Do::Drop) => self.remote_draft = None,
            Some(Do::Open) => {
                let text = ui.inputs[p.input].text().trim().to_string();
                match self.remote_for.and_then(|i| self.config.remotes.get(i)).cloned() {
                    Some(h) if remote::valid_folder(&text) => {
                        let folder = h.remote.path(&text);
                        self.config.set_folder(Some(folder.clone()));
                        self.config.save();
                        (self.remote_for, p.adding) = (None, None);
                        if !demo {
                            remote::retry(h.remote.target());
                            self.check_remote(folder);
                        }
                        notice(self, true, &format!("New agents start in {text} on {}", h.name));
                        (p.closing, self.open) = (true, false);
                    }
                    Some(_) => notice(self, false, "A folder there starts with / or ~/"),
                    None => {}
                }
            }
            Some(Do::Send(id)) => {
                let secret = question.as_ref().is_some_and(|q| q.secret);
                remote::answer(id, Some(if secret { std::mem::take(&mut self.secret) } else { "yes".into() }));
            }
            Some(Do::Refuse(id)) => {
                self.secret.clear();
                remote::answer(id, None);
            }
            None => {}
        }
    }

    fn load_distros(&mut self, demo: bool) {
        if !self.distros.lock().unwrap().is_empty() {
            return;
        }
        if demo {
            *self.distros.lock().unwrap() = vec!["Ubuntu-24.04".into(), "Debian".into()];
        } else if !cfg!(test) {
            let found = self.distros.clone();
            std::thread::spawn(move || *found.lock().unwrap() = crate::remote::list_distros());
        }
    }

    fn connectors_card(&mut self, ui: &mut Ui, p: &mut Panel, area: Rect, focused: bool) {
        use crate::agents::settings::{self as cs, LEVELS, SCOPES};
        use crate::agents::mcp::{self, Switch};
        #[derive(Clone, Copy, PartialEq)]
        enum Line {
            Note,
            Server(usize),
            Head(usize),
            Hand,
            Known(usize),
            Search,
            Searched,
            Found(usize),
            Url(usize),
            Tools(usize),
            Tool(usize, usize),
            Logs(usize),
        }
        const HEADS: [&str; 2] = ["Add by hand", "Find a server"];
        const SECTIONS: [&str; 2] = ["Active", "Browse"];
        let (size, small, row) = (ui.px(13.0), ui.px(12.0), ui.px(ROW));
        let view = ui.well(area);
        let demo = self.repos.demo.is_some();
        let (servers, busy, failed, found, searching) = {
            let c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
            (c.servers.clone(), c.busy.clone(), c.failed.clone(), c.found.clone(), c.searching)
        };
        let (open, tools, looking, rules, logs) = {
            let c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
            (c.open.clone(), c.tools.clone(), c.looking, c.rules.clone(), c.logs.clone())
        };
        let list: Vec<cs::Server> = servers.as_ref().and_then(|s| s.as_ref().ok()).cloned().unwrap_or_default();
        let shares = self.share_survey(ui.time);
        if let Some(name) = logs {
            let state = list.iter().find(|s| s.name == name).map_or(String::new(), |s| s.state.clone());
            return self.mcp_logs(ui, p, view, focused, &name, &state);
        }
        let free = focused && p.adding.is_none();
        let step = free.then(|| self.tab_step(ui)).flatten().map(|s| cycle(p.section, s, SECTIONS.len()));
        let pos = p.section_glide.toward(p.section as f32, ui.motion_dt());
        let tips = ["Servers your chats can use, with their tools and logs", "Add a server by hand, from a short list or from the MCP registry"].map(String::from);
        let bar = Rect { h: row, ..view };
        if let Some(i) = pills(ui, &SECTIONS, p.section, pos, Rect { y: bar.y + ui.px(3.0), h: row - ui.px(3.0), ..bar }, "mcp-section", &tips).or(step) {
            (p.section, p.row, p.adding, p.scroll) = (i, None, None, Scroll::default());
        }
        let view = Rect { y: view.y + row, h: (view.h - row).max(0.0), ..view };
        let opened = open.and_then(|o| list.iter().position(|s| s.name == o));
        let folding: Vec<f32> = list.iter().enumerate().map(|(n, s)| ui.collapse(&format!("fold:mcp:{}", s.name), opened == Some(n))).collect();
        let names: Vec<Vec<String>> = list.iter().zip(&folding).map(|(s, e)| if *e > 0.0 { mcp::tools(tools.as_ref().and_then(|t| t.as_ref().ok()), &rules, &s.name) } else { Vec::new() }).collect();
        let note = match &servers {
            None => Some(("Loading…".to_string(), DIM)),
            Some(Err(e)) => Some((format!("Could not list the servers: {e}"), RED)),
            Some(Ok(v)) if v.is_empty() => Some(("No MCP servers yet".to_string(), DIM)),
            _ => None,
        };
        let results: Vec<cs::Found> = found.as_ref().and_then(|f| f.as_ref().ok()).cloned().unwrap_or_default();
        let searched = match &found {
            _ if searching => Some(("Searching the registry…".to_string(), DIM)),
            Some(Err(e)) => Some((e.clone(), RED)),
            Some(Ok(v)) if v.is_empty() => Some(("The registry found nothing".to_string(), DIM)),
            _ => None,
        };
        let levels = if p.folder.is_some() { LEVELS.len() } else { 1 };
        p.tab = p.tab.min(levels - 1);
        let scope = SCOPES[p.tab];
        let mut lines: Vec<Line> = note.iter().filter(|_| p.section == 0).map(|_| Line::Note).collect();
        let mut folds = Vec::new();
        let hold = ui.hovered(view) || p.row.is_some();
        let traits = list.iter().map(|s| {
            let n = self.library.hold(format!("mcp:{}", s.name), library_card::standing(&s.state), hold);
            library_card::Traits { name: s.name.clone(), on: Some(n != library_card::OFF), n, ..Default::default() }
        });
        let traits: Vec<library_card::Traits> = traits.collect();
        for n in library_card::sorted(self.library.by(3, 0), &traits).into_iter().filter(|_| p.section == 0) {
            lines.push(Line::Server(n));
            folds.resize(lines.len(), 1.0);
            if folding[n] > 0.0 {
                lines.push(Line::Tools(n));
                lines.extend((0..names[n].len()).map(|k| Line::Tool(n, k)));
                lines.push(Line::Logs(n));
                folds.resize(lines.len(), folding[n]);
            }
        }
        if p.section == 1 {
            lines.extend([Line::Head(0), Line::Hand, Line::Head(1)]);
            let traits = KNOWN.map(|k| library_card::Traits { name: k.0.into(), ..Default::default() });
            lines.extend(library_card::sorted(self.library.by(3, 1), &traits).into_iter().filter(|&k| !has_known(&list, k)).map(Line::Known));
            lines.push(Line::Search);
            lines.extend(searched.iter().map(|_| Line::Searched));
            lines.extend((0..results.len()).flat_map(|i| [Line::Found(i), Line::Url(i)]));
        }
        let usable = |l: &Line| matches!(l, Line::Server(_) | Line::Hand | Line::Known(_) | Line::Search | Line::Found(_) | Line::Tools(_) | Line::Tool(..) | Line::Logs(_));
        let keyed = focused && p.adding.is_none();
        if let Some(Line::Server(n)) = p.row.and_then(|r| lines.get(r)).copied().filter(|_| keyed) {
            if opened != Some(n) && ui.key(NamedKey::ArrowRight) {
                self.mcp_open(Some(list[n].name.clone()), p.folder.clone());
            } else if opened == Some(n) && ui.key(NamedKey::ArrowLeft) {
                self.mcp_open(None, None);
            }
        }
        let step = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 {
            let mut i = p.row.filter(|r| *r < lines.len()).map_or(if step > 0 { -1 } else { lines.len() as i32 }, |r| r as i32);
            while (0..lines.len() as i32).contains(&(i + step)) {
                i += step;
                if usable(&lines[i as usize]) {
                    p.row = Some(i as usize);
                    let top = i as f32 * row;
                    p.scroll.target = p.scroll.target.clamp(top + row - view.h, top);
                    break;
                }
            }
        }
        let space = keyed && ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        let activate = keyed && (space || ui.key(NamedKey::Enter));
        let delete = keyed && ui.key(NamedKey::Delete);
        if p.adding.is_some() && focused {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                let text = ui.inputs[p.input].text().trim().to_string();
                match cs::mcp_add(&text, scope) {
                    _ if text.is_empty() => p.adding = None,
                    Ok(args) => {
                        let name = args[args.iter().position(|a| a == "--").map_or(args.len() - 2, |at| at - 1)].clone();
                        self.mcp_cli(&name, args, "Adding…", format!("Added {name}: new chats start it"), p.folder.clone());
                        p.adding = None;
                        ui.set_input(p.input, "");
                    }
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                }
            }
        }
        folds.resize(lines.len(), 1.0);
        if p.reveal && p.section == 0 {
            p.row = lines.iter().position(|l| matches!(l, Line::Server(n) if opened == Some(*n)));
            p.scroll.target = p.row.map_or(0.0, |i| i as f32 * row);
            p.reveal = servers.is_none();
        } else if p.reveal {
            p.scroll.target = lines.iter().position(|l| *l == Line::Search).map_or(0.0, |k| k as f32 * row);
            p.reveal = searching || (searched.is_none() && results.is_empty());
        }
        let (tops, tall) = fold_tops(&folds, row);
        let y0 = ui.scroll_top(&mut p.scroll, view, tall);
        let solid = ui.alpha;
        for (i, &line) in lines.iter().enumerate() {
            let r = Rect::new(view.x, y0 + tops[i].0, view.w, row);
            let view = if folds[i] < 1.0 { view.intersect(&Rect { h: tops[i].1, ..r }) } else { view };
            ui.alpha = solid * folds[i];
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let inset = ui.px(8.0);
            let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let typing = line == Line::Hand && p.adding.is_some();
            let picked = activate && p.row == Some(i);
            if usable(&line) && (typing || ui.hovered(shown) || (focused && p.row == Some(i))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            match line {
                Line::Note | Line::Searched => {
                    let ((said, tone), key) = if line == Line::Note { (note.clone().unwrap_or_default(), "mcp-note") } else { (searched.clone().unwrap_or_default(), "mcp-searched") };
                    if if line == Line::Note { servers.is_none() } else { searching } {
                        ui.loading(&said, label, size, tone, Some(view));
                    } else {
                        let fitted = ui.fit(&said, size, Font::Text, label.w);
                        ui.text_in(&fitted, label, size, tone, Font::Text, Some(view));
                        ui.hint(shown, &said);
                    }
                    ui.describe(key, if tone == RED { Role::Alert } else { Role::Label }, said, shown);
                }
                Line::Head(h) => {
                    ui.text_in(HEADS[h], Rect { y: r.y + ui.px(4.0), ..label }, small, DIM, Font::Text, Some(view));
                    ui.describe(format!("mcp-head:{h}"), Role::Heading, HEADS[h], shown);
                }
                Line::Server(n) => {
                    let s = &list[n];
                    let doing = busy.get(&s.name).copied();
                    let google = s.scope == "claude.ai" && s.target.contains(".googleapis.com/");
                    let on = s.state != "off";
                    let asked = format!("mcp:{}", s.name);
                    let confirm = self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                    let right = label.x + label.w - ui.px(26.0);
                    let kill = s.added().then(|| Rect::new(right, r.y + ui.px(4.0), ui.px(26.0), row - ui.px(8.0)));
                    let mut right = right;
                    let track = (doing.is_none() && !s.state.starts_with("waiting")).then(|| {
                        let t = switch_track(ui, right - ui.px(S12), r);
                        right = t.x;
                        t
                    });
                    let shared = shares.as_ref().filter(|_| s.scope == "user").and_then(|(v, _)| v.mcp.get(&s.name)).filter(|v| !v.is_empty());
                    let sharing = shares.as_ref().is_some_and(|(_, d)| d.contains(&format!("mcp:{}", s.name)));
                    let share = shared.filter(|_| doing.is_none() && !sharing).and_then(share_row::act).map(|a| {
                        let c = word_chip(ui, if matches!(a, share_row::Act::TakeBack) { "Take back" } else { "Share" }, right - ui.px(S12), r, view);
                        right = c.x;
                        (c, a)
                    });
                    let chip = (doing.is_none() && s.state == "needs sign-in").then(|| {
                        let c = word_chip(ui, if google { "Open claude.ai" } else { "Sign in" }, right - ui.px(S12), r, view);
                        right = c.x;
                        c
                    });
                    let fold = ui.px(18.0);
                    ui.text_in(if opened == Some(n) { CHEVRON_DOWN } else { CHEVRON_RIGHT }, Rect { w: fold, ..label }, ui.px(10.0), DIM, Font::Icon, Some(view));
                    let text = Rect { x: label.x + fold, w: (right - label.x - fold - ui.px(8.0)).max(0.0), ..label };
                    let mut place = if s.scope.is_empty() { String::new() } else { format!(" · {}", s.scope) };
                    if let Some(st) = shared {
                        place = format!("{place} · {}", if sharing { "sharing…".to_string() } else { share_row::count(st) });
                    }
                    let (said, tone) = match (doing, failed.get(&s.name)) {
                        (Some(d), _) => (d.to_string(), DIM),
                        (_, Some(e)) => (e.clone(), RED),
                        _ if s.state == "needs sign-in" => (format!("{}{place}", s.state), super::AMBER),
                        _ if s.state.starts_with("failed") => (format!("{}{place}", s.state), RED),
                        _ if !on => (place.trim_start_matches(" · ").to_string(), DIM),
                        _ => (format!("{}{place}", s.state), DIM),
                    };
                    if confirm {
                        let ask = ui.fit(&format!("Click again to remove {} from the {} config", s.name, s.scope), size, Font::Text, text.w);
                        ui.text_in(&ask, text, size, RED, Font::Text, Some(view));
                    } else {
                        let name = ui.fit(&s.name, size, Font::Text, text.w * 0.55);
                        let nw = ui.text_in(&name, text, size, if on { TEXT } else { DIM }, Font::Text, Some(view)) + ui.px(S12);
                        let after = Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text };
                        if doing.is_some() {
                            ui.loading(&said, after, small, tone, Some(view));
                        } else {
                            let rest = ui.fit(&said, small, Font::Text, after.w);
                            ui.text_in(&rest, after, small, tone, Font::Text, Some(view));
                        }
                    }
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &format!("{}: {said}", s.target));
                    ui.describe(asked.clone(), Role::Label, format!("{}, {said}", s.name), shown);
                    let fold_zone = Rect { w: (right - shown.x).max(0.0), ..shown };
                    let unfold = if opened == Some(n) { format!("Hide the tools and logs of {}", s.name) } else { format!("Show the tools and logs of {}", s.name) };
                    ui.describe(format!("mcp-open:{}", s.name), Role::Button, unfold, fold_zone);
                    if ui.clicked(fold_zone) {
                        self.mcp_open((opened != Some(n)).then(|| s.name.clone()), p.folder.clone());
                    }
                    if let (Some((c, a)), Some(st)) = (&share, shared) {
                        let push = !matches!(a, share_row::Act::TakeBack);
                        let what = if push { format!("Copies {} into the config of each CLI that misses it", s.name) } else { "Removes the copies Nova added; copies changed by hand stay".to_string() };
                        ui.hint(*c, &format!("{what}. {}", share_row::detail(st)));
                        ui.describe(format!("mcp-share:{}", s.name), Role::Button, format!("{} {} {} every CLI, {}", if push { "Share" } else { "Take back" }, s.name, if push { "with" } else { "from" }, share_row::detail(st)), *c);
                        if ui.clicked(*c) {
                            self.share_mcp(&s.name, push);
                        }
                    }
                    if let Some(c) = chip {
                        let (tip, label) = if google { ("Gmail, Google Drive and Google Calendar are turned on at claude.ai", format!("Open claude.ai to connect {}", s.name)) } else { ("Opens your browser to sign in; no console window", format!("Sign in to {}", s.name)) };
                        ui.hint(c, tip);
                        ui.describe(format!("mcp-login:{}", s.name), Role::Button, label, c);
                        if ui.clicked(c) || picked {
                            match google {
                                true if !demo => crate::platform::browse(CLAUDE_CONNECTORS),
                                true => {}
                                false => self.mcp_login(&s.name, p.folder.clone()),
                            }
                        }
                    }
                    if let Some(t) = track {
                        if t.within(&view) {
                            ui.switch(&format!("switch:mcp:{}", s.name), t, on, super::KEY);
                        }
                        let zone = Rect::new(t.x - ui.px(4.0), r.y, t.w + ui.px(8.0), row).intersect(&view);
                        ui.hint(zone, if on { "Turn it off in this folder" } else { "Turn it on in this folder" });
                        ui.describe(format!("mcp-switch:{}", s.name), Role::CheckBox, format!("{} on in this folder", s.name), zone);
                        let node = ui.access.len() - 1;
                        ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                        if ui.clicked(zone) || (picked && chip.is_none()) {
                            self.mcp_toggle(&s.name, !on, p.folder.clone());
                        }
                    }
                    if let Some(k) = kill {
                        ui.button(k);
                        let w = ui.measure(CROSS, small, Font::Icon);
                        ui.text_in(CROSS, Rect { x: k.x + (k.w - w) * 0.5, ..k }, small, if confirm { RED } else { DIM }, Font::Icon, Some(view));
                        ui.hint(ui.reach(k), &format!("Remove it from the {} config", s.scope));
                        ui.describe(format!("mcp-remove:{}", s.name), Role::Button, format!("Remove {} ({} scope)", s.name, s.scope), ui.reach(k));
                        if ui.clicked(ui.reach(k)) || (delete && p.row == Some(i)) {
                            if confirm {
                                self.removing = None;
                                self.mcp_remove(&s.name, &s.scope, p.folder.clone());
                            } else {
                                self.removing = Some((asked, ui.time));
                            }
                        }
                    }
                }
                Line::Hand => {
                    let names = &LEVELS[..levels];
                    let chip = word_chip(ui, &format!("{} scope", names[p.tab]), label.x + label.w, r, view);
                    ui.hint(chip, "Where it is saved: User for every folder, Project in this folder's .mcp.json, Local for you in this folder. Click to change");
                    ui.describe("mcp-scope", Role::Button, format!("{} scope", names[p.tab]), chip);
                    if ui.clicked(chip) {
                        p.tab = (p.tab + 1) % levels;
                    }
                    let area = Rect { w: (chip.x - label.x - ui.px(8.0)).max(0.0), ..label };
                    if typing {
                        let what = "A name, then its URL or the command that starts it. Enter adds it, Esc cancels";
                        connector_field(ui, p.input, (area, r, view), focused, "name https://example.com/mcp   or   name npx -y package", ("mcp-field", what));
                        if ui.input.pressed && !ui.hovered(shown) {
                            p.adding = None;
                        }
                    } else {
                        ui.text_in("Add a server by hand…", area, size, TEXT, Font::Text, Some(view));
                        ui.hint(Rect { w: area.w, ..shown }, "A name, then its URL or the command that starts it");
                        ui.describe("mcp-add", Role::Button, "Add a server by hand", Rect { w: area.w, ..shown });
                        if ui.clicked(Rect { w: area.w, ..shown }) || picked {
                            (p.adding, p.row) = (Some(0), Some(i));
                            ui.set_input_in(p.input, "", Font::Mono);
                        }
                    }
                }
                Line::Known(k) => {
                    let (name, about, url, ..) = KNOWN[k];
                    let id = known_id(k);
                    let doing = busy.get(&id).copied();
                    let word = known_word(k);
                    let mut right = label.x + label.w;
                    let chip = match doing {
                        Some(d) => {
                            right = ui.loading_before(d, right, label, small, DIM, Some(view));
                            None
                        }
                        None => Some(word_chip(ui, word, right, r, view)),
                    };
                    right = chip.map_or(right, |c| c.x);
                    let text = Rect { w: (right - label.x - ui.px(8.0)).max(0.0), ..label };
                    let nw = ui.text_in(name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let rest = ui.fit(about, small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, DIM, Font::Text, Some(view));
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &format!("{about}. {url}"));
                    ui.describe(format!("mcp-known:{id}"), Role::Label, format!("{name}, {about}"), shown);
                    if let Some(c) = chip {
                        ui.hint(c, &known_tip(k));
                        ui.describe(format!("mcp-get:{id}"), Role::Button, format!("{word}: {name}"), c);
                        if ui.clicked(c) || picked {
                            self.get_known(k, p.folder.clone());
                        }
                    }
                }
                Line::Search => {
                    let said = if p.search.is_empty() { "Search the registry…".to_string() } else { format!("Registry results for “{}”", p.search) };
                    ui.text_in(FIND, label, small, DIM, Font::Icon, Some(view));
                    let fitted = ui.fit(&said, size, Font::Text, label.w - ui.px(S24));
                    ui.text_in(&fitted, Rect { x: label.x + ui.px(S24), w: label.w - ui.px(S24), ..label }, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, "Type in the box above, then pick Search the MCP registry. Nova adds only remote https servers that need no key");
                    ui.describe("mcp-search", Role::Button, said, shown);
                    if ui.clicked(shown) || picked {
                        self.library_ask(ui, &p.search);
                    }
                }
                Line::Found(n) => {
                    let f = &results[n];
                    let doing = busy.get(&f.name).copied();
                    let mut right = label.x + label.w;
                    let chip = match (doing, &f.url) {
                        (Some(d), _) => {
                            right = ui.loading_before(d, right, label, small, DIM, Some(view));
                            None
                        }
                        (None, None) => {
                            let d = "No remote URL";
                            let w = ui.measure(d, small, Font::Text);
                            ui.text_in(d, Rect { x: right - w, w, ..label }, small, DIM, Font::Text, Some(view));
                            right -= w;
                            None
                        }
                        (None, Some(_)) => Some(word_chip(ui, "Add", right, r, view)),
                    };
                    right = chip.map_or(right, |c| c.x);
                    let text = Rect { w: (right - label.x - ui.px(8.0)).max(0.0), ..label };
                    let name = ui.fit(&f.name, size, Font::Text, text.w * 0.4);
                    let nw = ui.text_in(&name, text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let rest = ui.fit(&f.about, small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, DIM, Font::Text, Some(view));
                    ui.hint(Rect { w: (right - shown.x).max(0.0), ..shown }, &format!("{} in the registry. {}", f.id, f.about));
                    ui.describe(format!("mcp-found:{n}"), Role::Label, format!("{}, {}", f.name, f.about), shown);
                    if let (Some(c), Some((url, kind))) = (chip, &f.url) {
                        ui.hint(c, "Adds it for every folder. Registry entries are not checked by anyone: trust the URL first");
                        ui.describe(format!("mcp-found-add:{n}"), Role::Button, format!("Add {}", f.name), c);
                        if ui.clicked(c) || picked {
                            let args = ["mcp", "add", "--scope", "user", "--transport", kind, f.name.as_str(), url.as_str()].map(String::from).to_vec();
                            self.mcp_cli(&f.name, args, "Adding…", format!("Added {}: sign in to it above if it asks", f.name), p.folder.clone());
                        }
                    }
                }
                Line::Url(n) => {
                    let said = results[n].url.as_ref().map_or("Runs on your computer, so Nova does not add it".to_string(), |u| u.0.clone());
                    let nested = Rect { x: label.x + ui.px(12.0), w: label.w - ui.px(12.0), ..label };
                    let fitted = ui.fit(&said, small, Font::Mono, nested.w);
                    ui.text_in(&fitted, Rect { y: r.y - ui.px(8.0), ..nested }, small, DIM, Font::Mono, Some(view));
                    ui.describe(format!("mcp-url:{n}"), Role::Label, said, shown);
                }
                Line::Tools(n) => {
                    let (s, names) = (&list[n], &names[n]);
                    let nested = Rect { x: label.x + ui.px(S16), w: label.w - ui.px(S16), ..label };
                    let states: Vec<Switch> = names.iter().map(|t| mcp::state(&rules, &s.name, t)).collect();
                    let any_on = states.contains(&Switch::On);
                    let free = states.iter().any(|st| !matches!(st, Switch::Locked(_)));
                    let chip = free.then(|| word_chip(ui, if any_on { "All off" } else { "All on" }, label.x + label.w, r, view));
                    let reported = tools.as_ref().and_then(|t| t.as_ref().ok()).and_then(|t| t.get(&mcp::key(&s.name)));
                    let (said, tone) = match &tools {
                        _ if looking && names.is_empty() => ("Looking up tools: this starts the servers once and uses no tokens".to_string(), DIM),
                        Some(Err(e)) if names.is_empty() => (format!("Could not look up the tools: {e}"), RED),
                        _ if names.is_empty() => (reported.map_or("This server reported no tools".to_string(), |r| format!("No tools: the server is {}", r.0)), DIM),
                        _ => (format!("{} · new chats follow these, restart a running one", inspect::plural(names.len(), "tool")), DIM),
                    };
                    let room = Rect { w: (chip.map_or(label.x + label.w, |c| c.x) - nested.x - ui.px(8.0)).max(0.0), ..nested };
                    let fitted = ui.fit(&said, small, Font::Text, room.w);
                    ui.text_in(&fitted, room, small, tone, Font::Text, Some(view));
                    ui.hint(room, &format!("{said}. Off adds a deny rule to your user settings.json"));
                    ui.describe(format!("mcp-tools:{}", s.name), Role::Label, said, room);
                    if let Some(c) = chip {
                        let tip = if any_on { format!("Adds mcp__{}__* to the deny list in your user settings", mcp::key(&s.name)) } else { format!("Removes the deny rules for {} from your user settings", s.name) };
                        ui.hint(c, &tip);
                        ui.describe(format!("mcp-all:{}", s.name), Role::Button, format!("Turn every {} tool {}", s.name, if any_on { "off" } else { "on" }), c);
                        if ui.clicked(c) || picked {
                            self.tool_switch(&s.name, names, None, !any_on, p.folder.as_deref());
                        }
                    }
                }
                Line::Tool(n, k) => {
                    let (s, t) = (&list[n], &names[n][k]);
                    let st = mcp::state(&rules, &s.name, t);
                    let (tw, th) = (ui.px(30.0), ui.px(16.0));
                    let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                    let nested = Rect { x: label.x + ui.px(S16), w: (track.x - label.x - ui.px(28.0)).max(0.0), ..label };
                    let name = ui.fit(t, small, Font::Mono, nested.w * 0.6);
                    let nw = ui.text_in(&name, nested, small, if st == Switch::On { TEXT } else { DIM }, Font::Mono, Some(view)) + ui.px(S12);
                    let rule = format!("mcp__{}__{t}", mcp::key(&s.name));
                    ui.hint(Rect { w: nw, ..nested }.intersect(&view), &rule);
                    if let Switch::Locked(why) = &st {
                        let rest = ui.fit(why, small, Font::Text, (nested.w - nw).max(0.0));
                        ui.text_in(&rest, Rect { x: nested.x + nw, w: (nested.w - nw).max(0.0), ..nested }, small, super::AMBER, Font::Text, Some(view));
                        let w = ui.measure(LOCK, small, Font::Icon);
                        ui.text_in(LOCK, Rect { x: track.x + (track.w - w) * 0.5, w, ..label }, small, DIM, Font::Icon, Some(view));
                    } else if track.within(&view) {
                        ui.switch(&format!("switch:mcp-tool:{rule}"), track, st == Switch::On, super::KEY);
                    }
                    let zone = Rect::new(track.x - ui.px(4.0), r.y, track.w + ui.px(8.0), row).intersect(&view);
                    let tip = match &st {
                        Switch::Locked(why) => format!("{why}: change it there"),
                        Switch::On => format!("Turn it off for new chats: adds {rule} to the deny list in your user settings"),
                        Switch::Off => "Turn it on for new chats: removes its deny rule from your user settings".to_string(),
                    };
                    ui.hint(zone, &tip);
                    let locked = if let Switch::Locked(why) = &st { format!(", locked: {why}") } else { String::new() };
                    ui.describe(format!("mcp-tool:{t}"), Role::CheckBox, format!("{t} tool of {}{locked}", s.name), zone);
                    let node = ui.access.len() - 1;
                    ui.access[node].value = Some(if st == Switch::On { "on" } else { "off" }.into());
                    if ui.clicked(zone) || picked {
                        match &st {
                            Switch::Locked(why) => (self.notice_ok, self.notice) = (false, Some(format!("{why}, so it stays off here"))),
                            _ => self.tool_switch(&s.name, &names[n], Some(t), st != Switch::On, p.folder.as_deref()),
                        }
                    }
                }
                Line::Logs(n) => {
                    let s = &list[n];
                    let nested = Rect { x: label.x + ui.px(S16), w: label.w - ui.px(S16), ..label };
                    ui.text_in(LOG, nested, small, DIM, Font::Icon, Some(view));
                    let text = Rect { x: nested.x + ui.px(S24), w: (nested.w - ui.px(S24)).max(0.0), ..nested };
                    let nw = ui.text_in("Server logs", text, size, TEXT, Font::Text, Some(view)) + ui.px(S12);
                    let rest = ui.fit("The newest lines the CLI wrote for this server", small, Font::Text, (text.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: text.x + nw, w: (text.w - nw).max(0.0), ..text }, small, DIM, Font::Text, Some(view));
                    ui.hint(shown, "Opens the newest log of this server in this folder");
                    ui.describe(format!("mcp-logs:{}", s.name), Role::Button, format!("Show the logs of {}", s.name), shown);
                    if ui.clicked(shown) || picked {
                        let mut c = self.connectors.lock().unwrap_or_else(|e| e.into_inner());
                        (c.logs, c.log, c.log_at) = (Some(s.name.clone()), None, f32::MIN);
                        p.tree_scroll = Scroll::default();
                    }
                }
            }
            if focused && p.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.alpha = solid;
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
    }

    fn mcp_logs(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool, name: &str, state: &str) {
        let (size, small, row, line) = (ui.px(13.0), ui.px(12.0), ui.px(ROW), ui.px(18.0));
        self.mcp_log(ui.time, name, p.folder.clone());
        let log = self.connectors.lock().unwrap_or_else(|e| e.into_inner()).log.clone();
        let head = Rect { h: row, ..view };
        let back = Rect::new(head.x, head.y + ui.px(4.0), ui.px(26.0), row - ui.px(8.0));
        ui.button(back);
        let w = ui.measure(CHEVRON_LEFT, small, Font::Icon);
        ui.text_in(CHEVRON_LEFT, Rect { x: back.x + (back.w - w) * 0.5, ..back }, small, TEXT, Font::Icon, None);
        ui.hint(ui.reach(back), "Back to the servers · Esc");
        ui.describe("mcp-logs-back", Role::Button, "Back to the servers", ui.reach(back));
        let chip = word_chip(ui, "Show folder", head.x + head.w, head, view);
        let title = Rect { x: back.x + back.w + ui.px(8.0), w: (chip.x - back.x - back.w - ui.px(16.0)).max(0.0), ..head };
        let named = ui.fit(&format!("{name} logs"), size, Font::Text, title.w * 0.6);
        let tw = ui.text_in(&named, title, size, TEXT, Font::Text, None) + ui.px(S12);
        let sub = if state.is_empty() { "newest first, times in UTC".to_string() } else { format!("{state} · newest first, times in UTC") };
        let subbed = ui.fit(&sub, small, Font::Text, (title.w - tw).max(0.0));
        ui.text_in(&subbed, Rect { x: title.x + tw, w: (title.w - tw).max(0.0), ..title }, small, DIM, Font::Text, None);
        ui.describe("mcp-logs-title", Role::Heading, format!("{name} logs, {sub}"), title);
        let dir = crate::agents::mcp::log_dir(p.folder.as_deref(), name);
        ui.hint(chip, &dir.as_ref().map_or("The CLI's cache folder was not found".to_string(), |d| format!("Opens {}", d.display())));
        ui.describe("mcp-logs-folder", Role::Button, "Show the log folder in Explorer", chip);
        if ui.clicked(chip) {
            match dir.filter(|d| d.is_dir()) {
                _ if self.repos.demo.is_some() => (self.notice_ok, self.notice) = (true, Some("The demo opens nothing".into())),
                Some(d) => _ = crate::platform::open(d),
                None => (self.notice_ok, self.notice) = (false, Some("No log folder yet: the server has not started in this folder".into())),
            }
        }
        if ui.clicked(ui.reach(back)) || (focused && ui.key(NamedKey::Escape)) {
            self.connectors.lock().unwrap_or_else(|e| e.into_inner()).logs = None;
        }
        let body = Rect { y: view.y + row + ui.px(4.0), h: (view.h - row - ui.px(4.0)).max(0.0), ..view };
        ui.fill(body, ui.px(ROUND), super::WELL);
        let inner = Rect::new(body.x + ui.px(8.0), body.y + ui.px(S8), body.w - ui.px(16.0), (body.h - ui.px(12.0)).max(0.0));
        let lines: Vec<(bool, String)> = match &log {
            None => vec![(false, "Reading…".into())],
            Some(Err(e)) => std::iter::once((false, e.clone())).chain((!state.is_empty()).then(|| (state.starts_with("failed"), format!("Status from claude mcp list: {state}")))).collect(),
            Some(Ok(l)) if l.is_empty() => vec![(false, "The log is empty".into())],
            Some(Ok(l)) => l.iter().rev().cloned().collect(),
        };
        let y0 = ui.scroll_top(&mut p.tree_scroll, inner, lines.len() as f32 * line);
        for (i, (bad, text)) in lines.iter().enumerate() {
            let r = Rect::new(inner.x, y0 + i as f32 * line, inner.w, line);
            let shown = r.intersect(&inner);
            if shown.h < 1.0 {
                continue;
            }
            if log.is_none() {
                ui.loading(text, r, small, DIM, Some(inner));
                continue;
            }
            let fitted = ui.fit(text, small, Font::Mono, r.w);
            ui.text_in(&fitted, r, small, if *bad { RED } else { TEXT }, Font::Mono, Some(inner));
            if fitted != *text {
                ui.hint(shown, text);
            }
            ui.describe(format!("mcp-log:{i}"), if *bad { Role::Alert } else { Role::Label }, text.clone(), shown);
        }
        ui.scroll_cue(p.tree_scroll.pos, p.tree_scroll.content, inner);
    }

    /// The card header's ⋯ menu: git, fix CI, terminal, Claude Code settings, remote control, Claude in Chrome and export, each with its hotkey where it has one.
    fn card_menu(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (id, anchor, mut menu) = self.card_menu.take()?;
        let a = v.store.get(&id)?;
        let mut items = self.card_items(v, a, v.store.orchestrated(&a.id).is_some() && self.config.shared_memory);
        if !menu.free {
            items.retain(|i| !NOT_IN_CARD_MENU.contains(&i.1));
            items.dedup_by(|a, b| a.1.is_empty() && b.1.is_empty());
        }
        let labels: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        let mut action = None;
        match ui.menu(&mut menu, anchor, false, ui.px(160.0), &labels) {
            Some(i) => {
                menu.closing = true;
                action = self.card_run(ui, a, anchor, &items, i);
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            self.card_menu = Some((id, anchor, menu));
        }
        action
    }

    fn card_items(&mut self, v: &View, a: &Agent, context: bool) -> Vec<(String, &'static str)> {
        let id = a.id.clone();
        let place = crate::config::folder_name(&a.home).unwrap_or("this folder".into());
        let mut items: Vec<(String, &str)> = Vec::new();
        let names = inspect::tabs(a, context);
        let shown = self.panels.iter().any(|p| p.aim.as_deref() == Some(id.as_str()));
        for (i, name) in names.iter().enumerate().filter(|(i, _)| shown && *i > 0 && !(*i == 1 && self.config.tools_in_messages)) {
            let key = TAB_KEYS.get(i).filter(|_| i < inspect::TABS.len() + context as usize);
            let (icon, about) = match (i, key) {
                (1, _) => (REPAIR, "Every tool call of this chat"),
                (2, _) => (FOLDER_ICON, "The files this chat changed, to read and edit"),
                (3, _) => (inspect::EDIT, "What changed: this session's edits, branches or a commit"),
                (TERMINAL_TAB, _) => (TERMINAL, "A shell in the chat's folder"),
                (PREVIEW_TAB, _) => (GLOBE, "A live page beside the messages"),
                (_, Some(_)) => (memory_card::NOTES, "The task's shared memory files"),
                _ => (CHATS, "The agents this chat works with"),
            };
            let said = key.map_or(String::new(), |k| format!(" · {}", self.config.key(k)));
            items.push((format!("{icon} {name}\t{about}{said}"), key.unwrap_or(&"team")));
        }
        let mut git: Vec<(String, &str)> = Vec::new();
        if let Some(r) = self.repos.get(&a.folder) {
            let changes = match r.changed {
                0 => "no changes".to_string(),
                n => inspect::plural(n, "changed file"),
            };
            git.push((format!("{BRANCH} Git\t{}, {changes}: commit, push, switch branch or open a pull request", r.branch), "git"));
            if let Some(pr) = r.pr.as_ref().filter(|p| p.open && p.ci == Some(Ci::Failing)) {
                git.push((format!("{REPAIR} Fix CI\tHave the agent read and fix the failing checks on PR #{}", pr.number), "ci"));
            }
        }
        if ((v.live)(&id) || self.repos.demo.is_some()) && crate::agents::acp::provider(&a.model).is_none() {
            let repo = self.repos.get(&a.folder);
            if repo.is_some() {
                let chat = self.pilot.chat(&id, &self.config).clone();
                let method = crate::pr::METHODS.iter().find(|m| m.1 == self.config.merge_method).map_or("Squash", |m| m.0);
                let tips = [format!("Send a fix prompt when the pull request's checks fail, up to {} times", crate::pr::TRIES), format!("{method} the pull request once checks pass and reviews allow it"), "Send new review comments to the chat as they arrive".into()];
                for (k, ((name, key), icon)) in PR_SWITCHES.into_iter().zip([REPAIR, BOLT, COMMENTS]).enumerate() {
                    let state = match ([chat.fix, chat.merge, chat.comments][k], k == 0 && chat.fix && chat.stopped) {
                        (_, true) => format!("stopped after {} tries", crate::pr::TRIES),
                        (on, _) => if on { "on" } else { "off" }.into(),
                    };
                    git.push((format!("{icon} {name}: {state}\t{} · {}", tips[k], self.config.key(key)), key));
                }
            }
            if let Some(pr) = repo.and_then(|r| r.pr.filter(|p| p.open)) {
                git.push((format!("{CHATS} Address review comments\tPull new review comments on PR #{} into the chat · {}", pr.number, self.config.key("comments")), "comments"));
            }
            git.push((format!("{VIEW} Review\tSend /review so the agent reviews the changes · {}", self.config.key("review")), "review"));
            git.push((format!("{SHIELD} Security review\tSend /security-review to check the pending changes for security issues · {}", self.config.key("security")), "security"));
        }
        let mut chat: Vec<(String, &str)> = Vec::new();
        if let Some(url) = &a.cloud {
            chat.push((format!("{CLOUD} Teleport\tBring this cloud session into a new chat in {place} · {}", self.config.key("teleport")), "teleport"));
            chat.push((format!("{GLOBE} Open on claude.ai\t{url}"), "open"));
        }
        if a.parent.is_none() && a.cloud.is_none() && ((v.live)(&id) || self.repos.demo.is_some()) {
            chat.push((format!("{HANDOFF} Handoff\tSummarise this chat and carry on in a fresh chat in {place} with that summary, on this model or another provider's · {}", self.config.key("handoff")), "handoff"));
        }
        if (v.live)(&id) && crate::local::claude(&a.model) {
            match &a.remote {
                Some(url) => {
                    chat.push((format!("{PLUG} Copy remote link\tCopies {url}"), "link"));
                    chat.push((format!("{PHONE} Stop remote control\tThe chat stays here; the phone and claude.ai/code let go · {}", self.config.key("remote")), "remote"));
                }
                None => chat.push((format!("{PHONE} Remote control\tContinue this chat from your phone or claude.ai/code · {}", self.config.key("remote")), "remote")),
            }
        }
        if ((v.live)(&id) || self.repos.demo.is_some()) && crate::agents::acp::provider(&a.model).is_none() {
            let (on, key) = (a.chrome.unwrap_or(self.config.chrome), self.config.key("chrome"));
            let (state, turn) = match (on, a.chrome_away) {
                (true, true) => ("on, not connected", "Turn it off"),
                (true, false) => ("on", "Turn it off"),
                _ => ("off", "Turn it on"),
            };
            if on && a.chrome_away {
                chat.push((format!("{PLUG} Connect Chrome\tOpens claude.ai/chrome in Chrome. The extension must be on in that profile and signed in to the same claude.ai account as Claude Code"), "connect"));
            }
            chat.push((format!("{GLOBE} Claude in Chrome: {state}\tLets Claude use your Chrome browser. {turn}; the chat's session restarts · {key}"), "chrome"));
        }
        if self.can_lead(v.store, a) {
            let about = crate::agents::acp::provider(&a.model).map_or("Splits what you ask into threads and keeps you updated. This chat keeps its messages; its session restarts".into(), |p| projects::not_claude(p.0.name));
            chat.push((format!("{} Make coordinator\t{about}", projects::PROJECTS), "coordinator"));
        }
        chat.push((format!("{CODE} Claude Code settings\tPermissions, hooks, plugins and environment variables in settings.json for {place}"), "claude"));
        if self.transcripts.get(&id).is_some_and(|t| t.0) {
            chat.push((format!("{EXPORT} Export transcript\tSaves the whole chat as Markdown in Downloads · {}", self.config.key("export")), "export"));
        }
        if a.parent.is_none() && crate::agents::acp::provider(&a.model).is_none() {
            chat.push((format!("{NEW_FOLDER} Add a folder\tLet this chat read and edit another folder too · /add-dir"), "add-dir"));
            chat.extend(a.dirs.iter().map(|d| (format!("{REMOVE} Remove {}\tAn extra folder of this chat: {}", crate::config::folder_name(d).unwrap_or_default(), d.display()), "dir")));
        }
        for part in [git, chat].into_iter().filter(|p| !p.is_empty()) {
            if !items.is_empty() {
                items.push((super::RULE.to_string(), ""));
            }
            items.extend(part);
        }
        items
    }

    fn card_run(&mut self, ui: &mut Ui, a: &Agent, anchor: Rect, items: &[(String, &'static str)], i: usize) -> Option<Action> {
        let id = a.id.clone();
        let mut action = None;
        match items[i].1 {
            "git" => {
                self.git_menu = Some((id.clone(), anchor, Menu { right: true, ..Menu::default() }));
                ui.input.pressed = false;
            }
            "ci" => action = Some(Action::Work(id.clone(), FIX_CI.into(), crate::workflows::Act::FixCi)),
            "teleport" => action = Some(Action::Teleport(id.clone())),
            "handoff" => {
                self.open_handoff(a, anchor);
                ui.input.pressed = false;
            }
            "open" => ui.link = a.cloud.clone(),
            "preview" => {
                let own = self.panels.iter_mut().rev().find(|p| p.aim.as_deref() == Some(id.as_str()));
                own.into_iter().for_each(|p| p.flip_preview(&mut self.previews));
            }
            view if view == "team" || TAB_KEYS.contains(&view) => {
                let tab = TAB_KEYS.iter().position(|k| *k == view).unwrap_or(inspect::TEAM_TAB + items.iter().any(|x| x.1 == "context") as usize);
                self.panels.iter_mut().rev().filter(|p| p.aim.as_deref() == Some(id.as_str())).take(1).for_each(|p| p.show(tab));
            }
            "claude" => self.claude_for = Some(a.folder.clone()),
            "remote" => action = Some(Action::Remote(id.clone())),
            "chrome" => action = Some(Action::Chrome(id.clone())),
            "connect" if self.repos.demo.is_some() => (self.notice_ok, self.notice) = (true, Some("The demo opens nothing".into())),
            "connect" => crate::platform::browse_chrome("https://claude.ai/chrome"),
            "coordinator" => match crate::agents::acp::provider(&a.model) {
                Some(p) => (self.notice_ok, self.notice) = (false, Some(projects::not_claude(p.0.name))),
                None => action = Some(Action::Promote(id.clone())),
            },
            "add-dir" => action = Some(Action::Slash(Some(id.clone()), "add-dir".into(), String::new())),
            "dir" => {
                let gone = i - items.iter().position(|x| x.1 == "dir").unwrap_or(i);
                action = Some(Action::Dirs(id.clone(), a.dirs.iter().enumerate().filter(|d| d.0 != gone).map(|d| d.1.clone()).collect()));
            }
            "link" => {
                Ui::copy(a.remote.clone().unwrap_or_default());
                (self.notice_ok, self.notice) = (true, Some("Copied the remote control link".into()));
            }
            w @ ("auto_fix" | "auto_merge" | "auto_comments" | "comments" | "review" | "security") => action = self.pr_do(a, w),
            _ => action = Some(Action::Export(id.clone(), a.title.clone())),
        }
        action
    }

    fn pr_do(&mut self, a: &Agent, what: &str) -> Option<Action> {
        let notice = |s: &mut Shell, ok: bool, text: String| (s.notice_ok, s.notice) = (ok, Some(text));
        if let Some(k) = PR_SWITCHES.iter().position(|s| s.1 == what) {
            let on = self.pilot.chat(&a.id, &self.config).flip(k);
            notice(self, true, format!("{} {} for this chat", PR_SWITCHES[k].0, if on { "on" } else { "off" }));
            return None;
        }
        if self.pilot.demo {
            notice(self, true, "The demo sends nothing".into());
            return None;
        }
        match what {
            "comments" => match self.repos.get(&a.folder).and_then(|r| r.pr.clone().filter(|p| p.open && p.head == r.branch)) {
                Some(pr) => {
                    self.pilot.pull(&a.id, &a.folder, pr.number);
                    notice(self, true, format!("Reading the review comments on PR #{}", pr.number));
                }
                None => notice(self, false, "This chat's branch has no open pull request".into()),
            },
            "review" => return Some(Action::Work(a.id.clone(), "/review".into(), crate::workflows::Act::Review)),
            _ => return Some(Action::Work(a.id.clone(), "/security-review".into(), crate::workflows::Act::Security)),
        }
        None
    }

    fn git_menu(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (id, anchor, mut menu) = self.git_menu.take()?;
        let (a, r) = (v.store.get(&id)?, self.repos.get(&v.store.get(&id)?.folder)?);
        let mut items: Vec<(String, Option<Action>)> = Vec::new();
        let send = |text: String| Some(Action::Send(id.clone(), text));
        if r.changed > 0 {
            items.push((format!("Commit changes\tCommit the {} with a message the agent writes", inspect::plural(r.changed, "changed file")), send(COMMIT.into())));
        }
        if r.branch == r.main_branch {
            items.push((format!("New branch\tMove this work off {} to a branch the agent names", r.branch), send(NEW_BRANCH.into())));
        }
        match r.pr.as_ref().filter(|p| p.open) {
            None if r.branch != r.main_branch => items.push((format!("Create PR\tPush {} and open a pull request", r.branch), send(CREATE_PR.into()))),
            None => {}
            Some(pr) => {
                if pr.ci == Some(Ci::Failing) {
                    items.push(("Fix failing CI\tHave the agent read the failing checks and push a fix".into(), Some(Action::Work(id.clone(), FIX_CI.into(), crate::workflows::Act::FixCi))));
                }
                items.push((format!("Open PR #{}\t{}", pr.number, pr.url), None));
                let merge = format!("Merge pull request #{0} with `gh pr merge {0} --squash --delete-branch`, then switch to {1} and pull.", pr.number, r.main_branch);
                items.push((format!("Merge PR #{}\tSquash-merge it and delete {}", pr.number, r.branch), send(merge)));
            }
        }
        if let Some(root) = &r.main_root {
            items.push(("Remove worktree\tDelete this worktree folder; git refuses while it has changes".into(), Some(Action::RemoveWorktree(id.clone(), root.clone(), a.folder.clone()))));
        }
        if items.is_empty() {
            items.push((format!("{} is up to date", r.branch), None));
        }
        let labels: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        let size = ui.px(13.0);
        let widest = labels.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
        let mut action = None;
        match ui.menu(&mut menu, anchor, true, widest.max(ui.px(120.0)) + ui.px(S32), &labels) {
            Some(i) => {
                menu.closing = true;
                let (label, act) = items.swap_remove(i);
                if act.is_some() {
                    self.repos.refresh(&a.folder);
                } else if let Some(pr) = r.pr.as_ref().filter(|_| label.starts_with("Open PR")) {
                    crate::platform::browse(&pr.url);
                }
                action = act;
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if !menu.done() {
            self.git_menu = Some((id, anchor, menu));
        }
        action
    }

    fn rewind_menu(&mut self, ui: &mut Ui, v: &View) -> Option<Action> {
        let (id, at, anchor, mut menu, resend, mut plan) = self.rewind_menu.take()?;
        if let Some((_, _, rx)) = self.planning.as_ref().filter(|p| p.0 == id && p.1 == at) {
            match rx.try_recv() {
                Ok(got) => (plan, self.planning) = (got, None),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.planning = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut items = match resend {
            None => vec!["Fork from here\tA new chat with the history before this message; files stay as they are".to_string(), "Fork and restore files\tAlso put files back as they were before this message".to_string()],
            Some(_) => vec!["Resend\tYour edit, from before that message; files stay as they are".to_string(), "Resend and restore files\tAlso put files back as they were before that message".to_string()],
        };
        let redo = resend.is_none().then(|| format!("{id}:{at}")).filter(|k| self.turned.iter().any(|t| t.0 == *k));
        let plan = plan.filter(|_| redo.is_none());
        if redo.is_some() {
            items.push("Redo this turn's file changes\tPut its files back as the turn left them".into());
        }
        let asked = format!("undo-turn:{id}:{at}");
        let confirm = plan.is_some() && self.removing.as_ref().is_some_and(|r| r.0 == asked);
        let folder = v.store.get(&id).map_or(PathBuf::new(), |a| a.folder.clone());
        if let Some(p) = &plan {
            let counts = [(&[Fate::Back][..], "put back"), (&[Fate::Recycle], if p.far() { "to the trash there" } else { "to the Recycle Bin" }), (&[Fate::Changed, Fate::Binary, Fate::Lost], "left as they are")];
            let counts: Vec<String> = counts.iter().map(|(f, said)| (p.items.iter().filter(|i| f.contains(&i.fate)).count(), said)).filter(|c| c.0 > 0).map(|(n, said)| format!("{n} {said}")).collect();
            items.push(match confirm {
                false => "Undo this turn's file changes\tPut back only this turn's files; the chat stays as it is".into(),
                true => format!("Click again to undo them\t{}", counts.join(", ")),
            });
            if confirm {
                items.extend(p.items.iter().map(|i| {
                    let shown = i.path.strip_prefix(&folder).unwrap_or(&i.path).display().to_string();
                    format!("{shown}{}\t{}", if i.fate == Fate::Changed { format!(" {MAX_WARNING}") } else { String::new() }, i.fate.said(p.far()))
                }));
            }
        }
        let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), ui.px(13.0), Font::Text)).fold(0.0, f32::max);
        let mut action = None;
        match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items) {
            Some(2) if redo.is_some() => {
                menu.closing = true;
                action = redo.as_deref().and_then(|k| self.redo_turn(k));
            }
            Some(2) if plan.is_some() && !confirm => self.removing = Some((asked.clone(), ui.time)),
            Some(2) if confirm => {
                menu.closing = true;
                action = plan.as_ref().and_then(|p| self.undo_turn(&id, folder, p));
            }
            Some(i) if i >= 2 => {}
            Some(i) => {
                menu.closing = true;
                action = Some(Action::Rewind(id.clone(), at.clone(), i == 1, resend.clone()));
                if let Some(p) = self.panels.iter_mut().find(|p| resend.is_some() && p.aim.as_ref() == Some(&id)) {
                    if let Some((_, draft, _)) = p.editing.take() {
                        ui.set_input(p.input, &draft);
                        p.images.clear();
                    }
                }
            }
            None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, anchor)) => menu.closing = true,
            None => {}
        }
        if menu.closing && self.removing.as_ref().is_some_and(|r| r.0 == asked) {
            self.removing = None;
        }
        if !menu.done() {
            self.rewind_menu = Some((id, at, anchor, menu, resend, plan));
        }
        action
    }

    fn undo_turn(&mut self, id: &str, folder: PathBuf, p: &crate::agents::undo::Plan) -> Option<Action> {
        if self.undoing.is_some() {
            return self.still_undoing();
        }
        if self.repos.demo.is_some() {
            let (done, said) = crate::agents::undo::pretend(p);
            return Some(self.undone(id.into(), folder, p.turns.clone(), false, (Default::default(), done, said)));
        }
        let plan = p.clone();
        self.write_turn(id.into(), folder, p.turns.clone(), false, move || crate::agents::undo::apply(&plan))
    }

    fn turn_plan(&mut self, a: &Agent, at: &str) -> Option<crate::agents::undo::Plan> {
        let last = a.messages.iter().rev().find(|m| m.user && m.id.is_some()).and_then(|m| m.id.as_deref());
        let locked = crate::remote::host(&a.folder).is_some_and(|h| h.password && !crate::remote::has_password(h.remote.target()));
        if locked || crate::agents::acp::provider(&a.model).is_some() || (a.busy() && last == Some(at)) {
            return None;
        }
        match self.repos.demo {
            Some(_) => crate::agents::demo::undo_plan(a, at),
            None => {
                let ((tx, rx), roots, id, turn, folder) = (std::sync::mpsc::channel(), self.roots.clone(), a.id.clone(), at.to_string(), a.folder.clone());
                std::thread::spawn(move || _ = tx.send(crate::agents::undo::plan(&roots, &id, &turn, &folder)));
                self.planning = Some((a.id.clone(), at.into(), rx));
                None
            }
        }
    }

    fn refs(&mut self, folder: &Path) -> Option<Arc<Option<Refs>>> {
        let dir = folder.to_path_buf();
        self.git_refs.get(&dir.clone(), REFS_EVERY, move || Arc::new(git::refs(&dir)))
    }

    /// The Diff tab's chips: what it compares, then the base and head branches or the commit.
    fn diff_chips(&mut self, ui: &mut Ui, p: &Panel, a: &Agent, row: Rect) {
        let small = ui.px(12.0);
        let refs = self.refs(&a.folder);
        let subject = |rev: &str| refs.as_deref().and_then(Option::as_ref).and_then(|r| r.commits.iter().find(|c| c.0 == rev)).map_or(String::new(), |c| inspect::short(&c.1, 48));
        let mut chips: Vec<(Chip, String, &str)> = match &p.diff_source {
            DiffSource::Session => vec![(Chip::Source, "Session edits".into(), "What the diff shows")],
            DiffSource::Branches { base, head } => vec![
                (Chip::Source, "Branches".into(), "What the diff shows"),
                (Chip::Base, base.clone(), "Before: the base branch"),
                (Chip::Head, head.clone().unwrap_or("Working tree".into()), "After: the working tree or another branch"),
            ],
            DiffSource::Commit(rev) => vec![(Chip::Source, "Commit".into(), "What the diff shows"), (Chip::Commit, format!("{rev} {}", subject(rev)).trim_end().to_string(), "The commit shown")],
        };
        let mode = if self.config.diff_split { "Side by side" } else { "Unified" };
        chips.insert(1, (Chip::Mode, mode.into(), "How the diff is laid out"));
        let mut x = row.x;
        for (i, (chip, label, tip)) in chips.iter().enumerate() {
            if *chip == Chip::Head {
                let w = ui.text_in("→", Rect { x, ..row }, small, DIM, Font::Text, Some(row));
                x += w + ui.px(S8);
            }
            let w = ui.measure(label, small, Font::Text) + ui.px(32.0);
            let r = Rect::new(x, row.y, w, row.h).intersect(&row);
            x += w + ui.px(S8);
            if r.w < 1.0 {
                continue;
            }
            ui.fill(r, ui.px(ROUND), super::KEY);
            let open = self.diff_menu.as_ref().is_some_and(|m| m.aim == a.id && m.chip == *chip && !m.menu.closing);
            ui.button(r);
            if ui.clicked(ui.reach(r)) {
                match &mut self.diff_menu {
                    Some(m) if open => m.menu.closing = true,
                    _ => {
                        self.git_refs.forget(&a.folder);
                        let sel = if *chip == Chip::Mode { self.config.diff_split as usize } else { 0 };
                        self.diff_menu = Some(DiffMenu { aim: a.id.clone(), chip: *chip, anchor: r, menu: Menu { sel, tips: true, ..Menu::default() } });
                    }
                }
            }
            ui.text_in(label, Rect { x: r.x + ui.px(S8), w: r.w - ui.px(S8 * 3.0 + 10.0), ..r }, small, TEXT, Font::Text, Some(r));
            ui.text_in(CHEVRON_DOWN, Rect { x: r.x + r.w - ui.px(19.0), y: r.y + ui.px(1.0), ..r }, ui.px(10.0), DIM, Font::Icon, Some(r));
            if !open {
                ui.hint(r, tip);
            }
            let node = ui.access.len();
            ui.describe(format!("diff-chip:{i}"), Role::ComboBox, *tip, ui.reach(r));
            ui.access[node].value = Some(label.clone());
        }
    }

    fn diff_menu(&mut self, ui: &mut Ui, v: &View) {
        let Some(mut m) = self.diff_menu.take() else { return };
        if m.chip == Chip::Mode {
            let items = ["Unified\tOld and new lines in one column".to_string(), "Side by side\tOld on the left, new on the right".into()];
            match ui.menu(&mut m.menu, m.anchor, false, ui.px(160.0), &items) {
                Some(i) => {
                    m.menu.closing = true;
                    self.config.diff_split = i == 1;
                    self.config.save();
                }
                None if !m.menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &m.menu, m.anchor)) => m.menu.closing = true,
                None => {}
            }
            if !m.menu.done() {
                self.diff_menu = Some(m);
            }
            return;
        }
        let Some(a) = v.store.get(&m.aim) else { return };
        let Some(current) = self.panels.iter().rev().find(|p| p.aim.as_deref() == Some(m.aim.as_str())).map(|p| p.diff_source.clone()) else { return };
        let refs = self.refs(&a.folder);
        let (base, head) = match &current {
            DiffSource::Branches { base, head } => (base.clone(), head.clone()),
            _ => (String::new(), None),
        };
        let mut items: Vec<(String, Option<DiffSource>)> = match (m.chip, refs.as_deref()) {
            (Chip::Source | Chip::Mode, r) => {
                let r = r.and_then(Option::as_ref);
                let base = r.map_or("main".into(), |r| r.main.clone());
                let rev = r.and_then(|r| r.commits.first()).map_or("HEAD".into(), |c| c.0.clone());
                vec![
                    ("Session edits\tThe edits this agent made in this session".into(), Some(DiffSource::Session)),
                    ("Branches\tA base branch against the working tree or another branch".into(), Some(DiffSource::Branches { base, head: None })),
                    ("Commit\tThe changes of one commit".into(), Some(DiffSource::Commit(rev))),
                ]
            }
            (_, None) => vec![(format!("{}Loading…", super::orb::ORB), None)],
            (_, Some(None)) => vec![("Not a git repository".into(), None)],
            (Chip::Base, Some(Some(r))) => r.branches.iter().map(|b| (b.clone(), Some(DiffSource::Branches { base: b.clone(), head: head.clone() }))).collect(),
            (Chip::Head, Some(Some(r))) => std::iter::once(("Working tree\tCommitted and uncommitted changes".into(), Some(DiffSource::Branches { base: base.clone(), head: None })))
                .chain(r.branches.iter().map(|b| (b.clone(), Some(DiffSource::Branches { base: base.clone(), head: Some(b.clone()) }))))
                .collect(),
            (Chip::Commit, Some(Some(r))) => r.commits.iter().map(|c| (format!("{}  {}", c.0, inspect::short(&c.1, 60)), Some(DiffSource::Commit(c.0.clone())))).collect(),
        };
        if items.is_empty() {
            items.push(("No branches".into(), None));
        }
        let labels: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        let size = ui.px(13.0);
        let widest = labels.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
        match ui.menu(&mut m.menu, m.anchor, false, widest.max(ui.px(160.0)) + ui.px(S32), &labels) {
            Some(i) => {
                m.menu.closing = true;
                if let (Some(source), Some(p)) = (items.swap_remove(i).1, self.panels.iter_mut().rev().find(|p| p.aim.as_deref() == Some(m.aim.as_str()))) {
                    if p.diff_source != source {
                        (p.diff_source, p.diff_file, p.scroll, p.file_t, p.finding) = (source, None, Scroll::default(), 0.0, false);
                        p.unfolded.clear();
                        p.texts.clear();
                    }
                }
            }
            None if !m.menu.closing && (ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.input.cursor.is_some_and(|c| ui.over_ui(c)))) => m.menu.closing = true,
            None => {}
        }
        if !m.menu.done() {
            self.diff_menu = Some(m);
        }
    }

    pub fn label_at(&self, p: Vec2) -> Option<String> {
        self.labels.iter().find(|l| l.0.contains(p)).map(|l| l.1.clone())
    }

    fn chrome(&mut self, ui: &mut Ui, store: &Store, maximized: bool) -> Option<Action> {
        let (w, h, size) = (ui.px(46.0), ui.px(super::CAPTION), ui.px(10.0));
        let controls = [(MINIMIZE, "Minimise"), (if maximized { RESTORE } else { MAXIMIZE }, if maximized { "Restore" } else { "Maximise" }), (CLOSE, if cfg!(windows) { "Close to tray" } else { "Close" })];
        let mut action = None;
        if self.console() {
            let r = Rect::new(0.0, 0.0, w, h);
            ui.hits.push(r);
            let hovered = ui.hovered(r);
            if hovered {
                ui.fill(r, 0.0, HOVER);
            }
            let (icon, big) = (super::sessions::TOGGLE, ui.px(14.0));
            let iw = ui.measure(icon, big, Font::Icon);
            ui.text_in(icon, Rect { x: (r.x + (w - iw) * 0.5).round(), ..r }, big, if hovered { TEXT } else { DIM }, Font::Icon, None);
            let said = format!("{} the session list · {}", if self.sessions.open { "Hide" } else { "Show" }, self.config.key("sessions"));
            ui.hint(r, &said);
            ui.describe("chrome:sidebar", Role::Button, said, r);
            if ui.clicked(r) {
                self.sessions.toggle(ui);
            }
            let can = [!self.pages(true).is_empty(), !self.pages(false).is_empty(), self.shut.iter().any(|id| !self.grid.iter().flatten().any(|x| x == id))];
            let named = [("back", CHEVRON_LEFT, "Previous chat"), ("forward", CHEVRON_RIGHT, "Next chat"), ("reopen", REOPEN, "Reopen the chat closed last")];
            for (i, ((id, icon, name), can)) in named.into_iter().zip(can).enumerate() {
                let r = Rect::new(w * (i + 1) as f32, 0.0, w, h);
                ui.hits.push(r);
                let hovered = can && ui.hovered(r);
                if hovered {
                    ui.fill(r, 0.0, HOVER);
                }
                let iw = ui.measure(icon, big, Font::Icon);
                let alpha = ui.alpha;
                ui.alpha *= if can { 1.0 } else { 0.4 };
                ui.text_in(icon, Rect { x: (r.x + (w - iw) * 0.5).round(), ..r }, big, if hovered { TEXT } else { DIM }, Font::Icon, None);
                ui.alpha = alpha;
                let key = self.config.key(id);
                let said = if key.is_empty() { name.to_string() } else { format!("{name} · {key}") };
                ui.hint(r, &said);
                ui.describe(format!("chrome:{id}"), Role::Button, said, r);
                if can && ui.clicked(r) {
                    action = match id {
                        "reopen" => self.reopen(ui, store),
                        _ => self.page(ui, store, id == "back"),
                    };
                }
            }
        }
        for (i, (icon, name)) in controls.into_iter().enumerate() {
            let r = Rect::new(ui.size.x - w * (3 - i) as f32, 0.0, w, h);
            ui.hits.push(r);
            let hovered = ui.hovered(r);
            if hovered {
                ui.fill(r, 0.0, if i == 2 { CLOSE_HOVER } else { HOVER });
            }
            let iw = ui.measure(icon, size, Font::Icon);
            ui.text_in(icon, Rect { x: (r.x + (w - iw) * 0.5).round(), ..r }, size, if hovered { TEXT } else { DIM }, Font::Icon, None);
            ui.describe(format!("chrome:{i}"), Role::Button, name, r);
            if ui.clicked(r) {
                action = Some([Action::Minimize, Action::Maximize, Action::Close].into_iter().nth(i)?);
            }
        }
        action
    }

    fn more_items(&self, tasks: usize) -> Vec<(String, &'static str)> {
        let running = if tasks > 0 { format!(" · {} running", inspect::plural(tasks, "task")) } else { String::new() };
        let group = |g: usize, about: &str| (format!("{} {}\t{about}", GROUPS[g].icon, GROUPS[g].name), GROUPS[g].id);
        let check = match &update_offer() {
            Some((v, false)) if crate::update::ready() => format!("{EXPORT} Install Nova v{v}\tCloses Nova to install the update, then opens it again"),
            Some((v, false)) => format!("{EXPORT} Install Nova v{v}\tDownloads the update, then closes Nova to install it"),
            Some((v, true)) => format!("{EXPORT} Downloading Nova v{v}…\tNova closes to install the update when the download ends"),
            None if crate::update::busy() => format!("{REFRESH} Checking for updates…\tLooking on GitHub for a newer Nova"),
            None => format!("{REFRESH} Check for updates\tLooks on GitHub for a newer Nova; you have v{}", env!("CARGO_PKG_VERSION")),
        };
        vec![
            (format!("{} Session list\tEvery chat Nova knows: search, group, star and archive them · {}", super::sessions::TOGGLE, self.config.key("sessions")), "sessions"),
            group(LIBRARY, "Skills, plugins and connectors, the documents and pages your agents made, permission rules and Claude Code settings"),
            group(MANAGE, &format!("Background tasks, scheduled prompts, usage history, how busy the computer is, installation and your devices · {}{running}", crate::setup::lock(&self.setup).hint())),
            group(CODING, "Projects, the pull requests and issues your agents worked on, worktrees, workflows, memory, cloud sessions and older sessions to import"),
            (format!("{VIEW} Dashboard\tUsage, agents that need you, background tasks, scheduled prompts and more at a glance"), "dashboard"),
            (super::RULE.to_string(), ""),
            (format!("{} Release notes\tWhat changed in each version of Nova and of Claude Code", help::NOTES), "notes"),
            (check, "update"),
            (format!("{FEEDBACK} Send feedback\tOpens a new Nova issue on GitHub in your browser, with your Nova, OS and CLI versions filled in"), "feedback"),
            (format!("{MAX_WARNING} Report a bug\tShows your versions, settings and Nova's log with private details taken out, then opens a new issue on GitHub"), "report"),
            (format!("{} About Nova\tThe version you have, the licence, and links to the source, releases and privacy page", help::ABOUT), "about"),
        ]
    }

    fn tab_items(&self, tasks: usize) -> Vec<(String, &'static str)> {
        let about = |id: &str| match id {
            "artifacts" => "Documents and claude.ai pages your agents made, newest first".to_string(),
            "skills" => "Your own skills, the project's and the ones plugins bring: create, find, share and remove them".into(),
            "plugins" => "Plugins, marketplaces and hooks: install, update and remove them".into(),
            "connectors" => "MCP servers and claude.ai connectors: add them, sign in and choose their tools".into(),
            "rules" => "Allow, ask and deny rules that every provider's requests are checked against before they reach you".into(),
            "claude" => "Permissions, environment variables and subagents in Claude Code's settings.json".into(),
            "history" => "Tokens by day and by project, and Claude Code's insights report".into(),
            "system" => "Processor, memory, disk and GPU use, and which chats and projects use them".into(),
            "setup" => format!("Setup: install, update and sign in to the Claude CLI · {}", crate::setup::lock(&self.setup).hint()),
            "import" => "Import previous sessions: pick older ones of every provider you have on to bring back into Nova, to read or continue them".into(),
            "devices" => "Your other computers, phones and simulators: which are on, and what is in them".into(),
            "memory" => "The CLAUDE.md files and auto memory Claude reads at the start of every chat".into(),
            "tasks" => format!("The shells and agents your chats left running, with their output · {} · {}", if tasks > 0 { format!("{tasks} running") } else { "None running".into() }, self.config.key("tasks")),
            "schedules" => format!("Prompts that start a new agent on a timer; add one with /schedule · {}", if self.config.schedules.is_empty() { "None scheduled".into() } else { format!("{} scheduled", self.config.schedules.len()) }),
            "cloud" => format!("Send a prompt to a new session on claude.ai/code that runs in Anthropic's cloud; teleport it here later · {}", self.config.key("cloud")),
            "projects" => "Folders with their own instructions, pinned files, memory, coordinator and threads".into(),
            "source" => "Pull requests and issues your agents made, commented on, viewed or merged on GitHub".into(),
            "worktrees" => "The extra git worktrees of your projects, with their branch, changes and chat: open or remove them".into(),
            _ => format!("Rules that pick the provider and model for review, design, security and other work · {}", workflows_card::count(&self.config)),
        };
        GROUPS.iter().flat_map(|g| g.tabs).map(|&(id, icon, name)| (format!("{icon} {name}\t{}", about(id)), id)).collect()
    }

    fn more_run(&mut self, ui: &mut Ui, id: &str, target: Option<&Agent>) -> Option<Action> {
        if let Some(g) = GROUPS.iter().position(|g| g.id == id) {
            if let Some(p) = self.panels.last_mut().filter(|p| self.open && p.group().is_some_and(|at| at.0 == g)) {
                (p.closing, self.open) = (true, false);
                return None;
            }
            return self.more_run(ui, GROUPS[g].tabs[self.group_at[g]].0, target);
        }
        let folder = target.map(|a| a.folder.clone()).or(self.config.folder.clone());
        match (id, self.panels.last_mut().filter(|p| p.claude && self.open)) {
            ("claude", Some(p)) => (p.closing, self.open) = (true, false),
            ("claude", None) => self.open_claude(ui, folder, false),
            ("sessions", _) => {
                self.sessions.toggle(ui);
                self.sessions_top |= self.sessions.open;
            }
            ("rules", _) => self.toggle_rules(ui, folder),
            ("connectors", _) => self.toggle_connectors(ui, folder),
            ("artifacts", _) => self.toggle_artifacts(ui),
            ("skills", _) => self.toggle_skills(ui, folder, false),
            ("plugins", _) => self.toggle_skills(ui, folder, true),
            ("memory", _) => self.toggle_memory(ui, folder, target.is_some()),
            ("setup", _) => self.toggle_setup(ui),
            ("tasks", _) => self.toggle_tasks(ui),
            ("schedules", _) => self.toggle_schedules(ui),
            ("cloud", _) => self.cloud_prompt(ui),
            ("projects", _) => self.toggle_projects(ui),
            ("workflows", _) => self.toggle_workflows(ui),
            ("source", _) => self.toggle_source(ui),
            ("worktrees", _) => self.toggle_worktrees(ui),
            ("import", _) => self.importing.2 = true,
            ("devices", _) => self.toggle_devices(ui),
            ("history", _) => self.toggle_history(ui),
            ("system", _) => self.toggle_system(ui),
            ("notes", _) => self.toggle_notes(ui),
            ("dashboard", _) => self.toggle_dashboard(ui),
            ("update", _) => return Some(Action::Tray(TrayEvent::Update)),
            ("feedback", _) => self.feedback(ui, ""),
            ("report", _) => self.report(ui, ""),
            ("about", _) => self.toggle_about(ui),
            _ => {}
        }
        None
    }

    fn open_palette(&mut self, ui: &mut Ui) {
        ui.set_input(self.palette_input, "");
        (self.palette_chats, self.palette_said) = (None, None);
        self.more.iter_mut().chain(&mut self.speed).chain(&mut self.roles_menu).for_each(|m| m.closing = true);
        if let Some(p) = &mut self.pick {
            p.2.closing = true;
        }
        self.card_menus().into_iter().for_each(|m| m.1.closing = true);
        (self.focus, self.usage_open) = (None, false);
        self.palette = Some(Menu { rows: 12, ..Menu::default() });
    }

    fn open_setting(&mut self, ui: &mut Ui, row: usize, name: &str) {
        crate::voice::look();
        self.focus_on(ui, "", Panel { settings: true, ..Panel::default() });
        ui.set_input(self.search_input, name);
        self.row = Some(row);
    }

    fn commands(&mut self, ui: &Ui, v: &View, tasks: usize, card: &[(String, &'static str)], chat: bool, query: &str) -> Vec<Command> {
        let more: Vec<(String, &'static str)> = self.more_items(tasks).into_iter().chain(self.tab_items(tasks)).collect();
        let taken: Vec<&str> = more.iter().chain(card).map(|m| m.1).collect();
        let hotkey = |id: &str| HOTKEYS.iter().find(|h| h.0 == id).map_or(String::new(), |h| self.config.key(h.0).to_string());
        let trim = |text: &str, key: &str| text.strip_suffix(&format!(" · {key}")).filter(|_| !key.is_empty()).unwrap_or(text).to_string();
        let mut all: Vec<(&str, Command)> = Vec::new();
        for (k, (text, id)) in card.iter().enumerate().filter(|(_, m)| !m.1.is_empty()) {
            let key = hotkey(id);
            all.push(("This chat", Command { text: trim(text, &key), id: format!("card:{id}"), key, run: Some(Run::Card(k)), off: false }));
        }
        for (text, id) in more.iter().filter(|m| !m.1.is_empty()) {
            let key = hotkey(id);
            all.push(("More", Command { text: trim(text, &key), id: format!("more:{id}"), key, run: Some(Run::More(id)), off: false }));
        }
        let asked = (query.trim().to_string(), v.store.agents.len());
        let kept = self.palette_chats.take().filter(|k| k.0 == asked && ui.time - k.1 < 0.5);
        let mut chats = kept.as_ref().map_or(Vec::new(), |k| k.2.clone());
        let list = if kept.is_some() { Vec::new() } else { self.sessions.list(v.store, &self.config) };
        for (n, a) in list.into_iter().enumerate() {
            let title = if a.title.is_empty() { "Untitled agent" } else { a.title.as_str() };
            let about = format!("{} · {}", crate::config::folder_name(&a.home).unwrap_or_default(), a.status.label());
            let shown = match query.trim().is_empty() {
                true => n < PALETTE_SESSIONS || self.palette_recent.iter().any(|r| r.strip_prefix("chat:") == Some(&a.id)),
                false => rank(title, &about, query).is_some(),
            };
            if !shown {
                continue;
            }
            let text = format!("{} {title}\t{about}", inspect::status_icon(a.status));
            chats.push(Command { text, key: String::new(), id: format!("chat:{}", a.id), run: Some(Run::Chat(a.id.clone())), off: false });
        }
        self.palette_chats = Some((asked, kept.map_or(ui.time, |k| k.1), chats.clone()));
        all.extend(chats.into_iter().map(|c| ("Sessions", c)));
        let asking = v.store.agents.iter().any(|a| a.pending_permission.is_some());
        let mut group = "";
        for (i, &(id, name, _)) in HOTKEYS.iter().enumerate() {
            group = subheading(i, 0, 0, [0; 3], [usize::MAX; 5]).unwrap_or(group);
            if matches!(id, "show" | "palette" | "peek") || taken.contains(&id) {
                continue;
            }
            let key = self.config.key(id).to_string();
            let answer = matches!(id, "allow" | "deny");
            let needs_chat = matches!(group, "Chat" | "Chat card" | "Message box") && !answer && id != "chrome";
            let off = key.is_empty() || (needs_chat && !chat) || (answer && !asking) || (id == "folder" && chat);
            all.push((group, Command { text: format!("{CHEVRON_RIGHT} {name}"), key, id: format!("key:{id}"), run: Some(Run::Key(id)), off }));
        }
        let s = self.setting_rows(ui);
        for (t, rows) in s.sections.iter().enumerate() {
            let dispatch = s.away.iter().position(|r| *r == remote_rows::Row::Dispatch).map(|j| s.limits + 6 + j);
            for &i in rows.iter().filter(|&&i| i >= HOTKEYS.len() && Some(i) != dispatch) {
                let words = self.setting_words(i, [s.colors, s.launch, s.items], &s.color_rows, &s.logins, &s.model_rows);
                let name = words.split('\t').next().unwrap_or_default().to_string();
                if !name.is_empty() {
                    all.push(("Settings", Command { text: format!("{GEAR} {name}\t{}", SETTINGS_TABS[t]), key: String::new(), id: format!("set:{i}"), run: Some(Run::Setting(i, name)), off: false }));
                }
            }
        }
        let heading = |name: &str| Command { text: format!("{}{name}", super::HEAD), key: String::new(), id: String::new(), run: None, off: false };
        let mut out = Vec::new();
        if query.trim().is_empty() {
            let recent: Vec<Command> = self.palette_recent.iter().filter_map(|r| all.iter().find(|c| c.1.id == *r)).map(|c| c.1.clone()).collect();
            if !recent.is_empty() {
                out.push(heading("Recent"));
                out.extend(recent);
            }
            let (mut last, mut sessions) = ("", 0);
            for (group, c) in all {
                sessions += usize::from(group == "Sessions");
                if sessions > PALETTE_SESSIONS && group == "Sessions" {
                    continue;
                }
                if group != last {
                    out.push(heading(group));
                    last = group;
                }
                out.push(c);
            }
            return out;
        }
        let mut hits: Vec<(u8, bool, Command)> = all
            .into_iter()
            .filter_map(|(_, c)| {
                let (name, about) = c.text.split_once('\t').unwrap_or((c.text.as_str(), ""));
                let hit = rank(name.trim_start_matches(|ch: char| ('\u{E000}'..='\u{F8FF}').contains(&ch)).trim_start(), about, query)?;
                Some((hit, c.off, c))
            })
            .collect();
        hits.sort_by_key(|h| (h.0, h.1));
        hits.truncate(PALETTE_HITS);
        let (said, done) = self.said(v.store, query.trim());
        let close = if said.is_empty() { hits.len() } else { hits.partition_point(|h| h.0 < LOOSE) };
        let loose = hits.split_off(close);
        out.extend(hits.into_iter().map(|h| h.2));
        let note = |text: &str| Command { text: text.into(), key: String::new(), id: String::new(), run: None, off: true };
        if !said.is_empty() || !done {
            out.push(heading("In messages"));
        }
        out.extend(said.into_iter().map(|h| {
            let title = h.title.lines().next().filter(|t| !t.is_empty()).unwrap_or("Untitled agent").to_string();
            Command { text: format!("{FIND} {title}\t{}", h.line), key: String::new(), id: format!("chat:{}", h.id), run: Some(Run::Said(h.id, query.trim().to_lowercase())), off: false }
        }));
        if !done {
            out.push(note("Searching the saved chats…"));
        }
        if !loose.is_empty() {
            out.push(heading("Other matches"));
            out.extend(loose.into_iter().map(|h| h.2));
        }
        if done && out.is_empty() {
            out.push(note("No matches"));
        }
        out
    }

    fn said(&mut self, store: &Store, query: &str) -> (Vec<search::Hit>, bool) {
        let q = query.to_lowercase();
        if q.chars().count() < 3 {
            self.palette_said = None;
            return (Vec::new(), true);
        }
        if self.palette_said.as_ref().is_none_or(|s| s.0 != q) {
            let roots = if self.pilot.demo || cfg!(test) { Vec::new() } else { self.roots.clone() };
            self.palette_said = Some((q.clone(), search::in_store(store, &q), search::start(roots, q)));
        }
        let Some((_, live, found)) = &self.palette_said else { return (Vec::new(), true) };
        let found = found.lock().unwrap_or_else(|e| e.into_inner());
        let saved = found.hits.iter().filter(|h| !live.iter().any(|l| l.id == h.id));
        (live.iter().chain(saved).take(PALETTE_SAID).cloned().collect(), found.done)
    }

    fn palette(&mut self, ui: &mut Ui, v: &View, target: Option<&Agent>, tasks: usize) -> Option<Action> {
        let mut menu = self.palette.take()?;
        let live = !menu.closing;
        let e = bezier(EASE, ui.transition("palette", live, if live { BASE } else { FAST }));
        let (size, w) = (ui.px(14.0), (ui.size.x - ui.px(12.0)).min(ui.px(560.0)));
        let field = Rect::new(((ui.size.x - w) * 0.5).round(), (ui.px(super::CAPTION + 40.0) - (1.0 - e) * ui.px(8.0)).round(), w, ui.px(ROW_HEAD));
        let chat = self.panels.last().filter(|p| self.open && !p.closing && !p.card()).and_then(|p| p.aim.as_deref()).and_then(|id| v.store.get(id));
        let card = match chat {
            Some(a) => self.card_items(v, a, v.store.orchestrated(&a.id).is_some() && self.config.shared_memory),
            None => Vec::new(),
        };
        let query = ui.inputs[self.palette_input].text();
        let list = self.commands(ui, v, tasks, &card, chat.is_some(), &query);
        menu.locked = list.iter().enumerate().filter(|c| c.1.off).map(|c| c.0).collect();
        menu.keys = list.iter().map(|c| c.key.clone()).collect();
        if live && (ui.key(NamedKey::Escape) || shortcut(ui, self.config.key("palette"))) {
            menu.closing = true;
        }
        let items: Vec<String> = list.iter().map(|c| c.text.clone()).collect();
        let picked = ui.menu(&mut menu, field, false, w, &items);
        let alpha = ui.alpha;
        ui.alpha *= e;
        ui.popup(field, ui.px(ROUND_CARD), e);
        ui.occlude(field);
        let pad = ui.px(S16);
        let icon_w = ui.measure(FIND, size, Font::Icon) + ui.px(S8);
        ui.text_in(FIND, Rect { x: field.x + pad, ..field }, size, DIM, Font::Icon, Some(field));
        let line = (size * LINE).round();
        let text = Rect::new(field.x + pad + icon_w, field.y + ((field.h - line) * 0.5).round(), field.w - pad * 2.0 - icon_w, line);
        if live && !menu.closing {
            ui.input.keys.retain(|k| !matches!(k, Key::Named(NamedKey::Enter | NamedKey::Tab | NamedKey::ArrowUp | NamedKey::ArrowDown)));
            ui.input_field(self.palette_input, text, size);
        } else {
            ui.input_text(self.palette_input, text);
        }
        if ui.inputs[self.palette_input].text().is_empty() {
            ui.text_in("Search sessions, messages, actions and settings", Rect { x: text.x + ui.caret_room(), ..text }, size, DIM, Font::Text, Some(field));
        }
        let node = ui.access.len();
        ui.describe("palette-search", Role::SearchInput, "Command palette: search sessions, messages, actions, settings and hotkeys", field);
        ui.access[node].value = Some(query.clone());
        ui.alpha = alpha;
        if ui.inputs[self.palette_input].text() != query {
            menu.to_top();
        }
        if live && strayed(ui, &menu, field) {
            menu.closing = true;
        }
        let run = picked.and_then(|i| list.into_iter().nth(i)).and_then(|c| Some((c.run?, c.id)));
        menu.closing |= run.is_some();
        if !menu.done() {
            self.palette = Some(menu);
        }
        let (run, id) = run?;
        self.palette_recent.retain(|r| *r != id);
        self.palette_recent.insert(0, id);
        self.palette_recent.truncate(PALETTE_RECENT);
        match run {
            Run::More(id) => return self.more_run(ui, id, target),
            Run::Card(k) => return chat.and_then(|a| self.card_run(ui, a, field, &card, k)),
            Run::Key(id) => self.replay = Some(self.config.key(id).to_string()),
            Run::Setting(i, name) => self.open_setting(ui, i, &name),
            Run::Chat(id) => return Some(self.fly_to(id, None)),
            Run::Said(id, query) => return Some(self.fly_to(id, Some(query))),
        }
        None
    }

    fn fly_to(&mut self, id: String, query: Option<String>) -> Action {
        self.fly = Some((id.clone(), Instant::now()));
        self.find = query.map(|q| (id.clone(), q));
        Action::Open(id)
    }

    fn bar_keys(&mut self, ui: &mut Ui, stops: Vec<(String, Rect)>, target: Option<&Agent>) -> Option<String> {
        self.bar_stops = stops.iter().map(|s| s.0.clone()).collect();
        let last = stops.len() - 1;
        let f = self.focus.filter(|_| self.bar_menu().is_none())?;
        if ui.key(NamedKey::Escape) || ui.key(NamedKey::F6) {
            self.focus = None;
            return None;
        }
        let back = ui.input.mods.shift_key();
        let tab = ui.key(NamedKey::Tab);
        let mut f = f.min(last);
        if ui.key(NamedKey::ArrowLeft) || (tab && back) {
            f = f.saturating_sub(1);
        }
        if ui.key(NamedKey::ArrowRight) || (tab && !back) {
            f = (f + 1).min(last);
        }
        self.focus = Some(f);
        ui.focus(stops[f].1, ui.px(ROUND));
        let space = ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        if !(ui.key(NamedKey::Enter) || space) {
            return None;
        }
        let Some(&pick) = f.checked_sub(2).and_then(|k| PICKS.get(k)) else { return Some(stops[f].0.clone()) };
        if !(target.is_some() && pick == Pick::Folder) {
            let index = match pick {
                Pick::Folder => 0,
                what => what.choices().iter().position(|m| m.1 == self.setting(what, target)).unwrap_or(0),
            };
            if pick == Pick::Model {
                crate::local::refresh();
            }
            self.pick = Some((pick, stops[f].1, Menu { sel: pick.row(index), ..Menu::default() }));
        }
        None
    }

    fn next_needing(&mut self, ui: &mut Ui, needs: &[(String, String)]) {
        let open = self.panels.last().filter(|p| self.open && !p.closing).and_then(|p| p.aim.clone());
        let at = open.and_then(|id| needs.iter().position(|n| n.0 == id)).map_or(0, |i| (i + 1) % needs.len());
        if let Some(n) = needs.get(at) {
            self.open_aimed(ui, n.0.clone());
        }
    }

    fn ring_click(&mut self, id: &'static str, next: Option<&str>, shift: bool) {
        match next.filter(|_| !shift) {
            Some(id) => {
                self.config.rings_shown = if id == "claude" { String::new() } else { id.into() };
                self.config.save();
            }
            None => {
                self.usage_open = !(self.usage_open && self.usage_at == id);
                self.usage_at = id;
            }
        }
    }

    fn shows(&self, id: &str) -> bool {
        let Some(p) = self.panels.last().filter(|p| self.open && !p.closing && id != "sessions") else { return id == "sessions" && self.sessions.open };
        p.kind() == id || p.group().is_some_and(|(g, _)| GROUPS[g].id == id)
    }

    fn bar_menus(&mut self, ui: &mut Ui, target: Option<&Agent>, tasks: usize) -> Option<Action> {
        let mut action = None;
        let (speed, role, at, rolled) = self.bar_at;
        if let Some((kind, anchor, mut menu)) = self.pick.take() {
            let name = |p: &PathBuf| crate::config::folder_name(p).unwrap_or_else(|| p.display().to_string());
            let hosts = self.config.remotes.iter().map(|h| format!("On {}…\t{}", h.name, h.remote.label()));
            let items: Vec<String> = match kind {
                Pick::Folder => {
                    let here = self.config.folder.as_ref();
                    let mark = |text: String, now: bool| if now { format!("{text} {CHECK}") } else { text };
                    let recent = self.config.recent.iter().map(|p| mark(name(p), Some(p) == here));
                    ["Choose folder…".to_string(), mark("No folder".to_string(), here.is_none())].into_iter().chain(recent).chain(hosts).collect()
                }
                other => {
                    let now = self.setting(other, target);
                    let now = now.trim_end_matches("[1m]");
                    menu.locked = other.choices().iter().enumerate().filter(|(_, c)| other == Pick::Model && locked(c.1).is_some()).map(|(i, _)| other.row(i)).collect();
                    let mut rows: Vec<String> = other.choices().iter().map(|c| format!("{}{}{}{}", c.0, if c.1 == "max" { format!(" {MAX_WARNING}") } else { String::new() }, if c.1 == now { format!(" {CHECK}") } else { String::new() }, locked(c.1).filter(|_| other == Pick::Model).map_or(String::new(), |why| format!("\t{why}")))).collect();
                    if let Some(m) = other.makers() {
                        rows.insert(m, format!("{}{}", super::HEAD, crate::make::HEAD));
                    }
                    rows
                }
            };
            let size = ui.px(13.0);
            let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or_default(), size, Font::Text)).fold(0.0, f32::max);
            let width = widest.clamp(ui.px(120.0), ui.px(320.0)) + ui.px(S32);
            let picked = ui.menu(&mut menu, anchor, true, width, &items);
            if items.get(menu.sel).is_some_and(|i| i.contains(MAX_WARNING)) && ui.hovered(menu.rect) {
                ui.hint(menu.rect, MAX_TIP);
            }
            if let Some(path) = menu.sel.checked_sub(2).and_then(|i| self.config.recent.get(i)).filter(|_| kind == Pick::Folder && ui.hovered(menu.rect)) {
                ui.hint(menu.rect, &path.display().to_string());
            }
            if let Some(i) = picked {
                match kind {
                    Pick::Folder if i == 0 => action = Some(Action::ChooseFolder),
                    Pick::Folder if i >= 2 + self.config.recent.len() => self.pick_remote(ui, i - 2 - self.config.recent.len()),
                    Pick::Folder => {
                        let folder = if i == 1 { None } else { self.config.recent.get(i - 2).cloned() };
                        self.config.set_folder(folder);
                        self.config.save();
                    }
                    other => action = self.choose(other, other.choices()[other.at(i)].1, target).or(action),
                }
                menu.closing = true;
            } else if !menu.closing && ui.key(NamedKey::Escape) {
                menu.closing = true;
            }
            if !menu.done() {
                self.pick = Some((kind, anchor, menu));
            }
        }
        if let Some(mut menu) = self.speed.take() {
            let ultra = target.filter(|a| self.moded.get(&a.id).is_some_and(|m| m == crate::modes::ULTRACODE)).map(|a| a.id.clone());
            let items = [
                (MODE_ICONS[0], "Fast mode", "New Claude chats answer sooner on models that have a fast mode, at its higher price.", Some(self.config.fast_mode)),
                (MODE_ICONS[1], "Persistent mode", "New Codex chats keep working on one task for up to 24 hours, on models that offer it: GPT-6.3 Astra with Codex 0.177.3 or newer.", Some(self.config.persistent)),
                (MODE_ICONS[2], "Eco mode", "New chats use fewer tokens through smaller reads, fewer steps and shorter replies. Keeps your effort setting.", Some(self.config.eco)),
                (MODE_ICONS[3], "Feather mode", "New chats save the most tokens by also running at low effort. Good for clear tasks; plans, audits and hard problems can miss more.", Some(self.config.feather)),
                (MODE_ICONS[4], "Ultracode", ULTRA_TIP, Some(self.config.ultracode || ultra.is_some())),
            ];
            match icon_menu(ui, &mut menu, speed, &items) {
                Some(4) if ultra.is_some() => {
                    action = ultra.map(Action::Unmode);
                    if self.config.ultracode {
                        self.config.set_mode("");
                        self.config.save();
                    }
                }
                Some(picked) => {
                    self.config.pick_mode(picked);
                    self.config.save();
                    if self.config.ultracode {
                        (self.notice_ok, self.notice, menu.closing) = (true, Some(ULTRA_WARN.into()), true);
                    }
                }
                None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, speed)) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                self.speed = Some(menu);
            }
        }
        action = self.role_menu(ui, role).or(action);
        if let Some(mut menu) = self.more.take() {
            let more = self.more_items(tasks);
            menu.badge = more.iter().position(|m| m.1 == GROUPS[MANAGE].id).filter(|_| tasks > 0).map(|k| (k, rolled));
            menu.pins = more.iter().map(|m| (!m.1.is_empty()).then(|| self.config.bar_pins.iter().any(|p| pins_row(p, m.1)))).collect();
            let (items, ids): (Vec<String>, Vec<&str>) = more.into_iter().unzip();
            let picked = ui.menu(&mut menu, at, true, ui.px(160.0), &items);
            if let Some(i) = menu.pin {
                let had = self.config.bar_pins.len();
                self.config.bar_pins.retain(|p| !pins_row(p, ids[i]));
                if self.config.bar_pins.len() == had {
                    self.config.bar_pins.push(ids[i].into());
                }
                self.config.save();
            }
            match picked {
                Some(picked) => {
                    menu.closing = true;
                    action = self.more_run(ui, ids[picked], target).or(action);
                }
                None if !menu.closing && (ui.key(NamedKey::Escape) || strayed(ui, &menu, at)) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                self.more = Some(menu);
            }
        }
        action
    }

    fn notices(&mut self, ui: &mut Ui) -> Option<Action> {
        let (size, lift) = (ui.px(13.0), self.field.map_or(ui.floor, |f| f.0.y));
        if self.notice.as_ref().is_some_and(|n| *n != self.notice_at.0) {
            self.notice_at = (self.notice.clone().unwrap_or_default(), ui.time);
        }
        let age = ui.time - self.notice_at.1;
        let mut action = None;
        if age > NOTICE_SECS + NOTICE_FADE {
            (self.notice, self.notice_ok, self.notice_at.0, self.undo) = (None, false, String::new(), None);
        }
        if let Some(notice) = self.notice.clone() {
            let fade = 1.0 - ((age - NOTICE_SECS) / NOTICE_FADE).clamp(0.0, 1.0);
            let warn = [ULTRA_WARN, AUTO_ULTRA].contains(&notice.as_str());
            let (icon, tone) = if warn { (MAX_WARNING, super::AMBER) } else if self.notice_ok { (inspect::status_icon(crate::agents::Status::Done), TEXT) } else { (CROSS, RED) };
            let loading = self.notice_ok && notice.ends_with('…');
            let iw = if loading { ui.px(22.0) } else { ui.measure(icon, size, Font::Icon) + ui.px(8.0) };
            let undo = self.undo.as_ref().is_some_and(|u| u.0 == notice);
            let uw = if undo { ui.measure("Undo", size, Font::Label) + ui.px(16.0) } else { 0.0 };
            let w = ui.measure(&notice, size, Font::Text) + iw;
            let at = Rect::new(((self.span - w - uw) * 0.5).round(), lift - ui.px(28.0), w, (size * LINE).round());
            let a = |c: [u8; 4]| [c[0], c[1], c[2], (c[3] as f32 * fade) as u8];
            if ui.flat > 0.0 {
                let pill = Rect::new(at.x - ui.px(S12), at.y - ui.px(4.0), w + uw + ui.px(S24), at.h + ui.px(8.0));
                ui.popup(pill, ui.px(ROUND_TIP), fade * ui.flat);
                ui.occlude(pill);
            }
            if loading {
                let solid = ui.alpha;
                ui.alpha *= fade;
                ui.row_orb(at, None);
                ui.alpha = solid;
            } else {
                ui.text(icon, Vec2::new(at.x, at.y + ui.px(2.0)), size, a(tone), Font::Icon, None);
            }
            ui.text(&notice, Vec2::new(at.x + iw, at.y), size, a(if self.notice_ok { TEXT } else { RED }), Font::Text, None);
            ui.describe("notice", Role::Alert, notice.clone(), at);
            if undo {
                let r = Rect::new(at.x + w + ui.px(4.0), at.y - ui.px(2.0), uw, at.h + ui.px(4.0));
                ui.hits.push(r);
                ui.fill(r, ui.px(ROUND), veil(super::KEY, super::KEY[3] * fade));
                let clicked = ui.button(r);
                ui.text_in("Undo", Rect { x: r.x + ui.px(8.0), ..r }, size, a(TEXT), Font::Label, None);
                ui.describe("undo", Role::Button, format!("Undo: {notice}, Ctrl+Z"), r);
                ui.hint(r, "Undo (Ctrl+Z)");
                if clicked {
                    action = self.take_back(ui);
                }
            }
        }
        if let Some(offer) = self.resume_offer.clone() {
            let row = (size * LINE).round();
            let buttons = [("Resume", "resume-chats", "Enter"), ("Dismiss", "dismiss-resume", "Esc")];
            let widths = buttons.map(|b| ui.measure(b.0, size, Font::Label) + ui.px(16.0));
            let w = ui.measure(&offer, size, Font::Text);
            let at = Rect::new(((self.span - w - widths.iter().sum::<f32>() - ui.px(4.0)) * 0.5).round(), lift - ui.px(28.0) - if self.notice.is_some() { row + ui.px(S12) } else { 0.0 }, w, row);
            if ui.flat > 0.0 {
                let pill = Rect::new(at.x - ui.px(S12), at.y - ui.px(4.0), w + widths.iter().sum::<f32>() + ui.px(S24 + S4), at.h + ui.px(8.0));
                ui.popup(pill, ui.px(ROUND_TIP), ui.flat);
                ui.occlude(pill);
            }
            ui.text(&offer, Vec2::new(at.x, at.y), size, TEXT, Font::Text, None);
            ui.describe("resume-offer", Role::Alert, offer.clone(), at);
            let mut x = at.x + w + ui.px(4.0);
            for ((label, key, keys), bw) in buttons.into_iter().zip(widths) {
                let r = Rect::new(x, at.y - ui.px(2.0), bw, at.h + ui.px(4.0));
                ui.hits.push(r);
                let clicked = ui.button(r);
                ui.text_in(label, Rect { x: r.x + ui.px(8.0), ..r }, size, if key == "resume-chats" { TEXT } else { DIM }, Font::Label, None);
                let tip = if key == "resume-chats" { format!("Start the interrupted chats again where they were ({keys})") } else { format!("Leave them stopped ({keys})") };
                ui.describe(key, Role::Button, format!("{label}: {tip}"), r);
                ui.hint(r, &tip);
                if clicked {
                    action = Some(Action::Interrupted(key == "resume-chats"));
                }
                x += bw;
            }
        }
        action
    }

    fn bar(&mut self, ui: &mut Ui, (usage, limits): (Option<Usage>, &BTreeMap<String, Limits>), now: u64, (target, ran, mute): (Option<&Agent>, Option<(String, String)>, bool), signed_out: bool, tasks: usize, needs: &[(String, String)]) -> Option<Action> {
        let (size, h, pad, gap) = (ui.px(13.0), ui.px(ROW_HEAD), ui.px(S8), ui.px(S4));
        let usage = usage.map(|mut u| {
            (u.five_hour.used, u.seven_day.used) = (ui.count("ring:5h", u.five_hour.used), ui.count("ring:7d", u.seven_day.used));
            u.fable = u.fable.map(|f| Window { used: ui.count("ring:fable", f.used), ..f });
            u
        });
        let mut limits = limits.clone();
        for (id, windows) in limits.iter_mut() {
            windows.iter_mut().for_each(|w| w.1.used = ui.count(&format!("ring:{id}:{}", w.0), w.1.used));
        }
        let limits = &limits;
        let sets = ring_sets(&self.config.providers, usage, limits, now);
        let cycle = self.config.usage_rings == "cycle" && sets.len() > 1;
        let shown = sets.iter().position(|s| s.0 == self.config.rings_shown).unwrap_or(0);
        let drawn = if cycle { &sets[shown..=shown] } else { &sets[..] };
        let next = cycle.then(|| next_ring(&sets, shown));
        if !drawn.iter().any(|s| s.0 == self.usage_at) {
            self.usage_at = drawn[0].0;
        }
        let folder = target.map(|a| Some(a.home.clone())).unwrap_or(self.config.folder.clone());
        let folder = folder.as_deref().and_then(crate::config::folder_name);
        let current = |what: Pick| {
            let id = self.setting(what, target);
            let shown = match what {
                _ if id.is_empty() => "–".to_string(),
                Pick::Model => model_label(&id),
                _ => label(what.choices(), &id),
            };
            let base = id.trim_end_matches("[1m]");
            (what, shown, what.choices().iter().position(|c| c.1 == base).unwrap_or(0))
        };
        let whose = if target.is_some() { "of this agent" } else { "for new agents" };
        let locked = if target.is_some() { DIM } else { TEXT };
        let segments = [(Pick::Folder, folder.unwrap_or("none".into()), 0), current(Pick::Model), current(Pick::Effort), current(Pick::Mode)];
        let icon = ui.measure(FOLDER_ICON, size, Font::Icon) + ui.px(S8);
        let gear_w = ui.measure(GEAR, size, Font::Icon) + pad * 2.0;
        let update = update_offer();
        let marks: Vec<f32> = drawn.iter().map(|s| if sets.len() > 1 && s.0 != "claude" && self.config.usage_letters { ui.px(9.0) } else { 0.0 }).collect();
        let extras = (2 + drawn.len() + update.is_some() as usize + signed_out as usize) as f32 * (gear_w + gap) + marks.iter().sum::<f32>();
        let texts: Vec<f32> = segments.iter().map(|s| ui.measure(&s.1, size, Font::Label)).collect();
        let seat = self.console() && self.pane.as_ref().is_some_and(|id| id != FRESH && self.berths.contains_key(id));
        let pane = seat && self.veil < 0.5;
        self.compose &= pane;
        let tail = gear_w + if mute { gap } else { ui.px(38.0) };
        let tail_t = bezier(EASE, ui.transition("bar:compose", pane, BASE));
        let k = bezier(EASE, ui.transition("bar:field", pane && self.compose, BASE));
        let room = ui.size.x - ui.px(36.0) - (texts.iter().sum::<f32>() + icon + pad * 8.0 + gear_w * 2.0 + gap * (segments.len() + 3) as f32) - if pane { tail } else { 0.0 };
        let count = (ui.count("bar:needs", needs.len() as f64).round() as usize).to_string();
        let pill_w = ui.measure(NEEDS, size, Font::Icon) + ui.measure(&count, size, Font::Label) + ui.px(S8) + pad * 2.0;
        let pill_w = if !needs.is_empty() && extras + pill_w + gap <= room { pill_w } else { 0.0 };
        let extras = extras + if pill_w > 0.0 { pill_w + gap } else { 0.0 };
        let (step, least) = (gear_w + gap, ui.px(56.0));
        let spare = room - extras + texts[..2].iter().map(|w| (w - least).max(0.0)).sum::<f32>();
        let mut pins: Vec<(String, &'static str)> = if self.config.bar_pins.is_empty() && self.bar_slots.is_empty() { Vec::new() } else { self.more_items(tasks).into_iter().chain(self.tab_items(tasks)).collect() };
        let mut drawn_pins = pins.clone();
        pins.retain(|m| self.config.bar_pins.iter().any(|p| p == m.1));
        pins.sort_by_key(|m| self.config.bar_pins.iter().position(|p| p == m.1));
        pins.truncate((spare / step).max(0.0) as usize);
        let dt = ui.motion_dt();
        let fresh = self.bar_w[4].get() == 0.0;
        for (_, id) in &pins {
            if !self.bar_slots.iter().any(|s| s.0 == *id) {
                self.bar_slots.push((id, Glide::new(fresh as u8 as f32)));
            }
        }
        self.bar_slots.retain_mut(|(id, g)| g.toward(pins.iter().any(|p| p.1 == *id) as u8 as f32, dt) > 0.0 || pins.iter().any(|p| p.1 == *id));
        if self.bar_slots.len() == pins.len() {
            self.bar_slots.sort_by_key(|s| pins.iter().position(|p| p.1 == s.0));
        }
        drawn_pins.retain(|m| self.bar_slots.iter().any(|s| s.0 == m.1));
        drawn_pins.sort_by_key(|m| self.bar_slots.iter().position(|s| s.0 == m.1));
        let slots: f32 = self.bar_slots.iter().map(|s| s.1.get() * step).sum();
        let settled = extras;
        let extras = extras + pins.len() as f32 * step;
        let small = ui.px(12.0);
        let numbers: Vec<Option<RingNumber>> = drawn
            .iter()
            .map(|s| {
                let pct = (s.2.iter().map(|w| w.used).fold(0.0, f64::max) * 100.0).round();
                (self.config.usage_numbers && pct > 60.0).then(|| {
                    let text = format!("{pct:.0}%");
                    let w = ui.measure(&text, small, Font::Label) + ui.px(4.0);
                    (text, usage_color(pct / 100.0), w)
                })
            })
            .collect();
        let numbers: Vec<Option<RingNumber>> = if extras + numbers.iter().flatten().map(|n| n.2).sum::<f32>() <= room { numbers } else { vec![None; drawn.len()] };
        let settled = settled + numbers.iter().flatten().map(|n| n.2).sum::<f32>();
        let extras = extras + numbers.iter().flatten().map(|n| n.2).sum::<f32>();
        let over = extras - room;
        let cap = shrink(texts[0], texts[1], over);
        let shown: Vec<String> = segments.iter().enumerate().map(|(i, s)| if i < 2 && over > 0.0 { ui.fit(&s.1, size, Font::Label, cap) } else { s.1.clone() }).collect();
        let widths: Vec<f32> = segments
            .iter()
            .zip(&shown)
            .map(|((pick, _, _), text)| ui.measure(text, size, Font::Label) + pad * 2.0 + if *pick == Pick::Folder { icon } else { 0.0 })
            .collect();
        let glide = |g: &mut Glide, to: f32| {
            if g.get() == 0.0 {
                *g = Glide::new(to);
            }
            g.toward(to, dt).round()
        };
        let widths: Vec<f32> = widths.into_iter().zip(&mut self.bar_w).map(|(w, g)| glide(g, w)).collect();
        let extra = glide(&mut self.bar_w[4], settled) + slots.round();
        let total = widths.iter().sum::<f32>() + gear_w * 2.0 + extra + gap * (segments.len() + 3) as f32 + (tail * tail_t).round();
        self.bar_total = total;
        let bar = Rect::new(((self.span - total) * 0.5).min(ui.size.x - total - ui.px(8.0)).max(ui.px(8.0)).round(), ui.size.y - h - ui.px(S16), total, h);
        ui.floor = bar.y;
        let tall = self.field_h.max(h);
        let goal = self.main.filter(|_| seat || tail_t > 0.0).map(|m| {
            let [x, w] = self.lane.unwrap_or([m.x, m.w]);
            let wide = w.min(ui.px(inspect::READING + (S24 - CARD_GLASS) * 2.0));
            Rect::new((x + (w - wide) * 0.5).round(), bar.y + h - tall, wide, tall)
        });
        let shape = goal.map_or(bar, |to| {
            let r = bar.toward(&to, k);
            Rect::new(r.x.round(), r.y.round(), r.w.round(), r.h.round())
        });
        self.field = goal.map(|to| (shape, to, k));
        ui.lens(shape, h * 0.5, 1.0);
        if ui.flat > 0.0 {
            let [r, g, b] = super::TILE;
            ui.fill(shape, h * 0.5, [r, g, b, ui.flat]);
            ui.outline(shape, h * 0.5, veil(super::PILL_EDGE, ui.flat));
        }
        let mut action = None;
        self.bar_mark = ui.access.len();
        let bar = Rect { x: bar.x - (ui.px(16.0) * k).round(), ..bar };
        ui.alpha *= (1.0 - k) * (1.0 - k);
        if k > 0.5 {
            ui.input.cursor = None;
        }
        if tail_t > 0.0 {
            let spot = Rect::new(bar.x + bar.w - tail, bar.y + gap, gear_w, h - gap * 2.0);
            let faded = ui.alpha;
            ui.alpha *= tail_t;
            let draft = self.panels.iter().any(|p| p.spot().is_some() && p.spot() == self.pane.as_deref() && !(ui.inputs[p.input].text().is_empty() && p.images.is_empty()));
            if ui.round_button(spot, spot.h * 0.5) && pane {
                self.compose = true;
                if let Some(i) = self.panels.iter().position(|p| p.spot().is_some() && p.spot() == self.pane.as_deref()) {
                    let top = self.panels.remove(i);
                    self.panels.push(top);
                    self.open = true;
                }
            }
            ui.press_icon("bar:compose", spot, COMPOSE, size, if draft { TEXT } else { DIM });
            if draft {
                ui.text(DOT, Vec2::new(spot.x + spot.w - ui.px(13.0), spot.y + ui.px(5.0)), ui.px(7.0), super::AMBER, Font::Icon, None);
            }
            let tip = if draft { "Message this chat: your draft is kept. Click, or just type" } else { "Message this chat: click, or just start typing" };
            ui.hint(spot, tip);
            ui.describe("compose", Role::Button, tip, spot);
            ui.alpha = faded;
        }
        let list = Rect::new(bar.x + gap, bar.y + gap, gear_w, h - gap * 2.0);
        let round = list.h * 0.5;
        let gear_clicked = ui.round_button(list, round);
        ui.press_icon("bar:settings", list, GEAR, size, if self.shows("settings") { TEXT } else { DIM });
        let tip = format!("Settings ({})", self.config.key("settings"));
        ui.hint(list, &tip);
        ui.describe("settings", Role::Button, tip, list);
        let rings = Rect { x: list.x + gear_w + gap, w: drawn.len() as f32 * (gear_w + gap) - gap + marks.iter().sum::<f32>() + numbers.iter().flatten().map(|n| n.2).sum::<f32>(), ..list };
        let (mut x, mut spots) = (rings.x, Vec::new());
        for (k, (set, mark)) in drawn.iter().zip(&marks).enumerate() {
            let at = Rect { x, w: gear_w + mark + numbers[k].as_ref().map_or(0.0, |n| n.2), ..rings };
            if ui.hovered(at) && !self.usage_open {
                self.usage_at = set.0;
            }
            if ui.round_button(at, round) {
                self.ring_click(set.0, next, ui.input.mods.shift_key());
            }
            spots.push(at.x);
            let squeeze = ui.squeeze(&format!("bar:ring:{}", set.0), at);
            usage_rings(ui, set, (k == 0, *mark, cycle, squeeze), numbers[k].as_ref(), at);
            x += at.w + gap;
        }
        let mut segs = [Rect::default(); 4];
        for (i, (((kind, text, index), w), fitted)) in segments.into_iter().zip(widths).zip(shown).enumerate() {
            let seg = Rect::new(x, bar.y + gap, w, h - gap * 2.0);
            let mut tx = seg.x + pad;
            let name = ["Folder", "Model", "Effort", "Permission mode"][i];
            segs[i] = seg;
            ui.describe(format!("bar:{i}"), Role::Button, format!("{name} {whose}: {text}"), seg);
            let fixed = target.is_some() && kind == Pick::Folder;
            if !fixed && ui.round_button(seg, round) {
                match &mut self.pick {
                    Some(p) if p.0 == kind => p.2.closing = !p.2.closing,
                    _ => {
                        if kind == Pick::Model {
                            crate::local::refresh();
                        }
                        self.pick = Some((kind, seg, Menu { sel: kind.row(index), ..Menu::default() }));
                    }
                }
            }
            let hotkey = match kind {
                Pick::Folder if fixed => String::new(),
                Pick::Folder => format!(" ({})", self.config.key("folder")),
                Pick::Model => format!(" ({})", self.config.key("model")),
                Pick::Effort => format!(" ({})", self.config.key("effort")),
                Pick::Mode => format!(" ({})", self.config.key("mode")),
            };
            if !self.pick.as_ref().is_some_and(|p| p.0 == kind && !p.2.closing) {
                let full = if fitted == text { String::new() } else { format!(": {text}") };
                ui.hint(seg, &format!("{name} {whose}{hotkey}{full}"));
            }
            if kind == Pick::Folder {
                ui.text_in(FOLDER_ICON, Rect { x: tx, ..seg }, size, DIM, Font::Icon, None);
                tx += icon;
            }
            ui.text_in(&fitted, Rect { x: tx, ..seg }, size, if kind == Pick::Folder { locked } else { TEXT }, Font::Label, Some(Rect { w: seg.w - pad, ..seg }));
            x += w + gap;
        }
        let speed = Rect::new(x, bar.y + gap, gear_w, h - gap * 2.0);
        let speed_clicked = ui.round_button(speed, round);
        let ran = ran.filter(|_| self.speed.is_none());
        let picked = ran.as_ref().map_or_else(|| self.config.mode_on(), |m| WORK_MODES.iter().position(|w| w.1 == m.0));
        let last = WORK_MODES.iter().position(|m| m.1 == self.config.last_mode);
        let (on, lit) = (picked.map(|i| WORK_MODES[i].1), picked.is_some());
        let [_, r, g, b] = crate::scene::live::model_rgb(&ran.as_ref().map_or_else(|| self.setting(Pick::Model, target), |m| m.1.clone())).to_be_bytes();
        let tone = if lit { [r, g, b, 255] } else if self.speed.is_some() { TEXT } else { DIM };
        ui.press_icon("bar:speed", speed, picked.or(last).map_or(BOLT, |i| MODE_ICONS[i]), size, tone);
        let tip = match (&ran, on) {
            (Some(_), Some(crate::modes::ULTRACODE)) => "This chat is in ultracode. Click to turn it off, or to pick a mode for new agents".to_string(),
            (Some(_), Some(on)) => format!("This chat is in {on} mode. Click to pick one for new agents"),
            (Some(_), None) => "This chat is in no mode. Click to pick one for new agents".to_string(),
            (None, Some(on)) => format!("New agents start in {on} mode"),
            (None, None) => "Fast, persistent, eco, feather or ultracode mode for new agents: all off".to_string(),
        };
        if self.speed.is_none() {
            ui.hint(speed, &tip);
        }
        ui.describe("speed", Role::Button, tip, speed);
        let role = Rect { x: speed.x + gear_w + gap, ..speed };
        let role_clicked = self.role_button(ui, role, (size, round), target);
        let mut stops: Vec<(String, Rect)> = [("settings", list), ("usage:rings", rings), ("bar:0", segs[0]), ("bar:1", segs[1]), ("bar:2", segs[2]), ("bar:3", segs[3]), ("speed", speed), ("role", role)].map(|s| (s.0.to_string(), s.1)).into();
        let mut at = Rect { x: role.x + gear_w + gap, ..role };
        let rolled = ui.count("bar:tasks", tasks as f64).round() as usize;
        let badge = |ui: &mut Ui, icon: &str, at: Rect| {
            let spot = Vec2::new(at.x + pad + ui.measure(icon, size, Font::Icon) - ui.px(5.0), at.y + ui.px(3.0));
            ui.count_badge(rolled, spot);
        };
        let mut pinned = None;
        let faded = ui.alpha;
        for (text, id) in &drawn_pins {
            let t = self.bar_slots.iter().find(|s| s.0 == *id).map_or(1.0, |s| s.1.get());
            let spot = Rect { w: gear_w * t, ..at };
            at.x += step * t;
            ui.alpha = faded * t * t;
            let (name, about) = text.split_once('\t').unwrap_or((text, ""));
            let (icon, name) = name.split_once(' ').unwrap_or((name, ""));
            let (key, busy) = (format!("pinned:{id}"), counts_tasks(id) && tasks > 0);
            let live = pins.iter().any(|p| p.1 == *id);
            if live && ui.round_button(spot, spot.w.min(spot.h) * 0.5) {
                pinned = Some(*id);
            }
            ui.press_icon(&format!("bar:{key}"), spot, icon, size, if busy || self.shows(id) { TEXT } else { DIM });
            if busy {
                badge(ui, icon, spot);
            }
            if live {
                ui.hint(spot, &format!("{name}\n{about}"));
                ui.describe(key.clone(), Role::Button, format!("{name}, {about}"), spot);
                stops.push((key, spot));
            }
        }
        ui.alpha = faded;
        at.x = at.x.round();
        let pill = Rect { x: at.x + gear_w + gap, w: pill_w, ..at };
        let more_clicked = ui.round_button(at, round);
        let tasks = if pins.iter().any(|p| counts_tasks(p.1)) { 0 } else { tasks };
        let open = self.more.as_ref().is_some_and(|m| !m.closing);
        ui.press_icon("bar:more", at, MENU, size, if tasks > 0 || open { TEXT } else { DIM });
        if tasks > 0 {
            badge(ui, MENU, at);
        }
        let tip = match tasks {
            0 => "More: session list, library, setup, manage, code, dashboard, usage history, system, release notes, updates, feedback, bug reports and about".to_string(),
            n => format!("More ({} running)", inspect::plural(n, "background task")),
        };
        if !open {
            ui.hint(at, &tip);
        }
        ui.describe("more", Role::Button, tip, at);
        let mut jump = false;
        if pill_w > 0.0 {
            ui.alpha = faded * ((bar.x + bar.w - pill.x) / (pill_w + gap)).clamp(0.0, 1.0);
            jump = ui.round_button(pill, round);
            let icon_w = ui.measure(NEEDS, size, Font::Icon);
            ui.text_in(NEEDS, Rect { x: pill.x + pad, ..pill }, size, TEXT, Font::Icon, None);
            ui.text_in(&count, Rect { x: pill.x + pad + icon_w + ui.px(S8), ..pill }, size, TEXT, Font::Label, None);
            let key = self.config.key("needs");
            let list = needs.iter().take(8).map(|n| n.1.as_str()).collect::<Vec<_>>().join("\n");
            let rest = if needs.len() > 8 { format!("\nand {} more", needs.len() - 8) } else { String::new() };
            ui.hint(pill, &format!("{} need you ({key}, or click, opens the next)\n{list}{rest}", inspect::plural(needs.len(), "agent")));
            ui.alpha = faded;
            ui.describe("needs", Role::Button, format!("Needs you: {}, {key} opens the next", needs.iter().map(|n| n.1.as_str()).collect::<Vec<_>>().join(", ")), pill);
        }
        let over = ui.hovered(rings);
        self.usage_quiet = over && !cycle && (self.usage_quiet || ui.input.pressed);
        let rested = ui.transition("usage:hover", over && !self.usage_quiet, super::HINT_DELAY) >= 1.0;
        let showing = self.usage_open || rested;
        let open = ui.transition("usage", showing, if showing { BASE } else { FAST });
        if open > 0.0 {
            let own = drawn.iter().position(|s| s.0 == self.usage_at).unwrap_or(0);
            let (text, pad) = ([drawn[own].3.as_str()].into_iter().chain(cycle.then_some(CYCLE_TIP)).collect::<Vec<_>>().join("\n"), ui.px(12.0));
            let extent = ui.columns(&text, None, size, None);
            let (w, full) = (extent.x + pad * 2.0, extent.y + pad * 2.0);
            let h = (full * bezier(EASE, open)).round();
            let top = rings.y - ui.px(8.0) - full;
            let r = Rect::new(spots[own].min(ui.size.x - w - pad), top + full - h, w, h);
            if h >= 2.0 {
                self.usage_card = Some((r, text.clone(), Vec2::new(r.x + pad, top + pad), open));
            }
            if showing {
                ui.describe("usage-details", Role::Dialog, spoken(&text), r);
            }
            if self.usage_open {
                if ui.key(NamedKey::Escape) || (ui.input.pressed && !ui.input.cursor.is_some_and(|c| r.contains(c) || rings.contains(c))) {
                    self.usage_open = false;
                }
            }
        }
        stops.push(("more".into(), at));
        if pill_w > 0.0 {
            stops.push(("needs".into(), pill));
        }
        let keyed = self.bar_keys(ui, stops, target);
        let keyed = keyed.as_deref();
        if gear_clicked || keyed == Some("settings") {
            self.toggle_settings(ui);
        }
        if let Some(id) = pinned.or_else(|| pins.iter().map(|p| p.1).find(|id| keyed.and_then(|k| k.strip_prefix("pinned:")) == Some(id))) {
            action = self.more_run(ui, id, target).or(action);
        }
        match keyed {
            Some("usage:rings") => {
                let after = drawn.iter().position(|s| s.0 == self.usage_at).filter(|_| self.usage_open).map_or(0, |k| k + 1);
                self.ring_click(drawn.get(after).map_or(self.usage_at, |s| s.0), next, ui.input.mods.shift_key());
            }
            _ => {}
        }
        if speed_clicked || keyed == Some("speed") {
            match &mut self.speed {
                Some(m) => m.closing = !m.closing,
                None => self.speed = Some(Menu { tips: true, ..Menu::default() }),
            }
        }
        if role_clicked || keyed == Some("role") {
            self.role_flip();
        }
        if jump || keyed == Some("needs") {
            self.next_needing(ui, needs);
        }
        if more_clicked || keyed == Some("more") {
            match &mut self.more {
                Some(m) => m.closing = !m.closing,
                None => self.more = Some(Menu { right: true, tips: true, rows: 14, ..Menu::default() }),
            }
        }
        self.bar_at = (speed, role, at, rolled);
        at.x += gear_w + gap;
        if pill_w > 0.0 {
            at.x += pill_w + gap;
        }
        let fits = |at: Rect| at.x + gear_w <= bar.x + bar.w - (tail * tail_t).round();
        if signed_out && fits(at) {
            if ui.round_button(at, round) {
                action = Some(Action::Slash(None, "login".into(), String::new()));
            }
            ui.press_icon("bar:login", at, LOGIN, size, super::AMBER);
            let tip = "Signed out of Claude: sign in again";
            ui.hint(at, tip);
            ui.describe("login", Role::Button, tip, at);
            at.x += gear_w + gap;
        }
        let Some((version, downloading)) = update.filter(|_| fits(at)) else { return action };
        let clicked = !downloading && ui.round_button(at, round);
        let squeeze = if downloading { 1.0 } else { ui.squeeze("bar:update", at) };
        ui.morph("update", (EXPORT, TEXT), (inspect::status_icon(crate::agents::Status::Working), DIM), downloading, at, size * squeeze);
        let tip = if downloading { format!("Downloading Nova v{version}…") } else { format!("Install Nova v{version}") };
        ui.hint(at, &tip);
        ui.describe("update", Role::Button, tip, at);
        clicked.then_some(Action::Tray(TrayEvent::Update)).or(action)
    }

    fn panel(&mut self, ui: &mut Ui, v: &View, p: &mut Panel, focused: bool) -> Option<Action> {
        let (size, small, pad) = (ui.px(13.0), ui.px(13.0), ui.px(S24) - ui.px(CARD_GLASS).round());
        let line = (size * LINE).round();
        let agent = p.aim.as_deref().and_then(|id| v.store.get(id));
        let send = std::mem::take(&mut p.send);
        let mut sending = focused && send.w > 0.0 && ui.clicked(send);
        let base_y = (ui.size.y * 0.58).round();
        let plain = Vec2::new(ui.px(640.0).min(ui.size.x - ui.px(48.0)), ui.px(240.0).min(base_y - ui.px(150.0)).max(0.0));
        let least = plain.min(Vec2::new(ui.px(360.0), ui.px(80.0)));
        let g = ui.px(CARD_GLASS).round();
        let (top, floor) = (ui.px(super::CAPTION + 12.0) + g, ui.size.y - ui.px(88.0) - g);
        let most = Vec2::new(ui.size.x - ui.px(48.0), if p.card() { floor - top - ui.px(52.0) } else { ui.size.y - ui.px(270.0) }).max(plain);
        let motion = ui.motion_dt();
        let shown = agent.is_some_and(|a| self.previews.shows(&a.id)) && p.expanded;
        p.aside_t = if p.open_t == 0.0 { shown as u8 as f32 } else { (p.aside_t + (if shown { motion } else { -motion }) / SLOW).clamp(0.0, 1.0) };
        let side_room = Vec2::from(SIDE_ROOM.map(|r| ui.px(r)));
        let room = side_room * bezier(EASE, p.aside_t);
        let fit_in = move |grow: Vec2, room: Vec2| {
            let s = (plain + grow + room).max(least).min(most);
            Vec2::new((s.x * 0.5).round() * 2.0, s.y.round())
        };
        let fit = move |grow: Vec2| fit_in(grow, room);
        let (head, tabs, ask) = (ui.px(ROW_HEAD), ui.px(ROW_LIST + S8), ui.px(48.0));
        let tab_row = if p.aim.is_some() && self.console() { tabs } else { 0.0 };
        let r = p.rect;
        let zoom = self.zoom.as_ref().filter(|z| p.aim.as_deref() == Some(z.id.as_str())).map_or(0.0, |_| bezier(EASE, self.zoom_t));
        let free = (agent.is_some() || p.card()) && !p.closing && p.grab.is_none() && zoom == 0.0 && p.dock_t == 0.0;
        let near = ui.input.cursor.filter(|c| free && r.contains(*c)).map_or(Vec2::ZERO, |c| edge_at(ui, r, c));
        match (p.resize, ui.input.cursor) {
            (Some((dir, from, grow, _)), Some(c)) if ui.input.down => {
                let mut to = grow + dir * (c - from);
                if dir.y != 0.0 && to.y == 0.0 {
                    to.y = 0.1;
                }
                p.expanded |= dir.y != 0.0 && to.y > grow.y + ui.px(4.0);
                p.grow = if p.expanded { to } else { Vec2::new(to.x, p.grow.y) };
            }
            (Some(_), _) if !ui.input.down => {
                p.resize = None;
                if let Some(id) = &p.aim {
                    self.sessions.keep_chat_size(id, p.grow);
                }
            }
            (None, Some(c)) if ui.input.pressed && near != Vec2::ZERO => {
                let held = fit(p.grow);
                let list = if !p.expanded { -tab_row } else if p.grow.y == 0.0 || p.card() { p.list_h.max(least.y) } else { held.y };
                let from = Vec2::new(held.x - plain.x - room.x, if near.y == 0.0 { p.grow.y } else { list - plain.y - room.y });
                p.resize = Some((near, c, from, p.offset - Vec2::new(near.x * 0.5, near.y.max(0.0)) * Vec2::new(r.w - g * 2.0, r.h - g * 2.0)));
            }
            _ => {}
        }
        let pull = p.resize.map_or(near, |r| r.0);
        if pull != Vec2::ZERO {
            self.resize = pull;
        }
        let fitted = fit(p.grow);
        let (w, list) = (fitted.x, fitted.y);
        let greets = self.main.filter(|_| agent.is_none() && !p.card() && !p.slotted && ui.flat > 0.0);
        let w = greets.filter(|_| ui.flat >= 1.0).map_or(w, |m| w.min(m.w - ui.px(48.0)));
        let unable = agent.filter(|a| a.parent.is_some()).and_then(|a| crate::agents::relay::able(v.store, a).err());
        let blocked = unable.as_deref().or(agent.and_then(|a| a.cloud.as_ref().map(|_| "A cloud session: teleport it from ⋯ to chat here")));
        let sub = agent.filter(|a| a.parent.is_some() && blocked.is_none());
        let waits = agent.is_some_and(|a| a.parent.is_none() && !(v.live)(&a.id) && a.source == Source::External && a.busy());
        let resumes = blocked.is_none() && sub.is_none() && !waits && agent.is_some_and(|a| !(v.live)(&a.id));
        let lines = if blocked.is_some() { 1 } else { ui.inputs[p.input].lines().min(PROMPT_LINES) };
        let found = match p.spot() {
            Some(id) if !p.card() => self.berths.get(id).copied(),
            None if p.side() => self.side_cell(p.kind()).or(self.column.filter(|_| self.stack.is_empty())).map(|cell| Berth { cell, slot: None, rest: cell.w }),
            _ => None,
        };
        if found.is_some() || !p.closing {
            p.berth = found;
        }
        let berth = p.berth;
        p.dock_t = (p.dock_t + (if berth.is_some() && self.console() { motion } else { -motion }) / SLOW).clamp(0.0, 1.0);
        let dock = if berth.is_some() { bezier(EASE, p.dock_t) } else { 0.0 };
        p.expanded |= dock > 0.0;
        let field = self.field.filter(|_| berth.is_some_and(|b| b.slot.is_some()));
        let dip = if field.is_some() { ui.px(4.0) * dock } else { 0.0 };
        let heir = berth.filter(|_| p.closing && self.console()).and_then(|b| {
            let takes = |q: &&Panel| !q.closing && if p.side() { q.side() && q.open_t < 1.0 && self.side_cell(q.kind()).is_some_and(|c| (c.x, c.y) == (b.cell.x, b.cell.y)) } else { q.spot().and_then(|id| self.berths.get(id)).is_some_and(|c| c.cell.x == b.cell.x && c.cell.y == b.cell.y) };
            self.panels.iter().find(takes).map(|q| q.open_t)
        });
        match heir {
            Some(n) => p.open_t = p.open_t.min(1.0 - n * n * n),
            None => ease(&mut p.open_t, if p.closing { 0.0 } else { 1.0 }, if p.closing { 33.0 } else { 14.0 }, motion),
        }
        p.expand_t = (p.expand_t + (if p.expanded { motion } else { -motion }) / SLOW).clamp(0.0, 1.0);
        let merged = agent.is_some() && self.config.tools_in_messages;
        if merged && p.tab == 1 {
            p.tab = 0;
        }
        let place = |tab: usize| tab - (merged && tab > 1) as usize - (tab > PREVIEW_TAB) as usize;
        let goal = match (&self.zoom, berth) {
            (Some(z), _) if zoom > 0.0 && !z.leaving => ui.size.x - ui.px(24.0) - g * 2.0,
            (_, Some(b)) if self.console() => b.rest - g * 2.0,
            _ if agent.is_some() => fit_in(p.grow, if shown { side_room } else { Vec2::ZERO }).x,
            _ => w,
        };
        let (side_gap, side_least, share) = (ui.px(SIDE_GAP), ui.px(SIDE_LEAST), self.config.preview_share);
        let solo = goal - pad * 2.0 < side_least * 2.0 + side_gap;
        let split = if solo { 0.0 } else { bezier(EASE, p.aside_t) };
        let page_w = |w: f32| {
            let both = w - pad * 2.0 - side_gap;
            (both * share).min(both - side_least).max(side_least).round()
        };
        let chat_w = |w: f32, split: f32| w - pad * 2.0 - ((page_w(w) + side_gap) * split).round();
        if let Some(a) = agent.filter(|a| self.previews.pages.get(&a.id).is_some_and(|g| g.offered)) {
            let page = self.previews.page(&a.id);
            page.offered = false;
            if !page.open {
                page.chrome.on = Some(chrome_view::Show::Page);
            }
            page.open |= !solo && p.expanded;
        }
        if let Some(a) = agent.filter(|a| v.store.browsing(a)) {
            chrome_view::offer(self.previews.page(&a.id), !solo && p.expanded);
        }
        if let Some(page) = agent.and_then(|a| self.previews.pages.get_mut(&a.id)) {
            super::simulator_view::offer(page, !solo && p.expanded);
        }
        let solo = solo && shown;
        p.tab_pos = p.tab_glide.toward(place(p.tab) as f32, motion);
        let task = agent.and_then(|a| v.store.orchestrated(&a.id)).filter(|_| self.config.shared_memory).cloned();
        let on_task = task.is_some() && p.tab == inspect::CONTEXT_TAB;
        if agent.is_some() && p.tab == 0 && p.scroll.content > 0.0 {
            p.fit_h = p.scroll.content + ui.px(24.0);
        }
        let want = if p.sized() {
            list
        } else if p.card() {
            if p.scroll.content > 0.0 { (p.scroll.content + ui.px(S24)).min(list) } else if p.list_h > 1.0 { p.list_h } else { list }
        } else if agent.is_some() && p.grow.y == 0.0 && p.fit_h > 0.0 && !shown && !on_task {
            p.fit_h.max(least.y).min(list)
        } else {
            list
        };
        if p.open_t < 0.99 || p.resize.is_some() {
            p.list_h = want;
        } else {
            ease(&mut p.list_h, want, 14.0, motion);
        }
        let history = ((tab_row + p.list_h) * bezier(EASE, p.expand_t)).round();
        let folded = agent.is_some() && ui.size.y < ui.px(520.0) && p.comment_on.is_none() && p.editing.is_none();
        let stats = if agent.is_some() && !folded { ui.px(24.0) } else { 0.0 };
        let track = agent.filter(|a| p.tab == 0 && !solo && !folded && !p.card() && !super::timeline::items(a).is_empty()).map_or(0.0, |a| (super::timeline::height(ui) * ui.collapse(&format!("timeline-row:{}", a.id), true)).round());
        let doing = agent.and_then(|a| if self.handoff.as_deref() == Some(a.id.as_str()) { Some("Writing the handoff summary…".to_string()) } else { current_step(a, &self.config.step_text) });
        let now = if doing.is_some() { (ui.px(24.0) * (1.0 - bezier(EASE, p.expand_t))).round() } else { 0.0 };
        let card = agent.and_then(|a| a.pending_permission.as_ref()).filter(|q| ask::is_card(q));
        let stamp = card.map(|q| if q.tool_use.is_empty() { q.request_id.clone() } else { q.tool_use.clone() });
        if let Some(request) = stamp.filter(|s| *s != self.asked.request) {
            self.asked = Asked { request, ..Asked::default() };
            ui.set_input(self.other_input, "");
        }
        let failed = |a: &Agent| a.status == crate::agents::Status::Error && a.pending_permission.is_none() && blocked.is_none();
        let fixes = agent.filter(|a| failed(a)).map_or(Vec::new(), |a| self.fixes(ui, v.store, a, v.now));
        let across = chat_w(if r.w > 0.0 { r.w - g * 2.0 } else { w }, split);
        let ask = match card {
            _ if !fixes.is_empty() => handoff_ui::fix_spots(ui, &fixes, across).2,
            Some(q) => ask::height(ui, q, &self.asked, if shown && !solo { chat_w(goal, 1.0) } else { w - pad * 2.0 }, list) + ui.px(8.0),
            None => agent.and_then(|a| a.pending_permission.as_ref()).map_or(ask, |p| inspect::ask_height(ui, p, ask)),
        };
        let body = if p.card() { history } else { agent.map_or(0.0, |a| history + if a.pending_permission.is_some() || failed(a) { ask } else { 0.0 }) };
        let here = p.aim.clone().unwrap_or_default();
        let chips = if p.card() { Vec::new() } else { draft::chips(&ui.inputs[p.input].text(), &p.pastes) };
        let strip = if p.card() || (chips.is_empty() && p.outside.is_none() && !self.stashes.contains_key(&here) && !self.queued.contains_key(&here)) { 0.0 } else { ui.px(ROW) };
        let thumbs = if p.images.is_empty() { 0.0 } else { ui.px(72.0) } + strip;
        let above = head + now + track + stats + body + thumbs;
        let height = above + if p.card() { ui.px(16.0) } else { lines as f32 * line + pad * 2.0 - dip * 2.0 };
        let home = Vec2::new(((ui.size.x - w) * 0.5).round(), (base_y - above).min(floor - height).max(if p.card() { top } else { f32::MIN }));
        let home = greets.map_or(home, |m| Vec2::new((home.x + (m.x + (m.w - w) * 0.5 - home.x) * ui.flat).round(), home.y));
        let mut at = home;
        if agent.is_some() || p.card() || p.slotted {
            if let Some((dir, _, _, base)) = p.resize {
                p.offset = base + Vec2::new(dir.x * 0.5, dir.y.max(0.0)) * Vec2::new(w, height);
            }
            let grip = Rect { y: r.y, h: p.handle.y + p.handle.h - r.y, ..p.handle };
            match (p.grab, ui.input.cursor) {
                (Some(grab), Some(c)) if ui.input.down => p.offset = c - grab,
                (None, Some(c)) if ui.input.pressed && p.resize.is_none() && grip.contains(c) && !p.ring.contains(c) && zoom == 0.0 && dock == 0.0 => p.grab = Some(c - p.offset),
                (None, Some(c)) if ui.input.pressed && grip.contains(c) && !p.ring.contains(c) && zoom == 0.0 && dock == 1.0 && !p.closing && self.veil < 0.5 && self.berths.len() > 1 => self.lift = p.spot().map(|id| (id.into(), c)),
                (Some(_), _) if !ui.input.down => p.grab = None,
                _ => {}
            }
            let edge = ui.px(12.0) + g;
            at = (home + p.offset).min(Vec2::new(ui.size.x - w - edge, floor - height)).max(Vec2::new(edge, top)).round();
            p.offset = at - home;
        }
        let full = Rect::new(ui.px(12.0) + g, top, ui.size.x - ui.px(24.0) - g * 2.0, floor - top);
        let lower = if agent.is_some() || p.slotted { height - above + thumbs } else { 0.0 };
        p.seat = berth.map(|b| match p.seat {
            Some(s) if self.shift > 0.0 => s.toward(&b.cell, 1.0 - (-18.0 * motion).exp()),
            _ => b.cell,
        });
        let (full, zoom, docked) = match p.seat.filter(|_| dock > 0.0) {
            Some(c) => (Rect::new(c.x + g, c.y + g, c.w - g * 2.0, c.h - g * 2.0 + lower).toward(&full, zoom), dock.max(zoom), dock * (1.0 - zoom)),
            None => (full, zoom, 0.0),
        };
        let extra = (if docked > 0.0 { (full.h - height).max(-history) } else { (full.h - height).min(0.0).max(-history) + (full.h - height).max(0.0) * zoom }).round();
        let (history, above, height) = (history + extra, above + extra, height + extra);
        let w = (w + (full.w - w) * zoom).round();
        let (col, col_goal) = (chat_w(w, split), chat_w(goal, (shown && !solo) as u8 as f32));
        p.text_w = if self.sash.is_some() || self.divide.is_some() {
            (col / ui.px(S24 * 2.0)).floor() * ui.px(S24 * 2.0)
        } else if (col_goal - col).abs() < 1.0 || p.text_w == 0.0 {
            col
        } else {
            p.text_w.min(col_goal)
        };
        let at = (at + (Vec2::new(full.x, full.y) - at) * zoom).round();
        let shared = berth.is_some_and(|b| self.panels.iter().any(|q| !(q.side() && q.open_t >= 1.0) && q.berth.is_some_and(|c| c.cell.x == b.cell.x && c.cell.y == b.cell.y)));
        p.seated |= shared && docked > 0.0;
        let seen = p.open_t * if docked > 0.0 && agent.is_some() { 1.0 - self.veil } else { 1.0 };
        let settle = (1.0 - p.open_t) * (1.0 - ui.flat);
        let rect = Rect::new(at.x, (at.y + ui.px(8.0) * settle).round(), w, height);
        let outer = Rect::new(rect.x - g, rect.y - g, rect.w + g * 2.0, rect.h - (lower * docked).round() + g * 2.0);
        p.rect = outer;
        let typed = height - above;
        let (said, big) = (if p.lead.is_some() { LEAD_GREETING } else { GREETINGS[p.greeting % GREETINGS.len()] }, ui.px(24.0));
        let fit = (rect.w - pad * 2.0) / ui.measure(said, big, Font::Title).max(1.0);
        let big = if p.slotted && fit < 1.0 { (big * fit * 0.98).max(ui.px(16.0)) } else { big };
        let wide = if greets.is_some() || p.slotted { ui.measure(said, big, Font::Title) } else { 0.0 };
        let own = (p.slotted && berth.is_some()).then(|| {
            let (greeting, box_w) = ((big * LINE + ui.px(S24)).round(), (rect.w - pad * 2.0).min(ui.px(inspect::READING)));
            let under = outer.y + head + g;
            let room = outer.y + outer.h - pad - under - thumbs - typed;
            let greeting = if room >= greeting && wide <= box_w { greeting } else { 0.0 };
            let y = under + ((room - greeting) * 0.5).max(0.0).round();
            (y, Rect::new((rect.x + (rect.w - box_w) * 0.5).round(), y + greeting, box_w, thumbs + typed))
        });
        let (input_y, lx, lw) = match own {
            Some((_, b)) => (rect.y + above + (b.y + thumbs - rect.y - above) * docked, rect.x + pad + (b.x - rect.x) * docked, col + (b.w - pad * 2.0 - col) * docked),
            None => match berth.filter(|_| docked > 0.0).map(|b| b.slot.map(|s| field.map_or(s, |f| f.0))) {
            Some(Some(s)) => (rect.y + above + (s.y + s.h - typed - rect.y - above) * docked, rect.x + pad + (s.x - rect.x) * docked, col + (s.w - pad * 2.0 - col) * docked),
            Some(None) => (rect.y + above + (ui.size.y + ui.px(80.0) - rect.y - above) * docked, rect.x + pad, col),
            None => (rect.y + above, rect.x + pad, col),
            },
        };
        let (input_y, lx, lw) = (input_y.round(), lx.round(), lw.round());
        let brow = rect.y + above - thumbs - stats;
        let crown = if docked > 0.0 { field.map_or(input_y - thumbs, |f| f.0.y) } else { brow };
        let (fade, hidden) = field.map_or((1.0, false), |f| (1.0 - (1.0 - f.2 * f.2) * docked, f.2 < 0.5 && docked > 0.5));
        p.low = Rect::default();
        if let Some(Berth { slot: Some(_), .. }) = berth.filter(|_| docked > 0.0) {
            p.low = Rect::new(lx - pad, crown, lw + pad * 2.0, input_y + typed - crown);
            self.low_h = p.low.h;
            if let Some((f, to, _)) = field {
                p.low = Rect::new(f.x.min(to.x), crown, f.w.max(to.w), if hidden { 0.0 } else { f.h });
                (self.low_h, self.field_h) = ((f.h - ui.px(40.0)).max(0.0), thumbs + typed);
            }
        }
        let in_use = (berth.is_some_and(|b| b.slot.is_some()) || (own.is_some() && self.pane.as_deref() == Some(FRESH))) && docked > 0.0;
        let inset = (w * 0.02 * settle).round();
        let glass = Rect { x: outer.x + inset, w: outer.w - inset * 2.0, ..outer };
        ui.panel(glass, ui.px(ROUND_CARD), if (shared || (p.seated && !p.closing)) && docked > 0.0 { seen / p.open_t.max(1e-3) } else { seen });
        ease(&mut p.beam, agent.is_some_and(|a| a.status == crate::agents::Status::Working) as u8 as f32, 6.0, motion);
        if p.beam > 0.01 && ui.flat < 1.0 {
            ui.beam(glass, ui.px(ROUND_CARD), p.beam * seen * (1.0 - ui.flat), agent.map_or(super::SKETCH, |a| crate::scene::live::model_color(&a.model).extend(1.0).to_array()), agent.is_some_and(|a| self.moded.get(&a.id).is_some_and(|m| m == crate::modes::ULTRACODE)));
        }
        ui.alpha = seen;
        if in_use && self.berths.len() > 1 {
            let (one, tone) = (ui.px(1.0), veil(super::IN_USE, super::IN_USE[3] * docked * seen));
            ui.outline(glass, ui.px(ROUND_CARD), tone);
            ui.outline(Rect::new(glass.x + one, glass.y + one, glass.w - one * 2.0, glass.h - one * 2.0), ui.px(ROUND_CARD) - one, tone);
        }
        if greets.is_some_and(|m| wide <= m.w) {
            let alpha = std::mem::replace(&mut ui.alpha, p.open_t * ui.flat);
            ui.text(said, Vec2::new((rect.x + (rect.w - wide) * 0.5).round(), rect.y - ui.px(72.0)), big, TEXT, Font::Title, None);
            ui.alpha = alpha;
        } else if let Some((y, b)) = own.filter(|(y, b)| docked > 0.0 && b.y > *y) {
            ui.text(said, Vec2::new((b.x + (b.w - wide) * 0.5).round(), y), big, TEXT, Font::Title, None);
        }
        if (in_use && field.is_none()) || (own.is_some() && docked > 0.0) {
            let [r, g, b] = super::RAISED;
            let low = if own.is_some() { Rect { x: lx - pad, w: lw + pad * 2.0, ..p.low } } else { p.low };
            let low = Rect { y: input_y - thumbs, h: thumbs + typed, ..low };
            ui.fill(low, ui.px(ROUND_CARD), [r, g, b, docked * seen]);
            ui.outline(low, ui.px(ROUND_CARD), veil(super::PILL_EDGE, docked * seen));
        }

        let (x, inner_w) = (rect.x + pad, rect.w - pad * 2.0);
        let mut action = None;
        if let Some(a) = agent {
            let threads = self.config.threads_of(&a.id).to_vec();
            let touched = v.store.touched(a, &threads);
            let row = Rect::new(x, rect.y, inner_w, head);
            let pin = self.header_buttons(ui, p, row, focused, "chat", "history");
            let status = inspect::status_icon(a.status);
            let known = self.transcripts.get(&a.id).copied();
            if known.is_none_or(|(found, _)| !found) {
                let (roots, id) = (self.roots.clone(), a.id.clone());
                // looking through every project folder takes milliseconds, so it runs on a thread and is picked up on a later frame
                let found = self.transcript_paths.get(&a.id, Duration::from_secs_f32(RECHECK_SECS), move || roots.iter().find_map(|r| crate::agents::export::find_in(r, &id))).flatten().is_some();
                self.transcripts.insert(a.id.clone(), (found, ui.time));
            }
            let more = Rect { x: pin.x - ui.px(32.0), ..pin };
            if let Some(m) = self.handoff_menu.as_mut().filter(|m| m.0 == a.id) {
                m.1 = more;
            }
            let open = self.card_menu.as_ref().is_some_and(|m| m.0 == a.id && !m.2.closing);
            if ui.button(more) {
                match &mut self.card_menu {
                    Some(m) if m.0 == a.id => m.2.closing = !m.2.closing,
                    _ => self.card_menu = Some((a.id.clone(), more, Menu { right: true, tips: true, rows: 14, ..Menu::default() })),
                }
            }
            let w = ui.measure(MORE, small, Font::Icon);
            ui.text_in(MORE, Rect { x: (more.x + (more.w - w) * 0.5).round(), ..more }, small, if open { TEXT } else { DIM }, Font::Icon, None);
            let tip = if self.transcripts.get(&a.id).is_some_and(|t| t.0) { "Files, diff, terminal, git and export" } else { "Files, diff, terminal and git" };
            if !open {
                ui.hint(more, tip);
            }
            ui.describe("card-more", Role::Button, tip, more);
            let mut right = more.x - ui.px(S12);
            if cfg!(windows) || a.web.is_some() || self.previews.phones.ready() {
                let globe = Rect { x: more.x - ui.px(32.0), ..more };
                if ui.button(globe) {
                    p.flip_preview(&mut self.previews);
                }
                ui.press_icon(&format!("preview:{}", a.id), globe, GLOBE, small, if shown { TEXT } else { DIM });
                let tip = format!("{} the preview ({})", if shown { "Close" } else { "Open" }, self.config.key("preview"));
                ui.hint(globe, &tip);
                let node = ui.access.len();
                ui.describe("card-preview", Role::Button, tip, globe);
                ui.access[node].value = shown.then(|| "open".into());
                right = globe.x - ui.px(S12);
            }
            let repo = self.repos.get(&a.folder);
            if stoppable(v, a) {
                let (stop, clicked) = inspect::icon_button(ui, right, row, STOP_ICON, None);
                ui.hint(stop, &format!("Stop ({})", self.config.key("stop")));
                ui.describe("stop", Role::Button, format!("Stop this agent, {}", self.config.key("stop")), stop);
                if clicked {
                    action = Some(Action::Stop(a.id.clone()));
                }
                right = stop.x - ui.px(12.0);
            }
            let (working, orb) = (a.status == crate::agents::Status::Working, ui.px(18.0));
            let status_x = right - if working { orb } else { ui.measure(status, small, Font::Icon) };
            let title = Rect { x, w: status_x - ui.px(S16) - x, ..row };
            let big = ui.px(14.0);
            let full = a.title.lines().next().unwrap_or_default();
            let shown = ui.fit(full, big, Font::Title, if folded { title.w * 0.45 } else { title.w });
            ui.text_in(&shown, title, big, TEXT, Font::Title, Some(title));
            if shown != full {
                ui.hint(title, full);
            }
            p.ring = Rect::default();
            if folded {
                let at = title.x + ui.measure(&shown, big, Font::Title) + ui.px(S16);
                let room = Rect { x: at, w: (title.x + title.w - at).max(0.0), ..row };
                let (_, [ring, changes]) = inspect::stats(ui, a, &touched, room, v.now, repo.as_ref().and_then(|r| r.pr.as_ref()).filter(|p| p.open).and_then(|p| p.ci), [self.context_open(&a.id), self.files_open(&a.id)], v.store.left(&a.id), 0.0);
                p.ring = ring;
                action = self.context_ring(ui, a, ring).or(action);
                self.changed_files(ui, a, &touched, changes);
            }
            p.handle = Rect { w: status_x - x, ..row };
            if working {
                ui.orb(Rect::new(status_x, row.y + ((row.h - orb) * 0.5).round(), orb, orb), orb);
            } else {
                ui.text_in(status, Rect { x: status_x, ..row }, small, inspect::status_color(a.status), Font::Icon, None);
            }
            ui.hint(Rect::new(status_x - ui.px(S8), pin.y, right - status_x + ui.px(12.0), pin.h), &inspect::status_word(a.status));
            if focused && shortcut(ui, self.config.key("export")) {
                action = Some(Action::Export(a.id.clone(), a.title.clone()));
            }
            let names = inspect::tabs(a, task.is_some());
            p.tab = p.tab.min(names.len() - 1);
            let keyed = inspect::TABS.len() + task.is_some() as usize;
            for (i, hotkey) in TAB_KEYS.iter().take(keyed).enumerate() {
                if focused && shortcut(ui, self.config.key(hotkey)) {
                    match i {
                        PREVIEW_TAB => p.flip_preview(&mut self.previews),
                        _ => p.show(if merged && i == 1 { 0 } else { i }),
                    }
                }
            }
            let order: Vec<usize> = (0..names.len()).filter(|i| !(merged && *i == 1) && *i != PREVIEW_TAB).collect();
            if let Some(step) = focused.then(|| self.tab_step(ui)).flatten() {
                p.show(order[cycle(place(p.tab), step, order.len())]);
            }
            if let Some((path, line)) = p.goto.take() {
                let back = p.back.take().unwrap_or_else(|| if p.tab == 0 { std::mem::take(&mut p.scroll) } else { Scroll::default() });
                p.show(2);
                p.back = Some(back);
                if p.file.as_ref().is_none_or(|f| f.key != path) {
                    self.show_file(ui, p, &a.folder, Some(path));
                }
                p.file.iter_mut().for_each(|f| f.at = Some(line));
            }
            if let Some(f) = p.file.as_mut().filter(|_| (p.tab != 2 && !on_task) || !p.expanded) {
                f.focus = false;
            }

            if let Some(ask) = a.pending_permission.as_ref().filter(|_| focused) {
                if self.review.as_ref().is_none_or(|r| r.request != ask.request_id) {
                    self.review = review(ask);
                    if self.review.is_some() {
                        p.show(3);
                    }
                }
            }
            if std::mem::take(&mut p.turned) && solo {
                self.previews.page(&a.id).open = false;
            }
            let solo = solo && self.previews.shows(&a.id);
            let mut y = row.y + head;
            if split > 0.0 {
                let left = x + col + side_gap;
                let side = Rect::new(left, y, (x + inner_w - left).max(0.0), (outer.y + outer.h - ui.px(S8) - y).max(0.0));
                let sash = Rect::new(left - side_gap * 0.5 - ui.px(7.0), side.y, ui.px(14.0), side.h);
                if let Some(c) = ui.input.cursor.filter(|_| split >= 1.0 && p.resize.is_none() && p.grab.is_none()) {
                    if ui.clicked(sash) {
                        self.divide = Some((a.id.clone(), c.x, side.w));
                        ui.input.pressed = false;
                    }
                    let held = self.divide.as_ref().filter(|d| d.0 == a.id).map(|d| d.2 + d.1 - c.x);
                    if let Some(w) = held {
                        let both = inner_w - side_gap;
                        self.config.preview_share = w.min(both - side_least).max(side_least) / both;
                    }
                    if held.is_some() || (self.divide.is_none() && ui.hovered(sash)) {
                        self.sash_line(ui, sash, true, held.is_some());
                    }
                }
                ui.alpha = seen * (split * 2.0 - 1.0).clamp(0.0, 1.0);
                action = self.aside(ui, v, p, a, &touched, side, focused).or(action);
                ui.alpha = seen;
                if docked > 0.0 && self.berths.len() == 1 {
                    self.lane = Some([rect.x, col + pad * 2.0]);
                }
            }
            let inner_w = col;
            if history > 1.0 {
                let area = Rect::new(x, y, inner_w, history);
                let nav = match self.console() {
                    true => tabs,
                    false => (tabs * bezier(EASE, ui.transition(&format!("card-back:{}", a.id), p.tab != 0 || solo, BASE))).round(),
                };
                if self.console() {
                    let mut spans = vec![Rect::default(); order.len()];
                    let mut tx = x;
                    let widths: Vec<f32> = order.iter().map(|&i| ui.measure(names[i], small, Font::Text)).collect();
                    let (count, words) = (order.len() as f32, widths.iter().sum::<f32>());
                    let room = inner_w - ui.px(2.0) * (count - 1.0);
                    let pad = ((room - words) / count).clamp(ui.px(S8), ui.px(S24));
                    let fit = (room / (words + pad * count)).min(1.0);
                    for (span, w) in spans.iter_mut().zip(&widths) {
                        *span = Rect::new(tx, y, ((w + pad) * fit).floor(), tabs - ui.px(S8));
                        tx += span.w + ui.px(2.0);
                    }
                    let track = Rect::new(x, y, tx - x - ui.px(2.0), tabs - ui.px(S8));
                    ui.fill(track.intersect(&area), ui.px(ROUND), HOVER);
                    if !solo {
                        tab_mark(ui, stretched(&spans, p.tab_pos), area);
                    }
                    for (at, (span, &i)) in spans.into_iter().zip(&order).enumerate() {
                        let name = names[i];
                        let r = span.intersect(&area);
                        let hit = Rect { h: span.h.max(ui.px(ROW_LIST)), ..span }.intersect(&area);
                        let near = if solo { 0.0 } else { covered(p.tab_pos, at) };
                        if ui.clicked(hit) && (solo || i != p.tab) {
                            (p.tab, p.scroll, p.turned) = (i, Scroll::default(), true);
                        }
                        let node = ui.access.len();
                        let said = TAB_KEYS.get(i).filter(|_| i < keyed).map_or(name.to_string(), |k| format!("{name}, {}", self.config.key(k)));
                        ui.describe(format!("tab:{i}"), Role::Tab, said, hit);
                        ui.access[node].value = (i == p.tab && !solo).then(|| "selected".into());
                        let shown = if fit < 1.0 { ui.fit(name, small, Font::Text, span.w - pad * fit) } else { name.to_string() };
                        ui.text_in(&shown, Rect { x: span.x + (pad * fit * 0.5).round(), ..r }, small, blend(DIM, TEXT, near), Font::Text, Some(area));
                        if shown != name {
                            ui.hint(hit, name);
                        }
                    }
                } else if nav > 0.0 {
                    let side = self.previews.pages.get(&a.id).filter(|_| solo).map(|page| chrome_view::shown(page, a.web.is_some(), &self.previews.phones));
                    let name = match side {
                        Some(chrome_view::Show::Chrome) => "Chrome",
                        Some(chrome_view::Show::Simulator) => "Simulator",
                        _ => names[if solo { PREVIEW_TAB } else { p.tab }],
                    };
                    let shown = ui.alpha;
                    ui.alpha *= nav / tabs;
                    let back = Rect::new(x - ui.px(S8), y, ui.px(S32 + S8) + ui.measure(name, small, Font::Text), tabs - ui.px(S8)).intersect(&Rect { x: x - ui.px(S8), h: nav, ..area });
                    if ui.button(back) {
                        p.show(0);
                    }
                    ui.text_in(CHEVRON_LEFT, Rect { x: x + ui.px(2.0), ..back }, ui.px(11.0), DIM, Font::Icon, Some(area));
                    ui.text_in(name, Rect { x: x + ui.px(S24), ..back }, small, TEXT, Font::Text, Some(area));
                    let tip = format!("Back to the messages · {}", self.config.key("messages"));
                    ui.hint(back, &tip);
                    ui.describe("tab:0", Role::Button, format!("{name}. {tip}"), back);
                    ui.alpha = shown;
                }
                if p.tab == 3 && !solo {
                    if let Some(notes) = self.notes.get(&a.id).filter(|n| !n.is_empty()) {
                        let label = format!("Send {}", inspect::plural(notes.len(), "comment"));
                        let sw = ui.measure(&label, small, Font::Text) + ui.px(S24);
                        let send = Rect::new(x + inner_w - sw, y, sw, tabs - ui.px(S8)).intersect(&area);
                        ui.fill(send, ui.px(ROUND), ACTION_FILL);
                        ui.text_in(&label, Rect { x: send.x + ui.px(S12), ..send }, small, TEXT, Font::Text, Some(area));
                        ui.hint(send, "Send the comments to the agent as feedback");
                        ui.describe("send-comments", Role::Button, label.clone(), send);
                        if ui.clicked(send) {
                            let rel = |path: &str| Path::new(path).strip_prefix(&a.folder).map_or(path.to_string(), |r| r.display().to_string());
                            let lines: Vec<String> = notes.iter().map(|n| format!("- `{}` {}line {}: {}", rel(&n.path), if n.sign == '-' { "removed " } else { "" }, n.line, n.text)).collect();
                            action = Some(Action::Send(a.id.clone(), format!("Review comments on your changes:\n{}\n\nPlease address each one.", lines.join("\n"))));
                            self.notes.remove(&a.id);
                            inspect::save_notes(&self.notes);
                        }
                    }
                }
                let view = Rect::new(x, y + nav, inner_w, (history - nav - ui.px(S8)).max(0.0));
                p.tab_glide.toward(place(p.tab) as f32, 0.0);
                let slide = p.tab_glide.left();
                ui.alpha = seen * if solo { bezier(EASE, p.aside_t) } else { 1.0 - slide.abs().min(1.0) };
                ui.inside = cfg!(windows) && self.config.links_in_preview;
                if solo {
                    action = self.aside(ui, v, p, a, &touched, view, focused).or(action);
                } else if p.tab == 3 {
                    let reviewing = self.review.as_ref().is_some_and(|r| a.pending_permission.as_ref().is_some_and(|q| q.request_id == r.request));
                    let source = p.diff_source.clone();
                    let (mut view, mut git) = (view, None);
                    if !reviewing {
                        let chips = Rect { x: view.x + slide * ui.px(28.0), h: ui.px(ROW_LIST), ..view };
                        self.diff_chips(ui, p, a, chips);
                        view = Rect { y: view.y + chips.h + ui.px(S8), h: (view.h - chips.h - ui.px(S8)).max(0.0), ..view };
                        if source != DiffSource::Session {
                            let (dir, s) = (a.folder.clone(), source.clone());
                            let every = Duration::from_secs(if matches!(source, DiffSource::Branches { head: None, .. }) { 5 } else { 60 });
                            git = self.git_diffs.get(&(a.folder.clone(), source.clone()), every, move || Arc::new(git::diff(&dir, &s)));
                        }
                    }
                    let mut empty = match (&source, git.as_deref()) {
                        (DiffSource::Session, _) => "No edits yet",
                        (_, None) => "Loading the diff…",
                        (_, Some(Err(e))) => e.as_str(),
                        (_, Some(Ok(_))) => "No changes",
                    };
                    let find_input = self.find_input;
                    let pending = self.review.as_ref().filter(|_| reviewing);
                    let (files, accepted, area): (Vec<(&str, &[Hunk])>, _, _) = match pending {
                        Some(r) => (vec![(r.path.as_str(), r.hunks.as_slice())], Some(r.accepted.as_slice()), view),
                        None => {
                            let all: Vec<(&str, &[Hunk])> = match git.as_deref() {
                                Some(Ok(files)) => files.iter().map(|f| (f.0.as_str(), f.1.as_slice())).collect(),
                                _ if source == DiffSource::Session => {
                                    let mut all: Vec<(&str, &[Hunk])> = touched.diffs.iter().map(|d| (d.path.as_str(), d.hunks.as_slice())).collect();
                                    all.sort_by_key(|d| d.0);
                                    all
                                }
                                _ => Vec::new(),
                            };
                            if p.diff_file.as_deref().is_some_and(|f| !all.iter().any(|d| d.0 == f)) {
                                p.diff_file = None;
                            }
                            let tree_w = (view.w * 0.28).clamp(ui.px(150.0), ui.px(240.0));
                            if all.is_empty() || view.w < ui.px(480.0) {
                                (all, None, view)
                            } else {
                                let tree = Rect { x: view.x + slide * ui.px(28.0), w: tree_w, ..view };
                                p.finding &= focused;
                                if let Some(file) = find_files(ui, p, find_input, &a.folder, &all, &|f| touched.whose(a, f), tree).filter(|f| *f != p.diff_file) {
                                    (p.diff_file, p.scroll, p.file_t) = (file, Scroll::default(), 0.0);
                                }
                                let query = ui.inputs[find_input].text().to_lowercase();
                                let searching = p.finding && !query.trim().is_empty();
                                let shown: Vec<_> = all.into_iter().filter(|d| if searching { finds(&a.folder, d.0, &query) } else { p.diff_file.as_deref().is_none_or(|f| f == d.0) }).collect();
                                if shown.is_empty() {
                                    empty = "No files match";
                                }
                                (shown, None, Rect { x: view.x + tree_w + ui.px(S8 + S32), w: view.w - tree_w - ui.px(S8 + S32), ..view })
                            }
                        }
                    };
                    // only a session file's newest edit matches the file on disk that fills its folds
                    let one = |f: &str| touched.by.get(f).is_none_or(|by| by.len() == 1 && !a.files.contains_key(f));
                    let foldable: Vec<bool> = files.iter().enumerate().map(|(i, f)| source != DiffSource::Session || (one(f.0) && (i == 0 || files[i - 1].0 != f.0))).collect();
                    let notes = self.notes.get(&a.id).map_or(&[][..], Vec::as_slice);
                    if accepted.is_none() {
                        let unread: Vec<&str> = files.iter().zip(&foldable).filter(|(f, ok)| **ok && f.0.ends_with(".ipynb") && !p.texts.contains_key(f.0)).map(|(f, _)| f.0).collect();
                        for path in unread {
                            let lines = git::text(&a.folder, &source, path).map_or_else(Vec::new, |t| t.lines().map(String::from).collect());
                            p.texts.insert(path.to_string(), lines);
                        }
                    }
                    ease(&mut p.file_t, 1.0, 10.0, ui.motion_dt());
                    let d = inspect::Diffs { files: &files, folder: &a.folder, accepted, split: self.config.diff_split, notes, commenting: p.comment_on.as_ref().map(|c| (c.0.as_str(), c.1, c.2)), unfolded: &p.unfolded, texts: &p.texts, foldable: &foldable, whose: &|f| touched.whose(a, f), empty };
                    let alpha = ui.alpha;
                    ui.alpha *= p.file_t.clamp(0.0, 1.0);
                    let picked = inspect::diffs(ui, &d, &mut p.scroll, area, slide * ui.px(28.0) + (1.0 - p.file_t) * ui.px(24.0));
                    ui.alpha = alpha;
                    match picked {
                        Some(inspect::DiffPick::Hunk(k, on)) => {
                            if let Some(r) = &mut self.review {
                                r.accepted[k] = on;
                            }
                        }
                        Some(inspect::DiffPick::Line(path, line, sign)) => p.comment_on = Some((path, line, sign)),
                        Some(inspect::DiffPick::Unfold(path, start)) => match git::text(&a.folder, &source, &path) {
                            Some(text) => {
                                p.texts.insert(path.clone(), text.lines().map(String::from).collect());
                                p.unfolded.insert((path, start));
                            }
                            None => self.notice = Some("Could not read the file to show those lines".into()),
                        },
                        Some(inspect::DiffPick::Refold(path, start)) => {
                            p.unfolded.remove(&(path, start));
                        }
                        None => {}
                    }
                } else if p.tab == TERMINAL_TAB {
                    self.terminal(ui, a, Rect { x: view.x + slide * ui.px(28.0), ..view }, focused, &mut p.scroll);
                } else if let Some(dir) = task.as_deref().filter(|_| on_task) {
                    self.context_tab(ui, p, dir, Rect { x: view.x + slide * ui.px(28.0), ..view }, focused);
                } else if p.tab == inspect::TEAM_TAB + task.is_some() as usize {
                    if let Some(id) = inspect::team(ui, a, &v.store.agents, v.now, &mut p.scroll, &mut p.thoughts, view, slide * ui.px(28.0)) {
                        action = Some(Action::Open(id));
                    }
                } else if p.tab == 2 && p.file.is_some() {
                    self.file_tab(ui, p, a, &touched, Rect { x: view.x + slide * ui.px(28.0), ..view }, focused);
                } else {
                    let (find_input, mut view) = (self.find_input, view);
                    if p.tab < 2 {
                        ui.tend_runs(&a.id, focused, view, &mut p.scroll);
                    }
                    if p.tab == 0 && focused && shortcut(ui, "Ctrl+F") {
                        (p.finding, p.find_sel) = (true, 0);
                        ui.set_input(find_input, "");
                    }
                    p.finding &= focused;
                    let mut mark = p.jump.take().map(|i| (i, 0, true));
                    ui.folder = match (&self.repos.demo, crate::remote::split(&a.folder)) {
                        (_, Some(_)) => None,
                        (Some(_), None) => crate::agents::demo::folder(&a.folder),
                        (None, None) => Some(a.folder.clone()),
                    };
                    ui.pins = self.config.pins_said(&a.home);
                    if p.tab == 0 && p.finding {
                        let bar = Rect { x: view.x + slide * ui.px(28.0), h: ui.px(28.0), ..view };
                        let older;
                        (mark, older) = find_chat(ui, p, find_input, a, bar);
                        if let Some(older) = older {
                            action = Some(Action::Older(a.id.clone(), older));
                        }
                        view = Rect { y: view.y + bar.h + ui.px(S8), h: (view.h - bar.h - ui.px(S8)).max(0.0), ..view };
                    }
                    ui.runnable = true;
                    ui.text_room = (view.w - (col - p.text_w).max(0.0)).max(0.0);
                    if self.sash.is_some() || self.divide.is_some() || self.sessions.drag.is_some() {
                        ui.laid = ui.lay_budget;
                    }
                    ui.drafts.live = focused && !p.finding;
                    p.scroll.target += ui.px(-self.apps.wheels.remove(&a.id).unwrap_or(0.0));
                    let picked = inspect::history(ui, a, &touched, p.tab, merged, v.now, &mut p.scroll, &mut p.thoughts, &mut p.copied, view, slide * ui.px(28.0), mark);
                    ui.text_room = f32::INFINITY;
                    ui.find.clear();
                    ui.folder = None;
                    ui.pins.clear();
                    ui.runnable = false;
                    self.run_events(ui, p, a);
                    p.goto = ui.goto.take();
                    if let Some((path, line, _)) = ui.link.as_deref().filter(|_| cfg!(windows)).and_then(|l| l.strip_prefix(super::markdown::LOCAL)).and_then(super::markdown::file_ref) {
                        ui.preview = Some((path.into(), line));
                        ui.link = None;
                    }
                    if p.tab == 0 && action.is_none() {
                        if !a.past.is_empty() && p.scroll.content - p.scroll.target < view.h * 2.0 {
                            action = Some(Action::Older(a.id.clone(), OLDER_PART));
                        } else if !p.finding && p.scroll.target <= 0.0 && a.messages.len() > LOADED_MOST {
                            action = Some(Action::Trim(a.id.clone()));
                        }
                    }
                    match picked {
                        Some((path, ..)) if p.tab == 2 => self.show_file(ui, p, &a.folder, Some(path)),
                        Some((at, button, false)) => {
                            let plan = self.turn_plan(a, &at);
                            self.rewind_menu = Some((a.id.clone(), at, button, Menu { right: true, ..Menu::default() }, None, plan));
                        }
                        Some((at, button, true)) => {
                            let said = a.messages.iter().find(|m| m.id.as_ref() == Some(&at)).map_or(String::new(), |m| m.text.clone());
                            let draft = p.editing.take().map_or_else(|| ui.inputs[p.input].text(), |e| e.1);
                            ui.set_input(p.input, &said);
                            p.editing = Some((at, draft, button));
                        }
                        None => {}
                    }
                }
                if let Some(text) = self.apps.drafts.remove(&a.id) {
                    let old = ui.inputs[p.input].text();
                    ui.set_input(p.input, &if old.trim().is_empty() { text } else { format!("{}\n{text}", old.trim_end()) });
                }
                if let Some(url) = self.apps.links.remove(&a.id) {
                    ui.link = Some(url);
                }
                let (inside, held) = (std::mem::take(&mut ui.inside), ui.input.mods.control_key());
                if let Some(url) = ui.link.take_if(|l| inside && !held && crate::preview::takes(l)) {
                    self.previews.open_url(&a.id, url);
                    self.previews.page(&a.id).chrome.on = Some(chrome_view::Show::Page);
                }
                if let Some((path, line)) = ui.preview.take() {
                    self.previews.open_file(&a.id, &path, line);
                    self.previews.page(&a.id).chrome.on = Some(chrome_view::Show::Page);
                }
                if let Some(text) = ui.drafts.insert.take() {
                    self.previews.insert(&a.id, text);
                }
                if let Some(told) = self.previews.inserted.borrow_mut().take() {
                    ui.drafts.told = Some((told, ui.time));
                }
                ui.alpha = seen;
                y += history;
            }
            if let Some(q) = a.pending_permission.as_ref().filter(|q| ask::is_card(q)) {
                let typed = ui.inputs[p.input].text();
                let enter = focused && q.tool == "ExitPlanMode" && !typed.trim().is_empty() && !ui.input.mods.shift_key() && (sending || ui.key(NamedKey::Enter));
                sending &= !enter;
                let mut step = ask::card(ui, q, &mut self.asked, Rect::new(x, y, inner_w, ask - ui.px(8.0)), self.other_input, focused);
                if enter && step.is_none() {
                    step = Some(Step::Keep);
                }
                if let Some(s) = step {
                    action = self.step(ui, p.input, q, &a.id, s, &typed).or(action);
                }
            } else if let Some(ask_for) = &a.pending_permission {
                let answer = inspect::permission(ui, ask_for, Rect::new(x, y, inner_w, ask), self.pressing(&a.id), [self.config.key("allow"), self.config.key("deny")], &mut self.always);
                self.pressed = answer.map(|allow| (a.id.clone(), allow, 0.0)).or(self.pressed.take());
            } else if failed(a) {
                let size = ui.px(13.0);
                let said = a.error.clone().unwrap_or_else(|| "The last turn ended with an error".into()).split_whitespace().collect::<Vec<_>>().join(" ");
                let (line, spots, _) = handoff_ui::fix_spots(ui, &fixes, inner_w);
                for (f, r) in fixes.into_iter().zip(spots) {
                    let r = Rect { x: x + r.x, y: y + r.y, ..r };
                    ui.fill(r, ui.px(ROUND), if ui.hovered(r) { KEY_HOVER } else { super::KEY });
                    let shown = ui.fit(&f.label, size, Font::Text, r.w - ui.px(S24) + 1.0);
                    ui.text_in(&shown, Rect { x: r.x + ui.px(S12), ..r }, size, TEXT, Font::Text, Some(r));
                    ui.hint(r, &if shown == f.label { f.tip.clone() } else { format!("{}\n{}", f.label, f.tip) });
                    ui.describe(f.key.clone(), Role::Button, format!("{}. {}", f.label, f.tip), r);
                    if !ui.clicked(r) {
                        continue;
                    }
                    if let Some(to) = f.to {
                        action = self.hand_to(&a.id, Some(to));
                    } else if f.key == "error-retry" {
                        action = a.messages.iter().rev().find(|m| m.user && !m.thinking).map(|m| Action::Send(a.id.clone(), m.text.clone()));
                    } else if let Some((path, line)) = crate::crash::find(&a.id).filter(|_| self.repos.demo.is_none()) {
                        if let editor::Event::Notice(ok, said) = editor::open_at(&format!("{}:{line}", path.display())) {
                            (self.notice_ok, self.notice) = (ok, Some(said));
                        }
                    } else if let Some(path) = self.transcript_paths.get(&a.id, Duration::MAX, || None).flatten() {
                        _ = crate::platform::reveal(&path);
                    } else {
                        (self.notice_ok, self.notice) = (false, Some("There is no log for this chat yet".into()));
                    }
                }
                let line = Rect { x, y, ..line };
                let shown = ui.fit(&said, size, Font::Text, line.w);
                ui.text_in(&shown, line, size, TEXT, Font::Text, Some(line));
                if shown != said {
                    ui.hint(line, &said);
                }
                ui.describe("error", Role::Label, format!("Failed: {said}"), line);
            }
            if let Some(text) = doing.as_deref().filter(|_| now > 0.5) {
                let (size, orb, full) = (ui.px(12.0), ui.px(16.0), ui.px(24.0));
                let row = Rect::new(x, brow - track - now, inner_w, now);
                let alpha = ui.alpha;
                ui.alpha *= (1.0 - p.expand_t * 2.0).max(0.0);
                ui.orb_at(Rect::new(x - ui.px(2.0), row.y + ((full - orb) * 0.5).round(), orb, orb), orb, working);
                let line = Rect { x: x + orb + ui.px(4.0), w: inner_w - orb - ui.px(4.0), h: full, ..row };
                let shown = ui.fit(text, size, Font::Text, line.w);
                ui.text_in(&shown, line, size, DIM, Font::Text, Some(row));
                if shown != text {
                    ui.hint(row, text);
                }
                ui.describe("now", Role::Label, format!("{}: {text}", if working { "Working on" } else { "Last step" }), row);
                ui.alpha = alpha;
            }
            if track > 1.0 {
                let line = Rect::new(x, brow - track, inner_w, track);
                let mut open = !p.timeline_off;
                if let Some(at) = super::timeline::draw(ui, a, line, &mut open) {
                    p.jump = Some(at);
                }
                p.timeline_off = !open;
            }
            let mut row = Rect::new(x, brow, inner_w, stats);
            let chip = p.comment_on.as_ref().map(|(path, line, _)| format!("Commenting on {}:{line}", Path::new(path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned())));
            if let Some(c) = &chip {
                let size = ui.px(12.0);
                let cw = (ui.measure(c, size, Font::Text) + ui.px(16.0)).min(inner_w * 0.6);
                let r = Rect { x: row.x + row.w - cw, w: cw, ..row };
                ui.fill(r, ui.px(ROUND), super::NOTE);
                let shown = ui.fit(c, size, Font::Text, cw - ui.px(16.0));
                ui.text_in(&shown, Rect { x: r.x + ui.px(8.0), ..r }, size, TEXT, Font::Text, Some(r));
                ui.describe("commenting", Role::Label, format!("{c}, Enter adds it, Esc cancels"), r);
                row.w -= cw + ui.px(8.0);
            }
            if let Some(e) = &mut p.editing {
                let (size, label) = (ui.px(12.0), "Editing an earlier message");
                let bw = ui.measure("Cancel", size, Font::Text) + ui.px(16.0);
                let cw = (ui.measure(label, size, Font::Text) + ui.px(12.0) + bw).min(inner_w * 0.7);
                let r = Rect { x: row.x + row.w - cw, w: cw, ..row };
                ui.fill(r, ui.px(ROUND), super::NOTE);
                let shown = ui.fit(label, size, Font::Text, cw - bw - ui.px(8.0));
                ui.text_in(&shown, Rect { x: r.x + ui.px(8.0), ..r }, size, TEXT, Font::Text, Some(r));
                ui.describe("editing", Role::Label, format!("{label}, Enter resends it, Esc cancels"), r);
                let cancel = Rect { x: r.x + r.w - bw, w: bw, ..r };
                if ui.hovered(cancel) {
                    ui.fill(cancel, ui.px(ROUND), KEY_HOVER);
                }
                ui.text_in("Cancel", Rect { x: cancel.x + ui.px(8.0), ..cancel }, size, TEXT, Font::Text, Some(r));
                ui.describe("edit-cancel", Role::Button, "Cancel editing and bring back the draft", cancel);
                e.2 = r;
                if ui.clicked(cancel) {
                    let draft = std::mem::take(&mut e.1);
                    ui.set_input(p.input, &draft);
                    p.editing = None;
                }
                row.w -= cw + ui.px(8.0);
            }
            let input = || {
                let transcript = self.transcript_paths.get(&a.id, Duration::MAX, || None).flatten();
                let folder = a.folder.display().to_string();
                serde_json::json!({
                    "session_id": a.id, "transcript_path": transcript, "cwd": folder,
                    "model": {"id": a.model, "display_name": model_label(&a.model)},
                    "workspace": {"current_dir": folder, "project_dir": folder},
                    "context_window": {"used_percentage": a.context_pct(), "context_window_size": a.context_window},
                })
            };
            let known = self.transcripts.get(&a.id).is_some_and(|t| t.0);
            let line = known.then(|| self.statuslines.line(&a.id, input)).flatten().filter(|_| !folded && chip.is_none());
            let used = if folded {
                0.0
            } else {
                let (w, [ring, changes]) = inspect::stats(ui, a, &touched, row, v.now, repo.as_ref().and_then(|r| r.pr.as_ref()).filter(|p| p.open).and_then(|p| p.ci), [self.context_open(&a.id), self.files_open(&a.id)], v.store.left(&a.id), if line.is_some() { ui.px(78.0) } else { 0.0 });
                action = self.context_ring(ui, a, ring).or(action);
                self.changed_files(ui, a, &touched, changes);
                w + ui.px(S16)
            };
            if let Some(line) = line.filter(|_| row.w - used > ui.px(60.0)) {
                let size = ui.px(12.0);
                let (room, mut shown) = (row.w - used, line.clone());
                while ui.measure(&shown, size, Font::Text) > room && shown.pop().is_some() {
                    shown.pop();
                    shown.push('…');
                }
                let w = ui.measure(&shown, size, Font::Text);
                let at = Rect { x: row.x + row.w - w, w, ..row };
                ui.text_in(&shown, at, size, DIM, Font::Text, Some(row));
                ui.hint(at, &line);
                ui.describe("statusline", Role::Label, line.clone(), at);
            }
        } else if p.card() && !p.settings {
            let group = p.group();
            let (icon, name, body, key) = match (group, p.kind()) {
                (Some((g, _)), _) => (GROUPS[g].icon, GROUPS[g].name, GROUPS[g].name, "group-title"),
                (_, "remotes") => (FOLDER_ICON, "Remotes", "remotes", "remotes-title"),
                (_, "dashboard") => (VIEW, "Dashboard", "dashboard", "dashboard-title"),
                (_, "doctor") => (help::HEALTH, "Doctor", "doctor", "doctor-title"),
                (_, "report") => (MAX_WARNING, "Report a bug", "report", "report-title"),
                (_, "about") => (help::ABOUT, "About Nova", "about", "about-title"),
                _ => (help::NOTES, "Release notes", "release notes", "notes-title"),
            };
            let place = match p.folder.as_deref().filter(|_| p.setup).and_then(crate::remote::name) {
                Some(n) => Some(format!("{name} · {n}")),
                None => p.folder.as_deref().filter(|_| p.claude || p.connectors || p.memory || p.skills || p.plugins || p.projects).and_then(crate::config::folder_name).map(|n| format!("{name} · {n}")),
            };
            let name = place.as_deref().unwrap_or(name);
            let row = Rect::new(x, rect.y, inner_w, head);
            let pin = self.header_buttons(ui, p, row, focused, "panel", body);
            let pin = if p.dashboard { self.arrange_chip(ui, p, row, pin) } else { pin };
            ui.text_in(icon, row, small, DIM, Font::Icon, None);
            let title = Rect { x: x + ui.px(S24), w: pin.x - x - ui.px(S32), ..row };
            ui.text_in(name, title, ui.px(14.0), TEXT, Font::Title, Some(title));
            ui.describe(key, Role::Label, name, title);
            p.handle = Rect { w: pin.x - x, ..row };
            let mut area = Rect::new(x, row.y + head, inner_w, history - ui.px(S8));
            let shelf = group.filter(|g| g.0 == library_card::LIBRARY && history > 1.0).map(|g| g.1);
            let looking = shelf.is_some() && !self.library_query(ui).is_empty();
            if let Some(at) = group.filter(|_| history > 1.0) {
                let alpha = ui.alpha;
                ui.alpha *= if looking && !self.library.here { 0.5 } else { 1.0 };
                area = self.group_rail(ui, p, at, below_line(ui, area), v.store.agents.iter().map(|a| a.tasks.len()).sum(), focused);
                ui.alpha = alpha;
                split_lines(ui, rect, row.y + head, area.x);
            }
            let field = shelf.map(|at| {
                let (field, rest) = self.library_bar(ui, p, at, area, focused);
                area = rest;
                field
            });
            let sought = shelf.filter(|_| !self.library_query(ui).is_empty());
            let free = focused && p.adding.is_none() && p.file.as_ref().is_none_or(|f| !f.focus);
            let (whole, focused) = (focused, focused && (sought.is_some() || shelf.is_none() || !self.library.typing));
            if let Some(at) = sought {
                self.library_results(ui, v, p, at, area, focused);
            } else if history > 1.0 && p.artifacts {
                self.artifacts_card(ui, v.store, p, area);
            } else if history > 1.0 && p.cloud {
                action = self.cloud_card(ui, p, area, focused);
            } else if history > 1.0 && p.claude {
                self.claude_card(ui, p, area, focused, None);
            } else if history > 1.0 && p.tasks {
                action = self.tasks_card(ui, v, p, area);
            } else if history > 1.0 && (p.skills || p.plugins) {
                self.skills_card(ui, p, area, focused);
            } else if history > 1.0 && p.connectors {
                self.connectors_card(ui, p, area, focused);
            } else if history > 1.0 && p.setup {
                action = self.setup_card(ui, p, area, focused);
            } else if history > 1.0 && p.remotes {
                self.remotes_card(ui, p, area, focused);
            } else if history > 1.0 && p.memory {
                self.memory_card(ui, p, area, focused);
            } else if history > 1.0 && p.projects {
                action = self.projects_card(ui, v, p, area, focused);
            } else if history > 1.0 && p.history {
                match self.history.draw(ui, &mut p.scroll, area, focused) {
                    Some(super::history::Event::Insights) => self.insights(None),
                    Some(super::history::Event::Open(path)) => _ = crate::platform::open(path),
                    None => {}
                }
            } else if history > 1.0 && p.system {
                self.system_card(ui, v.store, p, area, focused);
            } else if history > 1.0 && p.doctor {
                self.doctor_card(ui, p, area, focused);
            } else if history > 1.0 && p.dashboard {
                self.dashboard_card(ui, v, p, area, focused);
            } else if history > 1.0 && p.about {
                self.about_card(ui, p, area);
            } else if history > 1.0 && p.report.is_some() {
                self.report_card(ui, p, area, focused);
            } else if history > 1.0 && p.notes {
                self.notes_card(ui, p, area, focused);
            } else if history > 1.0 && p.imports {
                action = self.imports_card(ui, v.store, p, area, focused).or(action);
            } else if history > 1.0 && p.devices {
                self.devices_card(ui, p, area, focused);
            } else if history > 1.0 && p.workflows {
                self.workflows_card(ui, p, area, focused);
            } else if history > 1.0 && p.source {
                action = self.source_card(ui, v, p, area, focused);
            } else if history > 1.0 && p.worktrees {
                self.worktrees_card(ui, v, p, area, focused);
            } else if history > 1.0 && p.rules {
                self.rules_card(ui, p, area, focused);
            } else if history > 1.0 {
                self.schedules_card(ui, p, area);
            }
            if let Some((g, at)) = group.filter(|_| free) {
                let tabs = GROUPS[g].tabs;
                self.turn_to = self.tab_step(ui).map(|s| tabs[cycle(at, s, tabs.len())].0).or(self.turn_to);
            }
            if whole && ui.key(NamedKey::Escape) {
                (p.closing, self.open) = (true, false);
            }
            if let Some((field, at)) = field.zip(shelf) {
                let name = GROUPS[library_card::LIBRARY].tabs[at].2;
                let (ghost, tip) = match self.library.here {
                    _ if at >= library_card::SEARCHED => ("Search the library".to_string(), "Searches Artifacts, Skills, Plugins and Connectors (Ctrl+F)".into()),
                    true => (format!("Search {name}"), format!("Searches only {name} (Ctrl+F). Press Ctrl+F again for the whole library")),
                    false => ("Search the library".to_string(), format!("Searches Artifacts, Skills, Plugins and Connectors (Ctrl+F). Press Ctrl+F again for only {name}")),
                };
                search_bar(ui, self.library.input, field, whole && self.library.typing, &ghost, &tip, "library");
            }
            ui.alpha = 1.0;
            return action;
        } else if p.settings {
            let row = Rect::new(x, rect.y, inner_w, head);
            let pin = self.header_buttons(ui, p, row, focused, "settings", "settings");
            ui.text_in(GEAR, row, small, DIM, Font::Icon, None);
            let title = Rect { x: x + ui.px(S24), w: pin.x - x - ui.px(S32), ..row };
            ui.text_in("Settings", title, ui.px(14.0), TEXT, Font::Title, Some(title));
            ui.describe("settings-title", Role::Label, "Settings", title);
            p.handle = Rect { w: pin.x - x, ..row };
            if history > 1.0 {
                let body = below_line(ui, Rect::new(x, row.y + head, inner_w, history));
                split_lines(ui, rect, row.y + head, x + ui.px(RAIL_W + S32));
                action = self.settings(ui, p, body, focused);
            }
            if focused && ui.key(NamedKey::Escape) {
                (p.closing, self.open) = (true, false);
            }
            ui.alpha = 1.0;
            return action;
        } else {
            let row = Rect::new(x, rect.y, inner_w, head);
            let end = if p.slotted && p.dock_t >= 1.0 { self.header_buttons(ui, p, row, focused, "chat", "new-chat-close").x - ui.px(S8) } else { x + inner_w };
            let row = Rect { w: end - x, ..row };
            p.handle = row;
            let lead = p.lead.as_ref().and_then(|f| self.config.projects.iter().position(|x| x.folder == *f));
            let (target, mut settings) = match lead {
                Some(i) => {
                    let mut c = self.config.clone();
                    c.use_project(i);
                    (format!("New coordinator of {}", c.projects[i].name), new_agent(&c).1)
                }
                None => new_agent(&self.config),
            };
            let left = if lead.is_some() { 0.0 } else { self.rule_chip(ui, p, row, focused, &mut settings) };
            let sw = ui.measure(&settings, small, Font::Text);
            let mut row = row;
            if lead.is_some() {
                ui.text_in(projects::PROJECTS, row, small, DIM, Font::Icon, None);
                row = Rect { x: row.x + ui.px(S24), w: row.w - ui.px(S24), ..row };
            }
            let fits = (!p.slotted && lead.is_none()) || ui.measure(&target, ui.px(14.0), Font::Title) + ui.px(12.0) + sw + left <= row.w;
            let title = Rect { w: (row.w - left - if fits { sw + ui.px(12.0) } else { 0.0 }).max(0.0), ..row };
            let shown = ui.fit(&target, ui.px(14.0), Font::Title, title.w);
            ui.text_in(&shown, title, ui.px(14.0), TEXT, Font::Title, Some(title));
            if fits {
                ui.text_in(&settings, Rect { x: end - sw, ..row }, small, DIM, Font::Text, None);
            }
            ui.describe("target", Role::Label, format!("{target}, {settings}"), row);
        }

        let (x, inner_w) = (lx, lw);
        let low = Rect::new(lx - pad, crown, lw + pad * 2.0, input_y + typed - crown);
        let (rect, outer) = if docked > 0.0 { (low, low) } else { (Rect { w: col + pad * 2.0, ..rect }, Rect { w: col + pad * 2.0 + g * 2.0, ..outer }) };
        let held = ui.input.cursor;
        if field.is_some() {
            ui.alpha = seen * fade;
        }
        if hidden {
            ui.input.cursor = None;
        }
        if blocked.is_none() {
            let (kept, found) = take_images(&ui.inputs[p.input].text());
            if !found.is_empty() {
                ui.set_input(p.input, &kept);
                for f in found {
                    if !p.images.contains(&f) {
                        p.images.push(f);
                    }
                }
            }
        }
        if !p.images.is_empty() {
            let side = ui.px(56.0);
            let view = Rect::new(x, input_y - thumbs + ui.px(S8), inner_w, side);
            let all = p.images.len() as f32 * (side + ui.px(8.0)) - ui.px(8.0);
            let over = (all - view.w).max(0.0);
            let wheel = if over > 0.0 && ui.hovered(view) { std::mem::take(&mut ui.input.scroll) + std::mem::take(&mut ui.input.pan) } else { 0.0 };
            let s = &mut p.strip;
            self.compose |= field.is_some() && all > s.content;
            s.target = if all > s.content { over } else { super::wheeled(s.pos, s.target, -wheel * ui.px(60.0)).clamp(0.0, over) };
            s.content = all;
            ease(&mut s.pos, s.target, super::SCROLL_RATE, ui.dt);
            let mut tx = x - s.pos.min(over).round();
            let mut removed = None;
            for (k, path) in p.images.iter().enumerate() {
                let whole = Rect::new(tx, view.y, side, side);
                tx += side + ui.px(8.0);
                let r = whole.intersect(&view);
                if r.w < 1.0 {
                    continue;
                }
                if !ui.image(path, whole, ui.px(ROUND), Some(view)) {
                    ui.fill(r, ui.px(ROUND), super::KEY);
                    let w = ui.measure(IMAGE, small, Font::Icon);
                    ui.text_in(IMAGE, Rect { x: whole.x + (whole.w - w) * 0.5, ..whole }, small, DIM, Font::Icon, Some(view));
                }
                let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                if ui.hovered(r) && r.w >= ui.px(24.0) {
                    let dot = Rect::new(r.x + r.w - ui.px(20.0), r.y + ui.px(4.0), ui.px(16.0), ui.px(16.0));
                    ui.fill(dot, ui.px(8.0), veil(super::SCRIM, 0.7));
                    let w = ui.measure(CROSS, ui.px(8.0), Font::Icon);
                    ui.text_in(CROSS, Rect { x: dot.x + (dot.w - w) * 0.5, ..dot }, ui.px(8.0), TEXT, Font::Icon, None);
                }
                ui.hint(r, &format!("{name}, click to remove"));
                ui.describe(format!("image:{k}"), Role::Button, format!("Attached image {name}, remove"), r);
                if ui.clicked(r) {
                    removed = Some(k);
                }
            }
            if let Some(k) = removed {
                p.images.remove(k);
            }
        }
        if let Some(back) = p.outside.as_mut().and_then(|o| o.saved(ui.time)) {
            ui.edit_input(p.input, &back);
        }
        if strip > 0.0 {
            action = self.strip(ui, p, Rect::new(x, input_y - strip + ui.px(3.0), inner_w, ui.px(24.0)), &chips, &here).or(action);
        }
        let asking = agent.is_some_and(|a| self.rewind_menu.as_ref().is_some_and(|m| m.0 == a.id && m.4.is_some() && !m.3.closing));
        let typing = focused && !ui.drafting() && blocked.is_none() && !asking && !p.finding && !p.file.as_ref().is_some_and(|f| f.focus) && !(self.asked.typing && agent.is_some_and(|a| a.pending_permission.as_ref().is_some_and(|q| q.tool == "AskUserQuestion")));
        if field.is_some() {
            let keyed = typing && ui.input.keys.iter().any(|k| matches!(k, Key::Text(_) | Key::Preedit(_)) || *k == Key::Shortcut("Ctrl+V".into()));
            self.compose |= keyed || self.dictation.iter().chain(&self.ending).any(|d| d.0 == p.input) || (focused && self.drop.is_some()) || p.editing.is_some() || p.comment_on.is_some();
        }
        if sending && !asking {
            ui.input.keys.push(Key::Named(NamedKey::Enter));
        }
        if typing {
            let paste = ui.input.keys.iter().position(|k| *k == Key::Shortcut("Ctrl+V".into()));
            if let Some((k, (kept, found))) = paste.and_then(|k| Some((k, take_images(&super::input::pasted()?)))) {
                let folded = draft::fold(&mut p.pastes, &kept);
                if !found.is_empty() || folded != kept {
                    ui.input.keys[k] = Key::Text(folded);
                }
                p.images.extend(found.into_iter().filter(|f| !p.images.contains(f)).collect::<Vec<_>>());
            }
            ui.type_ahead(p.input);
        }
        let text = ui.inputs[p.input].text();
        let ghost = agent.and_then(|a| a.suggestion.clone()).filter(|_| text.is_empty() && blocked.is_none() && !waits && p.editing.is_none());
        if focused {
            let listening = self.dictation.as_ref().is_some_and(|d| d.0 == p.input);
            if blocked.is_none() && (shortcut(ui, self.config.key("dictate")) || (listening && ui.key(NamedKey::Escape))) {
                self.dictate(p.input, hint(agent, &text));
            }
            if blocked.is_none() && sub.is_none() && shortcut(ui, self.config.key("talk")) {
                self.talk(p.input, agent, &text);
            }
            if blocked.is_none() && shortcut(ui, self.config.key("stash")) {
                let now = Draft { text: text.clone(), pastes: std::mem::take(&mut p.pastes), images: std::mem::take(&mut p.images) };
                let back = self.stashes.remove(&here).unwrap_or_default();
                if !now.is_empty() {
                    self.stashes.insert(here.clone(), now);
                }
                ui.edit_input(p.input, &back.text);
                (p.pastes, p.images) = (back.pastes, back.images);
            }
            if blocked.is_none() && p.outside.is_none() && shortcut(ui, self.config.key("editor")) {
                match Outside::open(&text, p.input, self.repos.demo.is_some(), ui.time) {
                    Ok(o) => p.outside = Some(o),
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                }
            }
            let folder = agent.map(|a| a.folder.clone()).or(self.config.folder.clone()).unwrap_or_default();
            if !self.commands.contains_key(&folder) {
                self.want = Some(folder.clone());
            }
            let commands = self.commands.get(&folder).filter(|l| !l.is_empty()).unwrap_or(&self.latest_commands);
            let mut found = if blocked.is_some() || sub.is_some() { Vec::new() } else { matches(commands, &text) };
            let known = |q: &str| crate::agents::slash::NATIVE.iter().map(|n| n.0).chain(commands.iter().map(|c| c.0.as_str())).any(|n| n == q);
            let unknown = blocked.is_none() && sub.is_none() && found.is_empty() && text.strip_prefix('/').is_some_and(|q| !q.is_empty() && !q.contains(char::is_whitespace) && !known(q));
            let token = text.rfind(char::is_whitespace).map_or(0, |i| i + 1);
            let at = text[token..].strip_prefix('@').filter(|_| blocked.is_none() && found.is_empty() && !folder.as_os_str().is_empty());
            if let Some(q) = at {
                let files = self.files.entry(folder.clone()).or_insert_with(|| walk(&folder));
                found = agent.filter(|_| token == 0).map_or(Vec::new(), |a| crate::agents::relay::menu(v.store, a, q));
                found.extend(fuzzy(files, q).into_iter().filter(|f| f[1..] != *q));
            }
            if let Some(g) = ghost.as_ref().filter(|_| found.is_empty() && (ui.key(NamedKey::Tab) || ui.key(NamedKey::ArrowRight))) {
                ui.edit_input(p.input, g);
            }
            let tab = !found.is_empty() && ui.key(NamedKey::Tab);
            let recalled = p.recall.filter(|&i| self.prompts.get(i) == Some(&text));
            if found.is_empty() && blocked.is_none() && (text.is_empty() || recalled.is_some()) && ui.key(NamedKey::ArrowUp) {
                if let Some(a) = agent.filter(|_| recalled.is_none()) {
                    let mut said: Vec<String> = a.messages.iter().filter(|m| m.user && !self.prompts.contains(&m.text)).map(|m| m.text.clone()).collect();
                    said.dedup();
                    self.prompts.splice(0..0, said);
                    let over = self.prompts.len().saturating_sub(PROMPTS);
                    self.prompts.drain(..over);
                }
                let at = recalled.unwrap_or(self.prompts.len());
                if at > 0 {
                    p.recall = Some(at - 1);
                    ui.set_input(p.input, &self.prompts[at - 1]);
                }
            } else if blocked.is_none() && !ui.vim_normal(p.input) && shortcut(ui, "Ctrl+R") {
                if recalled.is_none() {
                    p.search = text.trim().to_lowercase();
                }
                let before = recalled.unwrap_or(self.prompts.len());
                match self.prompts[..before].iter().rposition(|old| old.to_lowercase().contains(&p.search)) {
                    Some(i) => {
                        p.recall = Some(i);
                        ui.set_input(p.input, &self.prompts[i]);
                    }
                    None => self.notice = Some(format!("No earlier prompt contains \"{}\"", p.search)),
                }
            } else if let Some(i) = recalled.filter(|_| ui.key(NamedKey::ArrowDown)) {
                p.recall = (i + 1 < self.prompts.len()).then_some(i + 1);
                ui.set_input(p.input, p.recall.map_or("", |i| self.prompts[i].as_str()));
            }
            let below = ui.menu_rows(outer).1 >= super::MENU_FLOOR;
            let tall = Rect { y: outer.y, h: outer.h, ..rect };
            let anchor = if below { tall } else { Rect { y: crown, h: outer.y + outer.h - crown, ..rect } };
            if !found.is_empty() {
                self.complete.closing = false;
                let picked = ui.menu(&mut self.complete, anchor, !below, rect.w, &found);
                if let Some(i) = picked.or(tab.then_some(self.complete.sel)) {
                    let keep = if at.is_some() { &text[..token] } else { "" };
                    ui.set_input(p.input, &format!("{keep}{} ", found[i].split('\t').next().unwrap_or_default()));
                }
                self.shown = found;
            } else {
                if unknown {
                    (self.complete, self.shown) = (Menu::default(), Vec::new());
                    let h = ui.px(ROW_HEAD);
                    let r = Rect::new(rect.x, outer.y - ui.px(8.0) - h, rect.w, h);
                    ui.popup(r, ui.px(ROUND_CARD), 1.0);
                    ui.occlude(r);
                    ui.text_in("No commands match", Rect { x: r.x + ui.px(16.0), ..r }, size, DIM, Font::Text, None);
                    ui.describe("no-commands", Role::Label, "No commands match", r);
                }
                if !self.shown.is_empty() {
                    self.complete.closing = true;
                    ui.menu(&mut self.complete, anchor, !below, rect.w, &self.shown);
                    if self.complete.done() {
                        (self.complete, self.shown) = (Menu::default(), Vec::new());
                    }
                }
            }
            let comment = p.comment_on.clone().filter(|_| !text.trim().is_empty() && !ui.input.mods.shift_key());
            let resend = p.editing.as_ref().filter(|_| blocked.is_none() && sub.is_none() && !ui.input.mods.shift_key() && !(text.trim().is_empty() && p.images.is_empty())).map(|e| (e.0.clone(), e.2));
            let mut sent = false;
            if asking {
            } else if ui.vim_escape(p.input, self.config.vim && blocked.is_none()) {
            } else if p.editing.is_some() && ui.key(NamedKey::Escape) {
                let draft = p.editing.take().map(|e| e.1).unwrap_or_default();
                ui.set_input(p.input, &draft);
            } else if let Some(((at, anchor), a)) = resend.zip(agent).filter(|_| ui.key(NamedKey::Enter)) {
                self.rewind_menu = Some((a.id.clone(), at, anchor, Menu { right: true, ..Menu::default() }, Some(attach(draft::unfold(text.trim(), &p.pastes).trim(), &p.images, &folder)), None));
            } else if p.comment_on.is_some() && ui.key(NamedKey::Escape) {
                p.comment_on = None;
            } else if let Some((path, line, sign)) = comment.filter(|_| ui.key(NamedKey::Enter)) {
                let id = agent.map_or(String::new(), |a| a.id.clone());
                self.notes.entry(id).or_default().push(inspect::Note { path, line, sign, text: text.trim().to_string() });
                inspect::save_notes(&self.notes);
                ui.set_input(p.input, "");
                p.comment_on = None;
            } else if zoom > 0.0 && self.zoom.as_ref().is_some_and(|z| !z.leaving) && ui.key(NamedKey::Escape) {
                self.toggle_zoom();
            } else if field.is_some() && self.compose && !(p.slotted && text.is_empty() && p.images.is_empty()) && ui.key(NamedKey::Escape) {
                self.compose = false;
            } else if (dock < 1.0 || p.slotted) && ui.key(NamedKey::Escape) {
                (p.closing, self.open) = (true, false);
            } else if blocked.is_none() && !ui.input.mods.shift_key() && p.images.iter().any(|f| crate::remote::seen(&folder, f).is_none()) && ui.key(NamedKey::Enter) {
                (self.notice_ok, self.notice) = (false, Some("Images on this PC cannot reach an SSH machine: remove them, or copy them there and give the path".into()));
            } else if blocked.is_none() && !ui.input.mods.shift_key() && ui.key(NamedKey::Enter) && !(text.trim().is_empty() && p.images.is_empty()) {
                let prompt = attach(draft::unfold(text.trim(), &std::mem::take(&mut p.pastes)).trim(), &std::mem::take(&mut p.images), &folder);
                (p.outside, sent) = (None, true);
                self.prompts.retain(|old| *old != prompt);
                self.prompts.push(prompt.clone());
                if self.prompts.len() > PROMPTS {
                    self.prompts.remove(0);
                }
                if let Some(file) = crate::config::prompts_path().filter(|_| self.repos.demo.is_none()) {
                    _ = file.parent().map(std::fs::create_dir_all);
                    _ = std::fs::write(file, serde_json::to_string(&self.prompts).unwrap_or_default());
                }
                p.recall = None;
                let memory = prompt.strip_prefix('#').filter(|m| !m.contains('\n') && !m.starts_with('#')).map(str::trim).filter(|m| !m.is_empty());
                let run = prompt.strip_prefix('!').map(str::trim).filter(|c| !c.is_empty());
                if let Some(s) = sub {
                    match crate::agents::relay::send(v.store, &s.id, &prompt) {
                        Ok((root, said)) => {
                            ui.set_input(p.input, "");
                            action = Some(Action::Send(root, said));
                        }
                        Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                    }
                } else if memory.is_some_and(|line| self.nova_line(&folder, line)) {
                    ui.set_input(p.input, "");
                } else if let Some(line) = memory {
                    ui.set_input(p.input, "");
                    let file = crate::remote::local(&folder).unwrap_or_default().join("CLAUDE.md");
                    let far = crate::remote::local(&folder).is_none().then(|| std::io::Error::other("it is on an SSH machine, so ask the agent to add the line there"));
                    let added = far.map_or_else(|| std::fs::OpenOptions::new().create(true).append(true).open(&file).and_then(|mut f| std::io::Write::write_all(&mut f, format!("\n- {line}\n").as_bytes())), Err);
                    self.notice_ok = added.is_ok();
                    self.notice = Some(match added {
                        Ok(()) => format!("Added to {}", file.display()),
                        Err(e) => format!("Could not add to CLAUDE.md: {e}"),
                    });
                } else if let Some((name, args)) = crate::agents::slash::native(&prompt) {
                    ui.set_input(p.input, "");
                    if agent.is_none() {
                        (p.closing, self.open) = (true, false);
                    }
                    action = Some(Action::Slash(agent.map(|a| a.id.clone()), name.into(), args.into()));
                } else if let Some(command) = run {
                    ui.set_input(p.input, "");
                    let (done, target, command, dir) = (self.shelled.clone(), agent.map(|a| a.id.clone()), command.to_string(), folder.clone());
                    std::thread::spawn(move || {
                        let mut cmd = crate::agents::statusline::shell();
                        cmd.arg(&command).current_dir(&dir);
                        #[cfg(windows)]
                        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
                        let far = crate::remote::split(&dir).is_some();
                        let out = if far { crate::remote::output(&dir, &["sh", "-c", &command], None) } else { cmd.output() }.map_or_else(|e| e.to_string(), |o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)));
                        let mut out: String = out.trim_end().chars().take(SHELL_CHARS).collect();
                        if out.is_empty() {
                            out = "(no output)".into();
                        }
                        done.lock().unwrap().push((target, format!("I ran `{command}` in the shell:\n```\n{out}\n```")));
                    });
                    if agent.is_none() {
                        (p.closing, self.open) = (true, false);
                    }
                } else if let Some(Err(e)) = agent.and_then(|a| crate::agents::relay::to(v.store, a, &prompt)) {
                    (self.notice_ok, self.notice) = (false, Some(e));
                } else {
                    let prompt = agent.and_then(|a| crate::agents::relay::to(v.store, a, &prompt)).and_then(Result::ok).map_or(prompt, |r| r.1);
                    match agent {
                        Some(a) if waits || (a.busy() && !ui.input.mods.control_key()) => {
                            ui.set_input(p.input, "");
                            crate::agents::relay::enqueue(self.queued.entry(a.id.clone()).or_default(), &prompt);
                        }
                        Some(a) => {
                            ui.set_input(p.input, "");
                            action = Some(Action::Send(a.id.clone(), prompt));
                        }
                        None => {
                            (p.closing, p.sent, self.open) = (true, true, false);
                            self.unrouted = self.skip_rule.take().is_some_and(|s| crate::workflows::routed(&self.config, crate::workflows::Act::NewChat, &prompt).is_some_and(|r| r.name == s));
                            action = Some(match p.lead.take() {
                                Some(folder) => Action::Lead(folder, prompt),
                                None => Action::Launch(prompt),
                            });
                        }
                    }
                }
            } else if text.is_empty() && agent.is_some_and(|a| self.queued.contains_key(&a.id)) && ui.key(NamedKey::Backspace) {
                ui.set_input(p.input, &agent.and_then(|a| self.queued.remove(&a.id)).map(|q| crate::agents::relay::queued(&q, crate::agents::relay::typed, "\n\n")).unwrap_or_default());
            }
            if let Some(back) = (sent && !p.closing && ui.inputs[p.input].text().is_empty()).then(|| self.stashes.remove(&here)).flatten() {
                ui.set_input(p.input, &back.text);
                (p.pastes, p.images) = (back.pastes, back.images);
            }
        }
        let text = ui.inputs[p.input].text();
        let mic = if blocked.is_none() { ui.px(S32) } else { 0.0 };
        let tail = (mic * fade).round();
        let inner = Rect::new(x, input_y + pad - dip, inner_w - mic - tail, PROMPT_LINES as f32 * line);
        let dictate_key = self.config.key("dictate").to_string();
        if blocked.is_none() && !hidden {
            let b = Rect::new(x + inner_w - ui.px(24.0), inner.y + ((line - ui.px(24.0)) * 0.5).round(), ui.px(24.0), ui.px(24.0));
            let ready = !text.trim().is_empty() || (!p.images.is_empty() && p.comment_on.is_none());
            ui.fill(b, ui.px(ROUND), if ready { ACTION_FILL } else { super::KEY });
            if ready {
                ui.button(b);
                p.send = b;
            }
            let w = ui.measure(super::sessions::MESSAGE, small, Font::Icon);
            ui.text_in(super::sessions::MESSAGE, Rect { x: (b.x + (b.w - w) * 0.5).round(), ..b }, small, if ready { TEXT } else { super::FAINT }, Font::Icon, None);
            let tip = match agent {
                _ if p.comment_on.is_some() => "Add the comment (Enter)",
                _ if p.editing.is_some() => "Resend (Enter)",
                Some(_) if waits => "Send when it is idle (Enter)",
                Some(a) if a.busy() && sub.is_none() => "Send when this turn ends (Enter), or now (Ctrl+Enter)",
                _ => "Send (Enter)",
            };
            ui.hint(b, tip);
            let node = ui.access.len();
            ui.describe("send", Role::Button, tip, b);
            ui.access[node].value = (!ready).then(|| "nothing to send".into());
        }
        if blocked.is_none() {
            let dimmed = (ui.alpha, ui.input.cursor);
            if field.is_some() {
                (ui.alpha, ui.input.cursor) = (seen, held);
            }
            let sunk = field.map_or(0.0, |f| (lines - 1) as f32 * line * (1.0 - f.2) * docked).round();
            let b = Rect::new(x + inner_w - tail - mic + ui.px(S8), inner.y + sunk + ((line - ui.px(24.0)) * 0.5).round(), mic - ui.px(S8), ui.px(24.0));
            if ui.button(b) {
                self.dictate(p.input, hint(agent, &text));
            }
            let on = self.dictation.as_ref().is_some_and(|d| d.0 == p.input);
            if on {
                let orb = ui.px(16.0);
                ui.orb(Rect::new((b.x + (b.w - orb) * 0.5).round(), (b.y + (b.h - orb) * 0.5).round(), orb, orb), orb);
            } else {
                let w = ui.measure(MIC, small, Font::Icon);
                ui.text_in(MIC, Rect { x: (b.x + (b.w - w) * 0.5).round(), ..b }, small, DIM, Font::Icon, None);
            }
            let talk_key = self.config.key("talk");
            let tip = match (on, &self.talk) {
                (true, Some(_)) => format!("End voice chat ({talk_key} or Esc)"),
                (true, None) => format!("Stop dictation ({dictate_key} or Esc)"),
                _ if sub.is_some() => format!("Dictate with your microphone ({dictate_key})"),
                _ => format!("Dictate with your microphone ({dictate_key}), or talk with this chat by voice ({talk_key})"),
            };
            ui.hint(b, &tip);
            let node = ui.access.len();
            ui.describe("dictate", Role::Button, tip, b);
            ui.access[node].value = on.then(|| self.talk.as_ref().map_or("listening", Talk::state).into());
            (ui.alpha, ui.input.cursor) = dimmed;
        }
        let listening = self.dictation.as_ref().is_some_and(|d| d.0 == p.input);
        let dropping = focused && blocked.is_none() && self.drop.is_some();
        if dropping {
            let edge = ui.px(4.0);
            ui.dashed(Rect::new(rect.x + edge, input_y + edge, rect.w - edge * 2.0, lines as f32 * line + pad * 2.0 - dip * 2.0 - edge * 2.0));
        }
        let commenting = p.comment_on.as_ref().map(|(path, line, _)| {
            let name = Path::new(path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
            format!("Comment on {name} line {line}, Enter adds it, Esc cancels")
        });
        let editing = p.editing.as_ref().map(|_| "Editing an earlier message, Enter resends it, Esc cancels");
        let suggested = ghost.filter(|_| !dropping).map(|g| format!("{g}   Tab takes it"));
        let shows = format!("Message this agent, {} shows its history", self.config.key("fold"));
        let steers = format!("Enter holds it until this turn ends, Ctrl+Enter sends it now, {} stops", self.config.key("stop"));
        let passes = sub.map_or(String::new(), |s| format!("Message {}, the main agent passes it on", crate::agents::relay::name(s)));
        let hint = blocked.or(commenting.as_deref()).or(editing).or(suggested.as_deref()).unwrap_or(match agent {
            _ if dropping => "Drop the files to add them to this message",
            Some(_) if sub.is_some() => &passes,
            Some(a) if a.pending_permission.as_ref().is_some_and(|q| q.tool == "ExitPlanMode") => "Feedback for Keep planning, Enter sends it",
            Some(_) if waits => "Running elsewhere, Enter queues a message until it is idle",
            Some(a) if stoppable(v, a) => &steers,
            Some(a) if a.pending_permission.is_some() => "Waiting on your answer above, Allow or Deny to continue",
            Some(_) if resumes => "Message to resume this session in Nova",
            Some(_) => &shows,
            None if p.lead.is_some() => "Tell it what you want done",
            None => "Ask a new agent, or type / for commands",
        });
        let normal = blocked.is_none() && ui.vim_normal(p.input);
        let heard = match &self.talk {
            Some(Talk::Listening) => "Voice chat: listening, pause to send. Esc ends it".into(),
            Some(Talk::Thinking(_)) => "Voice chat: waiting for the reply. Esc ends it".into(),
            Some(Talk::Speaking(_)) => "Voice chat: reading the reply aloud. Esc ends it".into(),
            None => format!("Listening: speak, then {dictate_key} or Esc stops"),
        };
        let hint = if listening && blocked.is_none() { &heard } else if normal && !dropping { "Vim normal mode: i to type" } else { hint };
        if blocked.is_some() || text.is_empty() {
            let indent = if dropping && agent.is_none() { (pad * 0.5).round() } else if normal { (size * 0.55).round() + ui.px(4.0) } else { ui.caret_room() };
            ui.text(hint, Vec2::new(inner.x + indent, inner.y), size, DIM, Font::Text, Some(inner));
        }
        let access = ui.access.len();
        ui.describe("prompt", if blocked.is_some() { Role::Label } else { Role::MultilineTextInput }, hint, Rect { h: lines as f32 * line, ..inner });
        ui.access[access].value = Some(text);
        match (blocked, focused) {
            (Some(_), true) => ui.input.keys.clear(),
            (None, true) if typing => {
                use crate::voice::{Heard, Live, spaced};
                let (mut said, mut failed, vim, talking) = (String::new(), false, ui.vim_normal(p.input), self.talk.is_some());
                for (_, d) in self.dictation.iter_mut().chain(self.ending.iter_mut()).filter(|d| d.0 == p.input) {
                    let around = ui.inputs[p.input].around_caret();
                    for h in d.take() {
                        let (t, done) = match h {
                            Heard::Text(t) if talking || vim => {
                                said = format!("{said} {t}");
                                continue;
                            }
                            Heard::Partial(_) if talking || vim => continue,
                            Heard::Text(t) => (t, true),
                            Heard::Partial(t) => (t, false),
                            Heard::Note(n) => {
                                (self.notice_ok, self.notice) = (true, Some(n));
                                continue;
                            }
                            Heard::Failed(e) => {
                                (failed, d.ended, self.notice_ok, self.notice) = (true, true, false, Some(e));
                                continue;
                            }
                        };
                        match d.live.as_mut() {
                            Some(l) if l.done => {
                                let typed = spaced(l.at, &l.text);
                                let at = (typed.chars().last().or(l.at.0), l.at.1);
                                ui.input.keys.push(Key::Text(typed));
                                d.live = Some(Live::new(at, t, done));
                            }
                            Some(l) => l.revise(t, done),
                            None if t.trim().is_empty() => {}
                            None => d.live = Some(Live::new(around, t, done)),
                        }
                    }
                    if let Some(l) = d.live.as_mut() {
                        l.done |= d.ended;
                        let left = l.text.chars().count() as f32 - l.typed;
                        l.typed = if ui.reduced { f32::MAX } else { l.typed + ui.dt * (TYPED_PER_SECOND).max(left / 0.5) };
                        if l.done && l.typed >= l.text.chars().count() as f32 {
                            let typed = spaced(l.at, &l.text);
                            ui.input.keys.push(if typed.is_empty() { Key::Preedit(typed) } else { Key::Text(typed) });
                            d.live = None;
                        } else {
                            let shown = spaced(l.at, &l.text.chars().take(l.typed as usize).collect::<String>());
                            if shown != l.shown {
                                ui.input.keys.push(Key::Preedit(shown.clone()));
                                l.shown = shown;
                            }
                        }
                    }
                }
                if failed && let Some(d) = self.dictation.take_if(|d| d.1.ended) {
                    self.ending.push(d);
                }
                self.ending.retain(|d| !d.1.ended || d.1.live.is_some());
                if let (Some(talk), Some(a), Some((_, d))) = (self.talk.as_mut(), agent, self.dictation.as_ref()) {
                    match talk {
                        Talk::Listening if !said.trim().is_empty() => {
                            action = Some(Action::Send(a.id.clone(), said.trim().to_string()));
                            *talk = Talk::Thinking(false);
                        }
                        Talk::Thinking(started) if a.busy() => *started = true,
                        Talk::Thinking(true) => {
                            d.hint(self::hint(agent, ""));
                            *talk = Talk::Speaking(crate::voice::Speech::say(reply(a), self.config.voice.clone()));
                        }
                        Talk::Speaking(s) if s.done() => *talk = Talk::Listening,
                        _ => {}
                    }
                    d.pause(!matches!(talk, Talk::Listening));
                    said.clear();
                }
                if said.trim().is_empty() {
                } else if ui.vim_normal(p.input) {
                    let now = ui.inputs[p.input].text();
                    ui.edit_input(p.input, &format!("{now}{}", crate::voice::spaced((now.chars().last(), None), &said)));
                } else {
                    ui.input.keys.push(Key::Text(crate::voice::spaced(ui.inputs[p.input].around_caret(), &said)));
                }
                ui.field(p.input, inner, size, !hidden)
            }
            (None, _) => ui.input_text(p.input, inner),
            (Some(_), false) => {}
        }
        if hidden {
            ui.input.cursor = held;
        }
        ui.alpha = 1.0;
        action
    }

    fn dictate(&mut self, input: usize, hint: String) {
        self.talk = None;
        let same = self.dictation.as_ref().is_some_and(|d| d.0 == input);
        self.stop_dictation();
        if !same {
            self.dictation = Some((input, crate::voice::Dictation::start(hint, self.config.voice.clone())));
        }
    }

    pub fn stop_dictation(&mut self) {
        if let Some(d) = self.dictation.take() {
            d.1.finish();
            self.ending.push(d);
        }
    }

    fn talk(&mut self, input: usize, agent: Option<&Agent>, typed: &str) {
        if self.talk.is_some() && self.dictation.as_ref().is_some_and(|d| d.0 == input) {
            (self.talk, self.dictation) = (None, None);
        } else if cfg!(unix) {
            (self.notice_ok, self.notice) = (false, Some("Voice chat uses Windows speech, so it is not available on this system".into()));
        } else if let Some(a) = agent {
            self.dictation = Some((input, crate::voice::Dictation::start(hint(agent, typed), self.config.voice.clone())));
            self.talk = Some(if a.busy() { Talk::Thinking(true) } else { Talk::Listening });
        } else {
            (self.notice_ok, self.notice) = (false, Some("Voice chat talks with an open chat: send it a first message, then start voice chat".into()));
        }
    }

    fn strip(&mut self, ui: &mut Ui, p: &mut Panel, row: Rect, chips: &[(usize, usize, usize)], here: &str) -> Option<Action> {
        let small = ui.px(12.0);
        let mut tx = row.x;
        let mut action = None;
        if let Some(q) = self.queued.get(here).cloned() {
            let said = crate::agents::relay::queued(&q, crate::agents::relay::shown, " ").replace('\n', " ");
            let buttons = [("Edit", "Edit: put the held message back in the box; Enter holds it again"), ("Send now", "Send now: the agent reads it at its next step")];
            let room = buttons.iter().map(|b| ui.measure(b.0, small, Font::Label) + ui.px(S16 + 2.0)).sum::<f32>();
            let label = ui.fit(&format!("Held until this turn ends: {said}"), small, Font::Text, (row.w * 0.7 - room).max(ui.px(60.0)));
            let r = Rect { x: tx, w: ui.measure(&label, small, Font::Text) + ui.px(S24) + room, ..row };
            ui.fill(r, ui.px(ROUND), super::KEY);
            ui.text_in(&label, Rect { x: r.x + ui.px(S12), ..r }, small, DIM, Font::Text, None);
            ui.describe("held", Role::Label, format!("Held until this turn ends: {said}"), r);
            let mut bx = r.x + ui.px(S12) + ui.measure(&label, small, Font::Text) + ui.px(S8);
            for (word, about) in buttons {
                let b = Rect { x: bx, w: ui.measure(word, small, Font::Label) + ui.px(16.0), ..row };
                bx += b.w + ui.px(2.0);
                if word == "Send now" {
                    ui.fill(b, ui.px(ROUND), ACTION_FILL);
                }
                let hit = ui.button(b);
                ui.text_in(word, Rect { x: b.x + ui.px(8.0), ..b }, small, TEXT, Font::Label, None);
                ui.hint(b, about);
                ui.describe(format!("held:{word}"), Role::Button, about, b);
                if hit && word == "Edit" {
                    let typed = ui.inputs[p.input].text();
                    let back = crate::agents::relay::queued(&q, crate::agents::relay::typed, "\n\n");
                    self.queued.remove(here);
                    ui.set_input(p.input, &if typed.trim().is_empty() { back } else { format!("{back}\n\n{typed}") });
                } else if hit {
                    let (first, rest) = crate::agents::relay::dequeue(&q);
                    action = Some(Action::Send(here.to_string(), first.to_string()));
                    if rest.is_empty() {
                        self.queued.remove(here);
                    } else {
                        self.queued.insert(here.to_string(), rest.to_string());
                    }
                }
            }
            tx += r.w + ui.px(S8);
        }
        if p.outside.is_some() {
            let said = "Editing in your editor";
            let r = Rect { x: tx, w: ui.measure(said, small, Font::Text), ..row };
            ui.text_in(said, r, small, DIM, Font::Text, None);
            ui.describe("outside", Role::Label, "Editing in your editor; saving the file there brings the text back", r);
            tx += r.w + ui.px(S8);
            let mut done = None;
            for (finish, word, about) in [(true, "Done", "Done: take the text from your editor and stop watching"), (false, "Cancel", "Cancel: put back the text from before and stop watching")] {
                let r = Rect { x: tx, w: ui.measure(word, small, Font::Label) + ui.px(16.0), ..row };
                tx += r.w + ui.px(2.0);
                if ui.button(r) {
                    done = Some(finish);
                }
                ui.text_in(word, Rect { x: r.x + ui.px(8.0), ..r }, small, TEXT, Font::Label, None);
                ui.describe(format!("outside:{word}"), Role::Button, about, r);
            }
            if let Some(finish) = done {
                let back = p.outside.take().and_then(|o| if finish { o.read() } else { Some(o.before.clone()) });
                if let Some(t) = back {
                    ui.edit_input(p.input, &t);
                }
            }
            tx += ui.px(10.0);
        }
        let text = ui.inputs[p.input].text();
        let mut change = None;
        // shortcut: chips past the row's end are not drawn (Backspace still removes them), scroll the row if people paste that many
        for (n, &(s, e, i)) in chips.iter().enumerate() {
            let lines = p.pastes[i].lines().count();
            let label = format!("Pasted text · {lines} {}", if lines == 1 { "line" } else { "lines" });
            let r = Rect { x: tx, w: ui.measure(&label, small, Font::Text) + ui.px(64.0), ..row };
            tx += r.w + ui.px(S8);
            if r.x + r.w > row.x + row.w {
                break;
            }
            ui.fill(r, ui.px(ROUND), super::KEY);
            ui.text_in(&label, Rect { x: r.x + ui.px(S12), ..r }, small, TEXT, Font::Text, None);
            ui.describe(format!("paste:{n}"), Role::Label, label.clone(), r);
            for (k, icon, tip, put) in [(1.0, CHEVRON_DOWN, "Expand into the text", p.pastes[i].as_str()), (0.0, CROSS, "Remove this paste", "")] {
                let b = Rect { x: r.x + r.w - ui.px(26.0) - k * ui.px(24.0), w: ui.px(24.0), ..r };
                if ui.button(b) {
                    change = Some(format!("{}{put}{}", &text[..s], &text[e..]));
                }
                let w = ui.measure(icon, small, Font::Icon);
                ui.text_in(icon, Rect { x: b.x + (b.w - w) * 0.5, ..b }, small, DIM, Font::Icon, None);
                ui.hint(b, tip);
                ui.describe(format!("paste:{n}:{k}"), Role::Button, format!("{tip}: {label}"), b);
            }
        }
        if let Some(t) = change {
            ui.edit_input(p.input, &t);
        }
        if let Some(d) = self.stashes.get(here) {
            let key = self.config.key("stash");
            let said = "1 stashed draft";
            let w = ui.measure(said, small, Font::Text);
            let r = Rect { x: row.x + row.w - w, w, ..row };
            ui.text_in(said, r, small, DIM, Font::Text, None);
            ui.hint(r, &format!("{}. {key} brings it back, or it comes back after you send", inspect::short(&d.text.replace('\n', " "), 60)));
            ui.describe("stashed", Role::Label, format!("1 stashed draft, {key} brings it back"), r);
        }
        action
    }

    fn header_buttons(&self, ui: &mut Ui, p: &mut Panel, row: Rect, focused: bool, noun: &str, body: &str) -> Rect {
        let small = ui.px(13.0);
        let cross = |ui: &mut Ui, r: Rect| {
            let w = ui.measure(CROSS, ui.px(10.0), Font::Icon);
            ui.text_in(CROSS, Rect { x: (r.x + (r.w - w) * 0.5).round(), ..r }, ui.px(10.0), DIM, Font::Icon, None);
            ui.hint(r, &format!("Close this {noun} ({})", self.config.key("close")));
        };
        let chevron = Rect::new(row.x + row.w - ui.px(22.0), row.y + ui.px(4.0), ui.px(30.0), row.h - ui.px(8.0));
        let shut = chevron;
        let chevron = if p.card() && p.dock_t < 1.0 { Rect { x: chevron.x - ui.px(32.0), ..chevron } } else { chevron };
        let pin = Rect { x: chevron.x - ui.px(32.0), ..chevron };
        let pin_key = self.config.key("pin");
        if p.dock_t >= 1.0 {
            if ui.button(chevron) {
                p.closing = true;
            }
            cross(ui, chevron);
            ui.describe(body, Role::Button, format!("Close this {noun}"), chevron);
            return Rect { x: chevron.x + ui.px(4.0), ..chevron };
        }
        if ui.button(pin) | (focused && shortcut(ui, pin_key)) {
            p.pinned = !p.pinned;
        }
        let (verb, long) = if p.pinned { ("Unpin", format!("Unpin this {noun}")) } else { ("Pin", format!("Pin this {noun} so it stays open")) };
        ui.hint(pin, &format!("{verb} {noun} ({pin_key})"));
        let node = ui.access.len();
        ui.describe("pin", Role::Button, format!("{long}, {pin_key}"), pin);
        ui.access[node].value = p.pinned.then(|| "pinned".into());
        ui.pin(&format!("pin:{}", p.aim.as_deref().unwrap_or(body)), p.pinned, pin, small);
        let fold_key = self.config.key("fold");
        if ui.button(chevron) | (focused && shortcut(ui, fold_key)) {
            p.expanded = !p.expanded;
        }
        let fold = if p.expanded { "Hide" } else { "Show" };
        ui.describe(body, Role::Button, format!("{fold} {body}, {fold_key}"), chevron);
        ui.hint(chevron, &format!("{fold} {body} ({fold_key})"));
        let key = format!("fold:{}", p.aim.as_deref().unwrap_or(body));
        ui.morph(&key, (CHEVRON_UP, DIM), (CHEVRON_DOWN, DIM), p.expanded, chevron, small);
        if p.card() {
            p.closing |= ui.button(shut);
            cross(ui, shut);
            ui.describe("card-close", Role::Button, format!("Close this {noun}, {}", self.config.key("close")), shut);
        }
        pin
    }

    fn toggled(&self, ui: &Ui, e: TrayEvent) -> bool {
        let c = &self.config;
        match e {
            TrayEvent::ReduceMotion => ui.reduced,
            TrayEvent::Notifications => c.notifications,
            TrayEvent::AlertPermission => c.alert_permission,
            TrayEvent::AlertQuestion => c.alert_question,
            TrayEvent::AlertPlan => c.alert_plan,
            TrayEvent::AlertFinished => c.alert_finished,
            TrayEvent::AlertFailed => c.alert_failed,
            TrayEvent::AlertLimit => c.alert_limit,
            TrayEvent::AlertUpdates => c.alert_updates,
            TrayEvent::AlertRunning => c.alert_running,
            TrayEvent::AlertSound => c.alert_sound,
            TrayEvent::HoverTips => c.hover_tips,
            TrayEvent::EmptyHint => c.empty_hint,
            TrayEvent::CursorTrail => c.cursor_trail,
            TrayEvent::BendSpace => c.bend_space,
            TrayEvent::BendStrands => c.bend_strands,
            TrayEvent::OpenOnSend => c.open_on_send,
            TrayEvent::LinksInPreview => c.links_in_preview,
            TrayEvent::BlinkingStars => c.blinking_stars,
            TrayEvent::Console => c.layout == "console",
            TrayEvent::Theme => c.theme == "light",
            TrayEvent::UsageNumbers => c.usage_numbers,
            TrayEvent::UsageLetters => c.usage_letters,
            TrayEvent::UsageAlerts => c.usage_alerts,
            TrayEvent::AutoUpdate => c.auto_update,
            TrayEvent::InstallUpdates => c.install_updates,
            TrayEvent::VimKeys => c.vim,
            TrayEvent::ToolsInMessages => c.tools_in_messages,
            TrayEvent::KeepAwake => c.keep_awake,
            TrayEvent::QuietFullscreen => c.quiet_fullscreen,
            TrayEvent::AlertSubagents => c.alert_subagents,
            TrayEvent::AlertScripted => c.alert_scripted,
            _ => crate::platform::launches_at_login(),
        }
    }

    pub fn stale_accounts(&mut self) {
        self.accounts.0 = true;
    }

    fn refresh_accounts(&mut self) {
        if std::mem::take(&mut self.accounts.0) {
            let (slot, config) = (self.account_slot.clone(), self.config.clone());
            let load = move || *slot.lock().unwrap() = Some((crate::accounts::list(), claude_dir(&config)));
            if cfg!(test) {
                load();
            } else {
                std::thread::spawn(load);
            }
        }
        if let Some((list, dir)) = self.account_slot.lock().unwrap().take() {
            (self.accounts.1, self.config_dir) = (list, dir);
        }
    }

    fn plan_page(&mut self, url: &str) {
        if self.repos.demo.is_some() {
            (self.notice_ok, self.notice) = (true, Some("The demo changes nothing".into()));
        } else {
            crate::platform::browse(url);
        }
    }

    fn use_account(&mut self, name: Option<String>) {
        let name = name.filter(|n| n != crate::accounts::DEFAULT);
        let shown = name.clone().unwrap_or(crate::accounts::DEFAULT.into());
        self.config.account = name;
        self.config.save();
        // the account's plan decides which models it can pick
        self.check_cli();
        (self.notice_ok, self.notice, self.accounts.0) = (true, Some(format!("New agents use {shown}")), true);
    }

    fn own_compaction(&mut self, now: f32) -> &compact::Own {
        if now - self.own_compact.0 > 2.0 {
            let own = match self.repos.demo {
                Some(_) => compact::Own { at: crate::config::COMPACT_AT, from: "Set in Claude Code".into() },
                None => self.config.own_compact(self.config.folder.as_deref()),
            };
            self.own_compact = (now, own);
        }
        &self.own_compact.1
    }

    fn setting_rows(&mut self, ui: &Ui) -> SettingRows {
        let fade_row = HOTKEYS.len() + 1 + TOGGLES.len();
        let step_row = fade_row + 2;
        let shell_row = step_row + 1;
        let editor_row = shell_row + 1;
        let toggle_at = |e: TrayEvent| HOTKEYS.len() + 1 + TOGGLES.iter().position(|t| t.1 == e).unwrap_or(0);
        let [rate_row, density_row, quiet_row, theme_row, zoom_row] = [TrayEvent::FrameRate, TrayEvent::StarDensity, TrayEvent::QuietHours, TrayEvent::Theme, TrayEvent::Zoom].map(toggle_at);
        let voice_row = editor_row + 1;
        let colors = voice_row + voice_rows::ROWS.len();
        let color_rows = self.color_rows();
        let launch = colors + color_rows.len();
        let dirs = self.config.add_dirs.len();
        let limits = launch + LAUNCH.len() + dirs + 2;
        let away = self.remote_rows();
        let rules = self.standard_rows();
        let items = limits + 6 + away.len() + rules.len();
        self.refresh_accounts();
        let known = self.accounts.1.len();
        self.refresh_providers(ui);
        let logins: Vec<usize> = (0..PROVIDERS.len()).filter(|&k| self.clis.1[k]).collect();
        let accounts_end = items + known + ACCOUNT_ADDS.len() + logins.len() + 1;
        let rings_row = accounts_end + PROVIDERS.len();
        let (switch_row, ranks) = (rings_row + 1, self.ranking());
        let (models_at, model_rows) = (switch_row + 1 + ranks.len(), self.config.model_rows());
        let servers_at = models_at + model_rows.len();
        let servers = servers_at..=servers_at + crate::local::all(&self.config.servers).len();
        let bar_rows = [TrayEvent::UsageNumbers, TrayEvent::UsageLetters].map(toggle_at);
        let scene = [TrayEvent::Console, TrayEvent::Theme, TrayEvent::Zoom, TrayEvent::ReduceMotion, TrayEvent::FrameRate, TrayEvent::HoverTips, TrayEvent::EmptyHint, TrayEvent::CursorTrail, TrayEvent::BendSpace, TrayEvent::BendStrands, TrayEvent::BlinkingStars, TrayEvent::StarDensity].map(toggle_at);
        let visual: Vec<usize> = scene.into_iter().chain(fade_row..=step_row).chain(colors..launch).collect();
        let alerts: Vec<usize> = TOGGLES.iter().filter(|t| alert_row(t.1)).map(|t| toggle_at(t.1)).collect();
        let general = (HOTKEYS.len() + 1..voice_row).filter(|i| !bar_rows.contains(i) && !visual.contains(i) && !alerts.contains(i)).collect();
        let (pulls, folders, standards) = (launch + MERGE_ROW - 3, launch + LAUNCH.len(), limits + 6 + away.len());
        let agents = (launch..pulls).chain(folders..standards).collect();
        let behaviour = (pulls..folders).chain(standards..items).collect();
        let providers = (accounts_end..rings_row).chain(servers).chain([rings_row]).chain(bar_rows).chain(switch_row..models_at + model_rows.len()).collect();
        let sections = [general, visual, agents, behaviour, (0..HOTKEYS.len() + 1).collect(), (items..accounts_end).collect(), providers, alerts, (voice_row..colors).collect()];
        SettingRows { fade_row, step_row, shell_row, editor_row, voice_row, rate_row, density_row, quiet_row, theme_row, zoom_row, colors, color_rows, launch, dirs, limits, away, rules, items, known, logins, accounts_end, rings_row, switch_row, ranks, models_at, servers_at, model_rows, sections }
    }

    fn settings(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool) -> Option<Action> {
        let (size, small, row, inset) = (ui.px(14.0), ui.px(12.0), ui.px(ROW), ui.px(S8));
        let across = ui.px(RAIL_W + S32);
        let field = Rect { x: view.x + across, w: (view.w - across).max(0.0), h: ui.px(ROW), ..view };
        let busy = p.menu.as_ref().is_some_and(|m| !m.2.closing);
        let picking = self.picker.as_ref().is_some_and(|k| !k.closing);
        let SettingRows { fade_row, step_row, shell_row, editor_row, voice_row, rate_row, density_row, quiet_row, theme_row, zoom_row, colors, color_rows, launch, dirs, limits, away, rules, items, known, logins, accounts_end, rings_row, switch_row, ranks, models_at, servers_at, model_rows, sections } = self.setting_rows(ui);
        let rule_at = |row| rules.iter().position(|r| *r == row).map_or(usize::MAX, |j| limits + 6 + away.len() + j);
        let (cpu_row, memory_row) = (rule_at(standard_rows::Row::Cpu), rule_at(standard_rows::Row::Memory));
        let mut edited = false;
        if let Some(j) = p.adding.filter(|_| focused) {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                let name = ui.inputs[p.input].text();
                p.adding = None;
                ui.set_input(p.input, "");
                match crate::accounts::KINDS.get(j).map(|kind| crate::accounts::create(kind, &name)) {
                    None => self.add_server(&name),
                    Some(Ok((name, path))) => {
                        self.use_account(Some(name));
                        if j == 0 {
                            return Some(Action::Slash(None, "login".into(), String::new()));
                        }
                        _ = crate::platform::open(&path);
                    }
                    Some(Err(e)) => (self.notice_ok, self.notice) = (false, Some(e)),
                }
            }
        }
        if p.typing.is_some() && focused && ui.key(NamedKey::Escape) {
            p.typing = None;
            ui.set_input(p.input, "");
        }
        let query = ui.inputs[self.search_input].text();
        if (focused && shortcut(ui, "Ctrl+F")) || (ui.input.pressed && ui.hovered(field)) {
            (p.finding, p.typing, p.adding, self.binding) = (true, None, None, None);
        }
        if focused && p.adding.is_none() && p.typing.is_none() && !busy && !picking && ui.key(NamedKey::Escape) {
            match query.is_empty() {
                true => (p.closing, self.open) = (true, false),
                false => ui.set_input(self.search_input, ""),
            }
        }
        let keyed = focused && self.binding.is_none() && p.adding.is_none() && p.typing.is_none() && !busy && !picking;
        let mut tab = None;
        for (i, hotkey) in TAB_KEYS.iter().take(SETTINGS_TABS.len()).enumerate() {
            if focused && shortcut(ui, self.config.key(hotkey)) {
                tab = Some(i);
            }
        }
        if let Some(step) = focused.then(|| self.tab_step(ui)).flatten() {
            tab = Some(cycle(self.settings_tab, step, SETTINGS_TABS.len()));
        }
        if let Some(i) = tab {
            (self.settings_tab, self.row, p.scroll) = (i, None, Scroll::default());
            ui.set_input(self.search_input, "");
        }
        let pill = self.settings_pill.toward(self.settings_tab as f32, ui.motion_dt());
        let q = query.trim().to_lowercase();
        let searching = !q.is_empty();
        let top = field.h + ui.px(S12);
        let body = Rect { y: view.y + top, h: (view.h - top).max(0.0), ..view };
        let side = Rect { w: ui.px(RAIL_W), ..view };
        let keys = TAB_KEYS.iter().map(|k| format!(", {}", self.config.key(k))).chain(std::iter::repeat(String::new()));
        let stops: Vec<RailRow> = SETTINGS_TABS.iter().zip(SETTINGS_ICONS).zip(keys).map(|((name, icon), k)| RailRow { icon, name: name.to_string(), tag: String::new(), key: format!("settings-tab:{name}"), tip: format!("{name}{k}") }).collect();
        let alpha = ui.alpha;
        ui.alpha *= if searching { 0.5 } else { 1.0 };
        let step = rail_fit(ui, side.h, stops.len());
        if let Some(i) = rail(ui, &stops, if searching { usize::MAX } else { self.settings_tab }, pill, (side.y, step), side) {
            (self.settings_tab, self.row, p.scroll) = (i, None, Scroll::default());
            ui.set_input(self.search_input, "");
        }
        ui.alpha = alpha;
        let x = field.x - inset;
        let wide = Rect { x, w: body.x + body.w + inset - x, ..body };
        let view = Rect { w: wide.w.min(ui.px(CONTENT_W) + inset * 2.0), ..wide };
        let rows: Vec<usize> = match searching {
            true => sections.iter().flatten().copied().filter(|&i| self.setting_words(i, [colors, launch, items], &color_rows, &logins, &model_rows).replace('\t', " ").to_lowercase().contains(&q)).collect(),
            false => sections[self.settings_tab].clone(),
        };
        let over_picker = self.picker.as_ref().is_some_and(|k| ui.input.cursor.is_some_and(|c| k.rect.contains(c)));
        let (name_h, apart) = (ui.px(S24), ui.px(S16));
        let heads: Vec<Option<&str>> = rows.iter().map(|&i| subheading(i, fade_row, colors, [launch, limits, limits + 6 + away.len()], [accounts_end, rings_row, switch_row, models_at, servers_at]).filter(|_| !searching)).collect();
        let mut tall = 0.0;
        let head_h: Vec<f32> = heads.iter().enumerate().map(|(k, h)| h.map_or(0.0, |_| name_h + if k > 0 { apart } else { 0.0 })).collect();
        let tops: Vec<f32> = head_h.iter().map(|h| (tall += h + row, tall - row).1).collect();
        let top_of = |k: usize| tops[k];
        let step = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 && !rows.is_empty() {
            let k = self.row.and_then(|r| rows.iter().position(|&x| x == r)).map_or(0, |k| (k as i32 + step).clamp(0, rows.len() as i32 - 1) as usize);
            self.row = Some(rows[k]);
            p.scroll.target = p.scroll.target.clamp(top_of(k) + row - view.h, top_of(k) - head_h[k]);
        }
        let space = keyed && !p.finding && ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        let activate = keyed && (space || ui.key(NamedKey::Enter));
        let y0 = ui.scroll_top(&mut p.scroll, wide, tall.max(row) + inset);
        if rows.is_empty() {
            ui.text_in("No settings match", Rect::new(view.x + inset, y0, view.w - inset * 2.0, row), size, DIM, Font::Text, Some(view));
        }
        let col = SETTINGS_TABS.iter().map(|t| ui.measure(t, small, Font::Text)).fold(0.0, f32::max) + ui.px(12.0);
        let mut action = None;
        let mut anchored = false;
        for (k, &i) in rows.iter().enumerate() {
            let r = Rect::new(view.x, y0 + top_of(k), view.w, row);
            let head = Rect::new(r.x + inset, r.y - name_h, r.w - inset * 2.0, name_h);
            if let Some(name) = heads[k].filter(|_| head.intersect(&view).h >= 1.0) {
                ui.text_in(name, head, ui.px(11.0), DIM, Font::Tag, Some(view));
                ui.describe(format!("heading:{name}"), Role::Label, name, head.intersect(&view));
            }
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let hit = ui.clicked(shown) && !over_picker && (!busy || p.menu.as_ref().is_some_and(|m| m.0 == i));
            let picked = hit || (activate && self.row == Some(i));
            if hit {
                self.row = None;
            }
            let mut label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            if searching {
                let t = sections.iter().position(|s| s.contains(&i)).unwrap_or(0);
                ui.text_in(SETTINGS_TABS[t], label, small, DIM, Font::Text, Some(view));
                (label.x, label.w) = (label.x + col, label.w - col);
            }
            let node = ui.access.len();
            if let Some(&(id, name, _)) = HOTKEYS.get(i) {
                let capturing = self.binding == Some(id);
                let chord = self.config.key(id).to_string();
                if ui.hovered(shown) || capturing {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if let Some(f) = self.flash.filter(|f| f.0 == id) {
                    ui.fill(shown, ui.px(ROUND), veil(super::MARKED, super::MARKED[3] * f.1));
                }
                ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                let cap = if capturing { "Press keys" } else { chord.as_str() };
                let cw = ui.measure(cap, small, Font::Text) + ui.px(16.0);
                let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
                ui.text_in(cap, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                if !capturing {
                    ui.hint(shown, "Click, then press the new keys");
                }
                ui.describe(item_key(i, color_rows.len()), Role::Button, format!("{name}, {chord}"), shown);
                ui.access[node].value = capturing.then(|| "press keys".into());
                if picked {
                    self.binding = if capturing { None } else { Some(id) };
                }
            } else if i == HOTKEYS.len() {
                let changed = !self.config.hotkeys.is_empty();
                if changed && ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                ui.text_in("Restore default hotkeys", label, size, if changed { TEXT } else { DIM }, Font::Text, Some(view));
                ui.describe(item_key(i, color_rows.len()), Role::Button, if changed { "Restore default hotkeys" } else { "Hotkeys are at their defaults" }, shown);
                if picked && changed {
                    self.config.hotkeys.clear();
                    self.config.save();
                }
            } else if let Some(which) = [fade_row, fade_row + 1, limits, limits + 1, limits + 2, quiet_row, limits + 3, zoom_row, cpu_row, memory_row].iter().position(|&x| x == i) {
                let [name, tip] = NUMBERS[which];
                let c = &self.config;
                let (n, zero, unit) = [(c.fade_minutes, "Never", " min"), (c.max_strands, "No limit", ""), (c.max_turns, "No limit", " turns"), (c.max_budget, "No cap", " USD"), (0, "None", ""), (0, "Off", ""), (c.run_size, "No limit", " agents"), (c.zoom, "", "%"), (c.idle_cpu, "Measure only", "%"), (c.idle_memory, "Measure only", " MB")][which];
                let (words, hours) = (which == 4 || which == 5, which == 5);
                if ui.hovered(shown) || p.typing == Some(i) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let named = ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                if i == zoom_row && !self.console() {
                    ui.text_in(CONSOLE_ONLY, Rect { x: label.x + named + ui.px(8.0), ..label }, small, DIM, Font::Text, Some(view));
                }
                if p.typing == Some(i) {
                    let enter = focused && ui.key(NamedKey::Enter);
                    let w = if hours { ui.px(110.0) } else if words { (label.w * 0.62).round() } else { ui.px(84.0) };
                    let key = Rect::new(label.x + label.w - w, r.y + ui.px(S4), w, row - ui.px(S8));
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
                    let h = (small * LINE).round();
                    let field = Rect::new(key.x + ui.px(8.0), key.y + ((key.h - h) * 0.5).round(), w - ui.px(16.0), h);
                    if focused {
                        ui.input_field(p.input, field, small);
                    } else {
                        ui.input_text(p.input, field);
                    }
                    let typed = ui.inputs[p.input].text();
                    let digits: String = if words { typed.clone() } else { typed.chars().filter(char::is_ascii_digit).take(6).collect() };
                    if digits != typed {
                        ui.set_input(p.input, &digits);
                    }
                    if digits.is_empty() {
                        ui.text_in(&if hours { "22-7".to_string() } else if words { "Text to add".to_string() } else { n.to_string() }, Rect { x: field.x + ui.caret_room(), ..field }, small, DIM, Font::Text, Some(view));
                    }
                    ui.describe("number-field", Role::TextInput, format!("{name}, {tip}, Enter saves, Esc cancels"), shown);
                    ui.access[node].value = Some(digits.clone());
                    if enter && digits.is_empty() && !words {
                        p.typing = None;
                    } else if enter && hours && !digits.trim().is_empty() && crate::toast::hours(&digits).is_none() {
                        (self.notice_ok, self.notice) = (false, Some("Type quiet hours like 22-7 or 22:30-07:00".into()));
                    } else if enter {
                        let n = digits.parse().unwrap_or(0);
                        match which {
                            0 => {
                                self.config.fade_minutes = n;
                                crate::agents::set_fade_minutes(n);
                            }
                            1 => {
                                self.config.max_strands = n;
                                crate::scene::live::set_max_strands(n);
                            }
                            2 => self.config.max_turns = n,
                            3 => self.config.max_budget = n,
                            4 => self.config.append_prompt = digits.trim().to_string(),
                            6 => self.config.run_size = n,
                            7 => self.set_zoom(n.into()),
                            8 => self.config.idle_cpu = n.min(100),
                            9 => self.config.idle_memory = n,
                            _ => {
                                self.config.quiet_hours = crate::toast::hours(&digits).map(|(a, b)| format!("{:02}:{:02}-{:02}:{:02}", a / 60, a % 60, b / 60, b % 60)).unwrap_or_default();
                                crate::platform::set_quiet(&self.config.quiet_hours);
                            }
                        }
                        self.config.save();
                        p.typing = None;
                        ui.set_input(p.input, "");
                    } else if ui.input.pressed && !ui.hovered(shown) {
                        p.typing = None;
                        ui.set_input(p.input, "");
                    }
                } else {
                    let said = if hours { self.config.quiet_hours.clone() } else { self.config.append_prompt.clone() };
                    let value = match (words && !said.is_empty(), n) {
                        (true, _) => ui.fit(&said, small, Font::Text, label.w * 0.5),
                        (false, 0) => zero.to_string(),
                        (false, n) => format!("{n}{unit}"),
                    };
                    let cw = ui.measure(&value, small, Font::Text) + ui.px(16.0);
                    let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
                    ui.text_in(&value, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                    ui.hint(shown, tip);
                    ui.describe(item_key(i, color_rows.len()), Role::Button, format!("{name} {value}, click to type a new value"), shown);
                    if picked {
                        p.typing = Some(i);
                        ui.set_input(p.input, if words { &said } else { "" });
                    }
                }
            } else if i == limits + 4 {
                let [name, tip] = AUTO_ULTRA_ROW;
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                let (tw, th) = (ui.px(30.0), ui.px(16.0));
                let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                if track.within(&view) {
                    ui.switch(&format!("switch:{name}"), track, self.config.auto_ultracode, super::KEY);
                }
                ui.hint(shown, tip);
                ui.describe(item_key(i, color_rows.len()), Role::CheckBox, name, shown);
                ui.access[node].value = Some(if self.config.auto_ultracode { "on" } else { "off" }.into());
                if picked {
                    self.config.auto_ultracode ^= true;
                    self.config.save();
                }
            } else if i == limits + 5 {
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                ui.text_in("Remotes", label, size, TEXT, Font::Text, Some(view));
                let names: Vec<&str> = self.config.remotes.iter().map(|h| h.name.as_str()).collect();
                let value = if names.is_empty() { "None".to_string() } else { ui.fit(&names.join(", "), small, Font::Text, label.w * 0.5) };
                let cw = ui.measure(&value, small, Font::Text) + ui.px(16.0);
                let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
                ui.text_in(&value, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                ui.hint(shown, "SSH machines and WSL distros agents can run on");
                ui.describe("settings-remotes", Role::Button, format!("Remotes {value}, click to add or change them"), shown);
                self.want_remotes |= picked;
            } else if let Some(&which) = i.checked_sub(limits + 6).and_then(|j| away.get(j)) {
                action = self.remote_row(ui, p, which, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored }).or(action);
            } else if let Some(&which) = i.checked_sub(limits + 6 + away.len()).and_then(|j| rules.get(j)) {
                self.standard_row(ui, which, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored });
            } else if i == step_row || i == rate_row || i == density_row || i == shell_row || i == editor_row || i == theme_row {
                let (head, list, now): ([&str; 2], &Choices, &str) = if i == step_row { (STEP_ROW, STEP_TEXTS, &self.config.step_text) } else if i == shell_row { (SHELL_ROW, crate::term::shells(), crate::term::chosen(&self.config.terminal_shell)) } else if i == editor_row { (EDITOR_ROW, editor::editors(), editor::chosen(&self.config.file_editor)) } else if i == density_row { (DENSITY_ROW, &crate::config::STAR_DENSITIES, &self.config.star_density) } else if i == theme_row { (THEME_ROW, &crate::config::THEMES, &self.config.theme) } else { (RATE_ROW, &crate::config::FRAME_RATES, &self.config.frame_rate) };
                let at = list.iter().position(|c| c.1 == now).unwrap_or(0);
                if ui.hovered(shown) || busy {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let named = ui.text_in(head[0], label, size, TEXT, Font::Text, Some(view));
                if i == theme_row && !self.console() {
                    ui.text_in(CONSOLE_ONLY, Rect { x: label.x + named + ui.px(8.0), ..label }, small, DIM, Font::Text, Some(view));
                }
                let anchor = choice_chip(ui, list[at].0, label, r, view);
                if !busy {
                    ui.hint(shown, head[1]);
                }
                ui.describe(item_key(i, color_rows.len()), Role::ComboBox, head[0], shown);
                ui.access[node].value = Some(list[at].0.into());
                if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
                    (m.1, anchored) = (anchor, true);
                }
                if picked {
                    match &mut p.menu {
                        Some(m) if busy => m.2.closing = true,
                        _ => (p.menu, anchored) = (Some((i, anchor, Menu { sel: at, right: true, ..Menu::default() })), true),
                    }
                }
            } else if let Some(which) = i.checked_sub(voice_row).filter(|&w| w < voice_rows::ROWS.len()) {
                self.voice_row(ui, p, which, remote_rows::At { i, label, r, shown, view, busy, picked, anchored: &mut anchored });
            } else if i == rings_row {
                let at = RINGS.iter().position(|c| c.1 == self.config.usage_rings).unwrap_or(0);
                if ui.hovered(shown) || busy {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                ui.text_in(RINGS_ROW[0], label, size, TEXT, Font::Text, Some(view));
                let anchor = choice_chip(ui, RINGS[at].0, label, r, view);
                if !busy {
                    ui.hint(shown, RINGS_ROW[1]);
                }
                ui.describe("settings-rings", Role::ComboBox, format!("{}. {}", RINGS_ROW[0], RINGS_ROW[1]), shown);
                ui.access[node].value = Some(RINGS[at].0.into());
                if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
                    (m.1, anchored) = (anchor, true);
                }
                if picked {
                    match &mut p.menu {
                        Some(m) if busy => m.2.closing = true,
                        _ => (p.menu, anchored) = (Some((i, anchor, Menu { sel: at, right: true, ..Menu::default() })), true),
                    }
                }
            } else if (switch_row..models_at).contains(&i) {
                self.limit_row(ui, i - switch_row, &ranks, label, r, view, hit, picked);
            } else if i >= servers_at {
                self.local_row(ui, p, i - servers_at, (i, label, r, shown, view), (focused, hit, picked));
            } else if i >= models_at {
                let renaming = p.typing == Some(i);
                if ui.hovered(shown) || renaming {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if let Some((name, id, on)) = model_rows.get(i - models_at).cloned() {
                    if renaming {
                        let enter = focused && ui.key(NamedKey::Enter);
                        let h = (size * LINE).round();
                        let field = Rect::new(label.x, r.y + ((row - h) * 0.5).round(), label.w, h);
                        if focused {
                            ui.input_field(p.input, field, size);
                        } else {
                            ui.input_text(p.input, field);
                        }
                        let typed = ui.inputs[p.input].text();
                        ui.describe("model-field", Role::TextInput, format!("Name for {name}, Enter saves, Esc cancels"), shown);
                        ui.access[node].value = Some(typed.clone());
                        if enter {
                            if !typed.trim().is_empty() {
                                self.config.rename_model(&id, typed.trim());
                                edited = true;
                            }
                            p.typing = None;
                            ui.set_input(p.input, "");
                        } else if ui.input.pressed && !ui.hovered(shown) {
                            p.typing = None;
                            ui.set_input(p.input, "");
                        }
                    } else {
                        ui.text_in(&name, label, size, if on { TEXT } else { DIM }, Font::Text, Some(view));
                        ui.describe(format!("model:{id}"), Role::Button, format!("{name}, click to rename"), shown);
                        ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                        let (tw, th, side) = (ui.px(30.0), ui.px(16.0), ui.px(24.0));
                        let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                        if track.within(&view) {
                            ui.switch(&format!("switch:model:{id}"), track, on, super::KEY);
                        }
                        let zone = Rect::new(track.x - ui.px(4.0), r.y, tw + ui.px(4.0) + inset, row).intersect(&view);
                        let on_switch = ui.hovered(zone);
                        let last = on && model_rows.iter().filter(|m| m.2).count() < 2;
                        let tip = if last { "The model list keeps at least one model" } else if on { "Take it off the model list" } else { "Put it on the model list" };
                        ui.describe(format!("model-switch:{id}"), Role::CheckBox, format!("{name} in the model list"), zone);
                        let far = ui.input.mods.shift_key();
                        let mut over = None;
                        for (k, up) in [(2.0, true), (1.0, false)] {
                            let zone = Rect::new(track.x - ui.px(8.0) - side * k, r.y + ((row - side) * 0.5).round(), side, side);
                            let lit = ui.hovered(zone.intersect(&view));
                            if zone.within(&view) {
                                ui.button(zone);
                            }
                            let icon = match (up, far && lit) {
                                (true, false) => CHEVRON_UP,
                                (false, false) => CHEVRON_DOWN,
                                (true, true) => TO_TOP,
                                (false, true) => TO_BOTTOM,
                            };
                            let w = ui.measure(icon, small, Font::Icon);
                            ui.text_in(icon, Rect { x: zone.x + ((side - w) * 0.5).round(), y: r.y, h: row, ..zone }, small, if lit { TEXT } else { DIM }, Font::Icon, Some(view));
                            let what = match (up, far) {
                                (true, false) => "Move up (hold Shift to move it to the top)",
                                (false, false) => "Move down (hold Shift to move it to the bottom)",
                                (true, true) => "Move to the top",
                                (false, true) => "Move to the bottom",
                            };
                            ui.describe(format!("model-{}:{id}", if up { "up" } else { "down" }), Role::Button, format!("{name}: {what}"), zone.intersect(&view));
                            if lit {
                                over = Some((up, what));
                            }
                        }
                        ui.hint(shown, over.map_or(if on_switch { tip } else { "Click to rename" }, |o| o.1));
                        match (over, on_switch) {
                            (Some((up, _)), _) if hit => self.config.move_model(&id, up, far),
                            (None, true) if hit => self.config.toggle_model(&id),
                            (None, false) if picked => {
                                p.typing = Some(i);
                                let stored = self.config.models.iter().find(|m| m.0 == id).map_or(name.clone(), |m| m.1.clone());
                                ui.set_input(p.input, &stored);
                            }
                            _ => {}
                        }
                        edited |= hit && (over.is_some() || on_switch);
                    }
                }
            } else if i >= accounts_end {
                let (k, provider) = (i - accounts_end, &PROVIDERS[i - accounts_end]);
                let (installed, on) = (self.clis.1[k], self.config.providers.iter().any(|x| x == provider.id));
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                ui.text_in(provider.name, label, size, TEXT, Font::Text, Some(view));
                let state = if !installed {
                    let cw = ui.measure("Download", small, Font::Text) + ui.px(16.0);
                    let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
                    ui.text_in("Download", Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                    ui.hint(shown, &format!("{} is not installed. Click to get it: {}", provider.cmd, provider.install));
                    "not installed"
                } else {
                    let (tw, th) = (ui.px(30.0), ui.px(16.0));
                    let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                    if track.within(&view) {
                        ui.switch(&format!("switch:{}", provider.id), track, on, super::KEY);
                    }
                    ui.hint(shown, &format!("{} its models {} the model list", if on { "Take" } else { "Add" }, if on { "off" } else { "to" }));
                    if on { "on" } else { "off" }
                };
                ui.describe(format!("provider:{}", provider.id), Role::CheckBox, provider.name, shown);
                ui.access[node].value = Some(state.into());
                if picked {
                    action = Some(Action::Provider(provider.id));
                }
            } else if i >= items {
                let k = i - items;
                if ui.hovered(shown) || k.checked_sub(known).is_some_and(|j| p.adding == Some(j)) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if let Some(a) = self.accounts.1.get(k).cloned() {
                    let removable = k > 0;
                    let current = self.config.account.as_deref().filter(|n| self.accounts.1.iter().any(|x| x.name == *n)).unwrap_or(crate::accounts::DEFAULT);
                    let active = current == a.name;
                    let cross = Rect::new(label.x + label.w - ui.px(24.0), r.y, ui.px(24.0), row);
                    let confirm = self.removing.as_ref().is_some_and(|(n, t)| *n == a.name && ui.time - t < CONFIRM_SECS);
                    if confirm {
                        ui.text_in(&format!("Click × again to remove {}", a.name), label, size, RED, Font::Text, Some(view));
                    } else {
                        let w = ui.text_in(&a.name, label, size, TEXT, Font::Text, Some(view));
                        if active {
                            ui.text_in(CHECK, Rect { x: label.x + w + ui.px(8.0), ..label }, small, TEXT, Font::Icon, Some(view));
                        }
                        let right = label.x + label.w - if removable { ui.px(S32) } else { 0.0 };
                        let login = active && (a.kind == "Subscription" || a.kind == crate::accounts::KINDS[0]);
                        let chip = crate::setup::lock(&self.setup).plan.clone().filter(|_| login).map_or(a.kind.clone(), |p| format!("Claude {}", crate::config::plan_name(&p)));
                        let cw = ui.measure(&chip, small, Font::Text) + ui.px(16.0);
                        let key = Rect::new(right - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                        ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
                        ui.text_in(&chip, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                    }
                    let on_cross = removable && ui.hovered(cross);
                    if removable {
                        let w = ui.measure(CROSS, small, Font::Icon);
                        ui.text_in(CROSS, Rect { x: cross.x + (cross.w - w) * 0.5, ..cross }, small, if confirm || on_cross { RED } else { DIM }, Font::Icon, Some(view));
                    }
                    let tip = if on_cross { "Remove this account" } else if active { "New agents use this account" } else { "Click to use this account for new agents" };
                    ui.hint(shown, tip);
                    ui.describe(item_key(i, color_rows.len()), Role::RadioButton, format!("{}, {}", a.name, a.kind), shown);
                    ui.access[node].value = Some(if active { "in use" } else { "not in use" }.into());
                    if hit && on_cross && confirm {
                        crate::accounts::remove(&a.name);
                        self.removing = None;
                        if active {
                            self.use_account(None);
                        }
                        self.accounts.0 = true;
                    } else if hit && on_cross {
                        self.removing = Some((a.name.clone(), ui.time));
                    } else if picked && !active {
                        self.use_account(Some(a.name.clone()));
                    }
                } else if let Some(&(text, tip)) = ACCOUNT_ADDS.get(k - known) {
                    let j = k - known;
                    if p.adding == Some(j) {
                        let h = (size * LINE).round();
                        let field = Rect::new(label.x, r.y + ((row - h) * 0.5).round(), label.w, h);
                        if ui.input.pressed && !ui.hovered(shown) {
                            p.adding = None;
                        }
                        let typed = ui.inputs[p.input].text();
                        if typed.is_empty() {
                            ui.text_in(["Name for this login", "", "Name for this Bedrock profile", "Name for this Vertex profile"][j], Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, Font::Text, Some(view));
                        }
                        ui.describe("account-field", Role::TextInput, format!("{}, Enter adds it, Esc cancels", text.trim_end_matches('…')), shown);
                        ui.access[node].value = Some(typed);
                        if focused {
                            ui.input_field(p.input, field, size);
                        } else {
                            ui.input_text(p.input, field);
                        }
                    } else {
                        ui.text_in(text, label, size, TEXT, Font::Text, Some(view));
                        ui.hint(shown, tip);
                        ui.describe(item_key(i, color_rows.len()), Role::Button, text.trim_end_matches('…'), shown);
                        if picked && text == CHANGE_PLAN {
                            self.plan_page(PLAN_PAGE);
                        } else if picked && j == 1 {
                            let out = self.prompted.clone();
                            std::thread::spawn(move || *out.lock().unwrap() = Some(crate::accounts::prompt_api_key()));
                        } else if picked {
                            (p.adding, self.row) = (Some(j), Some(i));
                            ui.set_input(p.input, "");
                        }
                    }
                } else if let Some(&j) = logins.get(k - known - ACCOUNT_ADDS.len()) {
                    let provider = &PROVIDERS[j];
                    let text = format!("Sign in to {}…", provider.name);
                    let line = std::iter::once(provider.cmd).chain(provider.login.iter().copied()).collect::<Vec<_>>().join(" ");
                    let w = ui.text_in(&text, label, size, TEXT, Font::Text, Some(view));
                    let signed = self.signed.1.lock().unwrap()[j];
                    let plan = crate::setup::lock(&self.setup).codex_plan.clone().filter(|_| provider.id == "codex").map(|p| crate::config::plan_name(&p));
                    let state = plan.clone().unwrap_or_else(|| "Signed in".into());
                    if signed {
                        ui.text_in(&state, Rect { x: label.x + w + ui.px(S12), w: (label.w - w - ui.px(S12)).max(0.0), ..label }, small, DIM, Font::Text, Some(view));
                    }
                    ui.hint(shown, &if provider.login.is_empty() { format!("Opens {line} in a console window, where it asks you to sign in") } else { format!("Opens {line} in a console window") });
                    ui.describe(format!("signin:{}", provider.id), Role::Button, text.trim_end_matches('…'), shown);
                    ui.access[node].value = signed.then(|| plan.map_or("signed in".into(), |p| format!("signed in, {p} plan")));
                    if picked {
                        action = Some(Action::SignIn(provider.id));
                    }
                } else {
                    ui.text_in("Open the accounts folder…", label, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, "Each account is a .env file of variables: edit one to change it");
                    ui.describe(item_key(i, color_rows.len()), Role::Button, "Open the accounts folder", shown);
                    if let Some(dir) = crate::accounts::folder().filter(|_| picked) {
                        _ = std::fs::create_dir_all(&dir);
                        _ = crate::platform::open(&dir);
                    }
                }
            } else if i >= launch {
                let k = i - launch;
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                if k == MERGE_ROW {
                    let (methods, (name, tip)) = (crate::pr::METHODS, LAUNCH[k]);
                    let at = methods.iter().position(|m| m.1 == self.config.merge_method).unwrap_or(0);
                    ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                    let anchor = choice_chip(ui, methods[at].0, label, r, view);
                    if !busy {
                        ui.hint(shown, tip);
                    }
                    ui.describe(item_key(i, color_rows.len()), Role::ComboBox, name, shown);
                    ui.access[node].value = Some(methods[at].0.into());
                    if let Some(m) = p.menu.as_mut().filter(|m| m.0 == i) {
                        (m.1, anchored) = (anchor, true);
                    }
                    if picked {
                        match &mut p.menu {
                            Some(m) if busy => m.2.closing = true,
                            _ => (p.menu, anchored) = (Some((i, anchor, Menu { sel: at, right: true, ..Menu::default() })), true),
                        }
                    }
                } else if let Some(&(name, tip)) = LAUNCH.get(k) {
                    let (mut tip, own) = (Cow::Borrowed(tip), self.own_compaction(ui.time).clone());
                    let c = &self.config;
                    let on = [c.thinking, c.worktree, c.wide_context, c.catch_up, c.chrome, c.auto_fix, c.auto_merge, c.auto_comments, false, c.suggestions, c.calls, c.shared_memory, c.unified_instructions, c.share, c.continue_on_reset, c.compact_early.unwrap_or(own.early()), c.artifacts, c.computer, c.timeline, c.estimates][k];
                    ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                    let (tw, th) = (ui.px(30.0), ui.px(16.0));
                    let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                    if k == COMPACT_ROW {
                        let said = own.said();
                        tip = match c.compact_early {
                            None => format!("{said}, which Nova follows until you click; Claude Code's own files are never changed. {tip}"),
                            Some(_) => format!("Set in Nova, over Claude Code's own setting ({said}). {tip}"),
                        }.into();
                        let from = if c.compact_early.is_some() { "Set in Nova" } else { said.as_str() };
                        let from = ui.fit(from, small, Font::Text, label.w * 0.5);
                        let w = ui.measure(&from, small, Font::Text);
                        ui.text_in(&from, Rect { x: track.x - w - ui.px(S12), ..label }, small, DIM, Font::Text, Some(view));
                    }
                    if track.within(&view) {
                        ui.switch(&format!("switch:{name}"), track, on, super::KEY);
                    }
                    ui.hint(shown, &tip);
                    ui.describe(item_key(i, color_rows.len()), Role::CheckBox, name, shown);
                    ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                    if picked {
                        let c = &mut self.config;
                        match k {
                            0 => c.thinking ^= true,
                            1 => c.worktree ^= true,
                            2 => c.wide_context ^= true,
                            3 => c.catch_up ^= true,
                            4 => c.chrome ^= true,
                            5 => c.auto_fix ^= true,
                            6 => c.auto_merge ^= true,
                            7 => c.auto_comments ^= true,
                            9 => c.suggestions ^= true,
                            10 => c.calls ^= true,
                            11 => c.shared_memory ^= true,
                            12 => c.unified_instructions ^= true,
                            13 => c.share ^= true,
                            14 => c.continue_on_reset ^= true,
                            COMPACT_ROW => c.toggle_compact(own.early()),
                            16 => c.artifacts ^= true,
                            17 => c.computer ^= true,
                            18 => c.timeline ^= true,
                            _ => c.estimates ^= true,
                        }
                        c.save();
                    }
                } else if let Some(dir) = self.config.add_dirs.get(k - LAUNCH.len()).cloned() {
                    let path = dir.display().to_string();
                    let fitted = ui.fit(&path, size, Font::Text, label.w - ui.px(24.0));
                    ui.text_in(&fitted, label, size, TEXT, Font::Text, Some(view));
                    let w = ui.measure(CROSS, small, Font::Icon);
                    ui.text_in(CROSS, Rect { x: label.x + label.w - w, ..label }, small, DIM, Font::Icon, Some(view));
                    ui.hint(shown, &if fitted == path { "Click to stop giving new agents this folder".into() } else { format!("{path}. Click to stop giving new agents this folder") });
                    ui.describe(item_key(i, color_rows.len()), Role::Button, format!("Remove extra folder {path}"), shown);
                    if picked {
                        self.config.add_dirs.retain(|d| *d != dir);
                        self.config.save();
                        self.removed(format!("Removed the extra folder {path}"), Undo::Folder(k - LAUNCH.len(), dir));
                    }
                } else if k == LAUNCH.len() + dirs {
                    ui.text_in("Add a folder agents can use…", label, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, "New agents get this folder with --add-dir");
                    ui.describe(item_key(i, color_rows.len()), Role::Button, "Add a folder agents can use", shown);
                    if picked {
                        action = Some(Action::AddDir);
                    }
                } else {
                    if ui.time - self.env_seen.0 > 2.0 {
                        self.env_seen = (ui.time, crate::config::launch_env().len());
                    }
                    let value = format!("{} set", self.env_seen.1);
                    ui.text_in("Environment variables", label, size, TEXT, Font::Text, Some(view));
                    let cw = ui.measure(&value, small, Font::Text) + ui.px(16.0);
                    let key = Rect::new(label.x + label.w - cw, r.y + ui.px(S4), cw, row - ui.px(S8));
                    ui.fill(key.intersect(&view), ui.px(ROUND), super::KEY);
                    ui.text_in(&value, Rect { x: key.x + ui.px(8.0), ..key }, small, TEXT, Font::Text, Some(view));
                    ui.hint(shown, "Opens env.txt: one KEY=value per line for every new agent");
                    ui.describe(item_key(i, color_rows.len()), Role::Button, format!("Environment variables, {value}"), shown);
                    if let Some(path) = crate::config::env_path().filter(|_| picked) {
                        if !path.exists() {
                            _ = path.parent().map(std::fs::create_dir_all);
                            _ = std::fs::write(&path, ENV_FILE_HEAD);
                        }
                        self.env_seen.0 = f32::MIN;
                        _ = crate::platform::open(&path);
                    }
                }
            } else if i >= colors {
                let f = i - colors;
                let (key, name) = color_rows[f].clone();
                let (default, now) = (family_rgb(&key), model_rgb(&key));
                let tint = |rgb: u32| crate::scene::srgb(rgb).extend(1.0).to_array();
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let (dot, d, step) = (ui.px(10.0), ui.px(12.0), ui.px(20.0));
                let fitted = ui.fit(&name, size, Font::Text, label.w - step * (PALETTE.len() + 1) as f32 - dot - ui.px(S24));
                let w = ui.text_in(&fitted, label, size, TEXT, Font::Text, Some(view));
                let at = Rect::new(label.x + w + ui.px(8.0), r.y + ((row - dot) * 0.5).round(), dot, dot);
                if at.within(&view) {
                    ui.swatch(at, tint(now));
                }
                let x0 = label.x + label.w - step * (PALETTE.len() + 1) as f32 + step - d;
                let mut over = None;
                for (j, &(cname, c)) in PALETTE.iter().enumerate() {
                    let cell = Rect::new(x0 + j as f32 * step - (step - d) * 0.5, r.y, step, row).intersect(&view);
                    let sw = Rect::new(x0 + j as f32 * step, r.y + ((row - d) * 0.5).round(), d, d);
                    if sw.intersect(&view) != sw {
                        continue;
                    }
                    ui.swatch(sw, tint(c));
                    if c == now {
                        let g = ui.px(3.0);
                        ui.ring(Rect::new(sw.x - g, sw.y - g, d + g * 2.0, d + g * 2.0), d);
                    }
                    let tip = if c == default { format!("{cname}, the default") } else { cname.to_string() };
                    ui.hint(cell, &tip);
                    let n = ui.access.len();
                    ui.describe(format!("color:{f}:{j}"), Role::RadioButton, format!("{name} {tip}"), cell);
                    ui.access[n].value = Some(if c == now { "chosen" } else { "not chosen" }.into());
                    over = over.or(ui.hovered(cell).then_some(j));
                }
                let any = PALETTE.len();
                let cell = Rect::new(x0 + any as f32 * step - (step - d) * 0.5, r.y, step, row);
                let sw = Rect::new(x0 + any as f32 * step, r.y + ((row - d) * 0.5).round(), d, d);
                if sw.within(&view) {
                    if PALETTE.iter().any(|p| p.1 == now) {
                        ui.spectrum(sw, d, None);
                    } else {
                        ui.swatch(sw, tint(now));
                        let g = ui.px(3.0);
                        ui.ring(Rect::new(sw.x - g, sw.y - g, d + g * 2.0, d + g * 2.0), d);
                    }
                    ui.hint(cell, "Any colour");
                    ui.describe(format!("color:{f}:any"), Role::Button, format!("{name}, pick any colour"), cell);
                    over = over.or(ui.hovered(cell).then_some(any));
                    if let Some(k) = self.picker.as_mut().filter(|k| k.key == key) {
                        (k.anchor, k.seen) = (cell, true);
                    }
                }
                if over.is_none() {
                    ui.hint(shown, "Click a swatch; strands already in the scene change too");
                }
                let current = PALETTE.iter().find(|p| p.1 == now).map_or("custom", |p| p.0);
                ui.describe(item_key(i, color_rows.len()), Role::Button, format!("{name}, {current}, Enter picks the next colour"), shown);
                let chosen = if hit { over } else if picked { Some(PALETTE.iter().position(|p| p.1 == now).map_or(0, |j| (j + 1) % PALETTE.len())) } else { None };
                if chosen == Some(any) {
                    self.picker = match self.picker.take() {
                        Some(k) if k.key == key && !k.closing => Some(Picker { closing: true, ..k }),
                        _ => Some(Picker { key: key.clone(), name: name.clone(), hsv: to_hsv(now), start: now, anchor: cell, seen: true, ..Picker::default() }),
                    };
                } else if let Some(c) = chosen.map(|j| PALETTE[j].1) {
                    self.set_strand_color(&key, c);
                    self.config.save();
                    if let Some(k) = self.picker.as_mut().filter(|k| k.key == key) {
                        k.hsv = to_hsv(c);
                    }
                }
            } else {
                let (name, event) = TOGGLES[i - HOTKEYS.len() - 1];
                let on = self.toggled(ui, event);
                if ui.hovered(shown) {
                    ui.fill(shown, ui.px(ROUND), HOVER);
                }
                let muted = !self.config.notifications && alert_kind(event);
                ui.text_in(name, label, size, if muted { DIM } else { TEXT }, Font::Text, Some(view));
                let (tw, th) = (ui.px(30.0), ui.px(16.0));
                let track = Rect::new(label.x + label.w - tw, r.y + ((row - th) * 0.5).round(), tw, th);
                if track.within(&view) {
                    ui.switch(&format!("switch:{name}"), track, on, super::KEY);
                }
                if muted {
                    ui.hint(shown, "Notifications are off, so this one does not show either");
                }
                ui.describe(item_key(i, color_rows.len()), Role::CheckBox, name, shown);
                ui.access[node].value = Some(if on { "on" } else { "off" }.into());
                if picked {
                    action = Some(Action::Tray(event));
                }
            }
            if focused && self.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        if edited {
            self.config.save();
            set_models(self.config.picks());
        }
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        let chooser = p.menu.as_ref().and_then(|m| away.get(m.0.checked_sub(limits + 6)?)).copied();
        if let Some((which, items)) = chooser.and_then(|w| Some((w, self.remote_choices(w)?))) {
            if let Some((c, anchor, mut menu)) = p.menu.take() {
                let widest = items.iter().map(|i| ui.measure(i.split('\t').next().unwrap_or(i), ui.px(13.0), Font::Text)).fold(0.0, f32::max);
                let picked = ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items);
                let left = !focused || !anchored || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, row));
                menu.closing |= picked.is_some() || left;
                if let Some(k) = picked {
                    action = self.remote_choose(which, k).or(action);
                }
                if !menu.done() && (picked.is_none() || matches!(which, remote_rows::Row::Scope | remote_rows::Row::Reach)) {
                    p.menu = Some((c, anchor, menu));
                }
            }
        } else if let Some(which) = p.menu.as_ref().and_then(|m| m.0.checked_sub(voice_row)).filter(|&w| w < voice_rows::ROWS.len()) {
            self.voice_menu(ui, p, which, focused && anchored, view);
        } else if let Some((c, anchor, mut menu)) = p.menu.take() {
            let list: &Choices = if c == step_row { STEP_TEXTS } else if c == shell_row { crate::term::shells() } else if c == editor_row { editor::editors() } else if c == rate_row { &crate::config::FRAME_RATES } else if c == density_row { &crate::config::STAR_DENSITIES } else if c == theme_row { &crate::config::THEMES } else if c == rings_row { RINGS } else { &crate::pr::METHODS };
            let items: Vec<String> = list.iter().map(|c| c.0.to_string()).collect();
            let widest = items.iter().map(|i| ui.measure(i, ui.px(13.0), Font::Text)).fold(0.0, f32::max);
            match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items) {
                Some(k) => {
                    menu.closing = true;
                    let at = Vec2::new(anchor.x + anchor.w * 0.5, anchor.y + anchor.h * 0.5);
                    self.wipe_from = Some(ui.input.cursor.filter(|_| ui.input.pressed).unwrap_or(at));
                    *if c == step_row { &mut self.config.step_text } else if c == shell_row { &mut self.config.terminal_shell } else if c == editor_row { &mut self.config.file_editor } else if c == rate_row { &mut self.config.frame_rate } else if c == density_row { &mut self.config.star_density } else if c == theme_row { &mut self.config.theme } else if c == rings_row { &mut self.config.usage_rings } else { &mut self.config.merge_method } = list[k].1.into();
                    self.config.save();
                    editor::set_editor(&self.config.file_editor);
                }
                None if !menu.closing && (!focused || !anchored || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, row))) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                p.menu = Some((c, anchor, menu));
            }
        }
        p.finding &= p.typing.is_none() && p.adding.is_none() && self.binding.is_none() && self.picker.as_ref().is_none_or(|k| k.closing);
        search_bar(ui, self.search_input, field, focused && p.finding, "Search settings", "Search every section (Ctrl+F)", "settings");
        self.color_picker(ui, view, focused);
        action
    }

    fn color_rows(&self) -> Vec<(String, String)> {
        let models = self.config.model_choices().into_iter().map(|(name, id)| (id.to_lowercase(), format!("{name} strands")));
        models.chain([("other".to_string(), "Other model strands".to_string())]).collect()
    }

    fn set_strand_color(&mut self, key: &str, rgb: u32) {
        self.config.strand_colors.remove(key);
        crate::scene::live::set_model_colors(&self.config.strand_colors);
        if model_rgb(key) != rgb {
            self.config.strand_colors.insert(key.into(), rgb);
            crate::scene::live::set_model_colors(&self.config.strand_colors);
        }
    }

    /// The picker under a colour row's last swatch: drag in the field for saturation and brightness, along the bar for hue.
    fn color_picker(&mut self, ui: &mut Ui, view: Rect, focused: bool) {
        let Some(mut k) = self.picker.take().filter(|k| k.seen) else { return };
        k.seen = false;
        k.t = (k.t + ui.motion_dt() / if k.closing { -FAST } else { FAST }).clamp(0.0, 1.0);
        if k.closing && k.t <= 0.0 {
            return;
        }
        let (pad, gap, w, field, bar_h, foot) = (ui.px(S12), ui.px(S12), ui.px(204.0), ui.px(120.0), ui.px(12.0), ui.px(18.0));
        let h = pad * 2.0 + field + gap + bar_h + gap + foot;
        let (below, above) = (k.anchor.y + k.anchor.h + ui.px(2.0), k.anchor.y - ui.px(2.0) - h);
        let y = if below + h > view.y + view.h && above >= view.y { above } else { below.min(ui.size.y - h - pad) };
        let x = (k.anchor.x + k.anchor.w - w).min(view.x + view.w - w).max(view.x);
        let rect = Rect::new(x.round(), y.round(), w, h);
        k.rect = rect;
        let sv = Rect::new(rect.x + pad, rect.y + pad, w - pad * 2.0, field);
        let bar = Rect::new(sv.x, sv.y + field + gap, sv.w, bar_h);
        if !k.closing {
            match (k.drag, ui.input.cursor) {
                (None, Some(c)) if ui.input.pressed && (sv.contains(c) || bar.contains(c)) => k.drag = Some(bar.contains(c)),
                (Some(_), _) if !ui.input.down => {
                    k.drag = None;
                    self.config.save();
                }
                _ => {}
            }
            if let (Some(on_bar), Some(c)) = (k.drag, ui.input.cursor) {
                let across = ((c.x - sv.x) / sv.w).clamp(0.0, 1.0);
                // never black: 0 is how the config says "the default colour"
                let hsv = if on_bar { [across.min(0.999), k.hsv[1], k.hsv[2]] } else { [k.hsv[0], across, (1.0 - (c.y - sv.y) / sv.h).clamp(0.05, 1.0)] };
                if hsv != k.hsv {
                    k.hsv = hsv;
                    self.set_strand_color(&k.key.clone(), from_hsv(hsv));
                }
            }
            if focused {
                let step = if ui.input.mods.shift_key() { 0.1 } else { 0.02 };
                let (x, y) = ((ui.key(NamedKey::ArrowRight) as i32 - ui.key(NamedKey::ArrowLeft) as i32) as f32 * step, (ui.key(NamedKey::ArrowUp) as i32 - ui.key(NamedKey::ArrowDown) as i32) as f32 * step);
                let hsv = nudge(k.hsv, ui.ring.as_deref() == Some("color-hue"), x, y);
                if hsv != k.hsv {
                    k.hsv = hsv;
                    self.set_strand_color(&k.key.clone(), from_hsv(hsv));
                }
            }
            let (accept, cancel) = (focused && ui.key(NamedKey::Enter), focused && ui.key(NamedKey::Escape));
            if cancel {
                k.hsv = to_hsv(k.start);
                self.set_strand_color(&k.key.clone(), k.start);
            }
            if accept || cancel {
                self.config.save();
            }
            let outside = ui.input.pressed && k.drag.is_none() && !ui.input.cursor.is_some_and(|c| rect.contains(c) || k.anchor.contains(c));
            k.closing = outside || accept || cancel;
        }
        let shown = bezier(EASE, k.t);
        ui.occlude(rect);
        ui.popup(rect, ui.px(ROUND_CARD), shown);
        let alpha = std::mem::replace(&mut ui.alpha, shown);
        ui.spectrum(sv, ui.px(6.0), Some(k.hsv[0]));
        ui.spectrum(bar, bar_h, None);
        ui.knob(Vec2::new(sv.x + k.hsv[1] * sv.w, sv.y + (1.0 - k.hsv[2]) * sv.h));
        ui.knob(Vec2::new(bar.x + k.hsv[0] * bar.w, bar.y + bar_h * 0.5));
        let (rgb, dot) = (from_hsv(k.hsv), ui.px(10.0));
        let row = Rect::new(sv.x, bar.y + bar_h + gap, sv.w, foot);
        ui.swatch(Rect::new(row.x, row.y + ((foot - dot) * 0.5).round(), dot, dot), crate::scene::srgb(rgb).extend(1.0).to_array());
        let hex = format!("#{rgb:06X}");
        ui.text_in(&hex, Rect { x: row.x + dot + ui.px(8.0), ..row }, ui.px(12.0), TEXT, Font::Text, None);
        let name = ui.fit(&k.name, ui.px(12.0), Font::Text, row.w - dot - ui.px(72.0));
        let nw = ui.measure(&name, ui.px(12.0), Font::Text);
        ui.text_in(&name, Rect { x: row.x + row.w - nw, ..row }, ui.px(12.0), DIM, Font::Text, None);
        ui.alpha = alpha;
        let n = ui.access.len();
        ui.describe("color-picker", Role::ColorWell, format!("{name}, any colour: drag the field or use the arrows, Shift for bigger steps, Tab for the hue bar, Enter keeps it, Esc cancels"), sv);
        ui.describe("color-hue", Role::Slider, format!("{name} hue: drag or use the arrows"), bar);
        ui.access[n].value = Some(hex);
        if focused && !k.closing {
            ui.scope(n, true);
        }
        self.picker = Some(k);
    }

    fn setting_words(&self, i: usize, [colors, launch, items]: [usize; 3], color_rows: &[(String, String)], logins: &[usize], models: &[(String, String, bool)]) -> String {
        let k = i.saturating_sub(launch);
        let dirs = self.config.add_dirs.len();
        let known = self.accounts.1.len();
        let adds = known + ACCOUNT_ADDS.len();
        let voice = colors - voice_rows::ROWS.len();
        match HOTKEYS.get(i) {
            Some(h) => format!("{}\t{}", h.1, self.config.key(h.0)),
            None if i == HOTKEYS.len() => "Restore default hotkeys".into(),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::FrameRate => format!("{} {}", RATE_ROW.join("\t"), crate::config::FRAME_RATES.map(|c| c.0).join(" ")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::QuietHours => NUMBERS[5].join("\t"),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::Zoom => format!("{} size scale bigger smaller", NUMBERS[7].join("\t")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::Theme => format!("{} {} mode", THEME_ROW.join("\t"), crate::config::THEMES.map(|c| c.0).join(" ")),
            None if i < voice - 5 && TOGGLES[i - HOTKEYS.len() - 1].1 == TrayEvent::StarDensity => format!("{} {}", DENSITY_ROW.join("\t"), crate::config::STAR_DENSITIES.map(|c| c.0).join(" ")),
            None if i < voice - 5 => match TOGGLES[i - HOTKEYS.len() - 1] {
                (name, e) if alert_kind(e) && e != TrayEvent::UsageAlerts => format!("Notifications: {name}"),
                (name, _) => name.into(),
            },
            None if i < voice - 3 => NUMBERS[i + 5 - voice].join("\t"),
            None if i < voice - 2 => format!("{} {}", STEP_ROW.join("\t"), STEP_TEXTS.iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
            None if i < voice - 1 => format!("{} {}", SHELL_ROW.join("\t"), crate::term::shells().iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
            None if i < voice => format!("{} {}", EDITOR_ROW.join("\t"), editor::editors().iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
            None if i < colors => format!("{} voice dictation", voice_rows::ROWS[i - voice].join("\t")),
            None if i < launch => format!("{} colour", color_rows[i - colors].1),
            None if i < items => match LAUNCH.get(k) {
                Some(l) => format!("{}\t{}", l.0, l.1),
                None if k < LAUNCH.len() + dirs => format!("{}\textra folder", self.config.add_dirs[k - LAUNCH.len()].display()),
                None if k == LAUNCH.len() + dirs => "Add a folder\tagents can use --add-dir".into(),
                None if k == LAUNCH.len() + dirs + 1 => "Environment variables\tenv.txt".into(),
                None if k == LAUNCH.len() + dirs + 5 => NUMBERS[6].join("\t"),
                None if k == LAUNCH.len() + dirs + 6 => AUTO_ULTRA_ROW.join("\t"),
                None if k == LAUNCH.len() + dirs + 7 => "Remotes\tSSH WSL machines distros".into(),
                None if k > LAUNCH.len() + dirs + 7 => {
                    let (j, away) = (k - LAUNCH.len() - dirs - 8, self.remote_rows());
                    match away.get(j) {
                        Some(&r) => self.remote_words(r),
                        None => self.standard_rows().get(j - away.len()).map_or(String::new(), |&r| self.standard_words(r)),
                    }
                }
                None => NUMBERS[k - LAUNCH.len() - dirs].join("\t"),
            },
            None => match i - items {
                a if a < known => format!("{}\t{}", self.accounts.1[a].name, self.accounts.1[a].kind),
                a if a < adds => format!("{}\t{}", ACCOUNT_ADDS[a - known].0, ACCOUNT_ADDS[a - known].1),
                a if a < adds + logins.len() => format!("Sign in to {}\tlogin account", PROVIDERS[logins[a - adds]].name),
                a if a == adds + logins.len() => "Open the accounts folder".into(),
                a => {
                    let (j, ranks) = (a - adds - logins.len() - 1, self.ranking());
                    match (PROVIDERS.get(j), j.checked_sub(PROVIDERS.len() + 2)) {
                        (Some(p), _) => format!("{}\tprovider models", p.name),
                        _ if j == PROVIDERS.len() => format!("{}\t{} usage {}", RINGS_ROW[0], RINGS_ROW[1], RINGS.iter().map(|c| c.0).collect::<Vec<_>>().join(" ")),
                        (None, None) => self.limit_words(),
                        (None, Some(k)) => match ranks.get(k) {
                            Some(key) => format!("Continue on {}\tprovider order when one runs out", crate::agents::handoff::label(key)),
                            None => models.get(k - ranks.len()).map_or_else(|| local_rows::words(&crate::local::all(&self.config.servers), k - ranks.len() - models.len()), |m| format!("{}\tmodel", m.0)),
                        },
                    }
                }
            },
        }
    }

    fn run_claude(&self, args: &[&str], folder: Option<PathBuf>, done: String) {
        let (out, env) = (self.ran.clone(), self.config.agent_env());
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        std::thread::spawn(move || {
            let result = crate::agents::slash::cli(&args, folder.as_deref(), &env).map(|_| done);
            out.lock().unwrap_or_else(|e| e.into_inner()).push(result);
        });
    }

    fn install_plugin(&mut self, id: &str, scope: &str, folder: Option<PathBuf>) {
        (self.notice_ok, self.notice) = (true, Some(format!("Installing {id}…")));
        self.run_claude(&["plugin", "install", id, "--scope", scope], folder, format!("Installed {id}: new chats load it"));
    }

    fn load_catalog(&mut self) {
        if std::mem::replace(&mut self.catalog_asked, true) {
            return;
        }
        let (catalog, out, env) = (self.catalog.clone(), self.ran.clone(), self.config.agent_env());
        std::thread::spawn(move || {
            let args = ["plugin", "list", "--json", "--available"].map(String::from);
            let listed = crate::agents::slash::cli(&args, None, &env).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| format!("Could not read the plugin list: {e}")));
            let row = |p: &Value| p["pluginId"].as_str().map(|id| (id.to_string(), p["description"].as_str().unwrap_or_default().to_string(), id.to_lowercase()));
            let all = listed.as_ref().ok().and_then(|v| v["available"].as_array()).map_or(Vec::new(), |a| a.iter().filter_map(row).collect());
            *catalog.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(all));
            if let Err(e) = listed {
                out.lock().unwrap_or_else(|e| e.into_inner()).push(Err(e));
            }
        });
    }

    fn claude_card(&mut self, ui: &mut Ui, p: &mut Panel, view: Rect, focused: bool, only: Option<usize>) {
        use crate::agents::settings::{self as cs, LEVELS, SCOPES};
        #[derive(Clone, Copy, PartialEq)]
        enum Line {
            Error,
            Note,
            Choice(usize),
            Head(usize),
            Item(usize, usize),
            Field(usize, usize),
            Found(usize),
            Add(usize),
            All,
            Open,
        }
        const HEADS: [&str; 7] = ["Allow", "Ask first", "Deny", "Environment", "Hooks", "Plugins", "Subagents"];
        const ADDS: [&str; 7] = ["Add an allow rule…", "Add an ask rule…", "Add a deny rule…", "Add a variable…", "Add a hook…", "Install a plugin…", "Add a subagent…"];
        const EXAMPLES: [&str; 7] = ["Bash(npm test:*)", "Bash(git push:*)", "Read(./secrets/**)", "KEY=value", "PreToolUse Bash = npm run lint", "name@marketplace", "reviewer: reviews a diff for bugs"];
        const RULE_TIP: &str = "A tool, or a tool with a pattern in brackets";
        const ADD_TIPS: [&str; 7] = [
            RULE_TIP,
            RULE_TIP,
            RULE_TIP,
            "Set for every session in this scope",
            "An event, a tool to match if it needs one, then = and the command to run",
            "Type to search the marketplaces; Enter installs the first match",
            "A name, a colon, then what it is for",
        ];
        const FIELDS: [(&str, &str, &str); 3] =
            [("Description", "description", "When Claude should hand work to it"), ("Model", "model", "inherit, sonnet, opus, haiku or a model id"), ("Tools", "tools", "Read, Grep, Bash and so on; empty allows every tool")];
        const UNSET: [&str; 3] = ["", "inherit", "every tool"];
        const ON_OFF: &Choices = &[("On", "true"), ("Off", "false")];
        const FOUND: usize = 6;
        const LOADING: usize = usize::MAX;
        const EDITING: usize = 100;
        let (size, small, row, inset, tab_h) = (ui.px(14.0), ui.px(12.0), ui.px(ROW), ui.px(S8), ui.px(ROW_LIST + S8));
        let levels = if p.folder.is_some() { LEVELS.len() } else { 1 };
        self.refresh_accounts();
        let user = if only.is_some() { self.skills_root() } else { self.config_dir.clone() };
        let Some(paths) = (0..levels).map(|l| cs::path(l, p.folder.as_deref(), user.as_deref())).collect::<Option<Vec<_>>>() else { return };
        p.tab = p.tab.min(paths.len() - 1);
        let tips: Vec<String> = paths.iter().zip(LEVELS).map(|(path, name)| format!("{name}: {}", path.display())).collect();
        let arrows = |ui: &mut Ui| Some(ui.key(NamedKey::ArrowRight) as isize - ui.key(NamedKey::ArrowLeft) as isize).filter(|s| *s != 0);
        let mut levels_at = view;
        if only.is_none() {
            let page_tips = CLAUDE_PAGES.map(|name| format!("{name} settings"));
            let pill = self.claude_pill.toward(self.claude_page as f32, ui.motion_dt());
            let step = focused.then(|| self.tab_step(ui)).flatten().map(|s| cycle(self.claude_page, s, CLAUDE_PAGES.len()));
            if let Some(i) = pills(ui, &CLAUDE_PAGES, self.claude_page, pill, view, "claude-page", &page_tips).or(step) {
                (self.claude_page, p.row, p.adding, p.scroll, p.sub) = (i, None, None, Scroll::default(), None);
            }
            let span = |ui: &mut Ui, names: &[&str]| names.iter().map(|n| ui.measure(n, ui.px(13.0), Font::Text) + ui.px(S24 + 2.0)).sum::<f32>() - ui.px(2.0);
            let (pages_w, levels_w) = (span(ui, &CLAUDE_PAGES), span(ui, &LEVELS[..paths.len()]));
            levels_at = match pages_w + ui.px(S12) + levels_w <= view.w {
                true => Rect { x: view.x + view.w.min(ui.px(CONTENT_W)).max(pages_w + ui.px(S12) + levels_w) - levels_w, w: levels_w, ..view },
                false => Rect { y: view.y + tab_h, h: (view.h - tab_h).max(0.0), ..view },
            };
        }
        let step = (only.is_some() && focused && p.adding.is_none()).then(|| arrows(ui)).flatten().map(|s| cycle(p.tab, s, paths.len()));
        if let Some(i) = pills(ui, &LEVELS[..paths.len()], p.tab, p.tab_pos, levels_at, "claude-level", &tips).or(step) {
            (p.tab, p.row, p.adding, p.scroll, p.sub) = (i, None, None, Scroll::default(), None);
        }
        let (path, scope) = (paths[p.tab].clone(), SCOPES[p.tab]);
        let demo = self.repos.demo.is_some();
        if p.doc.as_ref().is_none_or(|d| d.0 != path || (ui.time - d.2 > 2.0 && !demo)) {
            p.doc = Some((path.clone(), cs::load(&path), ui.time));
        }
        let agents_dir = cs::agents_dir(p.tab, p.folder.as_deref(), user.as_deref());
        if p.extras.as_ref().is_none_or(|e| e.0 != path || ((ui.time - e.1 > 2.0 || e.1 < self.ran_at) && !demo)) {
            let (folder, user) = (p.folder.as_deref(), user.as_deref());
            let agents = agents_dir.as_ref().map_or(Vec::new(), |d| cs::subagents(d));
            let extras = Extras { styles: cs::output_styles(folder, user), plugins: cs::plugins(user), agents, installs: crate::agents::skills::installed(user), under: paths[..p.tab].iter().map(|f| cs::load(f).unwrap_or_default()).collect(), ..Extras::default() };
            p.extras = Some((path.clone(), ui.time, extras));
        }
        let ex = p.extras.as_ref().map(|e| e.2.clone()).unwrap_or_default();
        let (mut doc, error) = match p.doc.as_ref().map(|d| &d.1) {
            Some(Ok(v)) => (Some(v.clone()), None),
            Some(Err(e)) => (None, Some(e.clone())),
            None => (None, None),
        };
        let styles: Vec<(&str, &str)> = ex.styles.iter().map(|s| (if s == "default" { "Default" } else { s.as_str() }, s.as_str())).collect();
        let choices: [(&str, &[&str], &[(&str, &str)]); 7] = [
            ("Model", &["model"], CLAUDE_MODELS),
            ("Effort", &["effortLevel"], &EFFORTS[..4]),
            ("Permission mode", &["permissions", "defaultMode"], JSON_MODES),
            ("Output style", &["outputStyle"], &styles),
            ("Sandbox for commands", &["sandbox", "enabled"], ON_OFF),
            ("Sandboxed commands run without asking", &["sandbox", "autoAllowBashIfSandboxed"], ON_OFF),
            ("Commands may leave the sandbox", &["sandbox", "allowUnsandboxedCommands"], ON_OFF),
        ];
        let switches = 4..choices.len();
        let wide = ui.bleed(Rect { y: levels_at.y + tab_h, h: (view.y + view.h - levels_at.y - tab_h).max(0.0), ..view });
        let view = Rect { w: if only.is_some() { wide.w } else { wide.w.min(ui.px(CONTENT_W) + inset * 2.0) }, ..wide };
        let page = self.claude_page;
        let mut lists: Vec<Vec<String>> = doc.as_ref().map_or(Vec::new(), |v| (0..cs::LISTS.len()).map(|k| cs::entries(v, k)).collect());
        if doc.is_some() {
            lists.push(ex.plugins.clone());
            lists.push(ex.agents.iter().map(|a| format!("{}: {}", a.name, a.description)).collect());
        }
        let catalog = self.catalog.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let query = if p.adding == Some(5) { ui.inputs[p.input].text().trim().to_lowercase() } else { String::new() };
        let found: Vec<(String, String)> = match &catalog {
            Some(all) if !query.is_empty() => all.iter().filter(|c| c.2.contains(&query) && !ex.plugins.contains(&c.0)).take(FOUND).map(|c| (c.0.clone(), c.1.clone())).collect(),
            _ => Vec::new(),
        };
        let searching = ui.collapse("fold:plugin-search", p.adding == Some(5) && (catalog.is_none() || !found.is_empty()));
        if !found.is_empty() {
            self.plugins_found.clone_from(&found);
        }
        let found = if found.is_empty() && searching > 0.0 { self.plugins_found.clone() } else { found };
        let (mut lines, mut folds) = (Vec::new(), Vec::new());
        if error.is_some() {
            lines.push(Line::Error);
        }
        if doc.is_some() {
            lines.extend((0..choices.len()).filter(|_| only.is_none() && page == 0).map(Line::Choice));
            let on_page = |k: usize| match page {
                1 => k < 3,
                2 => k == 3,
                3 => k == 6,
                _ => false,
            };
            if only.is_none() && page == 3 && agents_dir.is_none() {
                lines.push(Line::Note);
            }
            for (k, items) in lists.iter().enumerate().filter(|(k, _)| (*k != 6 || agents_dir.is_some()) && only.map_or(on_page(*k), |o| o == *k)) {
                if only.is_none() {
                    lines.push(Line::Head(k));
                }
                let hold = ui.hovered(wide) || p.row.is_some();
                let traits = items.iter().map(|id| {
                    let on = k == 5 && doc.as_ref().is_some_and(|v| plugin_on(v, &ex.under, id));
                    let on = k == 5 && self.library.hold(format!("plugin:{}:{id}", p.tab), on as u64, hold) == 1;
                    library_card::Traits { name: id.clone(), on: Some(on), ..Default::default() }
                });
                let traits: Vec<library_card::Traits> = traits.collect();
                let by = match k {
                    4 => self.library.by(2, 2),
                    5 => self.library.by(2, 0),
                    _ => "",
                };
                for j in library_card::sorted(by, &traits) {
                    lines.push(Line::Item(k, j));
                    folds.resize(lines.len(), 1.0);
                    let e = if k == 6 { ui.collapse(&format!("fold:agent:{}", ex.agents[j].name), p.sub.as_deref() == Some(ex.agents[j].name.as_str())) } else { 0.0 };
                    if e > 0.0 {
                        lines.extend((0..FIELDS.len() + 2).map(|f| Line::Field(j, f)));
                        folds.resize(lines.len(), e);
                    }
                }
                lines.push(Line::Add(k));
                if k == 5 && searching > 0.0 {
                    folds.resize(lines.len(), 1.0);
                    lines.extend(if catalog.is_none() { vec![Line::Found(LOADING)] } else { (0..found.len()).map(Line::Found).collect() });
                    folds.resize(lines.len(), searching);
                }
                if k == 5 && !ex.installs.is_empty() {
                    lines.push(Line::All);
                }
            }
        }
        lines.push(Line::Open);
        let usable = |l: &Line| !matches!(l, Line::Error | Line::Note | Line::Head(_) | Line::Found(LOADING));
        let busy = p.menu.as_ref().filter(|m| !m.2.closing).map(|m| m.0);
        let keyed = focused && p.adding.is_none() && busy.is_none();
        let step = if keyed { ui.key(NamedKey::ArrowDown) as i32 - ui.key(NamedKey::ArrowUp) as i32 } else { 0 };
        if step != 0 {
            let mut i = p.row.filter(|r| *r < lines.len()).map_or(if step > 0 { -1 } else { lines.len() as i32 }, |r| r as i32);
            while (0..lines.len() as i32).contains(&(i + step)) {
                i += step;
                if usable(&lines[i as usize]) {
                    p.row = Some(i as usize);
                    let top = i as f32 * row;
                    p.scroll.target = p.scroll.target.clamp(top + row - view.h, top);
                    break;
                }
            }
        }
        let space = keyed && ui.input.keys.iter().position(|k| *k == Key::Text(" ".into())).map(|i| ui.input.keys.remove(i)).is_some();
        let activate = keyed && (space || ui.key(NamedKey::Enter));
        let mut changed = false;
        let edited = ex.agents.iter().find(|a| p.sub.as_deref() == Some(a.name.as_str()));
        if let Some(code) = p.adding.filter(|_| focused) {
            if ui.key(NamedKey::Escape) {
                p.adding = None;
            } else if ui.key(NamedKey::Enter) {
                let text = ui.inputs[p.input].text().trim().to_string();
                let done: Result<bool, String> = match code {
                    0..EDITING if text.is_empty() => Ok(false),
                    0..=4 => doc.as_mut().map_or(Ok(false), |v| cs::add(v, code, &text).map(|()| true)),
                    _ if demo => Ok(false),
                    5 => {
                        self.install_plugin(found.first().map_or(text.as_str(), |f| f.0.as_str()), scope, p.folder.clone());
                        Ok(false)
                    }
                    6 => agents_dir.as_ref().ok_or("Subagents live in the User and Project scopes".to_string()).and_then(|d| cs::subagent_new(d, &text)).map(|made| {
                        p.sub = made.file_stem().map(|n| n.to_string_lossy().into_owned());
                        false
                    }),
                    _ if code == EDITING && text.is_empty() => Err("A subagent needs a description".into()),
                    _ => edited.map_or(Ok(false), |a| cs::subagent_set(&a.path, FIELDS[code - EDITING].1, &text).map(|()| false)),
                };
                match done {
                    Err(e) => (self.notice_ok, self.notice) = (false, Some(e)),
                    Ok(saved) => {
                        (changed, p.adding, p.extras) = (saved, None, None);
                        ui.set_input(p.input, "");
                    }
                }
            }
        }
        let label_of = |list: &[(&str, &str)], id: &str| label(list, id);
        folds.resize(lines.len(), 1.0);
        let (tops, tall) = fold_tops(&folds, row);
        let y0 = ui.scroll_top(&mut p.scroll, wide, tall + inset);
        let solid = ui.alpha;
        for (i, &line) in lines.iter().enumerate() {
            let r = Rect::new(view.x, y0 + tops[i].0, view.w, row);
            let view = if folds[i] < 1.0 { view.intersect(&Rect { h: tops[i].1, ..r }) } else { view };
            ui.alpha = solid * folds[i];
            let shown = r.intersect(&view);
            if shown.h < 1.0 {
                continue;
            }
            let label = Rect { x: r.x + inset, w: r.w - inset * 2.0, ..r };
            let nested = Rect { x: label.x + ui.px(16.0), w: label.w - ui.px(16.0), ..label };
            let code = match line {
                Line::Add(k) => Some(k),
                Line::Field(_, f) if f < FIELDS.len() => Some(EDITING + f),
                _ => None,
            };
            let typing = code.is_some() && code == p.adding;
            let free = busy.is_none_or(|c| line == Line::Choice(c));
            let hit = usable(&line) && !typing && free && ui.clicked(shown);
            let picked = hit || (activate && p.row == Some(i));
            if hit {
                p.row = None;
            }
            if usable(&line) && (typing || (free && ui.hovered(shown))) {
                ui.fill(shown, ui.px(ROUND), HOVER);
            }
            let key = format!("claude:{i}");
            let node = ui.access.len();
            if typing {
                let (what, ghost, font, area) = match line {
                    Line::Add(k) => (ADDS[k].trim_end_matches('…'), EXAMPLES[k], if k <= 4 { Font::Mono } else { Font::Text }, label),
                    Line::Field(_, f) => (FIELDS[f].0, FIELDS[f].2, Font::Text, nested),
                    _ => ("", "", Font::Text, label),
                };
                let h = (size * LINE).round();
                let field = Rect::new(area.x, r.y + ((row - h) * 0.5).round(), area.w, h);
                if ui.input.pressed && !ui.hovered(shown) {
                    p.adding = None;
                }
                let text = ui.inputs[p.input].text();
                if text.is_empty() {
                    ui.text_in(ghost, Rect { x: field.x + ui.caret_room(), ..field }, size, DIM, font, Some(view));
                }
                ui.describe("claude-field", Role::TextInput, format!("{what}, Enter saves it, Esc cancels"), shown);
                ui.access[node].value = Some(text);
                if focused {
                    ui.input_field(p.input, field, size);
                } else {
                    ui.input_text(p.input, field);
                }
                continue;
            }
            match line {
                Line::Note => {
                    let said = "Subagents live in the User and Project scopes";
                    ui.text_in(said, label, size, DIM, Font::Text, Some(view));
                    ui.describe(key, Role::Label, said, shown);
                }
                Line::Error => {
                    let e = error.as_deref().unwrap_or_default();
                    ui.text_in(e, label, size, RED, Font::Text, Some(view));
                    ui.hint(shown, &format!("{e}. Fix it in an editor; Nova leaves the file alone until then"));
                    ui.describe(key, Role::Alert, e, shown);
                }
                Line::Choice(c) => {
                    let (name, keys, list) = choices[c];
                    let now = doc.as_ref().and_then(|v| cs::text_at(v, keys));
                    let value = now.as_deref().map_or("Not set".to_string(), |id| label_of(list, id));
                    ui.text_in(name, label, size, TEXT, Font::Text, Some(view));
                    let anchor = choice_chip(ui, &value, label, r, view);
                    let open = busy == Some(c);
                    if !open {
                        ui.hint(shown, "Click to choose");
                    }
                    ui.describe(key, Role::ComboBox, name, shown);
                    ui.access[node].value = Some(value.clone());
                    if let Some(m) = p.menu.as_mut().filter(|m| m.0 == c) {
                        m.1 = anchor;
                    }
                    if picked {
                        let sel = now.as_deref().and_then(|id| list.iter().position(|x| x.1 == id)).map_or(0, |at| at + 1);
                        match &mut p.menu {
                            Some(m) if open => m.2.closing = true,
                            _ => p.menu = Some((c, anchor, Menu { sel, right: true, ..Menu::default() })),
                        }
                    }
                }
                Line::Head(k) => {
                    ui.text_in(HEADS[k], Rect { y: r.y + ui.px(4.0), ..label }, small, DIM, Font::Text, Some(view));
                    ui.describe(key, Role::Heading, HEADS[k], shown);
                }
                Line::Item(k, j) => {
                    let entry = &lists[k][j];
                    let secret = k == 3 && entry.split_once('=').is_some_and(|(name, _)| SECRET_WORDS.iter().any(|w| name.to_uppercase().contains(w)));
                    let name = entry.split('=').next().filter(|_| k == 3).unwrap_or(entry).to_string();
                    let text = if secret { format!("{name}=••••••") } else { entry.clone() };
                    let asked = format!("{}:{k}:{entry}", path.display());
                    let confirm = (3..=4).contains(&k) && self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                    let font = if k <= 4 { Font::Mono } else { Font::Text };
                    let state = doc.as_ref().filter(|_| k == 5).and_then(|v| v["enabledPlugins"][entry.as_str()].as_bool());
                    let open = k == 6 && p.sub.as_deref() == Some(ex.agents[j].name.as_str());
                    let on = k == 5 && doc.as_ref().is_some_and(|v| plugin_on(v, &ex.under, entry));
                    let above = ex.under.iter().rposition(|v| v["enabledPlugins"][entry.as_str()].is_boolean());
                    let (mark, mark_font) = match k {
                        6 => (if open { CHEVRON_UP } else { CHEVRON_DOWN }, Font::Icon),
                        _ => (CROSS, Font::Icon),
                    };
                    let track = (k == 5).then(|| switch_track(ui, label.x + label.w, r));
                    let mw = track.map_or_else(|| ui.measure(mark, small, mark_font), |t| t.w);
                    let (room, over) = if k == 5 { self.plugin_chips(ui, entry, &ex.installs, Rect { w: label.w - mw - ui.px(S12), ..label }, r, view, p.folder.clone()) } else { (label.w - mw - ui.px(12.0), false) };
                    let picked = picked && !over;
                    let fitted = ui.fit(&text, size, font, room);
                    let tip = match k {
                        5 => {
                            let verb = if on { "off" } else { "on" };
                            match (state, above) {
                                (None, Some(l)) => format!("Not set here, so the {} setting counts. Click to turn it {verb} in this scope", LEVELS[l]),
                                (None, None) => "Not set yet. Click to turn it on in this scope".into(),
                                _ => format!("Click to turn it {verb} in this scope"),
                            }
                        }
                        6 => "Click to edit".into(),
                        _ => "Click to remove".into(),
                    };
                    if confirm {
                        let ask = ui.fit(&format!("Click again to remove {name}"), size, Font::Text, label.w - ui.px(24.0));
                        ui.text_in(&ask, label, size, RED, Font::Text, Some(view));
                    } else {
                        ui.text_in(&fitted, label, size, TEXT, font, Some(view));
                        ui.hint(shown, &if fitted == text { tip } else { format!("{text}. {tip}") });
                    }
                    match track {
                        Some(t) if t.within(&view) => ui.switch(&format!("switch:plugin:{}:{entry}", p.tab), t, on, super::KEY),
                        Some(_) => {}
                        None => _ = ui.text_in(mark, Rect { x: label.x + label.w - mw, ..label }, small, if confirm { RED } else { DIM }, mark_font, Some(view)),
                    }
                    let said = match k {
                        3 => format!("Remove variable {text}"),
                        5 => format!("Plugin {text}"),
                        6 => format!("Subagent {text}"),
                        _ => format!("Remove {} {text}", HEADS[k]),
                    };
                    ui.describe(key, if k == 5 { Role::CheckBox } else { Role::Button }, said, shown);
                    let node = ui.access.len() - 1;
                    ui.access[node].value = if confirm { Some("press again to remove".into()) } else { (k == 5).then(|| if on { "on" } else { "off" }.to_string()) };
                    match (k, doc.as_mut().filter(|_| picked)) {
                        (5, Some(v)) => {
                            let same = above.is_some_and(|l| ex.under[l]["enabledPlugins"][entry.as_str()] == !on);
                            cs::set(v, &["enabledPlugins", entry.as_str()], (!same).then_some(Value::Bool(!on)));
                            changed = true;
                        }
                        (6, Some(_)) => p.sub = if open { None } else { Some(ex.agents[j].name.clone()) },
                        (3..=4, Some(_)) if !confirm => self.removing = Some((asked, ui.time)),
                        (_, Some(v)) => {
                            cs::remove(v, k, j);
                            (changed, self.removing) = (true, None);
                        }
                        (_, None) => {}
                    }
                }
                Line::Field(j, f) if f < FIELDS.len() => {
                    let a = &ex.agents[j];
                    let (name, _, about) = FIELDS[f];
                    let value = [&a.description, &a.model, &a.tools][f];
                    let nw = ui.text_in(name, nested, size, DIM, Font::Text, Some(view)) + ui.px(12.0);
                    let fitted = if value.is_empty() { UNSET[f].to_string() } else { ui.fit(value, size, Font::Text, nested.w - nw) };
                    ui.text_in(&fitted, Rect { x: nested.x + nw, ..nested }, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, &if fitted == *value || value.is_empty() { format!("{about}. Click to change") } else { format!("{value}. Click to change") });
                    ui.describe(key, Role::Button, format!("{name} of {}", a.name), shown);
                    ui.access[node].value = Some(value.clone());
                    if picked {
                        (p.adding, p.row) = (Some(EDITING + f), Some(i));
                        ui.set_input(p.input, value);
                    }
                }
                Line::Field(j, f) => {
                    let a = &ex.agents[j];
                    let removes = f > FIELDS.len();
                    let asked = format!("{}", a.path.display());
                    let confirm = removes && self.removing.as_ref().is_some_and(|(n, t)| *n == asked && ui.time - t < CONFIRM_SECS);
                    let (said, tone) = match (removes, confirm) {
                        (false, _) => ("Edit the prompt…".to_string(), TEXT),
                        (true, false) => ("Remove this subagent".to_string(), TEXT),
                        (true, true) => (format!("Click again to delete {}.md", a.name), RED),
                    };
                    ui.text_in(&said, nested, size, tone, Font::Text, Some(view));
                    ui.hint(shown, &if removes { format!("Deletes {}", a.path.display()) } else { format!("Opens {} in your editor", a.path.display()) });
                    ui.describe(key, Role::Button, format!("{said} {}", a.name), shown);
                    match (picked, removes, confirm) {
                        (true, false, _) => _ = crate::platform::open(&a.path),
                        (true, true, false) => self.removing = Some((asked, ui.time)),
                        (true, true, true) if !demo => {
                            let removed = std::fs::remove_file(&a.path);
                            (self.notice_ok, self.notice) = match removed {
                                Ok(()) => (true, Some(format!("Deleted the subagent {}", a.name))),
                                Err(e) => (false, Some(format!("Could not delete it: {e}"))),
                            };
                            (self.removing, p.sub, p.extras) = (None, None, None);
                        }
                        _ => {}
                    }
                }
                Line::Found(LOADING) => {
                    ui.loading("Loading the plugin list…", nested, size, DIM, Some(view));
                    ui.describe(key, Role::Label, "Loading the plugin list", shown);
                }
                Line::Found(n) => {
                    let (id, about) = &found[n];
                    let name = ui.fit(id, size, Font::Text, nested.w);
                    let nw = ui.text_in(&name, nested, size, TEXT, Font::Text, Some(view)) + ui.px(12.0);
                    let rest = ui.fit(about, size, Font::Text, (nested.w - nw).max(0.0));
                    ui.text_in(&rest, Rect { x: nested.x + nw, ..nested }, size, DIM, Font::Text, Some(view));
                    ui.hint(shown, &if about.is_empty() { format!("Click to install {id}") } else { format!("{about}. Click to install") });
                    ui.describe(key, Role::Button, format!("Install {id}"), shown);
                    if picked && !demo {
                        self.install_plugin(id, scope, p.folder.clone());
                        p.adding = None;
                        ui.set_input(p.input, "");
                    }
                }
                Line::Add(k) => {
                    ui.text_in(ADDS[k], label, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, ADD_TIPS[k]);
                    ui.describe(key, Role::Button, ADDS[k].trim_end_matches('…'), shown);
                    if picked {
                        (p.adding, p.row) = (Some(k), Some(i));
                        ui.set_input_in(p.input, "", if k <= 4 { Font::Mono } else { Font::Text });
                        if k == 5 && !demo {
                            self.load_catalog();
                        }
                    }
                }
                Line::All => self.update_all_row(ui, &ex.installs, (label, shown, view), picked, p.folder.clone()),
                Line::Open => {
                    ui.text_in("Open the file…", label, size, TEXT, Font::Text, Some(view));
                    ui.hint(shown, &format!("Other keys stay as they are. {}", path.display()));
                    ui.describe(key, Role::Button, format!("Open {}", path.display()), shown);
                    if picked {
                        if !path.exists() && !demo {
                            _ = path.parent().map(std::fs::create_dir_all);
                            _ = std::fs::write(&path, "{}\n");
                        }
                        p.doc = None;
                        _ = crate::platform::open(&path);
                    }
                }
            }
            if focused && p.row == Some(i) {
                ui.focus(shown, ui.px(ROUND));
            }
        }
        ui.alpha = solid;
        ui.scroll_cue(p.scroll.pos, p.scroll.content, view);
        if let Some((c, anchor, mut menu)) = p.menu.take() {
            let (_, keys, list) = choices[c];
            let items: Vec<String> = std::iter::once("Not set").chain(list.iter().map(|x| x.0)).map(String::from).collect();
            let widest = items.iter().map(|i| ui.measure(i, ui.px(13.0), Font::Text)).fold(0.0, f32::max);
            match ui.menu(&mut menu, anchor, false, widest.max(ui.px(120.0)) + ui.px(S32), &items) {
                Some(i) => {
                    menu.closing = true;
                    let to = i.checked_sub(1).map(|n| list[n].1);
                    if let Some(v) = doc.as_mut().filter(|v| cs::text_at(v, keys).as_deref() != to) {
                        cs::set(v, keys, to.map(|t| if switches.contains(&c) { Value::Bool(t == "true") } else { t.into() }));
                        changed = true;
                    }
                }
                None if !menu.closing && (!focused || ui.key(NamedKey::Escape) || strayed(ui, &menu, Rect::new(view.x, anchor.y - ui.px(S4), view.w, row))) => menu.closing = true,
                None => {}
            }
            if !menu.done() {
                p.menu = Some((c, anchor, menu));
            }
        }
        if let Some(v) = doc.filter(|_| changed) {
            let before = p.doc.as_ref().and_then(|d| d.1.clone().ok());
            if self.keep_settings(&path, before, &v) {
                p.doc = Some((path, Ok(v), ui.time));
            }
        }
    }

    #[cfg(test)]
    fn top(&self) -> &Panel {
        self.panels.last().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentEvent, Message, Source};
    use crate::ui::Key;

    fn frame_with(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, store: &Store, live: bool) -> Option<Action> {
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        ui.input.keys = keys;
        let nucleus = store.agents.is_empty().then_some((Vec2::new(640.0, 400.0), 30.0));
        let view = View { store, now: 0, hover: None, live: &|_| live, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus };
        let action = shell.build(ui, view);
        ui.end();
        action
    }

    fn frame(ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>) -> Option<Action> {
        frame_with(ui, shell, keys, &Store::default(), true)
    }

    #[test]
    fn a_folding_row_takes_its_share_of_the_height_and_moves_the_rows_under_it() {
        assert_eq!(fold_tops(&[1.0, 0.5, 0.5, 1.0], 32.0), (vec![(0.0, 32.0), (32.0, 32.0), (64.0, 0.0), (64.0, 32.0)], 96.0));
        assert_eq!(fold_tops(&[1.0, 0.25, 0.25, 0.25, 0.25, 1.0], 32.0).0[1..5], [(32.0, 32.0), (64.0, 0.0), (96.0, 0.0), (128.0, 0.0)], "the run shows from its top, rows keep their places");
    }

    #[test]
    fn a_number_row_takes_typed_digits_and_enter_saves() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_settings(&mut ui);
        shell.settings_tab = 7;
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let quiet = format!("toggle:{}", TOGGLES.iter().position(|t| t.1 == TrayEvent::QuietHours).unwrap());
        shell.panels.last_mut().unwrap().scroll.target = 250.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        click(&mut ui, &mut shell, &quiet);
        frame(&mut ui, &mut shell, vec![Key::Text("22-7".into()), Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.quiet_hours, "22:00-07:00", "quiet hours are kept as clock times");
        frame(&mut ui, &mut shell, Vec::new());
        click(&mut ui, &mut shell, &quiet);
        frame(&mut ui, &mut shell, vec![Key::Text("x".into()), Key::Named(NamedKey::Enter)]);
        assert!(shell.config.quiet_hours == "22:00-07:00" && shell.notice.as_deref().is_some_and(|n| n.contains("22-7")), "hours that cannot be read are refused");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        frame(&mut ui, &mut shell, Vec::new());
        shell.settings_tab = 1;
        shell.panels.last_mut().unwrap().scroll.target = 200.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        click(&mut ui, &mut shell, "strands");
        frame(&mut ui, &mut shell, Vec::new());
        assert!(ui.access.iter().any(|a| a.key == "number-field"));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Backspace), Key::Text("1x2".into()), Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.max_strands, 12, "letters are dropped and the last digit typed with Enter counts");
        frame(&mut ui, &mut shell, Vec::new());
        assert!(!ui.access.iter().any(|a| a.key == "number-field"));
        click(&mut ui, &mut shell, "strands");
        frame(&mut ui, &mut shell, vec![Key::Text("3".into()), Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.max_strands, 3, "typing replaces the old value");
        frame(&mut ui, &mut shell, Vec::new());
        click(&mut ui, &mut shell, "strands");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.max_strands, 3, "Enter with nothing typed keeps it");
    }

    #[test]
    fn the_theme_turns_console_light_with_a_reveal_and_leaves_orbit_dark() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let theme = || vec![Key::Shortcut(Config::default().key("theme").into())];
        (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(shell.flat() && ui.light == 0.0 && !ui.lit());
        frame(&mut ui, &mut shell, theme());
        assert!(shell.config.theme == "light" && ui.snap && ui.light == 0.0, "the old look is drawn once more and kept");
        frame(&mut ui, &mut shell, Vec::new());
        assert!(!ui.snap && ui.light == 1.0 && ui.wipe.is_some_and(|(at, _)| at == ui.size * 0.5), "a key reveals from the middle");
        (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(ui.wipe.is_none() && ui.light == 1.0);
        shell.config.layout = "orbit".into();
        (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert_eq!(ui.light, 0.0, "Orbit is always dark");
        frame(&mut ui, &mut shell, theme());
        assert!(shell.config.theme == "dark" && !ui.snap && ui.wipe.is_none(), "nothing to reveal in Orbit");
        shell.config.layout = "console".into();
        (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        (shell.config.theme, shell.system_light, ui.reduced) = ("system".into(), true, true);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(ui.light == 1.0 && !ui.snap && ui.wipe.is_none(), "reduced motion follows the system at once");
    }

    #[test]
    fn zoom_keys_work_in_console_only_and_a_small_window_caps_them() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| drop(frame(ui, shell, vec![Key::Shortcut(Config::default().key(key).into())]));
        press(&mut ui, &mut shell, "zoom_in");
        assert!(shell.config.zoom == 100 && shell.zoom_for(Vec2::new(1280.0, 800.0)) == 1.0);
        shell.config.zoom = 150;
        assert_eq!(shell.zoom_for(Vec2::new(1280.0, 800.0)), 1.0, "Orbit ignores a saved zoom");
        (shell.config.zoom, shell.config.layout) = (100, "console".into());
        shell.zoom_for(Vec2::new(1280.0, 840.0));
        press(&mut ui, &mut shell, "zoom_in");
        assert!(shell.config.zoom == 110 && shell.notice.as_deref() == Some("Zoom 110%"));
        (0..12).for_each(|_| press(&mut ui, &mut shell, "zoom_in"));
        assert_eq!(shell.config.zoom, 200);
        assert_eq!(shell.zoom_for(Vec2::new(1280.0, 840.0)), 2.0);
        assert_eq!(shell.zoom_for(Vec2::new(960.0, 840.0)), 1.5, "a small window keeps room for the layout");
        assert_eq!(shell.zoom_for(Vec2::new(400.0, 300.0)), 1.0, "a tiny one never goes under 100% by itself");
        press(&mut ui, &mut shell, "zoom_reset");
        press(&mut ui, &mut shell, "zoom_out");
        assert_eq!(shell.config.zoom, 90);
        assert_eq!(shell.zoom_for(Vec2::new(400.0, 300.0)), 0.9);
    }

    #[test]
    fn an_empty_scene_says_how_to_start_until_a_card_opens() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        frame(&mut ui, &mut shell, Vec::new());
        assert!(ui.access.iter().any(|a| a.key == "empty-hint"));
        shell.toggle_settings(&mut ui);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(!ui.access.iter().any(|a| a.key == "empty-hint"), "hidden while a card is open");
    }

    #[test]
    fn allow_click_answers_after_its_animation() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        let p = crate::agents::Permission { request_id: "r".into(), tool: "Write".into(), description: "x".into(), input: serde_json::json!({}), tool_use: String::new(), suggestions: Default::default() };
        store.apply("a", AgentEvent::Permission(Some(p)));
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let allow = ui.access.iter().find(|a| a.key == "allow").map(|a| a.rect).unwrap();
        assert!(allow.w < 40.0 && !ui.quads.iter().any(|q| q.extra[0] == 1.0), "an icon button with no words, and no beam while it waits");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(allow.x + allow.w * 0.5, allow.y + allow.h * 0.5)), true);
        assert!(frame_with(&mut ui, &mut shell, Vec::new(), &store, true).is_none(), "the press plays first");
        let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        assert!(matches!(answer, Some(Action::Answer(id, true, None)) if id == "a"));

        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        ui.input.cursor = None;
        let deny = vec![Key::Shortcut("Ctrl+N".into())];
        assert!(frame_with(&mut ui, &mut shell, deny, &store, true).is_none());
        let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        assert!(matches!(answer, Some(Action::Answer(id, false, None)) if id == "a"), "Ctrl+N denies");
        let stop = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+.".into())], &store, true);
        assert!(matches!(stop, Some(Action::Stop(id)) if id == "a"), "Ctrl+. stops a live agent");
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+.".into())], &store, false).is_none(), "nothing to stop without a driver");
        store.apply("a", AgentEvent::Permission(None));
        (0..10).for_each(|_| _ = frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        assert!(ui.quads.iter().any(|q| q.extra[0] == 1.0), "an open chat whose agent is working wears the beam");
    }

    #[test]
    fn always_allow_answers_with_the_suggested_rule_and_allow_once_does_not() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        let rule = serde_json::json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}], "behavior": "allow", "destination": "localSettings"});
        let suggestions = serde_json::json!([rule, {"type": "setMode", "mode": "acceptEdits", "destination": "session"}]);
        let p = Permission { request_id: "r".into(), tool: "Bash".into(), description: "x".into(), input: serde_json::json!({"command": "npm test"}), tool_use: String::new(), suggestions };
        store.apply("a", AgentEvent::Permission(Some(p)));
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let always = ui.access.iter().find(|a| a.key == "always").expect("a rule to keep shows the button");
        assert_eq!(always.label, "Always allow Bash(npm test:*) in this folder");
        let at = always.rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(at.x + at.w * 0.5, at.y + at.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        let Some(Action::Respond(_, sent)) = answer else { panic!("Always allow answers with the rule") };
        assert_eq!(sent["updatedPermissions"], serde_json::json!([rule]), "the rule only, not the mode switch offered beside it");
        assert_eq!((sent["behavior"].as_str(), sent["updatedInput"]["command"].as_str()), (Some("allow"), Some("npm test")));
        ui.input.cursor = None;
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Y".into())], &store, true);
        let once = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        assert!(matches!(once, Some(Action::Answer(_, true, None))), "the Allow hotkey still allows once");
    }

    #[test]
    fn focus_mode_fills_the_window_with_the_chat_and_puts_it_back_exactly() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().offset = Vec2::new(-120.0, 40.0);
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        settle(&mut ui, &mut shell);
        let (before, expanded) = (shell.top().rect, shell.top().expanded);
        shell.sessions.open = true;
        let key = shell.config.key("focus").to_string();
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut(key)], &store, true);
        settle(&mut ui, &mut shell);
        assert!(shell.zoomed());
        assert_eq!(shell.top().rect, Rect::new(12.0, super::super::CAPTION + 12.0, 1280.0 - 24.0, 800.0 - 88.0 - super::super::CAPTION - 12.0), "the chat fills the window above the bar");
        assert!(!shell.sessions.open, "the session list is hidden");
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        settle(&mut ui, &mut shell);
        assert!(!shell.zoomed() && shell.prompt_open(), "Esc leaves focus mode and keeps the chat open");
        assert_eq!((shell.top().rect, shell.top().expanded, shell.sessions.open), (before, expanded, true));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+O".into())], &store, true);
        settle(&mut ui, &mut shell);
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+O".into())], &store, true);
        settle(&mut ui, &mut shell);
        assert_eq!(shell.top().rect, before, "the hotkey leaves it too");
    }

    #[test]
    fn focus_mode_drops_the_session_list_area_and_opening_the_list_leaves_focus_mode() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        settle(&mut ui, &mut shell);
        let (list, focus) = (shell.config.key("sessions").to_string(), shell.config.key("focus").to_string());
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut(list.clone())], &store, true);
        settle(&mut ui, &mut shell);
        assert!(shell.sessions.rect.is_some() && shell.sessions_top);
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut(focus)], &store, true);
        settle(&mut ui, &mut shell);
        assert!(shell.zoomed() && shell.sessions.rect.is_none() && !shell.sessions_top, "the hidden list leaves no area that swallows the pointer");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut(list)], &store, true);
        settle(&mut ui, &mut shell);
        assert!(!shell.zoomed() && shell.zoom.is_none() && shell.sessions.open && shell.sessions.rect.is_some(), "opening the list leaves focus mode and shows it");
    }

    #[test]
    fn dragging_the_header_moves_the_agent_panel() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let grab = Vec2::new(shell.top().handle.x + 40.0, shell.top().handle.y + 10.0);
        (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(grab), true, true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        ui.input.cursor = Some(grab + Vec2::new(-120.0, 60.0));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert_eq!(shell.top().offset, Vec2::new(-120.0, 60.0));
        assert!(shell.prompt_open());
        ui.input.cursor = Some(Vec2::new(-5000.0, -5000.0));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(shell.top().handle.x >= 0.0 && shell.top().handle.y >= 0.0, "the panel stays in the window");
    }

    #[test]
    fn esc_closes_a_working_chat_without_stopping_it_and_enter_holds_the_message() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![Key::Text("later".into())], &store, true);
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true).is_none());
        assert_eq!(shell.queued.get("a").map(String::as_str), Some("later"));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let edit = ui.access.iter().find(|a| a.key == "held:Edit").map(|a| a.rect).expect("the held message shows above the box");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(edit.x + edit.w * 0.5, edit.y + edit.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        (ui.input.cursor, ui.input.pressed) = (None, false);
        assert!(shell.queued.is_empty() && ui.inputs[shell.top().input].text() == "later", "Edit puts the held message back in the box");
        frame_with(&mut ui, &mut shell, vec![Key::Text(" now".into())], &store, true);
        ui.input.mods = winit::keyboard::ModifiersState::CONTROL;
        let sent = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        ui.input.mods = winit::keyboard::ModifiersState::empty();
        assert!(matches!(&sent, Some(Action::Send(id, t)) if id == "a" && t == "later now"), "Ctrl+Enter sends it at once");
        let esc = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        assert!(esc.is_none() && !shell.prompt_open(), "Esc closes the chat and leaves the agent working: only the stop key stops it");
    }

    #[test]
    fn notices_fade_after_three_seconds() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let store = Store::default();
        shell.notice = Some("Could not send".into());
        (0..120).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(shell.notice.is_some(), "still shown after two seconds");
        (0..120).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(shell.notice.is_none(), "gone after the fade");
        let mut dots = |said: &str| {
            (shell.notice_ok, shell.notice) = (true, Some(said.into()));
            drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
            ui.quads.len()
        };
        let (busy, done) = (dots("Signing in to linear in your browser…"), dots("Signed in to linear"));
        assert!(busy > done + 50, "a notice still under way shows the orb: {busy} {done}");
    }

    #[test]
    fn ctrl_r_searches_sent_prompts() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        for said in ["fix the tests", "add a button", "run the tests again"] {
            frame_with(&mut ui, &mut shell, vec![Key::Text(said.into())], &store, true);
            frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        }
        let input = shell.top().input;
        frame_with(&mut ui, &mut shell, vec![Key::Text("Tests".into())], &store, true);
        let mut search = || {
            frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+R".into())], &store, true);
            ui.inputs[input].text()
        };
        assert_eq!(search(), "run the tests again");
        assert_eq!(search(), "fix the tests");
        assert_eq!(search(), "fix the tests", "no older match keeps the last one");
    }

    #[test]
    fn at_picks_files_by_fuzzy_match() {
        let files: Vec<String> = ["src/ui/bar.rs", "src/main.rs", "docs/bar-notes.md", "README.md"].map(String::from).into();
        assert_eq!(fuzzy(&files, "bar"), ["@src/ui/bar.rs", "@docs/bar-notes.md"]);
        assert_eq!(fuzzy(&files, "smn"), ["@src/main.rs"]);
    }

    #[test]
    fn up_arrow_recalls_sent_prompts() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        for said in ["first", "second"] {
            frame_with(&mut ui, &mut shell, vec![Key::Text(said.into())], &store, true);
            frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        }
        let input = shell.top().input;
        let mut press = |key| {
            frame_with(&mut ui, &mut shell, vec![Key::Named(key)], &store, true);
            ui.inputs[input].text()
        };
        assert_eq!(press(NamedKey::ArrowUp), "second");
        assert_eq!(press(NamedKey::ArrowUp), "first");
        assert_eq!(press(NamedKey::ArrowUp), "first");
        assert_eq!(press(NamedKey::ArrowDown), "second");
        assert_eq!(press(NamedKey::ArrowDown), "");
        store.apply("b", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("b", AgentEvent::Text(Message { user: true, text: "typed in a terminal".into(), thinking: false, id: None, ..Default::default() }));
        shell.open_aimed(&mut ui, "b".into());
        let input = shell.top().input;
        let mut up = || {
            frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)], &store, true);
            ui.inputs[input].text()
        };
        assert_eq!([up(), up(), up()], ["second", "first", "typed in a terminal"], "a session's own prompts sit behind the ones sent from Nova");
    }

    #[test]
    fn aimed_prompt_sends_stays_open_and_expands() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Text("go on".into())], &store, true).is_none());
        let action = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        assert!(matches!(action, Some(Action::Send(id, text)) if id == "a" && text == "go on"));
        assert!(shell.prompt_open() && ui.inputs[shell.top().input].text().is_empty());

        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)], &store, true);
        assert!(!shell.top().expanded, "Tab moves focus and does not fold the card");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Z".into())], &store, true);
        assert!(shell.top().expanded);

        let mut say = |store: &Store| {
            frame_with(&mut ui, &mut shell, vec![Key::Text("again".into())], store, false);
            frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], store, false)
        };
        assert!(matches!(say(&store), Some(Action::Send(id, text)) if id == "a" && text == "again"), "an ended session resumes");

        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        assert!(say(&store).is_none(), "a session busy elsewhere queues the message");
        assert!(frame_with(&mut ui, &mut shell, vec![], &store, false).is_none(), "and holds it while busy");
        store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
        let sent = frame_with(&mut ui, &mut shell, vec![], &store, false);
        assert!(matches!(sent, Some(Action::Send(_, text)) if text == "again"), "once idle the queued message is sent");
    }

    #[test]
    fn prompt_types_completes_and_launches() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.latest_commands = vec![("clear".into(), "Clear the chat".into()), ("review".into(), String::new())];
        shell.open_prompt(&mut ui, "/");
        assert!(frame(&mut ui, &mut shell, vec![Key::Text("rev".into())]).is_none());
        assert!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)]).is_none());
        assert_eq!(ui.inputs[shell.top().input].text(), "/review ");
        assert!(frame(&mut ui, &mut shell, vec![Key::Text("now".into())]).is_none());
        let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(action, Some(Action::Launch(p)) if p == "/review now"));
        assert!(!shell.prompt_open());
        shell.open_prompt(&mut ui, "/mcp disable context7");
        let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(action, Some(Action::Slash(None, name, args)) if name == "mcp" && args == "disable context7"), "Nova answers its own commands");
    }

    #[test]
    fn text_typed_in_the_same_frame_as_enter_is_sent() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_prompt(&mut ui, "");
        let keys = vec![Key::Text("hel".into()), Key::Text("l".into()), Key::Text("o".into()), Key::Named(NamedKey::Enter)];
        let action = frame(&mut ui, &mut shell, keys);
        assert!(matches!(action, Some(Action::Launch(p)) if p == "hello"));
    }

    #[test]
    fn escape_and_outside_click_close_the_prompt() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_prompt(&mut ui, "");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(!shell.prompt_open());
        shell.open_prompt(&mut ui, "");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(5.0, 5.0)), true);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(!shell.prompt_open());
    }

    #[test]
    fn with_vim_keys_escape_leaves_insert_mode_before_it_closes_the_prompt() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { vim: true, ..Config::default() });
        shell.open_prompt(&mut ui, "");
        frame(&mut ui, &mut shell, vec![Key::Text("hello".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        frame(&mut ui, &mut shell, vec![Key::Text("x".into())]);
        assert!(shell.prompt_open() && ui.inputs[shell.top().input].text() == "hello", "Esc goes to normal mode, where x at the line's end deletes nothing");
        frame(&mut ui, &mut shell, vec![Key::Text("0".into())]);
        frame(&mut ui, &mut shell, vec![Key::Text("x".into())]);
        assert_eq!(ui.inputs[shell.top().input].text(), "ello");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(!shell.prompt_open(), "Esc in normal mode closes the prompt as before");
    }

    #[test]
    fn a_card_dropdown_closes_on_escape_before_its_card_and_with_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![], &store, true);
        let open = |shell: &Shell| shell.card_menu.as_ref().is_some_and(|m| !m.2.closing);
        let menu = || Some(("a".to_string(), Rect::new(600.0, 300.0, 30.0, 30.0), Menu::default()));
        shell.card_menu = menu();
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        assert!(!open(&shell) && shell.prompt_open(), "the first Esc closes the dropdown, not the card");
        shell.card_menu = menu();
        shell.dismiss();
        frame_with(&mut ui, &mut shell, vec![], &store, true);
        assert!(!open(&shell), "closing the card closes its dropdown");
    }

    #[test]
    fn pinned_chats_come_back_when_nova_opens_again() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        shell.reopen = Some((vec!["a".into(), "gone".into()], 0.02));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(shell.panels.is_empty() && shell.sessions.pinned_chats() == ["a", "gone"], "a chat not listed yet is waited for");
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(shell.top().pinned && shell.top().aim.as_deref() == Some("a") && !shell.prompt_open(), "it opens pinned and takes no keys");
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert_eq!(shell.sessions.pinned_chats(), ["a"], "a deleted chat is given up on");
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(shell.sessions.pinned_chats().is_empty(), "a closed chat stays closed");
    }

    #[test]
    fn a_pinned_chat_stays_open_beside_another_and_closing_fades_out() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        }
        let centre = |r: Rect| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
        let click = |ui: &mut Ui, shell: &mut Shell, at: Vec2| {
            (ui.input.cursor, ui.input.pressed) = (Some(at), true);
            frame_with(ui, shell, Vec::new(), &store, true);
        };
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![Key::Text("draft".into())], &store, true);
        let pin = ui.access.iter().find(|a| a.key == "pin").map(|a| centre(a.rect)).unwrap();
        click(&mut ui, &mut shell, pin);
        click(&mut ui, &mut shell, Vec2::new(5.0, 5.0));
        assert!(!shell.prompt_open() && !shell.holds_clicks() && !shell.top().closing, "pinned, it only loses focus");

        shell.open_aimed(&mut ui, "b".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert_eq!(shell.panels.len(), 2);
        assert!(shell.top().offset != Vec2::ZERO, "the second chat opens beside the first");
        assert!(ui.access.iter().any(|a| a.key == "prompt@a") && ui.access.iter().any(|a| a.key == "prompt"));

        click(&mut ui, &mut shell, Vec2::new(5.0, 5.0));
        assert!(shell.top().closing && shell.panels.len() == 2, "the unpinned chat plays its exit");
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert_eq!(shell.panels.len(), 1);

        let a = shell.top().rect;
        click(&mut ui, &mut shell, Vec2::new(a.x + a.w * 0.5, a.y + a.h - 6.0));
        assert!(shell.prompt_open(), "a click focuses the pinned chat");
        assert_eq!(ui.inputs[shell.top().input].text(), "draft");
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        assert!(shell.top().closing, "Escape closes even a pinned chat");
    }

    #[test]
    fn a_new_tab_starts_its_slide_in_the_frame_it_is_picked() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { tools_in_messages: false, ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
        assert_eq!(shell.top().tab_glide.left(), 0.0);
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+2".into())], &store, true);
        assert_eq!((shell.top().tab, shell.top().tab_glide.left()), (1, 1.0), "its content does not show in place for a frame first");
    }

    #[test]
    fn an_open_chat_keeps_one_size_on_every_tab() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        let say = |store: &mut Store, i: usize| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() }));
        say(&mut store, 0);
        shell.open_aimed(&mut ui, "a".into());
        let mut on = |store: &Store, tab: &str| {
            (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut(tab.into())], store, true)));
            shell.top().rect
        };
        let short = on(&store, "Ctrl+1");
        for tab in ["Ctrl+2", "Ctrl+3", "Ctrl+4"] {
            assert_eq!(on(&store, tab), short, "{tab}");
        }
        (1..12).for_each(|i| say(&mut store, i));
        assert!(on(&store, "Ctrl+1").h > short.h, "more messages grow the card");
    }

    #[test]
    fn picker_arrows_move_saturation_and_value_or_the_hue_and_stop_at_the_edges() {
        assert_eq!(nudge([0.5, 0.5, 0.5], false, 0.25, -0.25), [0.5, 0.75, 0.25], "right adds saturation, down takes value");
        assert_eq!(nudge([0.5, 0.5, 0.5], true, 0.25, 0.0), [0.75, 0.5, 0.5], "on the hue bar the arrows move the hue");
        assert_eq!(nudge([0.9, 1.0, 0.1], false, 0.5, -0.5), [0.9, 1.0, 0.05], "never past full or down to black");
        assert_eq!(nudge([0.9, 1.0, 0.1], true, 0.5, 0.0)[0], 0.999);
    }

    #[test]
    fn picker_colours_survive_the_trip_through_hue_saturation_and_value() {
        for (_, rgb) in PALETTE.into_iter().chain([("", 0x000001), ("", 0xFFFFFF), ("", 0x12AB34)]) {
            assert_eq!(from_hsv(to_hsv(rgb)), rgb, "{rgb:06X}");
        }
        assert_eq!((from_hsv([0.0, 1.0, 1.0]), from_hsv([1.0 / 3.0, 1.0, 1.0]), from_hsv([2.0 / 3.0, 1.0, 0.5])), (0xFF0000, 0x00FF00, 0x000080));
    }

    #[test]
    fn ctrl_f_searches_the_chat_and_steps_through_the_matches() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        (0..12).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
        shell.open_aimed(&mut ui, "a".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
        let found = |ui: &Ui| ui.access.iter().find(|n| n.key == "find-field").and_then(|n| n.value.clone());
        assert_eq!(found(&ui), None, "no search bar until it is asked for");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("LINE 1".into())], &store, true);
        assert_eq!(found(&ui).as_deref(), Some("LINE 1, 1 of 3"), "case is ignored and the newest match comes first");
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        assert_eq!(found(&ui).as_deref(), Some("LINE 1, 3 of 3"));
        (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(ui.access.iter().any(|n| n.label == "line 1"), "the chat scrolls to the match");
        assert!(ui.inputs[shell.top().input].text().is_empty(), "typing goes to the search, not the message box");
        frame_with(&mut ui, &mut shell, vec![Key::Text("x".into())], &store, true);
        assert_eq!(found(&ui).as_deref(), Some("LINE 1x, No matches"));
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(found(&ui).is_none() && !shell.top().closing, "Esc closes the search and leaves the chat open");
        store.apply("a", AgentEvent::Text(Message { text: "Line 1 and `line 1` twice".into(), ..Default::default() }));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("line 1".into())], &store, true);
        assert_eq!(found(&ui).as_deref(), Some("line 1, 1 of 5"), "each match counts, not each message");
    }

    fn long_chat() -> (Ui, Shell, Store) {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("s", AgentEvent::Init { source: Source::External, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        let text = |i: usize| if i == 4 || i == 302 { "the walrus ask".into() } else { format!("line {i}") };
        (0..400).for_each(|i| store.apply("s", AgentEvent::Text(Message { user: i % 2 == 0, text: text(i), ..Default::default() })));
        assert_eq!(store.get("s").map(|a| (a.messages.len(), a.past.len())), Some((crate::agents::MESSAGES, 400 - crate::agents::MESSAGES)));
        shell.open_aimed(&mut ui, "s".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
        (ui, shell, store)
    }

    fn settle(ui: &mut Ui, shell: &mut Shell, store: &mut Store, frames: usize) -> usize {
        (0..frames).filter(|_| match frame_with(ui, shell, Vec::new(), store, true) {
            Some(Action::Older(id, n)) => {
                store.older(&id, n);
                true
            }
            Some(Action::Trim(id)) => {
                store.trim(&id);
                false
            }
            _ => false,
        }).count()
    }

    #[test]
    fn scrolling_up_loads_a_chat_back_to_its_first_message() {
        let (mut ui, mut shell, mut store) = long_chat();
        assert_eq!(settle(&mut ui, &mut shell, &mut store, 20), 0, "nothing older loads while the chat is at its end");
        shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
        assert_eq!(settle(&mut ui, &mut shell, &mut store, 1), 1, "near the top one part loads, not the whole chat");
        assert_eq!(store.get("s").unwrap().messages.len(), crate::agents::MESSAGES + OLDER_PART);
        for _ in 0..40 {
            shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
            settle(&mut ui, &mut shell, &mut store, 60);
        }
        assert!(store.get("s").unwrap().past.is_empty() && ui.access.iter().any(|n| n.label == "You: line 0"), "the first message is in view");
        store.apply("s", AgentEvent::Text(Message { text: "one more".into(), ..Default::default() }));
        assert_eq!(store.get("s").unwrap().messages.len(), 401, "a new message does not take the first one away while it is read");
        shell.panels.last_mut().unwrap().scroll.target = 0.0;
        settle(&mut ui, &mut shell, &mut store, 60);
        let a = store.get("s").unwrap();
        assert_eq!((a.messages.len(), a.past.len()), (crate::agents::MESSAGES, 401 - crate::agents::MESSAGES), "back at the end the older part is let go");
        assert!(a.past.iter().chain(&a.messages).take(4).map(|m| m.text.as_str()).eq(["line 0", "line 1", "line 2", "line 3"]), "in order");
    }

    #[test]
    fn rows_off_screen_wait_for_a_spare_moment_and_never_move_the_ones_in_view() {
        let rows = |budget: std::time::Duration, widths: &[f32]| {
            let (mut ui, mut shell, mut store) = long_chat();
            for i in 0..80 {
                store.apply("s", AgentEvent::Text(Message { text: format!("Reply {i}. {}", "Words that wrap onto more lines. ".repeat(4 + i % 9)), ..Default::default() }));
            }
            ui.lay_budget = budget;
            for w in widths {
                for _ in 0..90 {
                    ui.begin(Vec2::new(*w, 800.0), 1.0, 0.016);
                    shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                    ui.end();
                }
            }
            let seen: Vec<_> = ui.access.iter().filter(|n| n.key.starts_with("row:")).map(|n| (n.key.clone(), n.rect.y, n.rect.h)).collect();
            (seen, ui.unsettled)
        };
        let widths = [1280.0, 700.0, 1000.0];
        let (whole, settled) = (rows(std::time::Duration::MAX, &widths), rows(std::time::Duration::MAX, &widths[2..]));
        let hurried = rows(std::time::Duration::ZERO, &widths);
        assert!(whole.0.len() > 1 && !whole.1 && hurried.1, "only the hurried chat still has rows to wrap");
        assert!(whole.0 == hurried.0 && whole.0 == settled.0, "{:?} {:?} {:?}", whole.0, hurried.0, settled.0);
    }

    #[test]
    fn find_reaches_a_match_older_than_the_loaded_messages_and_loads_it() {
        let (mut ui, mut shell, mut store) = long_chat();
        let found = |ui: &Ui| ui.access.iter().find(|n| n.key == "find-field").and_then(|n| n.value.clone());
        let Some(Action::Older(id, n)) = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("walrus".into())], &store, true) else { panic!("the older match asks for its messages") };
        assert_eq!((id.as_str(), n), ("s", 40), "only the messages back to just before the match load");
        store.older(&id, n);
        settle(&mut ui, &mut shell, &mut store, 60);
        assert_eq!(found(&ui).as_deref(), Some("walrus, 1 of 2"), "the loaded match is counted once and the whole chat is searched");
        assert!(ui.access.iter().any(|n| n.label == "You: the walrus ask"), "the chat scrolls to the loaded match");
        let Some(Action::Older(id, n)) = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true) else { panic!("Enter goes on to the match near the start") };
        store.older(&id, n);
        settle(&mut ui, &mut shell, &mut store, 200);
        assert_eq!(found(&ui).as_deref(), Some("walrus, 2 of 2"));
        assert!(ui.access.iter().any(|n| n.label == "You: the walrus ask"));
    }

    #[test]
    fn dragging_a_chat_edge_resizes_it_and_keeps_the_far_edge() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        (0..12).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
        shell.open_aimed(&mut ui, "a".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
        let was = shell.top().rect;
        let mut drag = |at: Vec2, pressed: bool, down: bool| {
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
            (shell.top().rect, shell.resize)
        };
        let corner = Vec2::new(was.x + was.w - 2.0, was.y + was.h - 2.0);
        assert_eq!(drag(corner, false, false), (was, Vec2::ONE), "hovering a corner offers a resize");
        assert_eq!(drag(corner - Vec2::new(18.0, 1.0), false, false).1, Vec2::ONE, "so does the edge beside the corner");
        assert_eq!(drag(corner - Vec2::new(8.0, 8.0), false, false).1, Vec2::ONE, "and the card just inside it");
        assert_eq!(drag(corner - Vec2::new(40.0, 1.0), false, false).1, Vec2::Y, "further along, the edge moves alone");
        assert_eq!(drag(corner - Vec2::new(18.0, 18.0), false, false).1, Vec2::ZERO, "and the inside of the card resizes nothing");
        drag(corner, true, true);
        let (now, _) = drag(corner + Vec2::new(100.0, 60.0), false, true);
        assert_eq!((now.x, now.y, now.w, now.h), (was.x, was.y, was.w + 100.0, was.h + 60.0));
        let (tiny, _) = drag(corner - Vec2::new(900.0, 900.0), false, true);
        assert!(tiny.w >= 360.0 && tiny.h < was.h && (tiny.x, tiny.y) == (was.x, was.y), "it stops at a least size");
        assert_eq!(drag(corner, false, false).1, Vec2::ZERO, "letting go ends the resize");
    }

    #[test]
    fn a_collapsed_chat_opens_under_a_vertical_drag_and_a_chat_at_its_least_size_grows_at_once() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        (0..12).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
        shell.open_aimed(&mut ui, "a".into());
        let mut drag = |at: Vec2, pressed: bool, down: bool| {
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
            (shell.top().rect, shell.top().expanded, shell.resize)
        };
        let was = (0..40).map(|_| drag(Vec2::ZERO, false, false)).last().unwrap();
        let edge = Vec2::new(was.0.x + was.0.w * 0.5, was.0.y + was.0.h - 2.0);
        assert_eq!((drag(edge, false, false).2, was.1), (Vec2::Y, false), "a collapsed chat offers its bottom edge");
        drag(edge, true, true);
        let (open, expanded, _) = (0..60).map(|_| drag(edge + Vec2::new(0.0, 150.0), false, true)).last().unwrap();
        assert!(expanded, "dragging the edge down opens the history");
        assert_eq!((open.x, open.y, open.w, open.h), (was.0.x, was.0.y, was.0.w, was.0.h + 150.0), "and the edge follows the pointer");
        drag(edge, false, false);
        let corner = Vec2::new(open.x + open.w - 2.0, open.y + open.h - 2.0);
        drag(corner, true, true);
        drag(corner - Vec2::new(900.0, 900.0), false, true);
        let (tiny, ..) = drag(corner, false, false);
        let corner = Vec2::new(tiny.x + tiny.w - 2.0, tiny.y + tiny.h - 2.0);
        drag(corner, true, true);
        let (grown, ..) = drag(corner + Vec2::new(50.0, 40.0), false, true);
        assert_eq!((grown.x, grown.y, grown.w, grown.h), (tiny.x, tiny.y, tiny.w + 50.0, tiny.h + 40.0), "a drag far past the least size leaves no slack behind");
    }

    #[test]
    fn held_files_open_a_prompt_and_ctrl_p_pins_a_chat() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        shell.drag_over(&mut ui, None);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(shell.prompt_open() && ui.quads.iter().any(|q| q.extra[0] == 5.0), "held files open the prompt with a dashed drop zone");
        ui.set_input(shell.top().input, "x");
        assert_eq!(shell.drop_text(&ui, Path::new("C:\\a.png")), " C:\\a.png ", "a dropped path is not glued to the word before it");
        ui.set_input(shell.top().input, "");
        shell.drag_end(false);
        assert!(!shell.prompt_open(), "taking the files away closes it again");
        shell.drag_over(&mut ui, None);
        shell.drag_end(true);
        frame_with(&mut ui, &mut shell, vec![Key::Text("C:\\a.png ".into())], &store, true);
        assert!(shell.prompt_open() && ui.inputs[shell.top().input].text().ends_with("a.png "), "a drop keeps it open with the path");

        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+P".into())], &store, true);
        assert!(shell.top().pinned, "Ctrl+P pins the focused chat");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+P".into())], &store, true);
        assert!(!shell.top().pinned);
    }

    #[test]
    fn reset_times_read_like_the_design() {
        assert_eq!(remaining(2 * 3600 + 15 * 60), "2h15m");
        assert_eq!(remaining(3 * 86400 + 9 * 3600 + 59), "3d9h");
        assert_eq!(remaining(5 * 60 + 30), "5m");
        assert_eq!(remaining(3600 + 5 * 60), "1h05m");
    }

    #[test]
    fn the_longer_bar_label_shrinks_first() {
        assert_eq!(shrink(300.0, 100.0, 50.0), 250.0);
        assert_eq!(shrink(100.0, 300.0, 250.0), 75.0);
        assert_eq!(shrink(200.0, 200.0, 100.0), 150.0);
    }

    #[test]
    fn the_bar_eases_to_its_new_width_when_a_label_changes() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut width = |shell: &mut Shell| {
            frame(&mut ui, shell, Vec::new());
            ui.access.iter().find(|n| n.key == "bar:0").unwrap().rect.w
        };
        let short = width(&mut shell);
        assert_eq!(width(&mut shell), short, "the bar opens at its width");
        shell.config.folder = Some("C:\\work\\a-much-longer-folder-name".into());
        let first = width(&mut shell);
        let settled = (0..30).map(|_| width(&mut shell)).last().unwrap();
        assert!(short < first && first < settled, "{short} {first} {settled}");
    }

    #[test]
    fn usage_shows_percent_and_reset() {
        let w = Window { used: 0.349, resets_at: 1000 + 8100 };
        assert_eq!(usage_text("5h", Some(w), 1000), "5h\t35%\t\u{E72C}2h15m");
        assert_eq!(usage_text("7d", None, 0), "7d\t–");
        assert_eq!([0.6, 0.61, 0.76, 0.91].map(usage_color), [DIM, super::super::CAUTION, super::super::AMBER, RED]);
        let credits = crate::agents::Credits { used: 12.4, limit: Some(50.0), usd: true };
        let u = Usage { five_hour: w, seven_day: Window { used: 0.62, resets_at: 0 }, fable: None, credits: Some(credits) };
        let lines = usage_lines(Some(u), 1000);
        assert_eq!(lines, "5h\t35%\t\u{E72C}2h15m\n7d\t62%\nCredits\t$12.40 / $50");
        assert_eq!(spoken(&lines), "5h 35% resets in 2h15m, 7d 62%, Credits $12.40 / $50");
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut height = |shell: &mut Shell, at: Option<Vec2>| {
            (ui.input.cursor, ui.input.pressed) = (at, at.is_some());
            frame(&mut ui, shell, Vec::new());
            let rect = |key: &str| ui.access.iter().find(|n| n.key == key).map(|n| n.rect);
            (rect("usage-details").map(|r| r.h), rect("usage:rings").unwrap())
        };
        let (closed, rings) = height(&mut shell, None);
        assert_eq!(closed, None);
        let first = height(&mut shell, Some(Vec2::new(rings.x + 4.0, rings.y + 4.0))).0.unwrap();
        let settled = (0..30).map(|_| height(&mut shell, None)).last().unwrap().0.unwrap();
        assert!(first < settled, "clicking the rings grows the details open: {first} {settled}");
        shell.usage_open = false;
        (0..30).for_each(|_| _ = height(&mut shell, None));
        ui.input.cursor = Some(Vec2::new(rings.x + 4.0, rings.y + 4.0));
        (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let rested = ui.access.iter().find(|n| n.key == "usage-details").map(|n| n.rect.h);
        assert_eq!((rested, shell.usage_open), (Some(settled), false), "resting on the rings shows the same details a click pins");
    }

    #[test]
    fn rings_show_for_every_enabled_provider_in_settings_order_after_claude_empty_until_it_reports() {
        let w = |used| Window { used, resets_at: 0 };
        let limits = BTreeMap::from([("kiro".to_string(), vec![("Credits".to_string(), w(0.25))]), ("codex".to_string(), vec![("7d".to_string(), w(0.1)), ("5h".to_string(), w(0.5))]), ("gemini".to_string(), Vec::new())]);
        let on = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let ids = |sets: &[RingSet]| sets.iter().map(|s| s.0).collect::<Vec<_>>();
        assert_eq!(ids(&ring_sets(&on(&[]), None, &limits, 0)), ["claude"]);
        assert_eq!(ring_sets(&on(&[]), None, &limits, 0)[0].3, "Usage: not known yet", "only Claude: the tooltip is as before");
        let sets = ring_sets(&on(&["kiro", "copilot", "codex", "gemini", "qwen"]), None, &limits, 0);
        assert_eq!(ids(&sets), ["claude", "codex", "kiro", "copilot", "gemini", "qwen"], "Settings order, numbers or not");
        assert_eq!((sets[1].2.len(), sets[2].3.as_str()), (2, "Kiro\nCredits\t25%"));
        assert_eq!((sets[3].2.as_slice(), sets[4].3.as_str()), ([w(0.0)].as_slice(), "Gemini"), "an empty ring and only the name until it reports");
        assert_eq!(ids(&ring_sets(&on(&["kiro"]), None, &limits, 0)), ["claude", "kiro"], "Codex is off");
        assert_eq!([0, 1, 5].map(|k| next_ring(&sets, k)), ["codex", "kiro", "claude"], "the cycle wraps back to Claude");
    }

    #[test]
    fn the_cycle_layout_shows_one_set_and_a_click_moves_on_while_shift_click_opens_details() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into(), "kiro".into()], ..Config::default() });
        let mut store = Store::default();
        store.limits.insert("kiro".into(), vec![("Credits".into(), Window { used: 0.3, resets_at: 0 })]);
        let keys = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("usage:rings")).map(|a| a.key.clone()).collect::<Vec<_>>();
        let shown = |ui: &Ui| ui.access.iter().find(|a| a.key == "usage:rings").map(|a| a.label.split(' ').next().unwrap_or_default().to_string()).unwrap_or_default();
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert_eq!(keys(&ui), ["usage:rings", "usage:rings:codex", "usage:rings:kiro"], "side by side by default, Codex too before it has numbers");
        assert!(ui.access.iter().any(|a| a.key == "usage:rings:codex" && a.label == "Codex"), "no placeholder for Codex");
        shell.config.usage_rings = "cycle".into();
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str, shift: bool| {
            let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap();
            ui.input.mods = if shift { winit::keyboard::ModifiersState::SHIFT } else { Default::default() };
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 4.0, r.y + 4.0)), true);
            frame_with(ui, shell, Vec::new(), &store, true);
            (ui.input.pressed, ui.input.mods) = (false, Default::default());
            (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        };
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert_eq!(keys(&ui), ["usage:rings"]);
        assert!(ui.access.iter().any(|a| a.key == "usage:rings" && a.label.contains("Click for the next provider")));
        assert_eq!(shown(&ui), "Claude,");
        press(&mut ui, &mut shell, "usage:rings", false);
        assert_eq!((keys(&ui).len(), shown(&ui).as_str(), shell.config.rings_shown.as_str(), shell.usage_open), (1, "Codex,", "codex", false));
        assert!(ui.access.iter().any(|a| a.key == "usage-details" && a.label.starts_with("Codex")), "the hover card stays up and moves to the next provider");
        press(&mut ui, &mut shell, "usage:rings", false);
        assert_eq!((keys(&ui).len(), shown(&ui).as_str(), shell.config.rings_shown.as_str(), shell.usage_open), (1, "Kiro,", "kiro", false));
        press(&mut ui, &mut shell, "usage:rings", true);
        assert!(shell.usage_open, "Shift+click still opens the details");
        assert!(ui.access.iter().any(|a| a.key == "usage-details" && !a.label.contains("Claude") && a.label.contains("Kiro, Credits 30%")), "the details are the shown provider's");
        shell.usage_open = false;
        press(&mut ui, &mut shell, "usage:rings", false);
        assert_eq!((shown(&ui).as_str(), shell.config.rings_shown.as_str()), ("Claude,", ""), "wraps back to Claude");
    }

    #[test]
    fn each_providers_rings_open_its_own_details_over_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into(), "kiro".into()], ..Config::default() });
        let mut store = Store::default();
        store.limits.insert("kiro".into(), vec![("Credits".into(), Window { used: 0.3, resets_at: 0 })]);
        let mut go = |shell: &mut Shell, key: Option<&str>, pressed: bool, keys: Vec<Key>| {
            let at = key.and_then(|k| ui.access.iter().find(|a| a.key == k)).map(|a| a.rect);
            (ui.input.cursor, ui.input.pressed) = (at.map(|r| Vec2::new(r.x + 4.0, r.y + 4.0)), pressed);
            frame_with(&mut ui, shell, keys, &store, true);
            ui.input.pressed = false;
            (0..60).for_each(|_| drop(frame_with(&mut ui, shell, Vec::new(), &store, true)));
            let card = ui.access.iter().find(|a| a.key == "usage-details").map(|a| (a.label.clone(), a.rect.x));
            (card, at.map(|r| r.x))
        };
        go(&mut shell, None, false, Vec::new());
        let (card, x) = go(&mut shell, Some("usage:rings:kiro"), false, Vec::new());
        assert_eq!(card, x.map(|x| ("Kiro, Credits 30%".to_string(), x)), "resting on Kiro's rings");
        let (card, _) = go(&mut shell, Some("usage:rings"), false, Vec::new());
        assert!(card.is_some_and(|c| c.0.starts_with("Claude,") && !c.0.contains("Kiro")), "moving to Claude's shows Claude's");
        assert!(go(&mut shell, None, false, Vec::new()).0.is_none());
        let mut click = |shell: &mut Shell, key: &str| {
            go(shell, Some(key), true, Vec::new());
            go(shell, None, false, Vec::new()).0.map(|c| c.0.split(',').next().unwrap_or_default().to_string())
        };
        assert_eq!(click(&mut shell, "usage:rings:kiro").as_deref(), Some("Kiro"), "a click keeps it open");
        assert_eq!(click(&mut shell, "usage:rings").as_deref(), Some("Claude"), "another provider's rings take it over");
        assert_eq!(click(&mut shell, "usage:rings"), None, "and the same ones close it");
        shell.focus = Some(1);
        let mut seen = Vec::new();
        for _ in 0..4 {
            let card = go(&mut shell, None, false, vec![Key::Named(NamedKey::Enter)]).0;
            seen.push(card.map(|c| c.0.split(',').next().unwrap_or_default().to_string()).unwrap_or_default());
        }
        assert_eq!(seen, ["Claude", "Codex", "Kiro", ""], "Enter on the rings walks through the providers");
    }

    #[test]
    fn a_short_chat_keeps_the_size_it_was_dragged_to() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Text(Message { user: true, text: "hi".into(), ..Default::default() }));
        shell.open_aimed(&mut ui, "a".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+1".into())], &store, true)));
        let mut drag = |at: Vec2, pressed: bool, down: bool, frames: usize| {
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
            ui.input.pressed = false;
            (1..frames).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
            shell.top().rect
        };
        let was = drag(Vec2::ZERO, false, false, 60);
        let side = Vec2::new(was.x + was.w - 2.0, was.y + was.h * 0.5);
        drag(side, true, true, 1);
        assert_eq!(drag(side + Vec2::new(60.0, 0.0), false, true, 30).h, was.h, "a wider card is no taller");
        let wide = drag(Vec2::ZERO, false, false, 60);
        assert_eq!((wide.w, wide.h), (was.w + 60.0, was.h));
        let edge = Vec2::new(wide.x + wide.w * 0.5, wide.y + wide.h - 2.0);
        assert_eq!(drag(edge, true, true, 2).h, wide.h, "taking hold of the edge moves nothing");
        for dy in [40.0, 90.0] {
            assert_eq!(drag(edge + Vec2::new(0.0, dy), false, true, 2).h, wide.h + dy, "the edge follows the pointer");
        }
        assert_eq!(drag(Vec2::ZERO, false, false, 60).h, wide.h + 90.0, "letting go keeps the height");
    }

    #[test]
    fn pasted_image_paths_become_attachments() {
        let dir = std::env::temp_dir().join("nova thumbs test");
        std::fs::create_dir_all(&dir).unwrap();
        let shot = dir.join("shot.png");
        std::fs::write(&shot, b"").unwrap();
        let text = format!("look at \"{}\" and C:\\missing.png please", shot.display());
        let (kept, found) = take_images(&text);
        assert_eq!(kept, "look at and C:\\missing.png please");
        assert_eq!(found, [shot.clone()]);
        if let Some((drive, rest)) = shot.to_str().and_then(|s| s.split_once(":\\")).filter(|_| cfg!(windows)) {
            let wsl = format!("\"/mnt/{}/{}\"", drive.to_lowercase(), rest.replace('\\', "/"));
            assert_eq!(take_images(&wsl).1, [shot.clone()], "a WSL chat's message names the same file");
        }
        assert_eq!(attach("fix it", &found, Path::new("C:\\dev")), format!("fix it \"{}\"", shot.display()), "paths go back into the prompt when it is sent");
        let wsl = crate::remote::Remote::Wsl { distro: "Ubuntu".into() }.path("/home/u");
        assert_eq!(attach("see", &[PathBuf::from("C:\\Users\\Me\\a b.png")], &wsl), "see \"/mnt/c/Users/Me/a b.png\"", "a WSL agent reads the image through /mnt");
        assert_eq!(crate::remote::seen(&crate::remote::Remote::Ssh { target: "u@h".into(), port: None }.path("/srv"), &shot), None, "an SSH machine cannot see it");
        _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_link_in_a_message_opens_in_the_preview_tab_at_its_line() {
        let dir = std::env::temp_dir().join(format!("nova-link-tab-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src").join("a.rs"), "fn a() {}\nfn b() {}\n").unwrap();
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: dir.clone(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Text(Message { text: "src/a.rs:2".into(), ..Default::default() }));
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let r = ui.access.iter().find(|a| a.key == "row:0").unwrap().rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 10.0, r.y + 8.0)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        assert!(shell.previews.shows("a") && shell.top().tab == 0 && ui.link.is_none(), "it opens beside the messages, not in the editor");
        let page = shell.previews.page("a").tab();
        assert_eq!((page.file.clone(), page.line), (Some(dir.join("src").join("a.rs")), 2));
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_clicked_in_the_files_tab_opens_beside_the_list_takes_typing_and_saves_with_ctrl_s() {
        let dir = std::env::temp_dir().join(format!("nova-files-tab-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let file = dir.join("src").join("a.rs");
        std::fs::write(&file, "fn a() {}\r\nfn b() {}\r\n").unwrap();
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: dir.clone(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::File { path: file.display().to_string(), added: 2, removed: 0, hunks: Vec::new() });
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_aimed(&mut ui, "a".into());
        let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, at: Option<&str>| {
            let r = at.map(|k| ui.access.iter().find(|a| a.key == k).map(|a| a.rect).unwrap_or_else(|| panic!("{k} is not on screen")));
            (ui.input.cursor, ui.input.pressed) = (r.map(|r| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), r.is_some());
            frame_with(ui, shell, keys, &store, true);
            ui.input.pressed = false;
            ui.access.iter().find(|a| a.key == "file-title").map(|a| a.label.clone())
        };
        step(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+3".into())], None);
        (0..30).for_each(|_| _ = step(&mut ui, &mut shell, Vec::new(), None));
        step(&mut ui, &mut shell, Vec::new(), Some("row:0"));
        for _ in 0..200 {
            if shell.top().file.as_ref().is_some_and(|f| matches!(f.body, editor::Body::Text { .. })) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            step(&mut ui, &mut shell, Vec::new(), None);
        }
        assert_eq!(step(&mut ui, &mut shell, Vec::new(), None).as_deref(), Some(std::path::Path::new("src").join("a.rs").to_str().unwrap()), "the file opens with its path in the chat's folder");
        assert!(ui.access.iter().any(|a| a.key.starts_with("tree:")), "the list stays on the left");
        step(&mut ui, &mut shell, Vec::new(), Some("file-text"));
        assert!(shell.top().file.as_ref().is_some_and(|f| f.focus), "a click in the text gives it the keyboard");
        step(&mut ui, &mut shell, vec![Key::Text("x".into())], None);
        assert_eq!(step(&mut ui, &mut shell, Vec::new(), None), Some(format!("{}, edited", std::path::Path::new("src").join("a.rs").display())));
        assert_eq!(ui.inputs[shell.top().input].text(), "", "the message box got no keys");
        step(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+S".into())], None);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains('x') && saved.matches("\r\n").count() == 2 && saved.matches('\n').count() == 2, "{saved:?}");
        assert_eq!((shell.notice.as_deref(), shell.notice_ok), (Some("Saved a.rs"), true));
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], None);
        assert!(shell.top().file.is_none() && !shell.top().closing, "Esc in the editor closes the file, and only the file");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn words_starting_with_wide_characters_pass_through() {
        let text = "ok 😀 “quoted” 日本 \"open";
        assert_eq!(take_images(text), (text.to_string(), Vec::new()));
    }

    #[test]
    fn slash_completion_matches_prefix_until_a_space() {
        let commands = ["clear", "compact", "review", "superpowers:brainstorming"].map(|c| (c.to_string(), format!("about {c}")));
        assert_eq!(matches(&commands, "/co"), ["/context\tShow what fills the context window", "/cost\tShow this session's cost and time", "/config\tOpen Settings", "/compact\tabout compact"], "Nova's own commands come first");
        assert_eq!(matches(&commands, "/cle"), ["/clear\tStart a new agent in this folder"], "and replace the CLI's");
        assert_eq!(matches(&commands, "/brain"), ["/superpowers:brainstorming\tabout superpowers:brainstorming"], "plugin commands match after their colon");
        assert_eq!(matches(&commands, "/").len(), 3 + crate::agents::slash::NATIVE.len());
        assert!(matches(&commands, "/clear").is_empty());
        assert!(matches(&[("plug:cost-report".into(), String::new())], "/cost").is_empty(), "a full name is not replaced by a longer one");
        assert!(matches(&commands, "/c x").is_empty());
        assert!(matches(&commands, "hello").is_empty());
    }

    #[test]
    fn a_folder_without_commands_is_asked_for() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        assert_eq!(shell.want.take(), Some(PathBuf::new()), "the default folder is asked for at start");
        shell.open_prompt(&mut ui, "/");
        frame(&mut ui, &mut shell, Vec::new());
        assert_eq!(shell.want.take(), Some(PathBuf::new()));
        shell.commands.insert(PathBuf::new(), Vec::new());
        frame(&mut ui, &mut shell, Vec::new());
        assert!(shell.want.is_none(), "a folder already asked for is not asked again");
    }

    #[test]
    fn ctrl_number_opens_a_history_tab() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), tools_in_messages: false, ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+2".into())], &store, true);
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let tab = ui.access.iter().find(|a| a.key == "tab:1").expect("tabs are described once open");
        assert_eq!(tab.value.as_deref(), Some("selected"));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+Tab".into())], &store, true);
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+Tab".into())], &store, true);
        assert_eq!(shell.top().tab, TERMINAL_TAB, "previous tab wraps round");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Tab".into())], &store, true);
        assert_eq!(shell.top().tab, 0, "next tab wraps round");
    }

    #[test]
    fn an_orbit_card_has_no_tabs_and_reaches_its_views_from_the_menu() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        let wait = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            frame_with(ui, shell, Vec::new(), &store, true);
            wait(ui, shell);
        };
        wait(&mut ui, &mut shell);
        assert!(!ui.access.iter().any(|a| a.key.starts_with("tab:")), "the messages show with no tab row");
        for (view, tab) in [("Files", 2), ("Diff", 3), ("Terminal", TERMINAL_TAB)] {
            press(&mut ui, &mut shell, "card-more");
            press(&mut ui, &mut shell, view);
            assert_eq!(shell.top().tab, tab, "{view}");
            press(&mut ui, &mut shell, "tab:0");
            assert_eq!(shell.top().tab, 0, "the back button goes to the messages");
        }
        wait(&mut ui, &mut shell);
        assert!(!ui.access.iter().any(|a| a.key.starts_with("tab:")));
    }

    #[test]
    fn a_changed_file_opens_at_its_line_and_closing_it_goes_back_to_the_messages() {
        let dir = std::env::temp_dir().join(format!("nova-goto-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new): (String, String) = ((1..400).map(|n| format!("line {n}\n")).collect(), (1..400).map(|n| if n == 300 { "new\n".into() } else { format!("line {n}\n") }).collect());
        let path = dir.join("a.rs");
        std::fs::write(&path, &new).unwrap();
        let key = path.display().to_string();
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: dir.clone(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Text(Message { user: true, text: "go".into(), ..Default::default() }));
        store.apply("a", AgentEvent::Step(crate::agents::Step { tool: "Edit".into(), arg: key.clone(), ..Default::default() }));
        store.apply("a", AgentEvent::File { path: key.clone(), added: 1, removed: 0, hunks: crate::agents::diff::hunks(&old, &new) });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        let wait = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| {
            frame_with(ui, shell, Vec::new(), &store, true);
            std::thread::sleep(Duration::from_millis(2));
        });
        let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap_or_else(|| panic!("{key} is not on screen"));
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            (ui.input.cursor, ui.input.pressed) = (Some(at(ui, key)), true);
            frame_with(ui, shell, Vec::new(), &store, true);
            wait(ui, shell);
        };
        wait(&mut ui, &mut shell);
        for popup in [false, true] {
            if popup {
                (ui.input.cursor, ui.input.moved) = (Some(at(&ui, "changed-files")), true);
                wait(&mut ui, &mut shell);
                assert!(ui.access.iter().any(|a| a.key == "changed-file:0" && a.label == "a.rs +1"), "resting on the counts lists the files");
                press(&mut ui, &mut shell, "changed-file:0");
            } else {
                press(&mut ui, &mut shell, "step:0");
            }
            let f = shell.top().file.as_ref().expect("the file is open");
            assert!(shell.top().tab == 2 && f.key == key && ui.inputs[f.input].scroll() > 3000.0, "it opens at line 300: {}", ui.inputs[f.input].scroll());
            press(&mut ui, &mut shell, "file-close");
            assert!(shell.top().tab == 0 && shell.top().file.is_none(), "closing it goes back to the messages");
        }
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hover_info_shows_on_every_visible_card_whatever_has_the_focus() {
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "manual".into() });
        }
        store.apply("a", AgentEvent::File { path: "/work/a.rs".into(), added: 1, removed: 0, hunks: Vec::new() });
        let run = |ui: &mut Ui, shell: &mut Shell, at: Option<Vec2>, strand: Option<&str>| (0..60).for_each(|_| {
            ui.begin(Vec2::new(1800.0, 900.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.moved) = (at, true);
            let hover = strand.map(|id| (id, Vec2::new(20.0, 100.0)));
            shell.build(ui, View { store: &store, now: 0, hover, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        });
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        let spot = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5)).unwrap_or_else(|| panic!("{key} is not on screen"));

        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        shell.open_aimed(&mut ui, "a".into());
        run(&mut ui, &mut shell, None, None);
        shell.toggle_history(&mut ui);
        run(&mut ui, &mut shell, None, None);
        assert!(shell.open && shell.top().history && has(&ui, "changed-files@a"), "the usage history has the focus beside the chat");
        let files = spot(&ui, "changed-files");
        run(&mut ui, &mut shell, Some(files), None);
        assert!(has(&ui, "changed-file:0") && shell.top().history, "the chat's file list shows without taking the focus");
        let more = spot(&ui, "card-more");
        ui.begin(Vec2::new(1800.0, 900.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.moved) = (Some(more), true);
        shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
        assert!(!shell.files_open("a"), "it starts to go in the frame the pointer leaves");
        run(&mut ui, &mut shell, Some(more), None);
        assert!(!has(&ui, "changed-file:0") && ui.hint_from.is_some(), "it goes when the pointer leaves, and tooltips work there too");

        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_aimed(&mut ui, "a".into());
        run(&mut ui, &mut shell, None, Some("b"));
        assert!(has(&ui, "card:0"), "another strand shows its hover card while a chat is open");
        run(&mut ui, &mut shell, None, Some("a"));
        assert!(!has(&ui, "card:0"), "the open chat's own strand does not repeat it");
        shell.config.hover_tips = false;
        run(&mut ui, &mut shell, None, Some("b"));
        assert!(!has(&ui, "card:0"), "Hover tooltips off hides it");
        let files = spot(&ui, "changed-files");
        run(&mut ui, &mut shell, Some(files), None);
        assert!(has(&ui, "changed-file:0"));
        shell.toggle_settings(&mut ui);
        run(&mut ui, &mut shell, None, None);
        run(&mut ui, &mut shell, Some(files), None);
        assert!(shell.top().rect.contains(files) && !has(&ui, "changed-file:0"), "a card on top covers the control under it");
    }

    #[test]
    fn a_narrow_chat_card_keeps_every_tab_inside_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), tools_in_messages: false, ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        for _ in 0..30 {
            ui.begin(Vec2::new(420.0, 800.0), 1.0, 0.016);
            let view = View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
            shell.build(&mut ui, view);
            ui.end();
        }
        let tabs: Vec<Rect> = ui.access.iter().filter(|a| a.key.starts_with("tab:")).map(|a| a.rect).collect();
        assert_eq!(tabs.len(), inspect::TABS.len() - 1, "the preview is not a tab");
        assert!(tabs.iter().all(|t| t.w > 0.0 && t.x >= 0.0 && t.x + t.w <= 420.0), "{tabs:?}");
        assert!(tabs.windows(2).all(|w| w[0].x + w[0].w <= w[1].x + 8.0), "{tabs:?}");
    }

    #[test]
    fn the_context_tab_shows_only_for_a_chat_that_started_a_subagent_with_shared_memory_on() {
        let dir = std::env::temp_dir().join(format!("nova-context-tab-{}", std::process::id()));
        crate::context::add(&dir, "decisions", "Use SQLite", "high", "claude-opus-5-5", crate::context::now()).unwrap();
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { shared_memory: true, ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        store.tasks.insert("a".into(), (dir.clone(), false));
        shell.open_aimed(&mut ui, "a".into());
        let tabs = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("tab:")).map(|a| a.label.clone()).collect::<Vec<_>>();
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(!tabs(&ui).iter().any(|t| t.starts_with("Context")), "no subagent yet: {:?}", tabs(&ui));
        store.apply("a", AgentEvent::Subagent { id: "s".into(), title: "Look".into(), model: None });
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+7".into())], &store, true);
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(tabs(&ui).iter().any(|t| t.starts_with("Context")) && shell.top().tab == inspect::CONTEXT_TAB);
        assert!(ui.access.iter().any(|a| a.label == "Task memory: Decisions"), "the task's files are listed");
        shell.config.shared_memory = false;
        (0..5).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(!tabs(&ui).iter().any(|t| t.starts_with("Context")), "off hides it");
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_codex_plan_locks_only_the_codex_models_it_lacks() {
        set_plan(None, Some("free".into()));
        let found = ["codex:gpt-6.3-astra", "codex:gpt-6-luna", "claude-fable-5-2", "kiro:auto"].map(locked);
        set_plan(None, None);
        assert_eq!(found, [Some("Not on your ChatGPT Free plan".to_string()), None, None, None]);
    }

    #[test]
    fn alt_keys_cycle_defaults_or_change_the_focused_agent() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        for key in ["Alt+M", "Alt+E", "Alt+P"] {
            assert!(frame(&mut ui, &mut shell, vec![Key::Shortcut(key.into())]).is_none());
        }
        let c = &shell.config;
        assert_eq!((c.model.as_str(), c.effort.as_str(), c.mode.as_str()), ("claude-opus-5-5", "xhigh", "manual"));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+F".into())]);
        assert_eq!(shell.config.folder, None, "no recent folders, nothing to cycle");
        shell.config.recent = vec![PathBuf::from("C:\\one"), PathBuf::from("C:\\two")];
        let folders: Vec<_> = (0..3).map(|_| {
            frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+F".into())]);
            shell.config.folder.clone().unwrap_or_default()
        }).collect();
        assert_eq!(folders, ["C:\\one", "C:\\two", "C:\\one"].map(PathBuf::from), "Alt+F cycles the recent folders without reordering them");

        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "default".into() });
        shell.open_aimed(&mut ui, "a".into());
        let mode = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+P".into())], &store, true);
        assert!(matches!(mode, Some(Action::Change(id, Pick::Mode, v)) if id == "a" && v == "acceptEdits"), "the CLI reports Manual as default");
        let model = frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+M".into())], &store, true);
        assert!(matches!(model, Some(Action::Change(_, Pick::Model, v)) if v == "claude-fable-5-2"), "an unknown model starts the list over");
        assert_eq!(shell.config.mode, "manual", "changing an agent leaves the defaults alone");
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+P".into())], &store, false).is_none());
        assert_eq!(shell.config.mode, "acceptEdits", "a session Nova does not drive is read-only, so the key sets the default");
    }

    #[test]
    fn a_remote_in_the_folder_menu_asks_for_its_path_and_new_agents_launch_there() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { remotes: crate::agents::demo::remotes(), ..Config::default() });
        shell.repos.demo = Some(crate::agents::demo::repo());
        let _one = crate::remote::ASKING.lock().unwrap_or_else(|e| e.into_inner());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "bar:0");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:2:On devbox…");
        settle(&mut ui, &mut shell);
        assert!(shell.top().remotes && shell.top().adding == Some(FOLDER), "picking a remote asks for the folder there");
        assert_eq!(ui.inputs[shell.top().input].text(), "/home/dev", "its default folder is filled in");
        ui.set_input(shell.top().input, "/home/dev/tide-cli");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        let there = shell.config.remotes[0].remote.path("/home/dev/tide-cli");
        assert_eq!(shell.config.folder.as_ref(), Some(&there));
        assert_eq!(shell.notice.as_deref(), Some("New agents start in /home/dev/tide-cli on devbox"));
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "bar:0" && a.label.contains("tide-cli (")), "the bar names the machine");
        shell.open_prompt(&mut ui, "hello");
        assert!(matches!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]), Some(Action::Launch(p)) if p == "hello"));
    }

    #[test]
    fn a_typed_password_shows_as_dots_and_reaches_no_config_notice_or_access_node() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { remotes: crate::agents::demo::remotes(), ..Config::default() });
        shell.repos.demo = Some(crate::agents::demo::repo());
        let _one = crate::remote::ASKING.lock().unwrap_or_else(|e| e.into_inner());
        crate::remote::demo_ask("password");
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        shell.open_remotes(&mut ui);
        settle(&mut ui, &mut shell);
        assert!(shell.top().remotes && ui.access.iter().any(|a| a.key == "ask-secret-field"), "the Remotes card shows the question");
        frame(&mut ui, &mut shell, vec![Key::Text("pw-7Qx".into())]);
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().all(|a| !a.label.contains("pw-7Qx") && !a.value.as_deref().unwrap_or("").contains("pw-7Qx")));
        assert!(ui.access.iter().any(|a| a.key == "ask-secret-field" && a.value.as_deref() == Some("6 characters")));
        assert!(!crate::config::render(&shell.config).contains("pw-7Qx") && !shell.notice.as_deref().unwrap_or("").contains("pw-7Qx"));
        click(&mut ui, &mut shell, "ask-secret-cancel");
        assert!(shell.secret.is_empty() && crate::remote::question().is_none_or(|q| q.target != "dev@devbox.local"));
        crate::remote::retry("dev@devbox.local");
    }

    fn click(ui: &mut Ui, shell: &mut Shell, key: &str) -> Option<Action> {
        let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame(ui, shell, Vec::new());
        ui.input.pressed = false;
        action
    }

    #[test]
    fn import_previous_sessions_opens_a_list_from_the_more_menu() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { providers: Vec::new(), ..Config::default() });
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:3:Code");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:import");
        settle(&mut ui, &mut shell);
        let said = |ui: &Ui| ui.access.iter().find(|a| a.key == "import-count").map(|a| a.label.clone()).unwrap_or_default();
        for _ in 0..200 {
            if said(&ui) == "No older sessions to import" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            drop(frame(&mut ui, &mut shell, Vec::new()));
        }
        assert!(shell.top().imports && said(&ui) == "No older sessions to import", "with no transcripts the card says so");
        assert!(!ui.access.iter().any(|a| a.key == "import-all"), "nothing to import, no Import all");

        let old = |i: usize| crate::agents::import::Old { id: format!("old-{i}"), provider: "codex", title: format!("Session {i}"), folder: "C:\\work".into(), home: "C:\\work".into(), by: None, hand: true, model: String::new(), when: std::time::SystemTime::now(), path: PathBuf::new() };
        shell.import = Some(Arc::new(Mutex::new(Some((0..10).map(old).collect()))));
        settle(&mut ui, &mut shell);
        assert_eq!(said(&ui), "10 older sessions");
        let mut next = click(&mut ui, &mut shell, "import-all");
        let mut got = Vec::new();
        for _ in 0..10 {
            if let Some(Action::ImportSome(some)) = next.take().or_else(|| frame(&mut ui, &mut shell, Vec::new())) {
                assert!(some.len() <= 4, "a few at a time");
                got.extend(some.into_iter().map(|o| o.id));
            }
        }
        assert_eq!(got, (0..10).map(|i| format!("old-{i}")).collect::<Vec<_>>(), "every session is imported once, in order");
    }

    #[test]
    fn the_bars_menus_draw_above_a_card_and_take_its_clicks_and_keys() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        shell.open_prompt(&mut ui, "hello");
        settle(&mut ui, &mut shell);
        for (button, row) in [("more", "Library"), ("bar:1", "Opus 5.5"), ("speed", "Eco mode")] {
            shell.open_prompt(&mut ui, "hello");
            settle(&mut ui, &mut shell);
            click(&mut ui, &mut shell, button);
            settle(&mut ui, &mut shell);
            let menu = shell.pick.as_ref().map(|p| p.2.rect).or(shell.speed.as_ref().or(shell.more.as_ref()).map(|m| m.rect)).unwrap();
            let last = |r: Rect| ui.quads.iter().rposition(|q| q.rect == [r.x, r.y, r.w, r.h]).unwrap();
            assert!(last(menu) > last(shell.top().rect), "{button} opens above the card");
            let (key, at) = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.key.ends_with(row)).map(|a| (a.key.clone(), a.rect)).unwrap();
            shell.panels.last_mut().unwrap().rect = Rect::new(at.x - 50.0, at.y - 50.0, at.w + 100.0, at.h + 100.0);
            assert!(click(&mut ui, &mut shell, &key).is_none(), "the card under the menu gets no click");
            settle(&mut ui, &mut shell);
            assert_eq!(shell.top().artifacts, button == "more");
        }
        assert!(shell.config.eco && shell.config.model == "claude-opus-5-5");
        shell.open_prompt(&mut ui, "hello");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "bar:1");
        settle(&mut ui, &mut shell);
        let keys = vec![Key::Named(NamedKey::ArrowDown), Key::Named(NamedKey::Enter)];
        assert!(frame(&mut ui, &mut shell, keys).is_none(), "Enter picks from the menu and does not send the prompt");
        assert_eq!(shell.config.model, "claude-sonnet-5-5");
    }

    #[test]
    fn tool_calls_have_a_tab_only_when_they_are_not_in_messages() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        let press = |ui: &mut Ui, shell: &mut Shell, key: Option<&str>| {
            let keys = key.map(|k| Key::Shortcut(shell.config.key(k).into())).into_iter().collect::<Vec<_>>();
            for keys in [keys].into_iter().chain((0..30).map(|_| Vec::new())) {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                ui.input.keys = keys;
                let view = View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
                shell.build(ui, view);
                ui.end();
            }
            (shell.top().tab, ui.access.iter().any(|a| a.key == "tab:1"))
        };
        assert_eq!(press(&mut ui, &mut shell, None), (0, false));
        assert_eq!(press(&mut ui, &mut shell, Some("next_tab")), (2, false), "the next tab skips the hidden one");
        assert_eq!(press(&mut ui, &mut shell, Some("tools")), (0, false), "its key goes to Messages");
        shell.config.tools_in_messages = false;
        assert_eq!(press(&mut ui, &mut shell, Some("tools")), (1, true));
        shell.config.tools_in_messages = true;
        assert_eq!(press(&mut ui, &mut shell, None), (0, false));
    }

    #[test]
    fn a_more_row_pins_to_the_bar_and_runs_from_there() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "settings") && !on(&ui, "sessions") && !ui.access.iter().any(|a| a.key.starts_with("pinned:")));
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        let r = ui.access.iter().find(|a| a.key == "menu:0:Session list").unwrap().rect;
        (ui.input.cursor, ui.input.moved) = (Some(Vec2::new(r.x + 20.0, r.y + 5.0)), true);
        frame(&mut ui, &mut shell, Vec::new());
        let spot = |ui: &Ui| ui.access.iter().find(|a| a.key == "more").unwrap().rect.x;
        let before = spot(&ui);
        click(&mut ui, &mut shell, "pin:0:Session list");
        assert_eq!(shell.config.bar_pins, ["sessions"]);
        let path: Vec<f32> = (0..30).map(|_| { frame(&mut ui, &mut shell, Vec::new()); spot(&ui) }).collect();
        let end = path[29];
        assert!(path.iter().any(|x| *x > before + 1.0 && *x < end - 1.0) && path.windows(2).all(|w| w[1] >= w[0] - 1.0), "the bar eases open around a new pin: {before} {path:?}");
        assert!(!shell.sessions.open && shell.more.is_some(), "the pin keeps the menu open and runs nothing");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown), Key::Text("p".into())]);
        assert_eq!(shell.config.bar_pins, ["sessions", "manage"], "P pins the row the keys are on");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        let x = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect.x).unwrap();
        assert!(x(&ui, "speed") < x(&ui, "role") && x(&ui, "role") < x(&ui, "pinned:sessions") && x(&ui, "pinned:sessions") < x(&ui, "pinned:manage") && x(&ui, "pinned:manage") < x(&ui, "more"));
        click(&mut ui, &mut shell, "pinned:sessions");
        assert!(shell.sessions.open);
        click(&mut ui, &mut shell, "pinned:sessions");
        assert!(!shell.sessions.open);
        settle(&mut ui, &mut shell);
        shell.focus_bar();
        (0..7).for_each(|_| drop(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowRight)])));
        assert_eq!(shell.focus_key().as_deref(), Some("pinned:manage"));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        settle(&mut ui, &mut shell);
        assert!(shell.top().tasks, "a group opens on its first tab, or the one it showed last");
        shell.config.bar_pins = shell.more_items(0).iter().map(|m| m.1.to_string()).filter(|id| !id.is_empty()).collect();
        settle(&mut ui, &mut shell);
        let shown = ui.access.iter().filter(|a| a.key.starts_with("pinned:")).count();
        let more = ui.access.iter().find(|a| a.key == "more").unwrap().rect;
        assert!(shown > 5 && more.x + more.w < ui.size.x, "pins show while they fit: {shown}");
    }

    #[test]
    fn every_old_card_opens_as_a_tab_of_its_group_and_keeps_its_state_while_another_tab_shows() {
        for layout in ["orbit", "console"] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), folder: Some("/work/api".into()), ..Config::default() });
            let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
            let picked = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("group-tab:") && a.value.is_some()).map(|a| a.key.clone()).collect::<Vec<_>>();
            settle(&mut ui, &mut shell);
            for (g, group) in GROUPS.iter().enumerate() {
                for tab in group.tabs {
                    shell.more_run(&mut ui, tab.0, None);
                    settle(&mut ui, &mut shell);
                    assert_eq!((shell.top().kind(), shell.top().group().map(|at| at.0)), (tab.0, Some(g)));
                    assert_eq!(picked(&ui), [format!("group-tab:{}", tab.0)]);
                    assert!(!shell.top().side() && shell.panels.iter().filter(|p| p.card()).count() == 1, "one centred card per group: {layout} {}", tab.0);
                    assert!(shell.shows(tab.0) && shell.shows(group.id));
                }
                shell.more_run(&mut ui, group.id, None);
                settle(&mut ui, &mut shell);
                assert!(!shell.panels.iter().any(Panel::card), "the group's own row closes it");
                shell.more_run(&mut ui, group.id, None);
                settle(&mut ui, &mut shell);
                assert_eq!(shell.top().kind(), group.tabs.last().unwrap().0, "and opens it on the tab shown last");
                shell.more_run(&mut ui, group.tabs.last().unwrap().0, None);
                settle(&mut ui, &mut shell);
                assert!(!shell.panels.iter().any(Panel::card), "the shown tab's own hotkey closes the card");
            }
            shell.more_run(&mut ui, "rules", None);
            settle(&mut ui, &mut shell);
            click(&mut ui, &mut shell, "rules-add-add");
            ui.set_input(shell.top().input, "Bash(cargo test:*)");
            shell.panels.last_mut().unwrap().scroll.target = 7.0;
            let size = shell.top().rect;
            click(&mut ui, &mut shell, "group-tab:claude");
            settle(&mut ui, &mut shell);
            assert!(shell.top().claude && shell.top().adding.is_none() && shell.top().rect == size, "a tab does not move or resize the card");
            frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+5".into())]);
            settle(&mut ui, &mut shell);
            assert!(shell.top().rules && shell.top().adding.is_some() && ui.inputs[shell.top().input].text() == "Bash(cargo test:*)", "what was being typed is still there");
            assert_eq!(shell.top().parked.len(), 1);
            shell.open_setup(&mut ui);
            shell.panels.last_mut().unwrap().folder = Some("ssh://box/work".into());
            shell.open_setup(&mut ui);
            assert!(shell.top().folder.is_none() && shell.top().parked.iter().all(|p| !p.setup), "Installation for another machine replaces the tab");
            let edited = |ui: &mut Ui| { let input = ui.new_input(); let mut f = FileView::open(ui, input, "a.md".into(), "a.md".into()); f.edited = true; f };
            shell.more_run(&mut ui, "memory", None);
            shell.panels.last_mut().unwrap().file = Some(edited(&mut ui));
            shell.more_run(&mut ui, "workflows", None);
            assert!(shell.top().workflows && shell.unsaved(), "an edited file in a tab behind still counts as unsaved");
            frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
            settle(&mut ui, &mut shell);
            assert_eq!(shell.notice.as_deref(), Some("Closed without saving a.md"));
        }
    }

    #[test]
    fn a_bar_pin_from_before_the_groups_opens_its_tab_and_the_group_s_row_unpins_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { bar_pins: ["skills", "setup", "gone"].map(String::from).to_vec(), ..Config::default() });
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        let shown = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("pinned:")).map(|a| a.key.clone()).collect::<Vec<_>>();
        assert_eq!(shown(&ui), ["pinned:skills", "pinned:setup"]);
        for (pin, kind) in [("pinned:skills", "skills"), ("pinned:setup", "setup")] {
            click(&mut ui, &mut shell, pin);
            settle(&mut ui, &mut shell);
            assert_eq!(shell.top().kind(), kind);
        }
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        assert_eq!(ui.access.iter().filter(|a| a.key.starts_with("pin:") && a.label.starts_with("Unpin")).map(|a| a.key.as_str()).collect::<Vec<_>>(), ["pin:1:Library", "pin:2:Manage"]);
        click(&mut ui, &mut shell, "pin:1:Library");
        assert_eq!(shell.config.bar_pins, ["setup", "gone"]);
        click(&mut ui, &mut shell, "pin:1:Library");
        assert_eq!(shell.config.bar_pins, ["setup", "gone", "library"]);
    }

    #[test]
    fn the_palette_finds_every_grouped_tab_by_the_card_s_old_name() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        let old = [("Artifacts", "artifacts"), ("Skills", "skills"), ("Plugins", "plugins"), ("Connectors", "connectors"), ("Permission rules", "rules"), ("Claude Code settings", "claude"), ("Installation", "setup"), ("Import sessions", "import"), ("Devices", "devices"), ("Memory", "memory"), ("Background tasks", "tasks"), ("Scheduled prompts", "schedules"), ("Cloud session", "cloud"), ("Projects", "projects"), ("Workflows", "workflows"), ("Source control", "source"), ("Worktrees", "worktrees")];
        for (name, kind) in old {
            frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+K".into())]);
            settle(&mut ui, &mut shell);
            frame(&mut ui, &mut shell, vec![Key::Text(name.into())]);
            settle(&mut ui, &mut shell);
            assert!(ui.access.iter().any(|a| a.key == format!("menu:0:{name}")), "{name} comes first");
            frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
            settle(&mut ui, &mut shell);
            assert_eq!(shell.top().kind(), kind);
        }
    }

    #[test]
    fn the_devices_tab_unfolds_one_device_and_offers_to_start_a_stopped_one() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        shell.more_run(&mut ui, "devices", None);
        settle(&mut ui, &mut shell);
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        assert!(shell.top().devices && has(&ui, "devices-head:0") && has(&ui, "device-check:wsl://Debian/~") && !has(&ui, "device-check:here"));
        click(&mut ui, &mut shell, "device:here");
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "device-fact:here:2" && a.label.starts_with("Memory: ")));
        click(&mut ui, &mut shell, "device:here");
        settle(&mut ui, &mut shell);
        assert!(!has(&ui, "device-fact:here:2"));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        settle(&mut ui, &mut shell);
        assert!(has(&ui, "device-fact:here:0"), "the keyboard opens it too");
    }

    #[test]
    fn source_control_lists_pulls_opens_their_page_and_chat_and_worktrees_ask_before_removing() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
        let settle = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
            let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), store, true);
            (ui.input.cursor, ui.input.pressed) = (None, false);
            action
        };
        let listed = |ui: &Ui, what: &str| ui.access.iter().filter(|a| a.key.starts_with(what) && !a.key.ends_with("-open-chat")).map(|a| a.key.clone()).collect::<Vec<_>>();
        shell.toggle_source(&mut ui);
        settle(&mut ui, &mut shell, &store);
        assert!(ui.access.iter().any(|a| a.key == "source-none"));
        let row = |repo: &str, number, at, chat: &str, state: &str| crate::pulls::Row { repo: repo.into(), number, at, chat: chat.into(), state: state.into(), home: "/work/api".into(), ..Default::default() };
        crate::pulls::lock(&shell.code.pulls).rows = vec![row("joe/api", 3, 50, "a", "Open"), row("joe/web", 9, 20, "gone", "Merged"), row("joe/web", 4, 10, "", crate::pulls::GONE)];
        settle(&mut ui, &mut shell, &store);
        assert_eq!(listed(&ui, "pull:"), ["pull:joe/api#3", "pull:joe/web#9"], "one GitHub does not know is left out");
        press(&mut ui, &mut shell, &store, "source-sort:number");
        settle(&mut ui, &mut shell, &store);
        assert_eq!(listed(&ui, "pull:"), ["pull:joe/web#9", "pull:joe/api#3"]);
        press(&mut ui, &mut shell, &store, "source-sort:number");
        settle(&mut ui, &mut shell, &store);
        assert_eq!(listed(&ui, "pull:"), ["pull:joe/api#3", "pull:joe/web#9"], "a second click turns it around");
        press(&mut ui, &mut shell, &store, "pull:joe/api#3");
        assert_eq!(ui.link.take().as_deref(), Some("https://github.com/joe/api/pull/3"));
        assert!(matches!(press(&mut ui, &mut shell, &store, "pull:joe/web#9-open-chat"), Some(Action::Open(id)) if id == "gone"));
        shell.repos.demo = Some(crate::agents::demo::repo());
        shell.toggle_worktrees(&mut ui);
        settle(&mut ui, &mut shell, &store);
        let first = listed(&ui, "worktree:").into_iter().find(|k| k.ends_with("rate-limit")).unwrap();
        press(&mut ui, &mut shell, &store, &format!("{first}-remove-worktree"));
        settle(&mut ui, &mut shell, &store);
        assert!(ui.access.iter().any(|a| a.key == first && a.label.starts_with("Remove rate-limit?")), "the first click only asks");
        press(&mut ui, &mut shell, &store, &format!("{first}-keep"));
        settle(&mut ui, &mut shell, &store);
        assert!(ui.access.iter().any(|a| a.key == first && a.label.starts_with("rate-limit, 4 changes not committed")));
    }

    #[test]
    fn the_artifacts_tab_lists_what_agents_made_and_opens_a_chat() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        shell.toggle_artifacts(&mut ui);
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(ui.access.iter().any(|a| a.key == "artifacts-none"));
        for (id, at) in [("old", 1), ("new", 2)] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(format!("Chat {id}")));
            store.agents.iter_mut().find(|a| a.id == id).unwrap().made = vec![crate::artifacts::Made { path: format!("https://claude.ai/artifact/{id}"), at, title: format!("Page {id}"), ..Default::default() }].into();
        }
        ui.time += 3.0;
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let rows: Vec<&str> = ui.access.iter().filter(|a| a.key.starts_with("artifacts-chat:")).map(|a| a.key.as_str()).collect();
        assert_eq!(rows, ["artifacts-chat:new", "artifacts-chat:old"], "newest first");
        assert!(ui.access.iter().any(|a| a.key == "made:new:0:card" && a.label.starts_with("Page new")));
        store.agents.iter_mut().find(|a| a.id == "old").unwrap().made = vec![crate::artifacts::Made { path: "/work/Alpha.pdf".into(), at: 1, ..Default::default() }].into();
        ui.time += 3.0;
        let next = |ui: &mut Ui, shell: &mut Shell| {
            let r = ui.access.iter().find(|a| a.key == "library-sort").unwrap().rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            frame_with(ui, shell, Vec::new(), &store, true);
            ui.input.pressed = false;
            (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
            ui.access.iter().filter(|a| a.key.starts_with("artifacts-") || a.key.ends_with(":card")).map(|a| a.key.clone()).collect::<Vec<_>>()
        };
        assert_eq!(next(&mut ui, &mut shell), ["made:old:0:card", "made:new:0:card"], "by name in one list, without the chats");
        assert_eq!(next(&mut ui, &mut shell), ["artifacts-type:PDF", "made:old:0:card", "artifacts-type:Pages on claude.ai", "made:new:0:card"], "by type under a heading each");
        next(&mut ui, &mut shell);
        let r = ui.access.iter().find(|a| a.key == "artifacts-chat:old").unwrap().rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert_eq!(shell.showing(), Some("old"));
    }

    #[test]
    fn the_library_search_covers_every_section_or_only_the_open_tab() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(crate::agents::demo::repo());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
        store.agents[0].made = vec![crate::artifacts::Made { path: "/work/Docs plan.pdf".into(), ..Default::default() }].into();
        shell.toggle_artifacts(&mut ui);
        let run = |ui: &mut Ui, shell: &mut Shell, key: Key| {
            frame_with(ui, shell, vec![key], &store, true);
            (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        };
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key == key).unwrap_or_else(|| panic!("{key} is not on screen")).rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            frame_with(ui, shell, Vec::new(), &store, true);
            (ui.input.cursor, ui.input.pressed) = (None, false);
            (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        };
        let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        let heads = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("library-head:")).map(|a| a.label.clone()).collect::<Vec<_>>();
        run(&mut ui, &mut shell, Key::Shortcut("Ctrl+F".into()));
        run(&mut ui, &mut shell, Key::Text("DOCS".into()));
        skills::lock(&shell.skills).markets = None;
        run(&mut ui, &mut shell, Key::Named(NamedKey::Tab));
        assert_eq!(heads(&ui), ["Artifacts, 1 result", "Plugins, 0 results", "Connectors, 1 result"]);
        assert!(on(&ui, "library-note:plugins") && on(&ui, "library:connectors:docs"), "a list that is still loading says so");
        skills::lock(&shell.skills).markets = Some(Ok(vec![crate::agents::skills::Market { name: "m".into(), source: "o/r".into(), plugins: vec![("scribe".into(), "Writes docs".into())] }]));
        run(&mut ui, &mut shell, Key::Named(NamedKey::Tab));
        assert!(heads(&ui).contains(&"Plugins, 1 result".into()) && on(&ui, "library:plugins:scribe@m"), "it joins the results when it arrives, matched by its description: {:?}", heads(&ui));
        press(&mut ui, &mut shell, "library-head:connectors");
        assert_eq!((shell.top().connectors, heads(&ui)), (true, vec!["Connectors, 1 result".to_string()]), "a heading goes to its tab with the same words");
        press(&mut ui, &mut shell, "library-scope:All");
        assert_eq!(heads(&ui).len(), 3);
        press(&mut ui, &mut shell, "group-tab:connectors");
        assert_eq!(heads(&ui).len(), 1, "so does a click on the tab, the open one too");
        run(&mut ui, &mut shell, Key::Named(NamedKey::ArrowDown));
        run(&mut ui, &mut shell, Key::Named(NamedKey::Enter));
        assert!(shell.library_query(&ui).is_empty() && shell.connectors.lock().unwrap().open.as_deref() == Some("docs") && on(&ui, "mcp:docs"), "Enter opens the server in its own list");
        run(&mut ui, &mut shell, Key::Shortcut("Ctrl+F".into()));
        run(&mut ui, &mut shell, Key::Text("zzzz".into()));
        assert!(on(&ui, "library-none") && heads(&ui).is_empty());
        run(&mut ui, &mut shell, Key::Named(NamedKey::Escape));
        assert!(shell.library_query(&ui).is_empty() && shell.top().connectors && !shell.top().closing, "Esc clears the words first");
        run(&mut ui, &mut shell, Key::Named(NamedKey::Escape));
        assert!(!shell.prompt_open(), "then closes the card");
    }

    #[cfg(windows)]
    #[test]
    fn a_document_in_the_library_opens_in_its_chats_preview_tab() {
        let doc = std::env::temp_dir().join(format!("nova-library-{}.docx", std::process::id()));
        std::fs::write(&doc, "x").unwrap();
        for layout in ["orbit", "console"] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
            let mut store = Store::default();
            for (id, path) in [("a", doc.display().to_string()), ("gone", "/work/lost.pdf".into())] {
                store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
                store.agents.iter_mut().find(|a| a.id == id).unwrap().made = vec![crate::artifacts::Made { path, ..Default::default() }].into();
            }
            shell.toggle_artifacts(&mut ui);
            (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
            let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
                let r = ui.access.iter().find(|a| a.key == key).unwrap().rect;
                (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
                frame_with(ui, shell, Vec::new(), store, true);
                ui.input.pressed = false;
                frame_with(ui, shell, Vec::new(), store, true);
            };
            press(&mut ui, &mut shell, &store, "made:gone:0:card");
            assert!(shell.top().artifacts, "a missing file opens nothing");
            store.agents.retain(|a| a.id != "gone");
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
            assert!(!ui.access.iter().any(|a| a.key.starts_with("made:gone")), "a chat that is gone takes its cards along");
            press(&mut ui, &mut shell, &store, "made:a:0:card");
            let file = shell.previews.page("a").tab().file.clone();
            assert_eq!((shell.showing(), shell.previews.shows("a"), file.as_deref()), (Some("a"), true, Some(doc.as_path())), "{layout}");
        }
        _ = std::fs::remove_file(&doc);
    }

    #[test]
    fn the_close_keys_close_the_card_in_focus_or_every_card() {
        for layout in ["orbit", "console"] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
            let mut store = Store::default();
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: String::new(), mode: String::new() });
            let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
            let open = |shell: &Shell| shell.panels.iter().filter(|p| !p.closing && !p.fresh()).map(|p| (p.kind(), p.aim.clone().unwrap_or_default())).collect::<Vec<_>>();
            shell.open_aimed(&mut ui, "a".into());
            shell.panels.last_mut().unwrap().pinned = true;
            settle(&mut ui, &mut shell);
            shell.more_run(&mut ui, "manage", None);
            settle(&mut ui, &mut shell);
            assert_eq!(open(&shell), [("", "a".to_string()), ("tasks", String::new())]);
            frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+W".into())], &store, true);
            assert_eq!(open(&shell), [("", "a".to_string())], "{layout}: the card on top goes first");
            shell.more_run(&mut ui, "manage", None);
            settle(&mut ui, &mut shell);
            frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+W".into())], &store, true);
            assert!(open(&shell).is_empty(), "{layout}: a pinned chat closes too");
        }
    }

    #[test]
    fn a_group_card_has_a_close_button_and_lines_beside_its_tabs() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame(ui, shell, Vec::new())));
        for id in ["library", "manage", "code"] {
            shell.more_run(&mut ui, id, None);
            settle(&mut ui, &mut shell);
            let at = |key: &str| ui.access.iter().find(|a| a.key == key).unwrap().rect;
            let (pin, close, title) = (at("pin"), at("card-close"), at("group-title"));
            assert!(close.x > pin.x + pin.w && close.x + close.w <= shell.top().rect.x + shell.top().rect.w);
            let hair = |q: &&crate::ui::Quad| q.color == crate::ui::HAIR;
            let lines: Vec<[f32; 4]> = ui.quads.iter().filter(hair).map(|q| q.rect).collect();
            assert!(lines.iter().any(|r| r[3] <= 2.0 && r[1] >= title.y + title.h - 1.0 && r[2] > shell.top().rect.w * 0.9), "{id}: {lines:?}");
            let rail = ui.access.iter().filter(|a| a.key.starts_with("group-tab:")).map(|a| a.rect.x + a.rect.w).fold(0.0, f32::max);
            assert!(lines.iter().any(|r| r[2] <= 2.0 && r[0] > rail && r[3] > 100.0), "{id}: {lines:?}");
            click(&mut ui, &mut shell, "card-close");
            settle(&mut ui, &mut shell);
            assert!(!shell.panels.iter().any(Panel::card));
        }
    }

    #[test]
    fn a_new_coordinator_starts_from_the_prompt_and_says_what_it_is() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.add_project("/work/api".into());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..40).for_each(|_| drop(frame(ui, shell, Vec::new())));
        shell.open_lead(&mut ui, Path::new("/work/api"), "");
        settle(&mut ui, &mut shell);
        let target = |ui: &Ui| ui.access.iter().find(|a| a.key == "target").unwrap().label.clone();
        assert!(target(&ui).starts_with("New coordinator of api"), "{}", target(&ui));
        ui.set_input(shell.top().input, "ship it");
        assert!(matches!(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]), Some(Action::Lead(f, p)) if f == Path::new("/work/api") && p == "ship it"));
        settle(&mut ui, &mut shell);
        shell.open_lead(&mut ui, Path::new("/work/api"), "");
        shell.open_prompt(&mut ui, "");
        settle(&mut ui, &mut shell);
        assert!(target(&ui).starts_with("New agent in"), "a plain new chat afterwards is a plain one");
    }

    #[test]
    fn the_mode_button_shows_the_focused_chats_mode() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { eco: true, last_mode: "eco".into(), ..Config::default() });
        let mut store = Store::default();
        for (id, model) in [("a", "claude-sonnet-5-6"), ("b", ""), ("c", ""), ("d", "claude-opus-5-6")] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: model.into(), mode: String::new() });
        }
        shell.moded = [("a", "feather"), ("b", crate::config::NO_MODE), ("d", "eco")].map(|(id, m)| (id.to_string(), m.to_string())).into();
        let said = |ui: &mut Ui, shell: &mut Shell| {
            frame_with(ui, shell, Vec::new(), &store, false);
            ui.access.iter().find(|a| a.key == "speed").unwrap().label.clone()
        };
        assert_eq!(said(&mut ui, &mut shell), "New agents start in eco mode");
        for (id, want) in [("a", "This chat is in feather mode"), ("b", "This chat is in no mode"), ("a", "This chat is in feather mode"), ("c", "New agents start in eco mode")] {
            shell.open_aimed(&mut ui, id.into());
            let got = said(&mut ui, &mut shell);
            assert!(got.starts_with(want), "{id}: {got}");
        }
        shell.config.eco = false;
        let icon = |ui: &Ui| {
            let r = ui.access.iter().find(|a| a.key == "speed").unwrap().rect;
            ui.texts.iter().filter(|t| r.contains(t.pos)).filter_map(|t| if let crate::ui::Src::Label(k) = t.src { Some(k) } else { None }).collect::<Vec<_>>()
        };
        shell.open_aimed(&mut ui, "b".into());
        (0..40).for_each(|_| _ = said(&mut ui, &mut shell));
        let chat = icon(&ui);
        shell.more_run(&mut ui, "manage", None);
        (0..40).for_each(|_| _ = said(&mut ui, &mut shell));
        assert_eq!(icon(&ui), chat, "a card over a chat in no mode keeps the icon");
        for (id, model) in [("a", "claude-sonnet-5-6"), ("d", "claude-opus-5-6"), ("a", "claude-sonnet-5-6")] {
            shell.open_aimed(&mut ui, id.into());
            said(&mut ui, &mut shell);
            let (r, [_, red, green, blue]) = (ui.access.iter().find(|a| a.key == "speed").unwrap().rect, model_rgb(model).to_be_bytes());
            assert!(ui.texts.iter().any(|t| r.contains(t.pos) && t.color == [red, green, blue, 255]), "{id} is not running, and its icon still has its model's colour");
        }
    }

    #[test]
    fn the_bolt_menu_picks_one_mode_for_new_agents() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "speed");
        settle(&mut ui, &mut shell);
        for (i, name) in ["Fast mode", "Persistent mode", "Eco mode", "Feather mode", "Ultracode"].into_iter().enumerate() {
            click(&mut ui, &mut shell, &format!("menu:{i}:{name}"));
            settle(&mut ui, &mut shell);
            let c = &shell.config;
            assert_eq!([c.fast_mode, c.persistent, c.eco, c.feather, c.ultracode].map(usize::from), std::array::from_fn(|k| (k == i) as usize), "one mode at a time");
        }
        assert!(shell.speed.as_ref().is_none_or(|m| m.closing), "picking ultracode closes the menu so its warning shows");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "speed");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:4:Ultracode");
        assert!(!shell.config.ultracode, "a second click turns it off");
        assert_eq!(shell.config.last_mode, "ultracode", "the bar keeps showing the last mode used");
        assert!(shell.wants_keys(), "an open menu gets Escape");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        assert!(shell.speed.is_none(), "Escape closes it");
    }

    #[test]
    fn the_specialization_button_sets_the_next_new_chat_and_starts_a_coordinator() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        let x = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).unwrap().rect.x;
        assert!(x(&ui, "speed") < x(&ui, "role") && x(&ui, "role") < x(&ui, "more"));
        let said = |ui: &Ui| ui.access.iter().find(|a| a.key == "role").unwrap().label.clone();
        assert!(said(&ui).ends_with(": none"), "{}", said(&ui));
        click(&mut ui, &mut shell, "role");
        settle(&mut ui, &mut shell);
        for (i, r) in crate::roles::ROLES.iter().enumerate() {
            click(&mut ui, &mut shell, &format!("menu:{i}:{}", r.name));
            settle(&mut ui, &mut shell);
            assert_eq!(shell.next_role, r.id, "one at a time, beside any mode");
        }
        assert_eq!(said(&ui), "The next new chat starts with the specialization Ship");
        click(&mut ui, &mut shell, "menu:6:Ship");
        assert!(shell.next_role.is_empty() && shell.config.mode_on().is_none(), "a second click turns it off");
        assert!(click(&mut ui, &mut shell, "menu:7:New coordinator").is_none(), "no project, no coordinator");
        assert!(ui.access.iter().any(|a| a.key == "menu:7:New coordinator" && a.label.contains("works in a project")), "the row says why");
        shell.config.folder = Some("/api".into());
        shell.config.projects = vec![crate::config::Project { folder: "/api".into(), ..Default::default() }];
        settle(&mut ui, &mut shell);
        assert!(matches!(click(&mut ui, &mut shell, "menu:7:New coordinator"), Some(Action::Coordinate(f)) if f == Path::new("/api")));
        settle(&mut ui, &mut shell);
        assert!(shell.roles_menu.is_none(), "starting one closes the menu");
    }

    #[test]
    fn an_open_chat_wears_its_own_specialization_and_is_told_with_the_next_message() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { projects: vec![crate::config::Project { name: "api".into(), folder: "/w".into(), coordinator: "lead".into(), ..Default::default() }], ..Config::default() });
        let mut store = Store::default();
        for (id, model) in [("a", "claude-opus-5-6"), ("lead", "claude-opus-5-6"), ("codex", "codex:gpt-6.3")] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: model.into(), mode: String::new() });
        }
        store.apply("a", AgentEvent::Subagent { id: "sub".into(), title: "Helper".into(), model: None });
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, false)));
        let at = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), &store, false);
            ui.input.pressed = false;
            settle(ui, shell);
            action
        };
        let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).unwrap().label.clone();
        shell.open_aimed(&mut ui, "a".into());
        settle(&mut ui, &mut shell);
        assert!(said(&ui, "role").starts_with("This chat has no specialization"));
        at(&mut ui, &mut shell, "role");
        at(&mut ui, &mut shell, "menu:1:Bug hunt");
        assert!(shell.role_of("a") == "bugs" && shell.next_role.is_empty(), "it is the open chat's, though the chat is not running");
        assert!(shell.role_due("a", "/compact").is_none(), "a command goes out unchanged");
        assert!(shell.role_due("a", "try it").is_some_and(|n| n.contains("Bug hunt") && n.contains("impatient user")));
        shell.role_told("a");
        assert!(shell.role_due("a", "more").is_none(), "told once");
        shell.role_lost("a");
        assert!(shell.role_due("a", "more").is_some(), "and again after a compaction");
        shell.role_told("a");
        shell.carry_role("a", "fork", true);
        shell.carry_role("a", "cut", false);
        assert!(shell.role_due("fork", "x").is_none() && shell.role_due("cut", "x").is_some());
        at(&mut ui, &mut shell, "menu:1:Bug hunt");
        assert!(shell.role_due("a", "x").is_some_and(|n| n.contains("ended the Bug hunt")));
        shell.open_aimed(&mut ui, "sub".into());
        settle(&mut ui, &mut shell);
        at(&mut ui, &mut shell, "menu:0:UI review");
        assert_eq!(shell.role_of("a"), "ui", "a subagent's pane sets its chat");
        let r = ui.access.iter().find(|a| a.key == "role").unwrap().rect;
        let [_, red, green, blue] = model_rgb("claude-opus-5-6").to_be_bytes();
        assert!(ui.texts.iter().any(|t| r.contains(t.pos) && t.color == [red, green, blue, 255]), "lit in the chat's model colour, as the mode button is");
        shell.open_aimed(&mut ui, "a".into());
        settle(&mut ui, &mut shell);
        assert!(matches!(at(&mut ui, &mut shell, "menu:7:Make coordinator"), Some(Action::Promote(id)) if id == "a"));
        for (id, why) in [("lead", "already coordinates api"), ("codex", "runs on Claude")] {
            shell.open_aimed(&mut ui, id.into());
            settle(&mut ui, &mut shell);
            if shell.roles_menu.is_none() {
                at(&mut ui, &mut shell, "role");
            }
            assert!(at(&mut ui, &mut shell, "menu:7:Make coordinator").is_none() && said(&ui, "menu:7:Make coordinator").contains(why), "{id}");
        }
    }

    #[test]
    fn ultracode_warns_when_picked_and_an_open_chat_can_turn_it_off() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/w".into(), model: String::new(), mode: String::new() });
        let at = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), &store, true);
            ui.input.pressed = false;
            action
        };
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        settle(&mut ui, &mut shell);
        at(&mut ui, &mut shell, "speed");
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "menu:4:Ultracode" && a.label.ends_with(ULTRA_TIP)), "its tooltip");
        at(&mut ui, &mut shell, "menu:4:Ultracode");
        assert!(shell.config.ultracode && shell.notice.as_deref() == Some(ULTRA_WARN), "one mode, with its warning");
        shell.moded.insert("a".into(), crate::modes::ULTRACODE.into());
        shell.open_aimed(&mut ui, "a".into());
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().find(|a| a.key == "speed").is_some_and(|a| a.label.starts_with("This chat is in ultracode")));
        at(&mut ui, &mut shell, "speed");
        settle(&mut ui, &mut shell);
        let action = at(&mut ui, &mut shell, "menu:4:Ultracode");
        assert!(matches!(action, Some(Action::Unmode(id)) if id == "a") && !shell.config.ultracode, "off for the chat and for new agents");
    }

    #[test]
    fn the_more_menu_opens_background_tasks_and_the_clock_lists_schedules_soonest_first() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        assert!(!ui.access.iter().any(|a| a.key == "tasks" || a.key == "claude-settings"), "both moved off the bar");
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        assert!(!ui.access.iter().any(|a| a.key.ends_with(":Claude Code settings") || a.key.ends_with(":Background tasks")), "single cards left the menu");
        click(&mut ui, &mut shell, "menu:2:Manage");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:tasks");
        settle(&mut ui, &mut shell);
        assert!(shell.top().tasks && shell.prompt_open());
        settle(&mut ui, &mut shell);
        assert!(shell.more.is_none(), "the menu closes after a pick");
        assert!(!ui.access.iter().any(|a| a.key == "schedules"), "the clock moved off the bar too");
        click(&mut ui, &mut shell, "group-tab:schedules");
        settle(&mut ui, &mut shell);
        assert!(shell.top().schedules && ui.access.iter().any(|a| a.key == "schedules-none"));
        let at = |prompt: &str, next| crate::schedule::Schedule { when: crate::schedule::When::Every(1800), prompt: prompt.into(), folder: None, model: "claude-haiku-5-5".into(), effort: "low".into(), mode: "auto".into(), next };
        shell.config.schedules = vec![at("later", u64::MAX), at("sooner", 0)];
        settle(&mut ui, &mut shell);
        let rows: Vec<&str> = ui.access.iter().filter(|a| a.key.starts_with("schedule:")).map(|a| a.key.as_str()).collect();
        assert_eq!(rows, ["schedule:1", "schedule:0"]);
        click(&mut ui, &mut shell, "remove-schedule:1");
        assert_eq!(shell.config.schedules, [at("later", u64::MAX)]);
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Z".into())]);
        assert_eq!(shell.config.schedules, [at("later", u64::MAX), at("sooner", 0)], "Ctrl+Z puts a removed schedule back in its place");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "remove-schedule:0");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "undo");
        assert_eq!((shell.config.schedules.len(), shell.notice.as_deref()), (2, Some("Put back the schedule")), "and so does the Undo on its notice");
    }

    #[test]
    fn a_folded_paste_is_sent_whole_and_a_stashed_draft_comes_back_after_the_send() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Suggest(Some("run the tests".into())));
        shell.open_aimed(&mut ui, "a".into());
        let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| frame_with(ui, shell, keys, &store, true);
        step(&mut ui, &mut shell, Vec::new());
        assert!(ui.access.iter().any(|a| a.key == "prompt" && a.label.starts_with("run the tests")), "the CLI's guess shows in the empty box");
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)]);
        assert_eq!(ui.inputs[shell.top().input].text(), "run the tests", "Tab takes it into the box");
        ui.set_input(shell.top().input, "keep this");
        step(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Shift+S".into())]);
        step(&mut ui, &mut shell, Vec::new());
        assert!(ui.inputs[shell.top().input].text().is_empty() && ui.access.iter().any(|a| a.key == "stashed"), "the draft is put aside with a mark");
        let log: String = (1..=142).map(|i| format!("line {i}\n")).collect();
        let token = draft::fold(&mut shell.panels.last_mut().unwrap().pastes, log.trim_end());
        ui.edit_input(shell.top().input, &format!("fix {token}"));
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!(ui.access.iter().find(|a| a.key == "paste:0").map(|a| a.label.as_str()), Some("Pasted text · 142 lines"));
        let sent = step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(sent, Some(Action::Send(id, text)) if id == "a" && text == format!("fix {}", log.trim_end())), "the full paste goes in place of its chip");
        assert_eq!(ui.inputs[shell.top().input].text(), "keep this", "the stashed draft comes back after the send");
        assert!(shell.stashes.is_empty() && shell.top().pastes.is_empty());
    }

    #[test]
    fn unsent_text_survives_a_restart_for_its_own_chat_only() {
        let file = std::env::temp_dir().join(format!("nova-drafts-shell-{}", std::process::id())).join("drafts.json");
        _ = std::fs::remove_dir_all(file.parent().unwrap());
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        }
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.load_drafts(Some(file.clone()));
        shell.open_aimed(&mut ui, "a".into());
        ui.set_input(shell.top().input, "half a thought");
        (0..80).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(shell.drafts_job.take().is_some_and(|j| j.join().is_ok()), "the debounced write ran off the frame");
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.load_drafts(Some(file.clone()));
        shell.open_aimed(&mut ui, "b".into());
        assert_eq!(ui.inputs[shell.top().input].text(), "", "another chat gets nothing");
        shell.open_aimed(&mut ui, "a".into());
        assert_eq!(ui.inputs[shell.top().input].text(), "half a thought");
        ui.set_input(shell.top().input, "");
        shell.save_drafts(&ui);
        assert!(draft::read(&file).is_empty(), "text that was sent or emptied is not brought back");
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.load_drafts(Some(file.clone()));
        shell.open_aimed(&mut ui, "a".into());
        assert_eq!(ui.inputs[shell.top().input].text(), "");
        _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn a_chat_closed_while_dictating_keeps_its_words_and_leaves_the_next_chat_alone() {
        use crate::voice::{Dictation, Heard};
        for listening in [true, false] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config::default());
            let mut store = Store::default();
            for id in ["a", "b"] {
                store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
            }
            shell.open_aimed(&mut ui, "a".into());
            let step = |ui: &mut Ui, shell: &mut Shell| drop(frame_with(ui, shell, Vec::new(), &store, true));
            step(&mut ui, &mut shell);
            ui.reduced = true;
            let (tx, d) = Dictation::fake();
            let input = shell.top().input;
            shell.dictation = Some((input, d));
            tx.send(Heard::Partial("some words".into())).unwrap();
            step(&mut ui, &mut shell);
            assert_eq!(ui.inputs[input].text(), "some words");
            if !listening {
                shell.stop_dictation();
            }
            shell.spare.push(input);
            shell.panels.clear();
            shell.open_aimed(&mut ui, "b".into());
            assert_eq!(shell.top().input, input, "the next chat takes over the text field");
            _ = tx.send(Heard::Text("some words more".into()));
            step(&mut ui, &mut shell);
            step(&mut ui, &mut shell);
            assert_eq!(ui.inputs[input].text(), "", "nothing is typed into the other chat");
        }
    }

    #[test]
    fn dictated_text_lands_at_the_caret_and_esc_stops_listening_without_closing_the_chat() {
        use crate::voice::{Dictation, Heard};
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| frame_with(ui, shell, keys, &store, true);
        step(&mut ui, &mut shell, Vec::new());
        ui.set_input(shell.top().input, "fix the parser");
        ui.reduced = true;
        let (tx, d) = Dictation::fake();
        shell.dictation = Some((shell.top().input, d));
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowLeft); 6]);
        assert_eq!(ui.access.iter().find(|a| a.key == "dictate").and_then(|a| a.value.as_deref()), Some("listening"));
        tx.send(Heard::Partial("token".into())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!(ui.inputs[shell.top().input].text(), "fix the token parser", "words show while they are spoken");
        tx.send(Heard::Partial("tokenizer".into())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!(ui.inputs[shell.top().input].text(), "fix the tokenizer parser");
        tx.send(Heard::Text("tokenizer and".into())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!(ui.inputs[shell.top().input].text(), "fix the tokenizer and parser", "the finished phrase replaces the live words, spaced like typing");
        tx.send(Heard::Partial("then".into())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        tx.send(Heard::Text(String::new())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!(ui.inputs[shell.top().input].text(), "fix the tokenizer and parser", "live words that came to nothing go away");
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(shell.dictation.is_none() && shell.prompt_open(), "Esc stops listening and leaves the chat open");
        drop(tx);
        step(&mut ui, &mut shell, Vec::new());
        assert!(shell.ending.is_empty());
        ui.set_input(shell.top().input, "");
        let (tx, d) = Dictation::fake();
        shell.dictation = Some((shell.top().input, d));
        tx.send(Heard::Partial("run the".into())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        step(&mut ui, &mut shell, vec![Key::Shortcut("Alt+V".into())]);
        assert!(shell.dictation.is_none(), "the hotkey stops it too");
        tx.send(Heard::Text("run the tests".into())).unwrap();
        drop(tx);
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!((ui.inputs[shell.top().input].text().as_str(), shell.ending.len()), ("run the tests", 0), "words still being heard when it stops are kept");
        let (tx, d) = Dictation::fake();
        shell.dictation = Some((shell.top().input, d));
        tx.send(Heard::Partial("cut off".into())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        shell.stop_dictation();
        drop(tx);
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!(ui.inputs[shell.top().input].text(), "run the tests cut off", "live words stay if the last phrase never arrives");
        ui.set_input(shell.top().input, "");
        ui.reduced = false;
        let (tx, d) = Dictation::fake();
        shell.dictation = Some((shell.top().input, d));
        tx.send(Heard::Partial("hello world".into())).unwrap();
        for _ in 0..8 {
            step(&mut ui, &mut shell, Vec::new());
        }
        let typed = ui.inputs[shell.top().input].text();
        assert!(!typed.is_empty() && "hello world".starts_with(&typed) && typed.len() < 11, "heard words type out: {typed:?}");
        tx.send(Heard::Text("hello world.".into())).unwrap();
        for _ in 0..40 {
            step(&mut ui, &mut shell, Vec::new());
        }
        assert_eq!(ui.inputs[shell.top().input].text(), "hello world.");
        ui.set_input(shell.top().input, "");
        let (tx, d) = Dictation::fake();
        shell.dictation = Some((shell.top().input, d));
        tx.send(Heard::Failed("No microphone".into())).unwrap();
        step(&mut ui, &mut shell, Vec::new());
        assert_eq!((shell.dictation.is_none(), shell.notice.as_deref()), (true, Some("No microphone")));
    }

    #[test]
    fn voice_chat_sends_what_was_said_reads_the_reply_and_listens_again() {
        use crate::voice::{Dictation, Heard};
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let (tx, d) = Dictation::fake();
        (shell.dictation, shell.talk) = (Some((shell.top().input, d)), Some(Talk::Listening));
        tx.send(Heard::Text("run the tests".into())).unwrap();
        let sent = frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(matches!(sent, Some(Action::Send(ref id, ref text)) if id == "a" && text == "run the tests"), "a pause sends what was said");
        assert!(matches!(shell.talk, Some(Talk::Thinking(false))) && shell.dictation.as_ref().is_some_and(|d| d.1.paused()), "the mic rests while Claude works");
        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        store.apply("a", AgentEvent::Text(Message { user: true, text: "run the tests".into(), ..Default::default() }));
        store.apply("a", AgentEvent::Text(Message { text: "All **42** pass:\n\n```\ncargo test\n```".into(), ..Default::default() }));
        store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(matches!(shell.talk, Some(Talk::Speaking(_))));
        assert_eq!(reply(store.get("a").unwrap()), "All 42 pass:");
        while matches!(shell.talk, Some(Talk::Speaking(_))) {
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        }
        assert!(matches!(shell.talk, Some(Talk::Listening)) && !shell.dictation.as_ref().unwrap().1.paused(), "listens again after the reply");
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        assert!(shell.talk.is_none() && shell.dictation.is_none() && shell.prompt_open(), "Esc ends voice chat and keeps the chat open");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+V".into())], &store, true);
        assert!(matches!(shell.talk, Some(Talk::Listening)) || shell.notice.as_deref().is_some_and(|n| n.contains("no speech model") || cfg!(unix)), "its hotkey starts it, and tests download no model");
    }

    #[test]
    fn the_more_menu_opens_connectors_with_each_server_state_and_the_browse_list() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(crate::agents::demo::repo());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:1:Library");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:connectors");
        settle(&mut ui, &mut shell);
        assert!(shell.top().connectors && shell.prompt_open());
        settle(&mut ui, &mut shell);
        let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.value.clone()));
        assert!(node(&ui, "mcp:linear").is_some_and(|n| n.0.contains("needs sign-in")) && node(&ui, "mcp-login:linear").is_some());
        assert_eq!(node(&ui, "mcp-switch:context7").and_then(|n| n.1).as_deref(), Some("off"));
        assert!(node(&ui, "mcp-remove:docs").is_some() && node(&ui, "mcp-remove:claude.ai Gmail").is_none(), "only servers the user added can be removed");
        assert!(node(&ui, "mcp-get:notion").is_none() && node(&ui, "mcp-search").is_none(), "Active lists only the servers");
        click(&mut ui, &mut shell, "mcp-switch:context7");
        assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"), "the switch asks the CLI, which the demo never runs");
        shell.notice = None;
        click(&mut ui, &mut shell, "mcp-remove:docs");
        assert!(shell.removing.as_ref().is_some_and(|r| r.0 == "mcp:docs"), "the first click asks again");
        click(&mut ui, &mut shell, "mcp-remove:docs");
        assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
        click(&mut ui, &mut shell, "mcp-section:Browse");
        settle(&mut ui, &mut shell);
        assert!(node(&ui, "mcp-get:notion").is_some() && node(&ui, "mcp-get:gmail").is_none() && node(&ui, "mcp:linear").is_none(), "browse skips what is already there");
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)])));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(shell.library.typing && shell.library.here, "the arrows end on the search row and Enter goes to the card's search box");
        frame(&mut ui, &mut shell, vec![Key::Text("notion".into())]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "library-online:connectors");
        settle(&mut ui, &mut shell);
        assert!(node(&ui, "mcp-searched").is_some_and(|n| n.0 == "The demo searches nothing"), "the demo never asks the registry");
    }

    #[test]
    fn connectors_share_a_server_with_every_cli_only_once_the_setting_is_on() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into(), "antigravity".into()], ..Config::default() });
        assert!(!Config::default().share, "off by default");
        shell.repos.demo = Some(crate::agents::demo::repo());
        let roots = shell.share_roots().unwrap();
        _ = std::fs::remove_dir_all(roots.home.parent().unwrap());
        std::fs::create_dir_all(&roots.home).unwrap();
        std::fs::write(&roots.claude, r#"{"mcpServers": {"linear": {"type": "http", "url": "https://mcp.linear.app/mcp", "headers": {"Authorization": "Bearer ${LINEAR_TOKEN}"}}}}"#).unwrap();
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:1:Library");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:connectors");
        settle(&mut ui, &mut shell);
        settle(&mut ui, &mut shell);
        let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
        let files = || std::fs::read_dir(&roots.home).unwrap().count();
        assert!(node(&ui, "mcp:linear").is_some_and(|l| !l.contains("CLIs")) && node(&ui, "mcp-share:linear").is_none() && files() == 1 && !roots.state.exists(), "off: the card is as before and nothing is written");
        shell.config.share = true;
        settle(&mut ui, &mut shell);
        let chip = node(&ui, "mcp-share:linear").expect("on: a user server gets the chip");
        assert!(chip.starts_with("Share linear") && chip.contains("Codex: missing") && chip.contains("Antigravity: skipped"), "{chip}");
        assert!(node(&ui, "mcp:linear").is_some_and(|l| l.contains("in 0 of 2 CLIs")) && node(&ui, "mcp-share:context7").is_none(), "only servers in the user config");
        click(&mut ui, &mut shell, "mcp-share:linear");
        settle(&mut ui, &mut shell);
        let codex = roots.home.join(".codex").join("config.toml");
        assert!(std::fs::read_to_string(&codex).unwrap().contains("bearer_token_env_var = \"LINEAR_TOKEN\""));
        assert!(shell.notice.as_deref().is_some_and(|n| n.starts_with("Shared linear with Codex") && n.contains("Antigravity skipped")), "{:?}", shell.notice);
        assert!(node(&ui, "mcp-share:linear").is_some_and(|l| l.starts_with("Take back")) && node(&ui, "mcp:linear").is_some_and(|l| l.contains("in 1 of 2 CLIs")));
        click(&mut ui, &mut shell, "mcp-share:linear");
        settle(&mut ui, &mut shell);
        assert!(!std::fs::read_to_string(&codex).unwrap().contains("linear"), "taken back");
        shell.config.share = false;
        settle(&mut ui, &mut shell);
        assert!(node(&ui, "mcp-share:linear").is_none());
        _ = std::fs::remove_dir_all(roots.home.parent().unwrap());
    }

    #[test]
    fn setup_opens_from_the_more_menu_or_by_itself_and_the_demo_runs_nothing() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(crate::agents::demo::repo());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        assert!(shell.panels.is_empty(), "nothing opens before the first check");
        shell.toggle_settings(&mut ui);
        *crate::setup::lock(&shell.setup) = crate::setup::demo("missing").unwrap();
        settle(&mut ui, &mut shell);
        assert!(shell.top().settings, "a card the user opened keeps the focus");
        shell.toggle_settings(&mut ui);
        settle(&mut ui, &mut shell);
        assert!(shell.top().setup && shell.prompt_open(), "it opens once the other card is closed");
        let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
        assert!(node(&ui, "setup-step:0:current").is_some() && node(&ui, "setup-step:1:waiting").is_some());
        click(&mut ui, &mut shell, "setup-install-button");
        assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
        assert!(crate::setup::lock(&shell.setup).job.is_none(), "the demo never runs the installer");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        *crate::setup::lock(&shell.setup) = crate::setup::demo("done").unwrap();
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        assert!(node(&ui, "menu:2:Manage").is_some_and(|l| l.contains("Claude CLI 2.1.330 · update available")), "{:?}", node(&ui, "menu:2:Manage"));
        click(&mut ui, &mut shell, "menu:2:Manage");
        settle(&mut ui, &mut shell);
        assert!(shell.top().setup && ui.access.iter().any(|a| a.key == "group-tab:setup" && a.value.as_deref() == Some("selected")), "it was the tab shown last");
        assert!(shell.top().setup && node(&ui, "setup-step:2:done").is_some());
        assert!(node(&ui, "setup-newest-button").is_some_and(|l| l == "Update: Version 2.1.340 is out"));
        assert!(node(&ui, "setup-plan").is_some_and(|l| l.starts_with("Claude plan")));
        shell.notice = None;
        click(&mut ui, &mut shell, "setup-plan-button");
        assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"), "the demo opens no page");
        assert!(!ui.access.iter().any(|a| a.key.starts_with("setup-provider:")), "a provider that is off has no row");
        shell.config.providers = vec!["codex".into(), "kiro".into()];
        shell.clis = (f32::MAX, std::array::from_fn(|k| PROVIDERS[k].id != "kiro"));
        settle(&mut ui, &mut shell);
        assert_eq!(node(&ui, "setup-provider:codex").as_deref(), Some("Codex, installed"));
        assert_eq!(node(&ui, "setup-provider:kiro-button").as_deref(), Some("Download: Kiro"));
        click(&mut ui, &mut shell, "setup-provider:codex-button");
        assert_eq!(shell.notice.take().as_deref(), Some("The demo changes nothing"));
        let demo = shell.repos.demo.take();
        assert!(matches!(click(&mut ui, &mut shell, "setup-provider:codex-button"), Some(Action::SignIn("codex"))));
        assert!(matches!(click(&mut ui, &mut shell, "setup-provider:kiro-button"), Some(Action::Provider("kiro"))));
        *shell.signed.1.lock().unwrap() = std::array::from_fn(|k| PROVIDERS[k].id == "codex");
        settle(&mut ui, &mut shell);
        assert!(node(&ui, "setup-provider:codex").is_some_and(|l| l == "Codex, signed in") && node(&ui, "setup-provider:codex-button").is_none());
        shell.versions.1.lock().unwrap()[0] = (Some("0.172.0".into()), Some("0.177.4".into()));
        settle(&mut ui, &mut shell);
        assert_eq!(node(&ui, "setup-provider:codex").as_deref(), Some("Codex, signed in · 0.172.0 · 0.177.4 is out"));
        assert_eq!(node(&ui, "setup-provider:codex-button").as_deref(), Some("Update: Codex"));
        let jobs = shell.cli_jobs.clone();
        let running = |phase: crate::setup::Phase| crate::setup::clis(&jobs).insert("codex", crate::setup::Cli { phase, lines: vec!["added 1 package".into()] });
        running(crate::setup::Phase::Running);
        settle(&mut ui, &mut shell);
        assert!(node(&ui, "setup-provider:codex").is_some_and(|l| l == "Codex, Updating…") && node(&ui, "setup-version").is_some() && node(&ui, "setup-doing").is_none(), "a provider's update shows on its own row, not as Claude Code's");
        assert!(node(&ui, "setup-out:0").is_some(), "its own output shows under its row");
        running(crate::setup::Phase::Failed("Still 0.172.0 after the update; close its running chats and try again".into()));
        settle(&mut ui, &mut shell);
        assert!(node(&ui, "setup-failed:codex").is_some_and(|l| l.contains("Still 0.172.0")) && node(&ui, "setup-provider:codex-button").is_some(), "a failure stays on its row with the button to try again");
        running(crate::setup::Phase::Waiting);
        settle(&mut ui, &mut shell);
        assert_eq!(node(&ui, "setup-provider:codex").as_deref(), Some("Codex, Waiting for another update…"));
        crate::setup::clis(&jobs).clear();
        settle(&mut ui, &mut shell);
        shell.repos.demo = demo;
        click(&mut ui, &mut shell, "setup-provider:codex-button");
        assert_eq!(shell.notice.take().as_deref(), Some("The demo changes nothing"), "the demo never runs a provider's updater");
        assert!(node(&ui, "setup-step:1:done").is_some_and(|l| l.contains("you@example.com")));
        *crate::setup::lock(&shell.setup) = crate::setup::demo("signing-in").unwrap();
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "setup-code-button");
        assert_eq!(shell.top().adding, Some(0), "Paste opens the code field");
        frame(&mut ui, &mut shell, vec![Key::Text("abc".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(shell.top().adding.is_none() && crate::setup::lock(&shell.setup).code.is_none(), "the demo sends no code");
    }

    #[test]
    fn the_memory_card_opens_from_the_more_menu_and_creates_edits_and_deletes_memory_files() {
        let home = std::env::temp_dir().join(format!("nova-memory-home-{}", std::process::id()));
        let base = std::env::temp_dir().join(format!("nova-memory-card-{}", std::process::id()));
        let project = base.join("api");
        _ = (std::fs::remove_dir_all(&home), std::fs::remove_dir_all(&base));
        std::fs::create_dir_all(project.join(".git")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("CLAUDE.md"), "# Me\n").unwrap();
        let mut ui = Ui::new();
        let mut config = Config::default();
        config.folder = Some(project.clone());
        let mut shell = Shell::new(&mut ui, config);
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        let by = |ui: &Ui, label: &str| ui.access.iter().find(|a| a.label == label).map(|a| a.key.clone()).unwrap_or_else(|| panic!("{label} is not on screen"));
        let loaded = |ui: &mut Ui, shell: &mut Shell| {
            for _ in 0..200 {
                if shell.top().file.as_ref().is_some_and(|f| matches!(f.body, editor::Body::Text { .. })) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
                frame(ui, shell, Vec::new());
            }
        };
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:3:Code");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:memory");
        settle(&mut ui, &mut shell);
        shell.panels.last_mut().unwrap().grow.y = 500.0;
        settle(&mut ui, &mut shell);
        assert!(shell.top().memory && ui.access.iter().any(|a| a.key == "memory-place" && a.label == "Project: api, the bar's folder"));
        assert!(ui.access.iter().any(|a| a.label == "Local: CLAUDE.local.md, not created"));
        assert!(!ui.access.iter().any(|a| a.label == "Delete CLAUDE.md"), "CLAUDE.md files are never deleted from the card");
        let user = by(&ui, "User: CLAUDE.md");
        click(&mut ui, &mut shell, &user);
        loaded(&mut ui, &mut shell);
        assert_eq!(shell.top().file.as_ref().map(|f| f.path.clone()), Some(home.join("CLAUDE.md")), "a click opens the file beside the list");
        settle(&mut ui, &mut shell);
        let view = |ui: &Ui| ui.access.iter().find(|a| a.key == "file-text").map(|a| a.label.clone()).unwrap_or_default();
        assert!(view(&ui).ends_with("preview"), "a Markdown file opens rendered: {}", view(&ui));
        click(&mut ui, &mut shell, "file-view:source");
        settle(&mut ui, &mut shell);
        assert!(view(&ui).contains("line"), "the Source tab shows the text to edit: {}", view(&ui));
        let create = by(&ui, "Create CLAUDE.md in Project");
        click(&mut ui, &mut shell, &create);
        assert!(project.join("CLAUDE.md").is_file() && shell.top().file.as_ref().is_some_and(|f| f.path == project.join("CLAUDE.md")));
        loaded(&mut ui, &mut shell);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "file-text");
        frame(&mut ui, &mut shell, vec![Key::Text("x".into())]);
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+S".into())]);
        assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x");
        assert_eq!(shell.notice.as_deref(), Some("Saved CLAUDE.md"));
        let new = by(&ui, "New file in Project rules");
        click(&mut ui, &mut shell, &new);
        assert!(shell.top().adding.is_some());
        frame(&mut ui, &mut shell, vec![Key::Text("a/b".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(!shell.notice_ok && !project.join(".claude").exists(), "a name with a slash is refused");
        let input = shell.top().input;
        ui.set_input(input, "testing");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        let rule = project.join(".claude").join("rules").join("testing.md");
        assert_eq!(std::fs::read_to_string(&rule).unwrap(), "# testing\n");
        settle(&mut ui, &mut shell);
        let delete = by(&ui, "Delete testing.md");
        click(&mut ui, &mut shell, &delete);
        assert!(rule.is_file(), "the first click asks again");
        click(&mut ui, &mut shell, &delete);
        assert!(!rule.exists() && shell.top().file.is_none());
        assert_eq!(shell.notice.as_deref(), Some("Moved testing.md to the Recycle Bin"));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        shell.open_prompt(&mut ui, "/memory");
        let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(action, Some(Action::Slash(None, name, _)) if name == "memory"));
        shell.open_memory(&mut ui, Some(project.clone()), true, true);
        shell.panels.last_mut().unwrap().grow.y = 500.0;
        settle(&mut ui, &mut shell);
        assert!(shell.top().memory && shell.top().file.as_ref().is_some_and(|f| f.path == project.join("CLAUDE.md")), "/memory opens the card with the folder's CLAUDE.md");
        assert!(ui.access.iter().any(|a| a.label == "Project: api, the open chat's folder"));
        assert!(!shell.config.unified_instructions && !ui.access.iter().any(|a| a.label.contains("NOVA.md")), "the switch is off by default: no NOVA.md and no Adopt");
        assert!(!shell.nova_line(&project, "Use tabs") && !home.join("nova").exists() && !project.join("NOVA.md").exists(), "off writes nothing, and # still goes to CLAUDE.md");
        shell.config.unified_instructions = true;
        shell.open_memory(&mut ui, Some(project.clone()), false, false);
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.label == "User: NOVA.md, not created"), "each level shows NOVA.md first");
        let adopt = by(&ui, "Adopt NOVA.md in Project");
        click(&mut ui, &mut shell, &adopt);
        settle(&mut ui, &mut shell);
        assert_eq!(std::fs::read_to_string(project.join("NOVA.md")).unwrap(), "x");
        assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x", "adopting leaves the file as it was");
        assert!(shell.top().file.as_ref().is_some_and(|f| f.path == project.join("NOVA.md")), "and opens NOVA.md");
        let made = by(&ui, "Project: CLAUDE.md, from NOVA.md");
        click(&mut ui, &mut shell, &made);
        assert!(shell.top().file.as_ref().is_some_and(|f| f.path == project.join("NOVA.md")), "a generated file opens NOVA.md");
        std::fs::write(project.join("CLAUDE.md"), "mine").unwrap();
        shell.open_memory(&mut ui, Some(project.clone()), false, false);
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.label == "Project: CLAUDE.md, changed outside Nova"));
        let over = by(&ui, "Overwrite CLAUDE.md in Project");
        click(&mut ui, &mut shell, &over);
        assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x");
        assert!(shell.nova_line(&project, "Use tabs"), "# adds to NOVA.md when the folder has one");
        assert_eq!(std::fs::read_to_string(project.join("CLAUDE.md")).unwrap(), "x\n- Use tabs\n");
        shell.open_memory(&mut ui, Some(project.clone()), true, true);
        shell.panels.last_mut().unwrap().grow.y = 500.0;
        settle(&mut ui, &mut shell);
        assert!(shell.top().file.as_ref().is_some_and(|f| f.path == project.join("NOVA.md")), "/memory opens NOVA.md, not a file Nova writes");
        let delete = by(&ui, "Delete NOVA.md");
        click(&mut ui, &mut shell, &delete);
        click(&mut ui, &mut shell, &delete);
        assert!(!project.join("NOVA.md").exists() && project.join("CLAUDE.md").is_file(), "deleting NOVA.md leaves the files it wrote");
        _ = (std::fs::remove_dir_all(&home), std::fs::remove_dir_all(&base));
    }

    #[test]
    fn the_projects_card_opens_a_project_with_its_defaults_and_chats_and_forgets_one_without_touching_its_folder() {
        let api = std::env::temp_dir().join(format!("nova-projects-card-{}", std::process::id())).join("api");
        let made = crate::config::projects_dir(false).unwrap().join("Receipts");
        _ = (std::fs::remove_dir_all(&api), std::fs::remove_dir_all(&made));
        std::fs::create_dir_all(&api).unwrap();
        std::fs::write(api.join("notes.md"), "# Notes\n").unwrap();
        let mut ui = Ui::new();
        let project = crate::config::Project { name: "api".into(), folder: api.clone(), pinned: vec![api.join("notes.md")], model: "claude-opus-5-5".into(), mode: "plan".into(), ..Default::default() };
        let mut shell = Shell::new(&mut ui, Config { projects: vec![project], ..Config::default() });
        let mut store = Store::default();
        for (id, folder) in [("here", api.clone()), ("elsewhere", PathBuf::from("elsewhere"))] {
            store.apply(id, AgentEvent::Init { source: Source::External, folder, model: "claude-sonnet-5-5".into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(format!("Chat {id}")));
        }
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:3:Code");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:projects");
        settle(&mut ui, &mut shell);
        settle(&mut ui, &mut shell);
        assert!(shell.top().projects && on(&ui, "project:0") && on(&ui, "project-new") && on(&ui, "project-add-add"));
        click(&mut ui, &mut shell, "project:0");
        settle(&mut ui, &mut shell);
        let c = &shell.config;
        assert_eq!((c.folder.as_ref(), c.model.as_str(), c.effort.as_str(), c.mode.as_str()), (Some(&api), "claude-opus-5-5", "high", "plan"), "opening a project sets the bar's folder and the defaults it has");
        assert!(on(&ui, "project-instructions-create"), "a folder with no CLAUDE.md offers to make one");
        click(&mut ui, &mut shell, "project-instructions-create");
        settle(&mut ui, &mut shell);
        assert!(api.join("CLAUDE.md").is_file() && shell.top().file.as_ref().is_some_and(|f| f.path == api.join("CLAUDE.md") && f.focus), "the instructions tab edits the folder's CLAUDE.md, ready for typing");
        click(&mut ui, &mut shell, "project-tab:Pinned files");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "project-pin:0");
        (0..40).for_each(|_| {
            settle(&mut ui, &mut shell);
            std::thread::sleep(std::time::Duration::from_millis(5));
        });
        assert!(shell.top().file.as_ref().is_some_and(|f| f.path == api.join("notes.md")) && ui.access.iter().any(|a| a.key == "file-text" && a.label.ends_with("preview")), "a pinned file opens in the card as its preview");
        click(&mut ui, &mut shell, "file-view:source");
        let top = shell.panels.last_mut().unwrap();
        let file = top.file.as_mut().unwrap();
        file.focus = true;
        frame(&mut ui, &mut shell, vec![Key::Text("Hi ".into())]);
        assert!(shell.top().file.as_ref().is_some_and(|f| f.edited), "and takes typing");
        let save = shell.config.key("save").to_string();
        frame(&mut ui, &mut shell, vec![Key::Shortcut(save)]);
        assert!(std::fs::read_to_string(api.join("notes.md")).unwrap().contains("Hi "), "the save key writes it");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        assert!(shell.top().file.is_none() && shell.top().folder.is_some() && on(&ui, "project-pin:0"), "Esc closes the file and keeps the list");
        click(&mut ui, &mut shell, "project-pin:0");
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(shell.top().file.is_none() && shell.top().folder.is_some(), "also while it shows the preview");
        click(&mut ui, &mut shell, "project-pin:0");
        click(&mut ui, &mut shell, "project-tab:Instructions");
        settle(&mut ui, &mut shell);
        assert!(shell.top().file.as_ref().is_some_and(|f| f.path == api.join("CLAUDE.md")), "the instructions tab goes back to CLAUDE.md");
        click(&mut ui, &mut shell, "project-tab:Pinned files");
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "project-pin:0") && matches!(click(&mut ui, &mut shell, "project-pin-add-pin"), Some(Action::PinFile(f)) if f == api));
        click(&mut ui, &mut shell, "project-tab:Memory");
        settle(&mut ui, &mut shell);
        let files = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("memory-file:")).count();
        assert!(ui.access.iter().any(|a| a.key == "memory-place" && a.label.starts_with("Project: api")) && files(&ui) > 2 && ui.access.iter().any(|a| a.key.starts_with("memory-new:")), "the tab lists the project's memory files itself, with New file");
        assert!(shell.top().projects && shell.top().file.as_ref().is_some_and(|f| f.path == api.join("CLAUDE.md")), "and edits them beside the list, in the Projects card");
        shell.panels.last_mut().and_then(|p| p.file.as_mut()).unwrap().focus = true;
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        assert!(shell.top().file.is_none() && shell.top().folder.is_some(), "Esc closes the file being edited before it leaves the project");
        click(&mut ui, &mut shell, "project-tab:Settings");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "project-default:1");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:2:Medium");
        assert_eq!(shell.config.projects[0].effort, "medium");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "project-default:1");
        settle(&mut ui, &mut shell);
        let (row, option) = (ui.access.iter().find(|a| a.key == "project-default:2").map(|a| a.rect).unwrap(), ui.access.iter().find(|a| a.key.starts_with("menu:0:")).map(|a| a.rect).unwrap());
        assert!(option.overlaps(&row), "the first option lies over the next row");
        click(&mut ui, &mut shell, "menu:0:Bar's choice");
        settle(&mut ui, &mut shell);
        assert_eq!(shell.config.projects[0].effort, "", "the option is picked");
        assert!(shell.top().menu.as_ref().is_none_or(|m| m.0 != 2), "and the row under it does not open its menu");
        assert!(matches!(click(&mut ui, &mut shell, "project-folder-add-add"), Some(Action::ProjectFolder(f)) if f == api));
        shell.add_project_folder(&api, "web".into());
        shell.add_project_folder(&api, "web".into());
        assert_eq!(shell.config.projects[0].folders, [PathBuf::from("web")], "a folder is in the project once");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "project-folder:0-remove");
        assert!(shell.config.projects[0].folders.is_empty());
        click(&mut ui, &mut shell, "project-tab:Threads");
        settle(&mut ui, &mut shell);
        assert!(matches!(click(&mut ui, &mut shell, "project-coordinator-start"), Some(Action::Coordinate(f)) if f == api));
        shell.panels.last_mut().unwrap().closing = false;
        shell.config.projects[0].coordinator = "lead".into();
        shell.config.projects[0].add_thread("gone", "Write the docs");
        shell.config.projects[0].add_thread("done", "Old job");
        shell.config.thread("done").unwrap().resolved = true;
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "project-thread:gone") && on(&ui, "project-group:Idle") && on(&ui, "project-group:Resolved") && !on(&ui, "project-group:Working"), "a thread Nova has not loaded is idle, under its saved title");
        assert!(matches!(click(&mut ui, &mut shell, "project-thread:gone-resolve"), Some(Action::Resolve(id, true)) if id == "gone"));
        assert!(matches!(click(&mut ui, &mut shell, "project-thread:done-reopen"), Some(Action::Resolve(id, false)) if id == "done"));
        assert!(matches!(click(&mut ui, &mut shell, "project-coordinator-pause"), Some(Action::Pause(f)) if f == api));
        shell.config.projects[0].paused = true;
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "project-coordinator-resume") && ui.access.iter().any(|a| a.key == "project-coordinator" && a.label == "Coordinator, Paused"));
        assert!(on(&ui, "project-chat:here") && !on(&ui, "project-chat:elsewhere"), "only the chats in the project's folder");
        let r = ui.access.iter().find(|a| a.key == "project-chat:here").map(|a| a.rect).unwrap();
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        assert_eq!(shell.showing(), Some("here"), "a past chat opens like it does from the session list");
        shell.toggle_projects(&mut ui);
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "project:0-remove");
        settle(&mut ui, &mut shell);
        assert!(shell.config.projects.len() == 1 && ui.access.iter().any(|a| a.key == "project:0" && a.label.starts_with("Remove api?")), "the first click only asks");
        click(&mut ui, &mut shell, "project:0-keep");
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "project:0" && a.label.starts_with("api")) && !on(&ui, "project:0-keep"), "Keep puts the row back");
        click(&mut ui, &mut shell, "project:0-remove");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "project:0-remove");
        assert!(shell.config.projects.is_empty() && api.join("notes.md").is_file() && api.join("CLAUDE.md").is_file(), "removing forgets the project and leaves its folder");
        shell.take_back(&mut ui);
        assert_eq!(shell.config.projects.len(), 1, "Undo puts it back");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "project-new-new");
        frame(&mut ui, &mut shell, vec![Key::Text("a/b".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(!shell.notice_ok && shell.config.projects.len() == 1, "a name with a slash is refused");
        let input = shell.top().input;
        ui.set_input(input, "Receipts");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(made.is_dir() && shell.config.projects.last().is_some_and(|p| p.folder == made && p.name == "Receipts"), "a new project makes its folder");
        let elsewhere = api.parent().unwrap().join("elsewhere");
        shell.config.projects_parent = Some(elsewhere.clone());
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "project-new" && a.label == format!("New project, in {}", elsewhere.display())));
        assert!(matches!(click(&mut ui, &mut shell, "project-new-folder"), Some(Action::ProjectParent)));
        click(&mut ui, &mut shell, "project-new-new");
        ui.set_input(input, "Trips");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(shell.config.projects.last().is_some_and(|p| p.folder == elsewhere.join("Trips") && p.folder.is_dir()), "a new project lands in the parent folder that was picked");
        _ = (std::fs::remove_dir_all(api.parent().unwrap()), std::fs::remove_dir_all(&made));
    }

    #[test]
    fn the_needs_you_pill_counts_agents_and_its_hotkey_opens_each_in_turn() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        for id in ["idle", "a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        }
        for (id, tool) in [("a", "Write"), ("b", "AskUserQuestion")] {
            let p = crate::agents::Permission { request_id: "r".into(), tool: tool.into(), description: "x".into(), input: serde_json::json!({}), tool_use: String::new(), suggestions: Default::default() };
            store.apply(id, AgentEvent::Permission(Some(p)));
        }
        for _ in 0..30 {
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        }
        let label = ui.access.iter().find(|a| a.key == "needs").map(|a| a.label.clone()).unwrap_or_default();
        assert!(label.starts_with("Needs you:") && label.contains("permission for Write") && label.contains("a question"), "{label}");
        assert_eq!(needing(&store).len(), 2, "a chat that only finished its turn asks for nothing");
        let open = |ui: &mut Ui, shell: &mut Shell| {
            frame_with(ui, shell, vec![Key::Shortcut("Alt+U".into())], &store, true);
            shell.panels.last().and_then(|p| p.aim.clone())
        };
        assert_eq!(open(&mut ui, &mut shell).as_deref(), Some("a"));
        assert_eq!(open(&mut ui, &mut shell).as_deref(), Some("b"));
        assert_eq!(open(&mut ui, &mut shell).as_deref(), Some("a"));
    }

    #[test]
    fn a_picker_marks_the_current_choice() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "bar:2");
        settle(&mut ui, &mut shell);
        let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
        assert_eq!(label(&ui, "menu:2:High").as_deref(), Some("High, current"));
        assert_eq!(label(&ui, "menu:0:Low").as_deref(), Some("Low"));
    }

    #[test]
    fn the_arrow_keys_step_over_the_more_menus_separators() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        for _ in 0..5 {
            frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        }
        assert_eq!(shell.more.as_ref().map(|m| m.sel), Some(6));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
        assert_eq!(shell.more.as_ref().map(|m| m.sel), Some(4));
    }

    #[test]
    fn the_more_menu_opens_release_notes_and_feedback_and_the_commands_open_doctor_and_sign_out() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(crate::agents::demo::repo());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:6:Release notes");
        settle(&mut ui, &mut shell);
        assert!(shell.top().notes);
        assert!(ui.access.iter().any(|a| a.key == "notes-section:0:0" && a.label.starts_with(env!("CARGO_PKG_VERSION")) && a.label.ends_with("· running")), "Nova's newest entry comes first and is marked");
        click(&mut ui, &mut shell, "notes-tab:Claude Code");
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "notes-section:1:0" && a.label == "2.1.340"));
        assert!(ui.access.iter().any(|a| a.key == "notes-section:1:2" && a.label == "2.1.337 · installed"), "the demo's installed CLI is marked");
        let nav = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("notes-nav:")).map(|a| (a.label.clone(), a.value.is_some())).collect::<Vec<_>>();
        assert_eq!(nav(&ui), [("2.1.340".into(), true), ("2.1.339".into(), false), ("2.1.337 · installed".into(), false)]);
        for i in [2, 1] {
            click(&mut ui, &mut shell, &format!("notes-nav:{i}"));
            (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
            assert!(nav(&ui)[i].1, "the version clicked is the one marked");
            let at = |key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect.y);
            assert!(at(&format!("notes-section:1:{i}")).is_some() && at(&format!("notes-section:1:{}", i - 1)).is_none(), "and it starts the page, the last one too");
        }
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("VERTEX".into())]);
        settle(&mut ui, &mut shell);
        assert_eq!(nav(&ui), [("2.1.337 · installed".into(), true)], "the search keeps the versions that say it, in any case");
        frame(&mut ui, &mut shell, vec![Key::Text("zzz".into())]);
        settle(&mut ui, &mut shell);
        assert!(nav(&ui).is_empty() && ui.access.iter().any(|a| a.key == "notes-none"));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        assert!(nav(&ui).len() == 3 && !shell.top().closing && ui.find.is_empty(), "Escape clears the search first");
        shell.demo_notes(&mut ui, "offline");
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "notes-offline") && ui.access.iter().any(|a| a.key == "notes-retry"));
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key == "menu:8:Send feedback") && ui.access.iter().any(|a| a.key == "menu:10:About Nova"), "the whole menu fits without scrolling");
        assert!(matches!(click(&mut ui, &mut shell, "menu:7:Check for updates"), Some(Action::Tray(TrayEvent::Update))));
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:8:Send feedback");
        assert_eq!(shell.notice.as_deref(), Some("The demo opens no browser"));
        shell.feedback(&mut ui, "Paste & crash");
        let url = ui.link.take().unwrap_or_default();
        assert!(url.starts_with("https://github.com/joezhuo2/nova/issues/new?body=") && url.ends_with("&title=Paste%20%26%20crash"), "{url}");
        assert!(!url.contains("Users") && !url.contains("%5C"), "no paths go into the link: {url}");
        for name in ["doctor", "logout", "release-notes", "feedback", "bug"] {
            shell.open_prompt(&mut ui, &format!("/{name}"));
            let action = frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
            assert!(matches!(action, Some(Action::Slash(None, ref n, _)) if n == name), "/{name} is Nova's own");
        }
        ui.link = None;
        shell.adapter = "Radeon (Dx12, IntegratedGpu)".into();
        (shell.config.providers, shell.config.mode) = (vec!["codex".into()], "secret mode of acme".into());
        shell.config.remotes = crate::agents::demo::remotes();
        shell.report(&mut ui, "Paste & crash");
        settle(&mut ui, &mut shell);
        let text = shell.top().report.as_ref().map(|r| r.text.clone()).unwrap();
        assert!(text.contains(env!("CARGO_PKG_VERSION")) && text.contains("Radeon") && text.contains("Providers: codex") && !text.contains("acme"), "{text}");
        assert!(shell.config.remotes.iter().all(|h| text.lines().filter(|l| !l.starts_with("- OS: ")).all(|l| !l.contains(&h.name) && !l.contains(h.remote.target()))), "a remote is counted, not named");
        assert!(ui.access.iter().any(|a| a.key == "report-text" && a.label == text) && ui.link.is_none(), "the whole text shows before anything opens");
        click(&mut ui, &mut shell, "report-open");
        let url = ui.link.take().unwrap_or_default();
        assert!(url.starts_with("https://github.com/joezhuo2/nova/issues/new?body=") && url.ends_with("&title=Paste%20%26%20crash") && url.len() < 2000, "{url}");
        assert!(!url.contains("Settings%0A") && url.contains("What%20happened"));
        shell.more_run(&mut ui, "about", None);
        settle(&mut ui, &mut shell);
        assert!(shell.top().about && ui.access.iter().any(|a| a.key == "about-version" && a.label.starts_with(env!("CARGO_PKG_VERSION"))));
        for (key, end) in [("about-source", "/nova"), ("about-releases", "/nova/releases"), ("about-privacy", "/docs/privacy.md"), ("about-licence", "/LICENSE")] {
            click(&mut ui, &mut shell, key);
            assert!(ui.link.take().is_some_and(|l| l.starts_with("https://github.com/joezhuo2/nova") && l.ends_with(end)), "{key}");
        }
        shell.more_run(&mut ui, "about", None);
        assert!(shell.top().closing, "the row closes the card again");
        shell.open_doctor(&mut ui, None);
        settle(&mut ui, &mut shell);
        assert!(shell.top().doctor && ui.access.iter().any(|a| a.key == "doctor-again"));
        assert!(ui.access.iter().any(|a| a.key.starts_with("doctor-check:") && a.key.ends_with(":fail") && a.label.starts_with("Project settings")));
        *crate::setup::lock(&shell.setup) = crate::setup::demo("done").unwrap();
        shell.sign_out(&mut ui);
        settle(&mut ui, &mut shell);
        assert!(shell.top().setup && ui.access.iter().any(|a| a.key == "setup-sign-out-button"), "/logout asks once more in the Setup card");
        click(&mut ui, &mut shell, "setup-sign-out-button");
        assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
        settle(&mut ui, &mut shell);
        assert!(!ui.access.iter().any(|a| a.key == "setup-sign-out-button"), "the question goes once answered");
    }

    #[test]
    fn the_more_menu_opens_settings_where_a_row_rebinds_and_a_taken_chord_swaps() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        frame(&mut ui, &mut shell, Vec::new());
        assert!(!ui.access.iter().any(|a| a.key == "gear"), "the gear moved off the bar");
        click(&mut ui, &mut shell, "more");
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        click(&mut ui, &mut shell, "settings");
        assert!(shell.top().settings && shell.prompt_open());
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(!ui.access.iter().any(|a| a.key == "hotkey:allow"), "settings open on General");
        click(&mut ui, &mut shell, "settings-tab:Hotkeys");
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        click(&mut ui, &mut shell, "hotkey:allow");
        assert_eq!(shell.binding, Some("allow"));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+C".into())]);
        assert_eq!(shell.binding, Some("allow"), "Ctrl+C stays for copying");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+N".into())]);
        assert_eq!((shell.config.key("allow"), shell.config.key("deny"), shell.binding), ("Ctrl+N", "Ctrl+Y", None));
        for key in [NamedKey::ArrowDown, NamedKey::ArrowDown, NamedKey::Enter] {
            frame(&mut ui, &mut shell, vec![Key::Named(key)]);
        }
        assert_eq!(shell.binding, Some("deny"), "arrows and Enter pick a row");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(shell.binding.is_none() && !shell.top().closing, "Escape cancels the capture before it closes the card");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        assert!(shell.top().closing, "Ctrl+, closes it again");
    }

    #[test]
    fn the_settings_search_lists_matching_rows_from_every_tab() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("FOLDER".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let keys: Vec<&str> = ui.access.iter().map(|a| a.key.as_str()).filter(|k| k.starts_with("hotkey:") || k.starts_with("launch:") || k.starts_with("toggle:")).collect();
        assert_eq!(keys[..3], ["launch:1", "launch:20", "launch:11"], "rows from New agents, Behaviour, then Hotkeys, by label or tip, any case");
        ui.set_input(shell.search_input, "compact at");
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        click(&mut ui, &mut shell, "launch:15");
        assert!(shell.config.compact_early == Some(false) && !shell.config.continue_on_reset, "it shows what Claude Code does, and a click is Nova's own choice");
        assert_eq!(ui.access.iter().find(|a| a.key == "launch:15").and_then(|a| a.value.clone()).as_deref(), Some("on"), "drawn before the click");
        click(&mut ui, &mut shell, "launch:15");
        assert_eq!(shell.config.compact_early, None, "and back to following Claude Code");
        frame(&mut ui, &mut shell, vec![Key::Text("zzz".into())]);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(!ui.access.iter().any(|a| a.key.starts_with("launch:") || a.key.starts_with("hotkey:")), "nothing matches");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(ui.inputs[shell.search_input].text().is_empty() && !shell.top().closing, "Escape clears the search first");
        assert!(ui.access.iter().any(|a| a.key == "heading:App"), "and General is back");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(shell.top().closing, "then closes the card");
    }

    #[test]
    fn a_settings_toggle_asks_for_the_tray_change() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let heads = |ui: &Ui| ui.access.iter().filter_map(|a| a.key.strip_prefix("heading:").map(String::from)).collect::<Vec<_>>();
        assert_eq!(heads(&ui)[0], "App", "General is grouped under subheadings");
        let alerts: Vec<String> = TOGGLES.iter().enumerate().filter(|t| alert_row(t.1.1)).map(|(i, _)| format!("toggle:{i}")).collect();
        assert!(!ui.access.iter().any(|a| alerts.contains(&a.key)), "General holds no notification row");
        assert!(shell.setting_rows(&ui).sections[0].iter().all(|i| TOGGLES.get(i - HOTKEYS.len() - 1).is_none_or(|t| !alert_row(t.1))));
        shell.panels.last_mut().unwrap().scroll.target = 9999.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(heads(&ui).iter().any(|h| h == "Terminal and editor"));
        frame(&mut ui, &mut shell, Vec::new());
        click(&mut ui, &mut shell, "settings-tab:Notifications");
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert_eq!(heads(&ui)[0], "What to tell you");
        let toggle = ui.access.iter().find(|a| a.key == "toggle:2").expect("Notifications starts with the switch for all of them");
        assert_eq!(toggle.value.as_deref(), Some("on"), "notifications start on");
        assert!(matches!(click(&mut ui, &mut shell, "toggle:2"), Some(Action::Tray(TrayEvent::Notifications))));
        assert!(matches!(click(&mut ui, &mut shell, "toggle:3"), Some(Action::Tray(TrayEvent::AlertPermission))), "each kind has its own switch");
        assert!(TOGGLES.iter().skip(3).take_while(|t| t.1 != TrayEvent::AlertSubagents).all(|t| alert_kind(t.1)));
        shell.config.hotkeys.insert("model".into(), "Alt+J".into());
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+5".into())]);
        (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let card = shell.top().rect;
        ui.input.cursor = Some(Vec2::new(card.x + card.w * 0.5, card.y + card.h * 0.5));
        shell.panels.last_mut().unwrap().scroll.target = 9999.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        click(&mut ui, &mut shell, "restore");
        assert!(shell.config.hotkeys.is_empty(), "Ctrl+5 opens Hotkeys, where restore sits at the end");
        click(&mut ui, &mut shell, "settings-tab:New agents");
        (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert_eq!(heads(&ui)[..2], ["Agents", "Folders and environment"], "New agents is grouped under subheadings");
        assert!(!ui.access.iter().any(|a| a.label == "Fast mode"), "fast mode lives in the bar's bolt menu only");
        assert!(click(&mut ui, &mut shell, "launch:2").is_none() && !shell.config.wide_context, "launch options flip in the config");
        assert!(click(&mut ui, &mut shell, "launch:4").is_none() && shell.config.chrome, "Claude in Chrome for new agents");
        assert!(matches!(click(&mut ui, &mut shell, "launch:20"), Some(Action::AddDir)));
        click(&mut ui, &mut shell, "settings-tab:Behaviour");
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert_eq!(heads(&ui)[..2], ["Pull requests", "Chats"]);
        assert!(click(&mut ui, &mut shell, "launch:6").is_none() && shell.config.auto_merge, "Auto-merge when green for new chats");
        click(&mut ui, &mut shell, "launch:8");
        (0..20).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let rebase = ui.access.iter().find(|a| a.label.starts_with("Rebase")).map(|a| a.key.clone()).expect("the merge method dropdown lists Rebase");
        click(&mut ui, &mut shell, &rebase);
        assert_eq!(shell.config.merge_method, "rebase", "the dropdown picks the merge method");
        (0..20).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        shell.panels.last_mut().unwrap().scroll.target = 160.0;
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(click(&mut ui, &mut shell, "launch:9").is_none() && shell.config.suggestions, "next prompt suggestions");
        assert!(!shell.config.calls && click(&mut ui, &mut shell, "launch:10").is_none() && shell.config.calls, "chats can call other chats, off until switched on");
        assert!(!shell.config.shared_memory && click(&mut ui, &mut shell, "launch:11").is_none() && shell.config.shared_memory, "shared memory, off until switched on");
        assert!(!shell.config.unified_instructions && click(&mut ui, &mut shell, "launch:12").is_none() && shell.config.unified_instructions, "one instructions file, off until switched on");
        assert!(!shell.config.artifacts && click(&mut ui, &mut shell, "launch:16").is_none() && shell.config.artifacts, "Claude Artifacts, off until switched on");
        assert!(!shell.config.share && click(&mut ui, &mut shell, "launch:13").is_none() && shell.config.share, "sharing with every CLI, off until switched on");
        assert!(!shell.config.continue_on_reset && click(&mut ui, &mut shell, "launch:14").is_none() && shell.config.continue_on_reset, "carrying on after a limit resets, off until switched on");
        assert!(!shell.config.computer && click(&mut ui, &mut shell, "launch:17").is_none() && shell.config.computer, "computer use, off until switched on");
        shell.panels.last_mut().unwrap().scroll.target = 260.0;
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(!shell.config.timeline && click(&mut ui, &mut shell, "launch:18").is_none() && shell.config.timeline, "the plan timeline, off until switched on");
        assert!(!shell.config.estimates && click(&mut ui, &mut shell, "launch:19").is_none() && shell.config.estimates, "time estimates, off until switched on");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+6".into())]);
        (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let default = ui.access.iter().find(|a| a.label == "Claude subscription, Subscription").expect("Ctrl+6 opens Accounts with the default first");
        assert_eq!(default.value.as_deref(), Some("in use"));
        for add in ["Add a Claude login", "Add an API key", "Add a Bedrock profile", "Add a Vertex profile"] {
            assert!(ui.access.iter().any(|a| a.label == add), "{add} is offered");
        }
    }

    #[test]
    fn each_model_has_a_colour_row_a_switch_and_move_buttons_and_a_provider_has_a_sign_in() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.clis = (f32::MAX, std::array::from_fn(|k| k == 0));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let rows = |shell: &Shell| shell.color_rows().into_iter().map(|r| r.1).collect::<Vec<_>>();
        assert_eq!(rows(&shell), ["Fable 5.2 strands", "Opus 5.5 strands", "Sonnet 5.5 strands", "Haiku 5.5 strands", "Other model strands"]);
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+2".into())]);
        shell.panels.last_mut().unwrap().scroll.target = 9999.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(ui.access.iter().any(|a| a.key == "color:0" && a.label.starts_with("Fable 5.2 strands")), "Visual lists them");
        shell.config.toggle_model("claude-opus-5-5");
        assert_eq!(rows(&shell).len(), 4, "a model that is off has no colour row");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+7".into())]);
        shell.panels.last_mut().unwrap().scroll.target = 200.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(ui.access.iter().any(|a| a.key == "heading:Usage on the bar"), "Providers has subheadings");
        shell.panels.last_mut().unwrap().scroll.target = 9999.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.value.clone())).unwrap_or_else(|| panic!("{key} is not on screen"));
        assert_eq!(node(&ui, "model:claude-opus-5-5").1.as_deref(), Some("off"), "it keeps its row on Providers");
        assert!(ui.access.iter().any(|a| a.key == "heading:Models"), "and a heading over the models");
        assert!(ui.access.iter().any(|a| a.label.starts_with("Provider letters on the bar")), "the bar's provider switches moved here from General");
        assert_eq!(node(&ui, "model:claude-fable-5-2").1.as_deref(), Some("on"));
        assert!(node(&ui, "model-switch:claude-opus-5-5").0.contains("Opus 5.5"));
        assert!(node(&ui, "model-up:claude-haiku-5-5").0.ends_with("Move up (hold Shift to move it to the top)"));
        ui.input.mods = winit::keyboard::ModifiersState::SHIFT;
        frame(&mut ui, &mut shell, Vec::new());
        assert!(node(&ui, "model-down:claude-fable-5-2").0.ends_with("Move to the bottom"), "Shift turns the move buttons into top and bottom");
        ui.input.mods = winit::keyboard::ModifiersState::empty();
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+6".into())]);
        (0..10).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(!ui.access.iter().any(|a| a.key == "signin:gemini"), "a CLI that is not installed has no sign-in row");
        assert_eq!(node(&ui, "signin:codex").1, None, "unknown stays unmarked");
        shell.signed.1.lock().unwrap()[0] = true;
        frame(&mut ui, &mut shell, Vec::new());
        assert_eq!(node(&ui, "signin:codex").1.as_deref(), Some("signed in"));
        assert!(matches!(click(&mut ui, &mut shell, "signin:codex"), Some(Action::SignIn("codex"))));
    }

    #[test]
    fn a_provider_row_is_on_off_or_offers_a_download() {
        let mut ui = Ui::new();
        let mut config = Config::default();
        config.providers = vec!["antigravity".into()];
        let mut shell = Shell::new(&mut ui, config);
        let at = |id: &str| PROVIDERS.iter().position(|p| p.id == id).unwrap();
        shell.clis = (f32::MAX, std::array::from_fn(|k| k == at("antigravity") || k == at("codex")));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+7".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let value = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).and_then(|a| a.value.clone()).unwrap_or_else(|| panic!("{key} is not on screen"));
        assert_eq!([value(&ui, "provider:antigravity"), value(&ui, "provider:codex"), value(&ui, "provider:qwen"), value(&ui, "provider:grok")], ["on", "off", "not installed", "not installed"]);
        assert!(matches!(click(&mut ui, &mut shell, "provider:antigravity"), Some(Action::Provider("antigravity"))));
    }

    #[test]
    fn the_remote_hotkey_toggles_remote_control_for_the_focused_claude_chat() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        for (id, model) in [("a", "claude-opus-5-5"), ("b", "codex:gpt-6-luna")] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: model.into(), mode: "auto".into() });
        }
        let keys = || vec![Key::Shortcut("Alt+R".into())];
        assert!(frame_with(&mut ui, &mut shell, keys(), &store, true).is_none(), "no chat is focused");
        shell.open_aimed(&mut ui, "a".into());
        assert!(matches!(frame_with(&mut ui, &mut shell, keys(), &store, true), Some(Action::Remote(id)) if id == "a"));
        shell.open_aimed(&mut ui, "b".into());
        assert!(frame_with(&mut ui, &mut shell, keys(), &store, true).is_none(), "another provider's chat has no remote control");
    }

    #[test]
    fn alt_k_starts_a_cloud_prompt_and_a_cloud_session_teleports_from_alt_t_or_its_menu() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("session_01A", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: String::new(), mode: String::new() });
        store.apply("session_01A", AgentEvent::Cloud(Some("https://claude.ai/code/session_01A".into())));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
        assert!(shell.top().cloud, "the Cloud session tab opens");
        ui.set_input(shell.top().input, "fix the build");
        assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, false), Some(Action::Slash(None, name, text)) if name == "cloud" && text == "fix the build"));
        assert!(shell.top().closing, "sending closes the card");
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, false)));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
        ui.set_input(shell.top().input, "half a tho");
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, false);
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, false)));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
        assert_eq!(ui.inputs[shell.top().input].text(), "half a tho", "unsent text comes back");
        shell.open_prompt(&mut ui, "typed first");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+K".into())], &store, false);
        assert!(shell.top().fresh() && ui.inputs[shell.top().input].text() == "/cloud typed first", "a prompt with text in it becomes the cloud prompt in place");
        shell.open_aimed(&mut ui, "session_01A".into());
        assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+T".into())], &store, false), Some(Action::Teleport(id)) if id == "session_01A"));
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, false)));
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), &store, false);
            ui.input.pressed = false;
            (0..30).map(|_| frame_with(ui, shell, Vec::new(), &store, false)).fold(action, Option::or)
        };
        press(&mut ui, &mut shell, "card-more");
        assert!(matches!(press(&mut ui, &mut shell, "Teleport"), Some(Action::Teleport(id)) if id == "session_01A"));
    }

    #[test]
    fn handoff_comes_from_the_card_menu_or_alt_g_once_and_only_when_the_chat_is_idle() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: String::new(), mode: String::new() });
        store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
            let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), store, true);
            ui.input.pressed = false;
            (0..30).map(|_| frame_with(ui, shell, Vec::new(), store, true)).fold(action, Option::or)
        };
        let enter = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>| {
            (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
            let action = frame_with(ui, shell, keys, store, true);
            (0..30).map(|_| frame_with(ui, shell, Vec::new(), store, true)).fold(action, Option::or)
        };
        press(&mut ui, &mut shell, &store, "card-more");
        assert!(press(&mut ui, &mut shell, &store, "Handoff").is_none(), "the row opens the picker of where the new chat runs");
        assert!(ui.access.iter().any(|a| a.key == "heading:Claude"), "models sit under their provider's heading");
        let own = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.label.ends_with(", current")).map(|a| a.label.clone());
        assert!(own.is_some_and(|l| l.starts_with(&model_label(&shell.config.model))), "the chat's own model is ticked");
        assert!(matches!(enter(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Enter)]), Some(Action::Handoff(id, None)) if id == "a"), "Enter keeps the chat's own model, as before");
        assert_eq!(shell.handoff.as_deref(), Some("a"));
        assert!(ui.access.iter().any(|a| a.label.contains("Writing the handoff summary")), "the chat shows the handoff is in progress");
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none() && shell.handoff_menu.is_none(), "a second request while one runs is ignored");
        shell.handoff = None;
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none());
        let other = enter(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::ArrowUp), Key::Named(NamedKey::Enter)]);
        assert!(matches!(other, Some(Action::Handoff(id, Some(to))) if id == "a" && to.model != shell.config.model && to.account.is_none()), "another model is the fresh chat's destination");
        shell.handoff = None;
        shell.config.workflows = vec![crate::workflows::Rule { name: "Handoff".into(), trigger: crate::workflows::Trigger::Action(crate::workflows::Act::Handoff), model: "claude-haiku-5-5".into(), effort: String::new(), mode: String::new() }];
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none());
        let ruled = enter(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(ruled, Some(Action::Handoff(id, Some(to))) if id == "a" && to.model == "claude-haiku-5-5"), "a Handoff workflow rule picks the model the picker starts on");
        shell.config.workflows.clear();
        shell.handoff = None;
        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+G".into())], &store, true).is_none());
        assert!(shell.handoff.is_none() && shell.notice.as_deref().is_some_and(|n| n.contains("Wait for this turn")), "a busy chat is refused with a notice");
    }

    #[test]
    fn a_chat_stopped_on_a_limit_offers_the_next_usable_providers_of_the_ranking() {
        let mut ui = Ui::new();
        let config = Config { providers: vec!["codex".into(), "kiro".into()], provider_order: vec!["kiro".into(), "codex".into()], ..Config::default() };
        let mut shell = Shell::new(&mut ui, config);
        *shell.signed.1.lock().unwrap() = std::array::from_fn(|k| PROVIDERS[k].id == "codex");
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-fable-5-2".into(), mode: String::new() });
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(!ui.access.iter().any(|a| a.key.starts_with("limit-continue:")), "no chips before a limit");
        for e in [AgentEvent::Limited(Some(99)), AgentEvent::Failed("API error: rate limit".into()), AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true }] {
            store.apply("a", e);
        }
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let mut chips: Vec<(f32, &str)> = ui.access.iter().filter_map(|a| Some((a.rect.x, a.key.strip_prefix("limit-continue:")?))).collect();
        chips.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(chips.first().map(|c| c.1), Some("codex"), "Kiro ranks first but is signed out, and the chat's own Claude account ran out");
        assert!(chips.len() <= 2 && !chips.iter().any(|c| c.1 == "kiro" || c.1 == "claude"));
        assert!(ui.access.iter().any(|a| a.label.starts_with("Continue on Codex")));
        let r = ui.access.iter().find(|a| a.key == "limit-continue:codex").unwrap().rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let action = frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(matches!(action, Some(Action::Handoff(id, Some(to))) if id == "a" && to.model.starts_with("codex:")), "the chip hands the chat to Codex");
    }

    #[test]
    fn the_buttons_after_a_usage_limit_wrap_inside_the_card_at_any_width_and_zoom() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-fable-5-2".into(), mode: String::new() });
        for i in 0..40 {
            store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: "A line of the chat".into(), ..Default::default() }));
        }
        for e in [AgentEvent::Limited(Some(99)), AgentEvent::Failed("API error: you have reached your usage limit".into()), AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true }] {
            store.apply("a", e);
        }
        for (layout, w, h, scale) in [("orbit", 1280.0, 800.0, 1.0), ("orbit", 420.0, 700.0, 1.0), ("orbit", 1280.0, 1200.0, 2.0), ("console", 1280.0, 800.0, 1.0), ("console", 640.0, 800.0, 1.0), ("console", 900.0, 1400.0, 2.0)] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), providers: vec!["codex".into(), "antigravity".into()], ..Config::default() });
            *shell.signed.1.lock().unwrap() = [true; PROVIDERS.len()];
            shell.open_aimed(&mut ui, "a".into());
            shell.panels.last_mut().unwrap().expanded = true;
            for _ in 0..120 {
                ui.begin(Vec2::new(w, h), scale, 0.016);
                shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            }
            let at = |key: &str| ui.access.iter().filter(|a| a.key.starts_with(key)).map(|a| a.rect).collect::<Vec<_>>();
            let (card, buttons) = (shell.top().rect, [at("limit-continue:"), at("error-retry"), at("error-log")].concat());
            assert_eq!(buttons.len(), 4, "{layout} {w} {scale}");
            let floor = [at("context-ring"), at("prompt").into_iter().filter(|_| layout == "orbit").collect()].concat().iter().map(|r| r.y).fold(card.y + card.h, f32::min);
            assert!(card.y >= 0.0 && card.y + card.h <= h, "{layout} {w} {scale}: {card:?}");
            for (i, r) in buttons.iter().enumerate() {
                assert!(r.x >= card.x && r.x + r.w <= card.x + card.w && r.y >= card.y && r.y + r.h <= floor, "{layout} {w} {scale}: {r:?} in {card:?} above {floor}");
                assert!(buttons[..i].iter().chain(&at("error").into_iter().filter(|e| e.w > r.w && !buttons.contains(e)).collect::<Vec<_>>()).all(|b| !b.overlaps(r)), "{layout} {w} {scale}: {r:?} overlaps in {buttons:?}");
            }
        }
    }

    #[test]
    fn providers_settings_lists_ollama_and_takes_other_servers_by_web_address_only() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("local model server".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(ui.access.iter().any(|a| a.key == "server:Ollama"));
        click(&mut ui, &mut shell, "server-add");
        frame(&mut ui, &mut shell, vec![Key::Text("file:///x".into())]);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(ui.access.iter().any(|a| a.key == "account-field" && a.value.as_deref() == Some("file:///x")));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(shell.config.servers.is_empty() && shell.notice.as_deref().is_some_and(|n| n.contains("http or https")));
        assert_eq!((model_label("local:Ollama/qwen3.5:9b"), locked("local:Ollama/qwen3.5:9b")), ("qwen3.5:9b (Ollama)".into(), None));
    }

    #[test]
    fn providers_settings_has_the_limit_switch_off_and_a_ranking_that_moves() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { providers: vec!["codex".into()], ..Config::default() });
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+F".into()), Key::Text("runs out".into())]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.value.clone())).unwrap_or_else(|| panic!("{key} is not on screen"));
        assert_eq!(node(&ui, "limit-switch").1.as_deref(), Some("off"), "off by default");
        assert_eq!(node(&ui, "rank:claude").0, "1. Claude (subscription)");
        assert!(click(&mut ui, &mut shell, "limit-switch").is_none() && shell.config.switch_on_limit);
        ui.input.mods = winit::keyboard::ModifiersState::SHIFT;
        click(&mut ui, &mut shell, "rank-up:codex");
        ui.input.mods = winit::keyboard::ModifiersState::empty();
        assert_eq!(shell.config.provider_order.first().map(String::as_str), Some("codex"), "Shift and up moved Codex to the top");
        frame(&mut ui, &mut shell, Vec::new());
        assert_eq!(node(&ui, "rank:codex").0, "1. Codex");
    }

    #[test]
    fn dispatch_from_phone_is_a_switch_in_new_agents_and_alt_d() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(crate::agents::demo::repo());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
        assert!(shell.config.dispatch.is_none() && shell.notice.as_deref().is_some_and(|n| n.starts_with("Choose a folder")), "no folder, nothing starts");
        shell.config.folder = Some(PathBuf::from("wsl://Ubuntu/home/joe"));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
        assert!(shell.config.dispatch.is_none(), "a remote folder is not served");
        let api = Path::new("work").join("api");
        shell.config.folder = Some(api.clone());
        assert!(!shell.more_items(0).iter().any(|m| m.1 == "dispatch"), "the More menu has no row for it");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        settle(&mut ui, &mut shell);
        ui.set_input(shell.search_input, "dispatch from phone");
        settle(&mut ui, &mut shell);
        let node = |ui: &Ui| ui.access.iter().find(|a| a.key == "dispatch").map(|a| (a.label.clone(), a.value.clone().unwrap_or_default())).unwrap();
        assert_eq!(node(&ui), ("Dispatch from phone, Off".into(), "off".into()));
        click(&mut ui, &mut shell, "dispatch");
        settle(&mut ui, &mut shell);
        assert_eq!(shell.config.dispatch.as_deref(), Some(api.as_path()));
        assert_eq!(node(&ui), ("Dispatch from phone, On in api".into(), "on".into()));
        assert!(shell.dispatch_words().1.contains("env_01DEMO run in api"));
        {
            let mut d = crate::dispatch::lock(&shell.dispatch[0]);
            (d.status, d.failed) = ("Down".into(), Some("the Claude CLI was not found.".into()));
        }
        settle(&mut ui, &mut shell);
        assert_eq!(node(&ui).0, "Dispatch from phone, Failed in api: the Claude CLI was not found");
        crate::dispatch::lock(&shell.dispatch[0]).failed = None;
        assert_eq!(shell.dispatch_words().0, "Starting in api");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
        assert!(shell.config.dispatch.is_none() && shell.dispatch.is_empty());

        shell.config.recent = vec![api.clone(), "wsl://Ubuntu/home/joe".into(), Path::new("work").join("web")];
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
        shell.remote_choose(remote_rows::Row::Reach, 1);
        settle(&mut ui, &mut shell);
        assert!(shell.config.dispatch_all && shell.dispatch.len() == 2, "every project on this computer gets a server");
        assert_eq!(node(&ui).0, "Dispatch from phone, On in 2 projects");
        shell.config.recent.push(Path::new("work").join("new"));
        crate::dispatch::lock(&shell.dispatch[1]).failed = Some("Workspace not trusted.".into());
        crate::dispatch::lock(&shell.dispatch[1]).status = "Stopped".into();
        settle(&mut ui, &mut shell);
        assert_eq!(node(&ui).0, "Dispatch from phone, On in 2 of 3 projects", "a new project joins, and one that fails is counted out");
        assert!(shell.dispatch_words().1.contains("web: Workspace not trusted"));
        shell.remote_choose(remote_rows::Row::Reach, 0);
        settle(&mut ui, &mut shell);
        assert_eq!(node(&ui).0, "Dispatch from phone, On in api");
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Alt+D".into())]);
        assert!(shell.config.dispatch.is_none() && shell.dispatch.is_empty());
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        settle(&mut ui, &mut shell);
        let store = Store::default();
        let view = View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
        let rows: Vec<String> = shell.commands(&ui, &view, 0, &[], false, "dispatch").into_iter().filter(|c| c.text.contains("Dispatch from phone")).map(|c| c.id).collect();
        assert_eq!(rows, ["key:dispatch"], "the palette lists it once");
    }

    #[test]
    fn build_standards_are_one_switch_with_groups_and_targets_under_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        settle(&mut ui, &mut shell);
        ui.set_input(shell.search_input, "build standards");
        settle(&mut ui, &mut shell);
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        assert!(has(&ui, "standards") && has(&ui, "thread-eco") && has(&ui, "standards:spacing") && shell.config.standards().is_empty(), "coordinators use the rules by default, so they can be edited");
        click(&mut ui, &mut shell, "thread-eco");
        settle(&mut ui, &mut shell);
        assert!(!shell.config.thread_eco && has(&ui, "standards") && !has(&ui, "standards:spacing"), "both off shows only the switches");
        click(&mut ui, &mut shell, "standards");
        settle(&mut ui, &mut shell);
        for g in &crate::standards::GROUPS {
            assert!(has(&ui, &format!("standards:{}", g.id)) && has(&ui, &format!("standards-edit:{}", g.id)), "{}", g.name);
        }
        click(&mut ui, &mut shell, "standards:states");
        settle(&mut ui, &mut shell);
        assert_eq!(shell.config.standards_off, ["states"]);
        assert!(shell.config.standards().contains("Performance:") && !shell.config.standards().contains("States:"));
        click(&mut ui, &mut shell, "standards:states");
        assert!(shell.config.standards_off.is_empty(), "a second click brings the group back");
        ui.set_input(shell.search_input, "memory target");
        settle(&mut ui, &mut shell);
        let row = ui.access.iter().find(|a| a.label.starts_with("Memory target")).map(|a| a.key.clone()).expect("the target row");
        click(&mut ui, &mut shell, &row);
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Text("250".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.idle_memory, 250);
        assert!(shell.config.standards().contains("250 MB of memory"));
    }

    #[test]
    fn remote_control_by_default_can_be_kept_to_some_folders() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let (api, web) = (Path::new("work").join("api"), Path::new("work").join("web"));
        shell.config.recent = vec![api.clone(), web.clone()];
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        frame(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+,".into())]);
        settle(&mut ui, &mut shell);
        ui.set_input(shell.search_input, "remote control");
        settle(&mut ui, &mut shell);
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        assert!(!shell.config.remote_default && !has(&ui, "remote-scope") && !has(&ui, "remote-add"));
        click(&mut ui, &mut shell, "remote-default");
        settle(&mut ui, &mut shell);
        assert!(shell.config.remote_default && has(&ui, "remote-scope") && !has(&ui, "remote-add"), "every folder, so there is no list");
        click(&mut ui, &mut shell, "remote-scope");
        settle(&mut ui, &mut shell);
        let only = ui.access.iter().find(|a| a.label.starts_with("Only these")).map(|a| a.key.clone()).expect("the dropdown is open");
        click(&mut ui, &mut shell, &only);
        settle(&mut ui, &mut shell);
        assert_eq!(shell.config.remote_scope, "only");
        for name in ["web", "api"] {
            click(&mut ui, &mut shell, "remote-add");
            settle(&mut ui, &mut shell);
            let row = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.label.starts_with(name)).map(|a| a.key.clone()).expect("recent folders are offered");
            click(&mut ui, &mut shell, &row);
            settle(&mut ui, &mut shell);
        }
        assert_eq!(shell.config.remote_folders, [web.clone(), api.clone()]);
        assert!(matches!(click(&mut ui, &mut shell, "remote-add"), Some(Action::AddRemoteFolder)), "nothing left to offer opens the picker");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "remote-folder:0");
        assert_eq!(shell.config.remote_folders, [api]);
        settle(&mut ui, &mut shell);
        assert!(shell.remote_offers() == [web], "a folder off the list is offered again");
    }

    #[test]
    fn claude_in_chrome_flips_the_default_with_no_chat_and_the_open_chat_from_alt_b_or_its_menu() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        let keys = || vec![Key::Shortcut("Alt+B".into())];
        assert!(frame_with(&mut ui, &mut shell, keys(), &store, true).is_none() && shell.config.chrome, "no chat is open: new agents get it");
        shell.open_aimed(&mut ui, "a".into());
        assert!(matches!(frame_with(&mut ui, &mut shell, keys(), &store, true), Some(Action::Chrome(id)) if id == "a"));
        assert!(shell.config.chrome, "the default stays as it was");
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), &store, true);
            ui.input.pressed = false;
            (0..30).map(|_| frame_with(ui, shell, Vec::new(), &store, true)).fold(action, Option::or)
        };
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        press(&mut ui, &mut shell, "card-more");
        assert!(matches!(press(&mut ui, &mut shell, "Claude in Chrome: on"), Some(Action::Chrome(id)) if id == "a"), "the menu says its state and flips it");
    }

    #[test]
    fn a_chat_that_found_no_browser_says_so_in_its_menu_and_offers_to_connect() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { chrome: true, ..Config::default() });
        shell.repos.demo = Some(crate::agents::demo::repo());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Step(crate::agents::Step { tool: "mcp__claude-in-chrome__navigate".into(), id: "t".into(), ..Default::default() }));
        store.apply("a", AgentEvent::Browser { call: "t".into(), said: "Browser extension is not connected.".into(), failed: true, at: 1 });
        let a = store.get("a").unwrap();
        let view = View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None };
        let items = shell.card_items(&view, a, false);
        assert!(items.iter().any(|i| i.0.contains("Claude in Chrome: on, not connected")));
        let i = items.iter().position(|i| i.0.contains("Connect Chrome")).expect("one action to fix it");
        shell.card_run(&mut ui, a, Rect::default(), &items, i);
        assert_eq!(shell.notice.as_deref(), Some("The demo opens nothing"));
    }

    #[test]
    fn pull_request_switches_and_reviews_work_from_the_card_menu_and_their_hotkeys() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { auto_merge: true, ..Config::default() });
        shell.repos.demo = Some(crate::agents::demo::repo());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key.contains(key)).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), &store, true);
            ui.input.pressed = false;
            (0..30).map(|_| frame_with(ui, shell, Vec::new(), &store, true)).fold(action, Option::or)
        };
        let scroll = |ui: &mut Ui, shell: &mut Shell| {
            let (mut seen, r) = (Vec::new(), ui.access.iter().find(|a| a.key.starts_with("menu:0:")).map(|a| a.rect).expect("the menu is open"));
            for i in 0..40 {
                seen.extend(ui.access.iter().map(|a| a.key.clone()));
                (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), if i % 10 == 0 { -1.0 } else { 0.0 });
                frame_with(ui, shell, Vec::new(), &store, true);
            }
            ui.input.scroll = 100.0;
            (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
            seen
        };
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        press(&mut ui, &mut shell, "card-more");
        let seen = scroll(&mut ui, &mut shell);
        for shown in ["Auto-fix CI: off", "Auto-merge when green: on", "Auto-send review comments: off", "Address review comments"] {
            assert!(seen.iter().any(|k| k.contains(shown)), "{shown} is in the menu, each switch starting from its Settings default");
        }
        for gone in [" Review", "Security review", "Make coordinator", "Preview"] {
            assert!(!seen.iter().any(|k| k.starts_with("menu:") && k.contains(gone)), "{gone} is not in the \u{22EF} menu");
        }
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        (0..20).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        press(&mut ui, &mut shell, "card-more");
        scroll(&mut ui, &mut shell);
        assert!(press(&mut ui, &mut shell, "Auto-fix CI: off").is_none() && shell.pilot.chats["a"].fix, "the menu flips the chat's switch");
        assert_eq!(shell.notice.as_deref(), Some("Auto-fix CI on for this chat"));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+M".into())], &store, true);
        assert!(!shell.pilot.chats["a"].merge && shell.config.auto_merge, "the hotkey flips the open chat, not the default");
        shell.pilot.chats.get_mut("a").unwrap().stopped = true;
        (0..10).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        press(&mut ui, &mut shell, "card-more");
        scroll(&mut ui, &mut shell);
        assert!(ui.access.iter().any(|a| a.key.contains("Auto-fix CI: stopped after 3 tries")), "the card marks a stopped auto-fix");
        ui.input.scroll = -100.0;
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+S".into())], &store, true), Some(Action::Work(id, text, _)) if id == "a" && text == "/security-review"));
        assert!(matches!(frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+R".into())], &store, true), Some(Action::Work(_, text, _)) if text == "/review"));
        shell.pilot.demo = true;
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+C".into())], &store, true);
        assert_eq!(shell.notice.as_deref(), Some("The demo sends nothing"), "the demo reads no comments");
        shell.open = false;
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Shift+C".into())], &store, true);
        assert!(shell.config.auto_comments, "with no chat open the hotkey flips the default for new chats");
    }

    #[test]
    fn a_chrome_site_card_names_the_site_and_always_keeps_it_in_the_folder() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        let site = |destination: &str| serde_json::json!({"type": "addRules", "rules": [{"toolName": "ClaudeInChromeDomain", "ruleContent": "example.com"}], "behavior": "allow", "destination": destination});
        let input = serde_json::json!({"url": "https://example.com"});
        let p = Permission { request_id: "r".into(), tool: "mcp__claude-in-chrome__navigate".into(), description: "Allow Claude in Chrome to navigate on example.com?".into(), input, tool_use: String::new(), suggestions: serde_json::json!([site("session")]) };
        store.apply("a", AgentEvent::Permission(Some(p)));
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
        assert!(label(&ui, "ask").starts_with("example.com"), "the site leads the request, not the tool name");
        assert_eq!([label(&ui, "allow"), label(&ui, "always"), label(&ui, "deny")], ["Allow example.com once, Ctrl+Y", "Always allow example.com in this folder", "Deny example.com, Ctrl+N"]);
        let at = ui.access.iter().find(|a| a.key == "always").map(|a| a.rect).unwrap();
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(at.x + at.w * 0.5, at.y + at.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        let Some(Action::Respond(_, sent)) = answer else { panic!("Always allow answers with the site rule") };
        assert_eq!(sent["updatedPermissions"], serde_json::json!([site("localSettings")]), "a rule the CLI keeps, not one for this session only");
        (ui.input.cursor, ui.input.pressed) = (None, false);
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+N".into())], &store, true);
        let denied = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        assert!(matches!(denied, Some(Action::Answer(_, false, None))));
    }

    #[test]
    fn a_short_chat_is_a_shorter_card_that_grows_with_its_messages() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        let say = |store: &mut Store, n: usize| (0..n).for_each(|i| store.apply("a", AgentEvent::Text(Message { user: i % 2 == 0, text: format!("line {i}"), thinking: false, id: None, ..Default::default() })));
        say(&mut store, 2);
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Alt+Z".into())], &store, true);
        (0..90).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let short = shell.top().rect.h;
        say(&mut store, 40);
        (0..90).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(short < shell.top().rect.h, "{short} then {}", shell.top().rect.h);
    }

    #[test]
    fn the_resume_offer_answers_resume_or_dismiss() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.resume_offer = Some("Nova closed unexpectedly while 2 chats were running".into());
        frame(&mut ui, &mut shell, Vec::new());
        assert!(ui.access.iter().any(|a| a.key == "resume-offer" && a.role == Role::Alert));
        for (key, resume) in [("dismiss-resume", false), ("resume-chats", true)] {
            let r = ui.access.iter().find(|a| a.key == key).map(|a| a.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let did = frame(&mut ui, &mut shell, Vec::new());
            assert!(matches!(did, Some(Action::Interrupted(r)) if r == resume), "{key}");
            (ui.input.cursor, ui.input.pressed) = (None, false);
            frame(&mut ui, &mut shell, Vec::new());
        }
    }

    #[test]
    fn a_failed_chat_offers_its_cause_a_retry_and_the_log() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Text(Message { user: true, text: "fix it".into(), thinking: false, id: None, ..Default::default() }));
        store.apply("a", AgentEvent::Failed("API error: overloaded".into()));
        store.apply("a", AgentEvent::TurnEnd { duration_ms: 0, windows: Vec::new(), error: true });
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let node = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.rect));
        assert_eq!(node(&ui, "error").map(|n| n.0).as_deref(), Some("Failed: API error: overloaded"));
        let at = node(&ui, "error-retry").unwrap().1;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(at.x + at.w * 0.5, at.y + at.h * 0.5)), true);
        let sent = frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(matches!(sent, Some(Action::Send(id, text)) if id == "a" && text == "fix it"));
        (ui.input.cursor, ui.input.pressed) = (None, false);
        store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(node(&ui, "error").is_none(), "a chat that is working again has no error strip");
    }

    #[test]
    fn a_pending_edit_opens_the_diff_tab_and_allow_sends_only_accepted_hunks() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "manual".into() });
        let old: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        let new = old.replace("line 2\n", "line two\n").replace("line 18\n", "line eighteen\n");
        let input = serde_json::json!({"file_path": "Z:\\nowhere\\a.txt", "old_string": old, "new_string": new});
        let ask = Permission { request_id: "r".into(), tool: "Edit".into(), description: "a.txt".into(), input, tool_use: String::new(), suggestions: Default::default() };
        store.apply("a", AgentEvent::Permission(Some(ask)));
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert_eq!(shell.top().tab, 3, "a pending edit opens the Diff tab");
        let reject = ui.access.iter().find(|a| a.key == "hunk:0:reject").map(|a| a.rect).expect("each hunk can be rejected");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(reject.x + 4.0, reject.y + reject.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        (ui.input.cursor, ui.input.pressed) = (None, false);
        assert_eq!(shell.review.as_ref().map(|r| r.accepted.clone()), Some(vec![false, true]));
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+Y".into())], &store, true);
        let answer = (0..30).find_map(|_| frame_with(&mut ui, &mut shell, Vec::new(), &store, true));
        let Some(Action::Answer(id, true, Some(sent))) = answer else { panic!("Allow sends an edited input") };
        let text = sent["new_string"].as_str().unwrap_or_default();
        assert!(id == "a" && text.contains("line 2\n") && text.contains("line eighteen\n"), "only the accepted hunk is applied");
    }

    #[test]
    fn edit_puts_the_message_in_the_box_and_enter_asks_the_rewind_question() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Text(Message { user: true, text: "fix the loader".into(), id: Some("u1".into()), ..Default::default() }));
        store.apply("a", AgentEvent::Text(Message { text: "Done.".into(), ..Default::default() }));
        shell.open_aimed_with(&mut ui, "a".into(), "my draft");
        let run = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| (0..30).fold(None, |got, i| frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, &store, false).or(got));
        let edit = |ui: &mut Ui, shell: &mut Shell| {
            run(ui, shell, Vec::new());
            let row = ui.access.iter().find(|n| n.key == "row:0").map(|n| n.rect).expect("the user's message shows");
            ui.input.cursor = Some(Vec2::new(row.x + 4.0, row.y + row.h * 0.5));
            run(ui, shell, Vec::new());
            let r = ui.access.iter().find(|n| n.key == "edit:0").map(|n| n.rect).expect("the user's message has an Edit button");
            ui.input.cursor = Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5));
            run(ui, shell, Vec::new());
            ui.input.pressed = true;
            frame_with(ui, shell, Vec::new(), &store, false);
            (ui.input.cursor, ui.input.pressed) = (None, false);
            run(ui, shell, Vec::new());
        };
        edit(&mut ui, &mut shell);
        assert_eq!(ui.inputs[shell.top().input].text(), "fix the loader");
        assert!(ui.access.iter().any(|n| n.key == "edit-cancel"), "the editing row shows with a Cancel");
        run(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert_eq!((ui.inputs[shell.top().input].text(), shell.top().editing.is_none()), ("my draft".to_string(), true), "Esc brings the draft back");
        edit(&mut ui, &mut shell);
        ui.set_input(shell.top().input, "fix the loader, gently");
        run(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(ui.access.iter().any(|n| n.key == "menu:0:Resend"), "Enter asks the rewind question");
        let r = ui.access.iter().find(|n| n.key == "menu:1:Resend and restore files").map(|n| n.rect).unwrap();
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        let picked = frame_with(&mut ui, &mut shell, Vec::new(), &store, false);
        assert!(matches!(picked, Some(Action::Rewind(id, at, true, Some(text))) if id == "a" && at == "u1" && text == "fix the loader, gently"));
        assert_eq!(ui.inputs[shell.top().input].text(), "my draft", "the draft comes back once the edit is sent");
    }

    #[test]
    fn undo_this_turn_shows_only_for_a_finished_turn_that_changed_files_and_asks_before_it_writes() {
        let base = std::env::temp_dir().join(format!("nova-undo-ui-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&base);
        let (work, claude) = (base.join("work"), base.join("claude"));
        let (history, projects) = (claude.join("file-history").join("sess"), claude.join("projects").join("p"));
        [&work, &history, &projects].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        let edited = work.join("edited.txt");
        std::fs::write(history.join("e@v1"), b"a\r\n").unwrap();
        std::fs::write(&edited, b"b\r\n").unwrap();
        let snap = |id: &str, files: Value| serde_json::json!({"type": "file-history-snapshot", "messageId": id, "snapshot": {"trackedFileBackups": files}}).to_string();
        let tracked = serde_json::json!({"edited.txt": {"backupFileName": "e@v1", "version": 1}});
        let lines = [
            snap("u0", tracked.clone()),
            snap("u1", tracked),
            serde_json::json!({"type": "user", "timestamp": "2099-01-01T00:00:00Z", "toolUseResult": {"filePath": edited.to_string_lossy()}}).to_string(),
        ];
        std::fs::write(projects.join("sess.jsonl"), lines.join("\n")).unwrap();
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.roots = vec![claude];
        let mut store = Store::default();
        store.apply("sess", AgentEvent::Init { source: Source::Spawned, folder: work.clone(), model: "m".into(), mode: "auto".into() });
        for (id, text) in [("u0", "look around"), ("u1", "fix it")] {
            store.apply("sess", AgentEvent::Text(Message { user: true, text: text.into(), id: Some(id.into()), ..Default::default() }));
            store.apply("sess", AgentEvent::Text(Message { text: "Done.".into(), ..Default::default() }));
        }
        shell.open_aimed_with(&mut ui, "sess".into(), "");
        let run = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>| (0..30).fold(None, |got, i| frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, store, false).or(got));
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
            let r = ui.access.iter().find(|n| n.key.starts_with(key)).map(|n| n.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            ui.input.cursor = Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5));
            run(ui, shell, store, Vec::new());
            ui.input.pressed = true;
            let got = frame_with(ui, shell, Vec::new(), store, false);
            ui.input.pressed = false;
            run(ui, shell, store, Vec::new()).or(got)
        };
        let open = |ui: &mut Ui, shell: &mut Shell, store: &Store, row: usize| {
            let r = ui.access.iter().find(|n| n.key == format!("row:{row}")).map(|n| n.rect).expect("the message shows");
            ui.input.cursor = Some(Vec2::new(r.x + 4.0, r.y + r.h * 0.5));
            run(ui, shell, store, Vec::new());
            press(ui, shell, store, &format!("rewind:{row}"));
            for _ in 0..200 {
                if shell.planning.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
                run(ui, shell, store, Vec::new());
            }
            ui.access.iter().any(|n| n.key == "menu:2:Undo this turn's file changes")
        };
        let offered = |ui: &mut Ui, shell: &mut Shell, store: &Store, row: usize| {
            let shown = open(ui, shell, store, row);
            run(ui, shell, store, vec![Key::Named(NamedKey::Escape)]);
            shown
        };
        run(&mut ui, &mut shell, &store, Vec::new());
        assert!(!offered(&mut ui, &mut shell, &store, 0), "a turn that changed no files offers no undo");
        store.apply("sess", AgentEvent::Status(crate::agents::Status::Working));
        run(&mut ui, &mut shell, &store, Vec::new());
        assert!(!offered(&mut ui, &mut shell, &store, 2), "not while that turn still runs");
        store.apply("sess", AgentEvent::Status(crate::agents::Status::Waiting));
        store.apply("sess", AgentEvent::Model("codex:gpt-5".into()));
        run(&mut ui, &mut shell, &store, Vec::new());
        assert!(!offered(&mut ui, &mut shell, &store, 2), "not in another provider's chat");
        store.apply("sess", AgentEvent::Model("m".into()));
        assert!(open(&mut ui, &mut shell, &store, 2), "a finished turn that changed a file offers it");
        press(&mut ui, &mut shell, &store, "menu:2:Undo this turn");
        assert!(ui.access.iter().any(|n| n.key == "menu:3:edited.txt"), "the first click lists the files");
        assert_eq!(std::fs::read(&edited).unwrap(), b"b\r\n", "and writes nothing");
        let undone = press(&mut ui, &mut shell, &store, "menu:2:Click again");
        assert!(matches!(&undone, Some(Action::Undone(id, turns, paths, false)) if id == "sess" && turns == &["u1"] && paths == &[edited.clone()]));
        assert_eq!(std::fs::read(&edited).unwrap(), b"a\r\n");
        let back = press(&mut ui, &mut shell, &store, "undo");
        assert!(matches!(back, Some(Action::Undone(_, _, _, true))), "the notice's Undo brings the files back");
        assert_eq!(std::fs::read(&edited).unwrap(), b"b\r\n");
        assert!(open(&mut ui, &mut shell, &store, 2));
        press(&mut ui, &mut shell, &store, "menu:2:Undo this turn");
        press(&mut ui, &mut shell, &store, "menu:2:Click again");
        shell.undo = None;
        assert!(!open(&mut ui, &mut shell, &store, 2) && ui.access.iter().any(|n| n.key == "menu:2:Redo this turn's file changes"), "an undone turn offers its changes back after the notice is gone");
        assert!(matches!(press(&mut ui, &mut shell, &store, "menu:2:Redo this turn"), Some(Action::Undone(_, _, _, true))));
        assert_eq!(std::fs::read(&edited).unwrap(), b"b\r\n");
        _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn plan_and_question_cards_answer_from_the_chat() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "plan".into() });
        let plan = serde_json::json!({"plan": "1. Split the loader\n2. Add tests"});
        store.apply("a", AgentEvent::Permission(Some(Permission { request_id: "p".into(), tool: "ExitPlanMode".into(), description: String::new(), input: plan, tool_use: String::new(), suggestions: Default::default() })));
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
            let r = ui.access.iter().find(|n| n.key == key).map(|n| n.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), store, true);
            (ui.input.cursor, ui.input.pressed) = (None, false);
            action
        };
        let approved = press(&mut ui, &mut shell, &store, "plan:auto");
        assert!(matches!(&approved, Some(Action::Respond(id, r)) if id == "a" && r["updatedPermissions"][0]["mode"] == "acceptEdits"));

        let questions = serde_json::json!({"questions": [{"question": "Which?", "header": "Pick", "options": [{"label": "A"}, {"label": "B"}]}]});
        store.apply("a", AgentEvent::Permission(Some(Permission { request_id: "q".into(), tool: "AskUserQuestion".into(), description: String::new(), input: questions, tool_use: String::new(), suggestions: Default::default() })));
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(press(&mut ui, &mut shell, &store, "question:submit").is_none(), "nothing is sent before an answer");
        press(&mut ui, &mut shell, &store, "option:1");
        let sent = press(&mut ui, &mut shell, &store, "question:submit");
        assert!(matches!(&sent, Some(Action::Respond(_, r)) if r["updatedInput"]["answers"]["Which?"] == "B"));
        press(&mut ui, &mut shell, &store, "option:2");
        frame_with(&mut ui, &mut shell, vec![Key::Text("C".into())], &store, true);
        let typed = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        assert!(matches!(&typed, Some(Action::Respond(_, r)) if r["updatedInput"]["answers"]["Which?"] == "C"), "Enter in the Other field answers with its text");
        assert!(ui.inputs[shell.top().input].text().is_empty(), "the message box is left alone");
    }

    #[test]
    fn two_open_chats_with_question_cards_each_keep_their_own_answer() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        let questions = serde_json::json!({"questions": [{"question": "Which?", "header": "Pick", "options": [{"label": "A"}, {"label": "B"}]}]});
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "default".into() });
            store.apply(id, AgentEvent::Permission(Some(Permission { request_id: format!("q{id}"), tool: "AskUserQuestion".into(), description: String::new(), input: questions.clone(), tool_use: String::new(), suggestions: Default::default() })));
            shell.open_aimed(&mut ui, id.into());
            shell.panels.last_mut().unwrap().pinned = true;
        }
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
            let r = ui.access.iter().find(|n| n.key == key).map(|n| n.rect).unwrap_or_else(|| panic!("{key} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), store, true);
            (ui.input.cursor, ui.input.pressed) = (None, false);
            (0..3).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
            action
        };
        press(&mut ui, &mut shell, &store, "option:1");
        let sent = press(&mut ui, &mut shell, &store, "question:submit");
        assert!(matches!(&sent, Some(Action::Respond(id, r)) if id == "b" && r["updatedInput"]["answers"]["Which?"] == "B"), "the top chat answers");
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        press(&mut ui, &mut shell, &store, "option:0");
        let sent = press(&mut ui, &mut shell, &store, "question:submit");
        assert!(matches!(&sent, Some(Action::Respond(id, r)) if id == "a" && r["updatedInput"]["answers"]["Which?"] == "A"), "the other chat answers too");
    }

    #[test]
    fn claude_card_edits_the_project_settings_file_and_keeps_other_keys() {
        let dir = std::env::temp_dir().join(format!("nova-claude-card-{}", std::process::id()));
        let file = dir.join(".claude").join("settings.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"hooks": {}, "permissions": {"allow": ["Bash(ls)"]}, "env": {"FOO": "1"}}"#).unwrap();
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.open_claude(&mut ui, Some(dir.clone()), true);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let press = |ui: &mut Ui, shell: &mut Shell, label: &str| {
            let r = ui.access.iter().find(|n| n.label == label).map(|n| n.rect).unwrap_or_else(|| panic!("{label} is not on screen"));
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            frame(ui, shell, Vec::new());
            (ui.input.cursor, ui.input.pressed) = (None, false);
        };
        let page = |ui: &mut Ui, shell: &mut Shell, name: &str| {
            click(ui, shell, &format!("claude-page:{name}"));
            (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        };
        assert!(ui.access.iter().any(|n| n.label == "Permission mode") && !ui.access.iter().any(|n| n.label == "Remove Allow Bash(ls)"), "it opens on General");
        page(&mut ui, &mut shell, "Permissions");
        assert!(ui.access.iter().any(|n| n.label == "Remove Allow Bash(ls)"), "the project file's rules are listed");
        press(&mut ui, &mut shell, "Add a deny rule");
        frame(&mut ui, &mut shell, vec![Key::Text("Read(./.env)".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        page(&mut ui, &mut shell, "General");
        press(&mut ui, &mut shell, "Permission mode");
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(read()["permissions"]["defaultMode"].is_null() && shell.top().menu.is_some(), "a choice opens a menu instead of stepping on");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(shell.top().menu.is_none(), "the menu closes once a choice is made");
        page(&mut ui, &mut shell, "Environment");
        press(&mut ui, &mut shell, "Remove variable FOO=1");
        assert_eq!(read()["env"]["FOO"], "1", "the first click on a variable only asks");
        press(&mut ui, &mut shell, "Remove variable FOO=1");
        let saved = read();
        assert_eq!(saved, serde_json::json!({"hooks": {}, "permissions": {"allow": ["Bash(ls)"], "deny": ["Read(./.env)"], "defaultMode": "auto"}}));
        page(&mut ui, &mut shell, "General");
        press(&mut ui, &mut shell, "Sandbox for commands");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        shell.panels.last_mut().unwrap().scroll.target = 9999.0;
        (0..150).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(!ui.access.iter().any(|n| n.label.contains("MCP")), "MCP servers moved to the Connectors card");
        assert!(!ui.access.iter().any(|n| n.label == "Add a hook" || n.label == "Install a plugin" || n.label == "Hooks" || n.label == "Plugins"), "hooks and plugins moved to the Skills and plugins card");
        page(&mut ui, &mut shell, "Subagents");
        press(&mut ui, &mut shell, "Add a subagent");
        frame(&mut ui, &mut shell, vec![Key::Text("reviewer: reviews a diff".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        (0..3).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let fields = ui.access.iter().any(|n| n.label == "Model of reviewer");
        let (saved, made) = (read(), std::fs::read_to_string(dir.join(".claude").join("agents").join("reviewer.md")));
        _ = std::fs::remove_dir_all(&dir);
        assert_eq!(saved["sandbox"], serde_json::json!({"enabled": true}), "a switch is saved as a JSON boolean");
        assert!(made.is_ok_and(|text| text.contains("description: reviews a diff")) && fields, "a new subagent is written and opens for editing");
    }

    #[test]
    fn skills_and_plugins_opens_from_the_more_menu_creates_and_deletes_a_skill_lists_plugins_and_edits_hooks() {
        let home = std::env::temp_dir().join(format!("nova-skills-home-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("skills").join("old")).unwrap();
        std::fs::create_dir_all(home.join("plugins")).unwrap();
        std::fs::write(home.join("skills").join("old").join("SKILL.md"), "---\nname: old\ndescription: An old skill\n---\n").unwrap();
        std::fs::write(home.join("plugins").join("installed_plugins.json"), r#"{"version": 2, "plugins": {"abc@m": [{"scope": "user", "installPath": "C:\\nowhere"}], "hello@m": [{"scope": "user", "installPath": "C:\\nowhere"}]}}"#).unwrap();
        std::fs::write(home.join("settings.json"), r#"{"enabledPlugins": {"hello@m": true}}"#).unwrap();
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:1:Library");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:skills");
        settle(&mut ui, &mut shell);
        settle(&mut ui, &mut shell);
        assert!(shell.top().skills && on(&ui, "skill:user:old"), "the menu item opens the card with the user's skills");
        click(&mut ui, &mut shell, "skill-create");
        frame(&mut ui, &mut shell, vec![Key::Text("notes: Takes notes".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        let made = home.join("skills").join("notes").join("SKILL.md");
        assert!(made.is_file() && shell.top().file.as_ref().is_some_and(|f| f.path == made), "a new skill is written and opens to edit");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "file-close");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "skill-delete:notes");
        assert!(made.is_file(), "the first click only asks");
        click(&mut ui, &mut shell, "skill-delete:notes");
        assert!(!home.join("skills").join("notes").exists() && home.join("skills").join("old").exists());
        click(&mut ui, &mut shell, "skills-section:Browse");
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "browse-head:Most installed on skills.sh") && on(&ui, "browse-install:skill:anthropics/skills/pdf") && on(&ui, "browse:skill:vercel-labs/skills/find-skills"), "Browse opens on the most installed public skills");
        click(&mut ui, &mut shell, "skill-search");
        frame(&mut ui, &mut shell, vec![Key::Text("docx".into())]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "library-online:skills");
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "browse-head:Skills on skills.sh") && on(&ui, "browse-install:skill:anthropics/skills/docx") && !on(&ui, "browse:skill:anthropics/skills/pdf"), "a search lists only what matches");
        std::fs::create_dir_all(home.join("skills").join("docx")).unwrap();
        ui.time += 3.0;
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "browse:skill:anthropics/skills/docx") && !on(&ui, "browse-install:skill:anthropics/skills/docx"), "a skill you already have offers no Install");
        click(&mut ui, &mut shell, "group-tab:plugins");
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "plugin-update:hello@m") && on(&ui, "plugin-uninstall:hello@m") && on(&ui, "plugins-update-all"));
        let rows = |ui: &Ui| ui.access.iter().filter(|n| n.label.starts_with("Plugin ")).map(|n| (n.label.clone(), n.value.clone().unwrap_or_default())).collect::<Vec<_>>();
        let (off, lit) = (("Plugin abc@m".to_string(), "off".to_string()), ("Plugin hello@m".to_string(), "on".to_string()));
        assert_eq!(rows(&ui), [off.clone(), lit.clone()], "in the order they were added, each with a switch");
        click(&mut ui, &mut shell, "library-sort");
        click(&mut ui, &mut shell, "library-sort");
        settle(&mut ui, &mut shell);
        assert_eq!(rows(&ui), [lit, off], "the ones that are on come first");
        let r = ui.access.iter().find(|n| n.label == "Plugin abc@m").unwrap().rect;
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 20.0, r.y + r.h * 0.5)), true);
        frame(&mut ui, &mut shell, Vec::new());
        ui.input.pressed = false;
        frame(&mut ui, &mut shell, Vec::new());
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
        assert_eq!((&saved["enabledPlugins"]["abc@m"], rows(&ui)[0].0.as_str()), (&Value::Bool(true), "Plugin hello@m"), "a switched row waits under the pointer");
        ui.input.cursor = None;
        settle(&mut ui, &mut shell);
        assert_eq!(rows(&ui)[0].0, "Plugin abc@m", "then takes its place");
        click(&mut ui, &mut shell, "skills-section:Hooks");
        settle(&mut ui, &mut shell);
        let r = ui.access.iter().find(|n| n.label == "Add a hook").map(|n| n.rect).expect("the hooks editor is in this card");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame(&mut ui, &mut shell, Vec::new());
        ui.input.pressed = false;
        frame(&mut ui, &mut shell, vec![Key::Text("Stop = say done".into())]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
        _ = std::fs::remove_dir_all(&home);
        assert_eq!(saved["hooks"], serde_json::json!({"Stop": [{"hooks": [{"type": "command", "command": "say done"}]}]}));
        assert_eq!(saved["enabledPlugins"]["hello@m"], true, "other keys are kept");
    }

    #[test]
    fn a_plugin_follows_the_scope_below_until_its_own_scope_sets_it() {
        let v = |on: Option<bool>| on.map_or(serde_json::json!({}), |on| serde_json::json!({"enabledPlugins": {"p": on}}));
        let on = |own, under: &[Option<bool>]| plugin_on(&v(own), &under.iter().map(|u| v(*u)).collect::<Vec<_>>(), "p");
        assert_eq!([on(None, &[]), on(None, &[Some(true)]), on(Some(false), &[Some(true)]), on(None, &[Some(true), Some(false)]), on(None, &[Some(true), None])], [false, true, false, false, true]);
    }

    #[test]
    fn a_collapsed_chat_names_the_todo_in_progress_or_else_the_last_tool_call() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        let current_step = |a: &Agent| super::current_step(a, "auto");
        assert_eq!(current_step(store.get("a").unwrap()), None, "no row before any work");
        store.apply("a", AgentEvent::Step(crate::agents::Step { tool: "Bash".into(), arg: "cargo test\n  --all".into(), ..Default::default() }));
        assert_eq!(current_step(store.get("a").unwrap()).as_deref(), Some("Bash cargo test --all"));
        let todo = |status: &str, active: &str| crate::agents::Todo { id: status.into(), text: "Split the parser".into(), active: active.into(), status: status.into(), at: None };
        store.apply("a", AgentEvent::Todos(vec![todo("completed", ""), todo("in_progress", "Splitting the parser")]));
        assert_eq!(current_step(store.get("a").unwrap()).as_deref(), Some("Splitting the parser"));
        store.apply("a", AgentEvent::Todos(vec![todo("in_progress", "")]));
        assert_eq!(current_step(store.get("a").unwrap()).as_deref(), Some("Split the parser"));
    }

    #[test]
    fn the_settings_card_keeps_one_size_on_every_tab_and_fades_out_whole() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_settings(&mut ui);
        let mut sizes = Vec::new();
        for tab in 0..SETTINGS_TABS.len() {
            shell.settings_tab = tab;
            (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
            sizes.push(shell.top().rect.h);
        }
        assert!(sizes.iter().all(|h| *h == sizes[0] && *h < 560.0), "a short tab leaves space and a long one scrolls: {sizes:?}");
        let names = SETTINGS_TABS.iter().map(|t| format!("settings-tab:{t}")).collect::<Vec<_>>();
        for (name, text) in names.iter().zip(SETTINGS_TABS) {
            let shown = ui.access.iter().find(|a| a.key == *name).unwrap().rect.w;
            assert!(shown >= ui.measure(text, ui.px(13.0), Font::Text), "{text} is cut off");
        }
        let spot = |key: &str| ui.access.iter().find(|a| a.key == key).unwrap().rect;
        let stops: Vec<Rect> = names.iter().map(|n| spot(n)).collect();
        assert!(stops.windows(2).all(|w| w[0].x == w[1].x && w[0].y + w[0].h <= w[1].y), "the sections stand in a column");
        let field = spot("settings-search");
        assert!(field.y == stops[0].y && field.x > stops[0].x + stops[0].w && field.x + field.w < shell.top().rect.x + shell.top().rect.w, "beside a search field over the rows");
        shell.settings_tab = 1;
        frame(&mut ui, &mut shell, Vec::new());
        let card = shell.top().rect;
        ui.input.cursor = Some(Vec2::new(card.x + card.w * 0.5, card.y + card.h * 0.5));
        ui.input.scroll = -100.0;
        (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        frame(&mut ui, &mut shell, Vec::new());
        let card = shell.top().rect;
        let inside = |q: &&crate::ui::Quad| card.contains(Vec2::new(q.rect[0] + q.rect[2] * 0.5, q.rect[1] + q.rect[3] * 0.5));
        let drawn = ui.quads.iter().filter(inside).count();
        assert!(shell.top().closing && drawn > 20, "{drawn} drawn, closing {}", shell.top().closing);
        assert!(ui.quads.iter().filter(inside).all(|q| q.params[3] < 0.9), "the rings round the chosen colours fade with the card");
    }

    #[test]
    fn the_step_line_shows_what_the_setting_picks() {
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        let shown = |store: &Store, kind: &str| current_step(store.get("a").unwrap(), kind);
        assert!(STEP_TEXTS.iter().all(|c| shown(&store, c.1).is_none()), "nothing to show before any work");
        let call = |name: &str, input: Value| serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t", "name": name, "input": input}]}});
        store.apply_line("a", &call("Edit", serde_json::json!({"file_path": "C:\\work\\src\\main.rs"})));
        store.apply_line("a", &call("Bash", serde_json::json!({"command": "cargo test"})));
        store.apply_line("a", &serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "is_error": true, "content": "Exit code 101\nerror: test failed"}]}}));
        store.apply("a", AgentEvent::Text(Message { text: "Two tests fail.\n\nI will fix the **parser** first.".into(), ..Default::default() }));
        store.apply("a", AgentEvent::Todos(vec![crate::agents::Todo { id: "1".into(), text: "Fix".into(), active: "Fixing the parser".into(), status: "in_progress".into(), at: None }]));
        let all: Vec<_> = STEP_TEXTS.iter().map(|c| shown(&store, c.1).unwrap_or_default()).collect();
        assert_eq!(all, ["Fixing the parser", "Bash cargo test", "Edit main.rs", "I will fix the parser first.", "Exit code 101 error: test failed", ""]);
        assert_eq!(shown(&store, "unknown"), shown(&store, "auto"), "a value this version does not know falls back to the default");

        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_settings(&mut ui);
        shell.settings_tab = 1;
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        shell.panels.last_mut().unwrap().scroll.target = 280.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        click(&mut ui, &mut shell, "step");
        assert!(shell.top().menu.is_some(), "the row opens a menu of choices");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.step_text, "tool");
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(shell.top().menu.is_none() && shell.open, "the menu closes and the card stays");
    }

    #[test]
    fn the_frame_rate_row_is_a_dropdown_that_sets_the_rate() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_settings(&mut ui);
        shell.settings_tab = 1;
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let row = ui.access.iter().find(|a| a.key == "toggle:1").expect("the frame rate row");
        assert_eq!((row.label.as_str(), row.value.as_deref()), ("Frame rate", Some("Adaptive")));
        click(&mut ui, &mut shell, "toggle:1");
        assert!(shell.top().menu.is_some(), "the row opens a menu of rates");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.config.frame_rate, "240");
    }

    #[test]
    fn split_view_fills_three_columns_then_two_rows_and_reads_the_drop_zone() {
        let mut grid = Vec::new();
        let out: Vec<Option<String>> = (0..7).map(|i| place(&mut grid, format!("c{i}"))).collect();
        assert_eq!(grid, [["c0", "c3"], ["c1", "c4"], ["c2", "c6"]], "columns first, then a second row, then the last cell is replaced");
        assert_eq!(out[6].as_deref(), Some("c5"));
        assert!(out[..6].iter().all(Option::is_none));
        let cell = Rect::new(100.0, 100.0, 400.0, 200.0);
        let zone = |x: f32, y: f32| zone_at(cell, Vec2::new(x, y));
        assert_eq!((zone(300.0, 200.0), zone(120.0, 200.0), zone(480.0, 200.0), zone(300.0, 110.0), zone(300.0, 290.0)), (Vec2::ZERO, Vec2::NEG_X, Vec2::X, Vec2::NEG_Y, Vec2::Y));
        let two = vec![vec!["a".to_string()], vec!["b".to_string()]];
        assert_eq!(moved(&two, "c", "a", Vec2::Y).unwrap(), [vec!["a", "c"], vec!["b"]]);
        assert_eq!(moved(&two, "b", "a", Vec2::NEG_X).unwrap(), [["b"], ["a"]], "an open chat moves instead of doubling");
        assert_eq!(moved(&two, "c", "b", Vec2::ZERO).unwrap(), [["a"], ["c"]]);
        assert_eq!(moved(&two, "a", "b", Vec2::ZERO).unwrap(), [["b"], ["a"]], "an open chat dropped on the middle of another trades places with it");
        assert!(moved(&grid, "x", "c0", Vec2::X).is_err() && moved(&grid, "x", "c0", Vec2::Y).is_err(), "a full grid takes no more");
    }

    #[test]
    fn console_docks_the_session_list_and_keeps_a_new_chat_prompt_open() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(shell.flat() && shell.covers_scene());
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        assert!(has(&ui, "chrome:sidebar") && !has(&ui, "sessions-new") && !has(&ui, "sessions-fold") && !has(&ui, "sessions-group"));
        assert!(shell.prompt_open() && shell.veil > 0.99, "with no chat open the prompt waits in the middle, as the whole view");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(shell.prompt_open(), "and Esc brings it straight back");
        let keys = vec![Key::Shortcut(shell.config.key("layout").into())];
        assert!(matches!(frame(&mut ui, &mut shell, keys), Some(Action::Tray(TrayEvent::Console))));
    }

    #[test]
    fn console_goes_back_and_forward_through_chats_and_reopens_a_closed_one() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        for id in ["a", "b", "c"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
        }
        let step = |ui: &mut Ui, shell: &mut Shell, mods: winit::keyboard::ModifiersState, key: Option<Key>| {
            ui.input.mods = mods;
            frame_with(ui, shell, key.into_iter().collect(), &store, true);
            ui.input.mods = winit::keyboard::ModifiersState::empty();
            (0..40).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        };
        let (none, ctrl, alt) = (winit::keyboard::ModifiersState::empty(), winit::keyboard::ModifiersState::CONTROL, winit::keyboard::ModifiersState::ALT);
        step(&mut ui, &mut shell, none, None);
        for id in ["a", "b", "c"] {
            shell.open_aimed(&mut ui, id.into());
            step(&mut ui, &mut shell, none, None);
        }
        assert_eq!((shell.pane.as_deref(), shell.trail.join("")), (Some("c"), "abc".into()));
        let (left, right) = (Key::Named(NamedKey::ArrowLeft), Key::Named(NamedKey::ArrowRight));
        step(&mut ui, &mut shell, ctrl, Some(left.clone()));
        step(&mut ui, &mut shell, ctrl, Some(left.clone()));
        assert_eq!(shell.pane.as_deref(), Some("a"));
        step(&mut ui, &mut shell, ctrl, Some(right.clone()));
        assert_eq!((shell.pane.as_deref(), shell.trail.len()), (Some("b"), 3), "moving through the trail adds nothing to it");
        step(&mut ui, &mut shell, none, Some(Key::Text("two words".into())));
        step(&mut ui, &mut shell, ctrl, Some(right));
        assert_eq!(shell.pane.as_deref(), Some("b"), "with text in the box the arrows move by word");
        let button = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| (a.label.clone(), a.rect)).unwrap();
        let (said, r) = button(&ui, "chrome:forward");
        assert_eq!(said, "Next chat · Ctrl+Right");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        ui.input.pressed = false;
        step(&mut ui, &mut shell, none, None);
        assert_eq!(shell.pane.as_deref(), Some("c"), "the button goes there all the same");
        shell.adopt = true;
        shell.open_aimed(&mut ui, "a".into());
        step(&mut ui, &mut shell, none, None);
        assert_eq!(shell.grid.concat(), ["c", "a"]);
        shell.panels.iter_mut().filter(|p| p.aim.as_deref() == Some("a")).for_each(|p| p.closing = true);
        step(&mut ui, &mut shell, none, None);
        assert_eq!((shell.grid.concat(), shell.shut.concat()), (vec!["c".to_string()], "a".into()));
        step(&mut ui, &mut shell, none, Some(Key::Shortcut("Ctrl+Shift+T".into())));
        assert_eq!((shell.grid.concat(), shell.shut.len()), (vec!["c".to_string(), "a".into()], 0), "it comes back beside the open chat");
        shell.binding = Some("back");
        shell.panels.push(Panel { settings: true, ..Panel::default() });
        shell.open = true;
        step(&mut ui, &mut shell, alt, Some(left));
        assert_eq!(shell.config.key("back"), "Alt+Left", "and a chord with an arrow can be set in Settings");
    }

    #[test]
    fn a_folder_row_in_the_docked_list_starts_a_new_chat_in_that_folder() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
        shell.open_aimed(&mut ui, "a".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect);
        let (add, row) = (at(&ui, "group-new:/work/api").unwrap(), at(&ui, "group:/work/api").unwrap());
        let asking = |shell: &Shell| shell.panels.iter().any(|p| p.aim.is_none() && !p.card() && !p.closing);
        assert!(!asking(&shell) && add.y >= row.y && add.x + add.w <= row.x + row.w + 1.0 && add.x > row.x + row.w - 40.0, "the + ends the folder's row: {add:?} {row:?}");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(add.x + add.w * 0.5, add.y + add.h * 0.5)), true);
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(asking(&shell) && shell.config.folder.as_deref() == Some(Path::new("/work/api")), "{:?}", shell.config.folder);
        assert!(at(&ui, "session:a").is_some(), "and the folder stays open");
    }

    #[test]
    fn a_side_card_reaches_the_bottom_when_the_bar_fits_between_it_and_the_list() {
        let store = Store::default();
        let ends = |width: f32| {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
            for i in 0..80 {
                ui.begin(Vec2::new(width, 800.0), 1.0, 0.016);
                if i == 40 {
                    shell.toggle_dashboard(&mut ui);
                }
                shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            }
            let column = shell.column.expect("the card docks on the right");
            for (x, pressed, down) in [(column.x - 4.0, true, true), (column.x - 54.0, false, true), (column.x - 54.0, false, false)] {
                ui.begin(Vec2::new(width, 800.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(Vec2::new(x, 400.0)), pressed, down);
                shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            }
            (column.y + column.h, column.x, shell.span, shell.bar_total, shell.widths[1])
        };
        let (bottom, x, span, total, dragged) = ends(2400.0);
        assert_eq!(dragged, COLUMN + 50.0, "the gap beside the card drags as soon as the card has opened");
        assert_eq!(bottom, 788.0, "a wide window gives the card the full height");
        assert!((span - total) * 0.5 > 308.0 && (span + total) * 0.5 < x, "and the bar sits between the list and the card: {span} {total} {x}");
        let narrow = ends(1000.0);
        assert!(narrow.0 < 740.0, "a narrow one ends it above the bar: {narrow:?}");
    }

    #[test]
    fn a_side_card_takes_the_new_chats_place_in_a_window_too_narrow_for_both() {
        let store = Store::default();
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let rest = |ui: &mut Ui, shell: &mut Shell, wide: f32| {
            for _ in 0..60 {
                ui.begin(Vec2::new(wide, 800.0), 1.0, 0.016);
                shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            }
        };
        let fresh = |shell: &Shell| shell.panels.iter().any(|p| p.fresh() && !p.closing);
        rest(&mut ui, &mut shell, 750.0);
        assert!(fresh(&shell));
        shell.toggle_dashboard(&mut ui);
        rest(&mut ui, &mut shell, 750.0);
        assert!(!fresh(&shell) && shell.side_cell("dashboard").is_some());
        rest(&mut ui, &mut shell, 1600.0);
        assert!(fresh(&shell) && shell.side_cell("dashboard").is_some(), "both show once there is room");
        rest(&mut ui, &mut shell, 750.0);
        shell.toggle_dashboard(&mut ui);
        rest(&mut ui, &mut shell, 750.0);
        assert!(!fresh(&shell));
        shell.toggle_dashboard(&mut ui);
        rest(&mut ui, &mut shell, 750.0);
        assert!(fresh(&shell) && !shell.panels.iter().any(|p| p.side() && !p.closing), "closing the card leaves the new chat");
    }

    #[test]
    fn the_cross_closes_any_stacked_side_card() {
        let store = Store::default();
        for first in ["dashboard", "notes"] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
            let step = |ui: &mut Ui, shell: &mut Shell, at: Option<Vec2>, down: bool| {
                ui.begin(Vec2::new(1600.0, 900.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, down, down);
                shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            };
            (0..40).for_each(|_| step(&mut ui, &mut shell, None, false));
            shell.toggle_dashboard(&mut ui);
            (0..60).for_each(|_| step(&mut ui, &mut shell, None, false));
            shell.toggle_notes(&mut ui);
            (0..60).for_each(|_| step(&mut ui, &mut shell, None, false));
            let cell = shell.side_cell(first).unwrap();
            let cross = ui.access.iter().find(|a| a.label.starts_with("Close this") && cell.contains(Vec2::new(a.rect.x + 2.0, a.rect.y + 2.0))).unwrap().rect;
            let at = Vec2::new(cross.x + cross.w * 0.5, cross.y + cross.h * 0.5);
            step(&mut ui, &mut shell, Some(at), false);
            step(&mut ui, &mut shell, Some(at), true);
            step(&mut ui, &mut shell, Some(at), false);
            (0..60).for_each(|_| step(&mut ui, &mut shell, None, false));
            assert!(shell.side_cell(first).is_none() && shell.stack.len() == 1, "{first} closes: {:?}", shell.stack);
        }
    }

    #[test]
    fn side_cards_stack_drag_their_gap_and_come_back_after_orbit() {
        let store = Store::default();
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let step = |ui: &mut Ui, shell: &mut Shell, tall: f32, at: Option<Vec2>, pressed: bool, down: bool| {
            ui.begin(Vec2::new(1600.0, tall), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, pressed, down);
            shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        };
        let open = |shell: &Shell| shell.panels.iter().filter(|p| p.side() && !p.closing).count();
        (0..40).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
        shell.toggle_dashboard(&mut ui);
        (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
        assert!(shell.panels.iter().any(|p| p.fresh() && !p.closing), "the new chat prompt stays beside the card");
        let alone = shell.side_cell("dashboard").unwrap();
        shell.toggle_notes(&mut ui);
        (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
        let cells = |shell: &Shell| (shell.side_cell("dashboard").unwrap(), shell.side_cell("notes").unwrap());
        let (a, b) = cells(&shell);
        assert!(open(&shell) == 2 && a.y == alone.y && (a.h - b.h).abs() <= 1.0 && b.y == a.y + a.h + 8.0 && b.y + b.h == alone.y + alone.h, "a second card goes below: {a:?} {b:?}");
        assert!(shell.panels.iter().filter(|p| p.side()).all(|p| p.rect.h <= a.h + 1.0));
        let gap = Vec2::new(a.x + 100.0, a.y + a.h + 4.0);
        step(&mut ui, &mut shell, 900.0, Some(gap), true, true);
        step(&mut ui, &mut shell, 900.0, Some(gap + Vec2::new(0.0, 90.0)), false, true);
        assert_eq!(shell.resize, Vec2::Y);
        step(&mut ui, &mut shell, 900.0, Some(gap + Vec2::new(0.0, 90.0)), false, false);
        (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
        let (c, d) = cells(&shell);
        assert!((c.h - a.h - 90.0).abs() <= 1.0 && (b.h - d.h - 90.0).abs() <= 1.0, "the gap drags: {c:?} {d:?}");
        assert_eq!(shell.sessions.sides(), shell.stack, "and the heights are kept");
        shell.config.layout = "orbit".into();
        (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
        assert_eq!(open(&shell), 1, "Orbit floats one of them");
        shell.config.layout = "console".into();
        (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
        assert_eq!((open(&shell), cells(&shell)), (2, (c, d)));
        (0..60).for_each(|_| step(&mut ui, &mut shell, 420.0, None, false, false));
        assert_eq!((open(&shell), shell.side_cell("notes").is_some()), (1, true), "a short window keeps the newest");
        (0..60).for_each(|_| step(&mut ui, &mut shell, 900.0, None, false, false));
        assert_eq!(shell.side_cell("notes").unwrap(), alone, "which takes the whole column");
    }

    #[test]
    fn the_dashboard_lists_what_matters_opens_it_and_keeps_its_sections_in_order() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() });
        }
        for (a, (title, status)) in store.agents.iter_mut().zip([("Fix the login", Status::NeedsPermission), ("Write the docs", Status::Working)]) {
            (a.title, a.status) = (title.into(), status);
        }
        let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>, click: Option<&str>| {
            let at = click.map(|key| ui.access.iter().find(|n| n.key == key).unwrap_or_else(|| panic!("no {key}")).rect).map(|r| Vec2::new(r.x + 20.0, r.y + r.h * 0.5));
            for held in [at.is_some(), false].into_iter().take(1 + at.is_some() as usize) {
                ui.begin(Vec2::new(1600.0, 900.0), 1.0, 0.016);
                (ui.input.cursor, ui.input.pressed, ui.input.down, ui.input.keys) = (at, held, held, if held || at.is_none() { keys.clone() } else { Vec::new() });
                shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            }
        };
        let rest = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| step(ui, shell, Vec::new(), None));
        rest(&mut ui, &mut shell);
        shell.toggle_dashboard(&mut ui);
        rest(&mut ui, &mut shell);
        let label = |ui: &Ui, key: &str| ui.access.iter().find(|n| n.key == key).map(|n| n.label.clone());
        assert!(label(&ui, "dash-needs:a").unwrap().starts_with("Fix the login: permission"));
        assert_eq!((label(&ui, "dash-agents:b").as_deref(), label(&ui, "dash-tasks:none").as_deref()), (Some("Write the docs, api"), Some("No background tasks running")));
        step(&mut ui, &mut shell, Vec::new(), Some("dash-edit"));
        rest(&mut ui, &mut shell);
        step(&mut ui, &mut shell, Vec::new(), Some("dash-show:notes"));
        step(&mut ui, &mut shell, Vec::new(), None);
        step(&mut ui, &mut shell, Vec::new(), Some("dash-up:agents"));
        assert_eq!(shell.config.dashboard, ["usage", "needs", "tasks", "agents", "schedules", "system", "updates"]);
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], None);
        rest(&mut ui, &mut shell);
        assert!(shell.top().dashboard && !shell.top().closing && label(&ui, "dash:notes").is_none(), "Esc leaves the editing, not the card");
        assert!(label(&ui, "dash:agents").is_some());
        step(&mut ui, &mut shell, Vec::new(), Some("dash-agents:b"));
        rest(&mut ui, &mut shell);
        assert_eq!(shell.top().aim.as_deref(), Some("b"), "an item opens its chat");
        assert!(shell.panels.iter().any(|p| p.dashboard && !p.closing), "and the dashboard stays beside it");
    }

    #[test]
    fn attached_images_stay_inside_the_card_and_scroll_sideways() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        shell.panels.last_mut().unwrap().images = (0..30).map(|i| PathBuf::from(format!("shot{i}.png"))).collect();
        (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let card = shell.panels.last().unwrap().rect;
        let shots = |ui: &Ui| ui.access.iter().filter(|a| a.key.starts_with("image:")).map(|a| (a.key.clone(), a.rect)).collect::<Vec<_>>();
        let seen = shots(&ui);
        assert!(seen.len() < 30 && seen.iter().all(|s| s.1.x >= card.x && s.1.x + s.1.w <= card.x + card.w), "{seen:?} in {card:?}");
        assert_eq!(seen.last().unwrap().0, "image:29", "a new image scrolls the row to its end");
        let over = seen[0].1;
        for _ in 0..60 {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(over.x + 4.0, over.y + 4.0)), 3.0);
            shell.build(&mut ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
        assert_eq!(shots(&ui)[0].0, "image:0", "and the wheel scrolls it back");
        for _ in 0..60 {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pan) = (Some(Vec2::new(over.x + 4.0, over.y + 4.0)), -3.0);
            shell.build(&mut ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        }
        assert_eq!(shots(&ui).last().unwrap().0, "image:29", "a sideways swipe scrolls it too");
    }

    #[test]
    fn console_keeps_the_message_box_in_the_bar_and_opens_it_on_a_click_or_a_key() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        shell.open_aimed(&mut ui, "a".into());
        let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect);
        let run = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| (0..40).for_each(|i| drop(frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, &store, true)));
        run(&mut ui, &mut shell, Vec::new());
        let (bar, mic, icon) = (shell.field.unwrap().0, at(&ui, "dictate").unwrap(), at(&ui, "compose").unwrap());
        assert!(!shell.compose && at(&ui, "bar:0").is_some() && bar.h == 40.0, "closed, it is an icon in the bar");
        assert!(mic.x > icon.x + icon.w - 1.0 && mic.x + mic.w < bar.x + bar.w && mic.y > bar.y && mic.y + mic.h < bar.y + bar.h, "with the microphone as the button after it: {mic:?} {icon:?} {bar:?}");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(icon.x + icon.w * 0.5, icon.y + icon.h * 0.5)), true);
        run(&mut ui, &mut shell, Vec::new());
        let (wide, mic) = (shell.field.unwrap().0, at(&ui, "dictate").unwrap());
        assert!(shell.compose && at(&ui, "bar:0").is_none() && at(&ui, "compose").is_none() && wide.w > bar.w + 100.0, "a click opens it over the whole bar");
        assert!(mic.x + mic.w < wide.x + wide.w && mic.x > wide.x + wide.w - 90.0, "and the microphone rides its right end");
        let send = at(&ui, "send").unwrap();
        assert!(send.x >= mic.x + mic.w && send.x + send.w < wide.x + wide.w, "with the send button after it: {mic:?} {send:?} {wide:?}");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(700.0, 300.0)), true);
        run(&mut ui, &mut shell, Vec::new());
        assert!(!shell.compose && at(&ui, "bar:0").is_some(), "a click elsewhere closes it");
        run(&mut ui, &mut shell, vec![Key::Text("h".into())]);
        assert!(shell.compose && ui.inputs[shell.panels.last().unwrap().input].text() == "h", "and typing opens it again with the key kept");
        let closed = at(&ui, "dictate").unwrap();
        run(&mut ui, &mut shell, vec![Key::Text("a long draft ".repeat(40))]);
        assert!(at(&ui, "dictate").unwrap().y < closed.y, "in the open box it stays on the first line");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(700.0, 100.0)), true);
        run(&mut ui, &mut shell, Vec::new());
        let (bar, mic) = (shell.field.unwrap().0, at(&ui, "dictate").unwrap());
        assert!(!shell.compose && mic.y > bar.y && mic.y + mic.h < bar.y + bar.h, "a draft of many lines leaves the microphone in the closed bar: {mic:?} {bar:?}");
        let input = shell.panels.last().unwrap().input;
        for (draft, images) in [("", 0), ("one line", 0), ("one\ntwo", 0), ("one\ntwo\nthree", 0), ("one line", 1), ("one\ntwo", 2)] {
            ui.set_input(input, draft);
            shell.panels.last_mut().unwrap().images = (0..images).map(|k| format!("shot{k}.png").into()).collect();
            run(&mut ui, &mut shell, Vec::new());
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(700.0, 100.0)), true);
            run(&mut ui, &mut shell, Vec::new());
            let (Some(mic), Some(icon)) = (at(&ui, "dictate"), at(&ui, "compose")) else { panic!("{draft:?} with {images} images opened the box: {}", shell.compose) };
            let middle = |r: Rect| r.y + r.h * 0.5;
            assert!(!shell.compose && (middle(mic) - middle(icon)).abs() <= 1.0, "{draft:?} with {images} images: the microphone is level with the pencil: {mic:?} {icon:?}");
        }
    }

    #[test]
    fn the_send_button_does_what_enter_does_in_every_message_box() {
        for layout in ["orbit", "console"] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
            let mut store = Store::default();
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
            store.apply("a", AgentEvent::Status(crate::agents::Status::Waiting));
            let run = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>| (0..40).map(|i| frame_with(ui, shell, if i == 0 { keys.clone() } else { Vec::new() }, store, true)).fold(None, Option::or);
            let press = |ui: &mut Ui, shell: &mut Shell, store: &Store| {
                let r = ui.access.iter().find(|a| a.key == "send").expect("the box has a send button").rect;
                (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
                run(ui, shell, store, Vec::new())
            };
            let state = |ui: &Ui| ui.access.iter().find(|a| a.key == "send").map(|a| (a.label.clone(), a.value.is_some()));
            shell.open_aimed(&mut ui, "a".into());
            run(&mut ui, &mut shell, &store, vec![Key::Text("x".into())]);
            run(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Backspace)]);
            assert_eq!(state(&ui), Some(("Send (Enter)".into(), true)), "{layout}: nothing to send yet");
            assert!(press(&mut ui, &mut shell, &store).is_none() && shell.prompt_open(), "{layout}: so a click does nothing");
            run(&mut ui, &mut shell, &store, vec![Key::Text("fix it".into())]);
            assert!(matches!(press(&mut ui, &mut shell, &store), Some(Action::Send(id, text)) if id == "a" && text == "fix it"), "{layout}");
            assert!(ui.inputs[shell.top().input].text().is_empty() && shell.open, "{layout}: the box is empty and keeps the focus");
            store.apply("a", AgentEvent::Status(crate::agents::Status::Working));
            run(&mut ui, &mut shell, &store, vec![Key::Text("then this".into())]);
            assert!(state(&ui).unwrap().0.starts_with("Send when this turn ends"), "{layout}");
            assert!(press(&mut ui, &mut shell, &store).is_none() && shell.has_queued("a"), "{layout}: a busy chat holds it, as Enter does");
            shell.open_prompt(&mut ui, "");
            run(&mut ui, &mut shell, &store, vec![Key::Text("a new one".into())]);
            assert!(matches!(press(&mut ui, &mut shell, &store), Some(Action::Launch(text)) if text == "a new one"), "{layout}");
        }
    }

    #[test]
    fn the_console_bar_leaves_no_microphone_gap_for_a_chat_that_takes_no_messages() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "helper".into(), model: None });
        shell.open_aimed(&mut ui, "child".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let at = |key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect);
        let (bar, icon) = (shell.field.unwrap().0, at("compose").unwrap());
        assert!(at("dictate").is_none() && bar.x + bar.w - (icon.x + icon.w) < 8.0, "the pencil ends the bar: {icon:?} {bar:?}");
    }

    #[test]
    fn a_subagent_pane_takes_typing_and_dictation_and_sends_through_the_main_agent() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        store.apply("a", AgentEvent::Subagent { id: "child".into(), title: "helper".into(), model: None });
        store.apply("child", AgentEvent::AgentId("a1b2".into()));
        shell.open_aimed(&mut ui, "child".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let prompt = ui.access.iter().find(|a| a.key == "prompt").unwrap();
        assert!(ui.access.iter().any(|a| a.key == "dictate") && prompt.label.starts_with("Message helper"), "{}", prompt.label);
        frame_with(&mut ui, &mut shell, vec![Key::Text("/go".into())], &store, true);
        assert!(shell.compose && shell.shown.is_empty(), "typing opens the box, and a slash is plain text here");
        let action = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        assert!(matches!(action, Some(Action::Send(id, text)) if id == "a" && crate::agents::relay::shown(&text).as_deref() == Some("to helper: /go")));
    }

    #[test]
    fn a_dropped_chat_lands_without_moving_the_open_pane_again() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        }
        shell.open_aimed(&mut ui, "a".into());
        let mut step = |shell: &mut Shell, at: Vec2, pressed: bool, down: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(at), pressed, down);
            shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
            (shell.panels.iter().find(|p| p.aim.as_deref() == Some("a")).unwrap().rect, ui.access.iter().find(|n| n.key == "session:b").map(|n| n.rect))
        };
        let idle = Vec2::new(900.0, 20.0);
        let row = (0..60).map(|_| step(&mut shell, idle, false, false).1).last().flatten().expect("the row of b");
        let whole = shell.berths["a"].cell;
        let (from, edge) = (Vec2::new(row.x + 40.0, row.y + row.h * 0.5), Vec2::new(whole.x + whole.w - 20.0, whole.y + whole.h * 0.5));
        step(&mut shell, from, true, true);
        let aside = (0..60).map(|_| step(&mut shell, edge, false, true).0).last().unwrap();
        assert!(shell.ghost.is_some() && aside.w < whole.w * 0.6, "the pane makes room while the chat is held over its edge: {aside:?}");
        for f in 0..30 {
            let now = step(&mut shell, edge, false, false).0;
            assert!((now.x - aside.x).abs() < 1.0 && (now.w - aside.w).abs() < 1.0, "frame {f} after the drop moves the pane: {now:?} from {aside:?}");
        }
        assert_eq!(shell.grid, [["a"], ["b"]]);
    }

    #[test]
    fn a_dragged_chat_shows_a_ghost_in_the_slot_it_will_take_and_each_pane_keeps_its_own_stats() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        }
        shell.open_aimed(&mut ui, "a".into());
        let run = |ui: &mut Ui, shell: &mut Shell, at: Option<Vec2>| {
            for _ in 0..60 {
                ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                ui.input.cursor = at;
                shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            }
        };
        let pane = |shell: &Shell, id: &str| shell.panels.iter().find(|p| !p.closing && p.aim.as_deref() == Some(id)).unwrap().rect;
        run(&mut ui, &mut shell, None);
        let whole = shell.berths["a"].cell;
        let right = Some(Vec2::new(whole.x + whole.w - 20.0, whole.y + whole.h * 0.5));
        shell.sessions.drag = Some("b".into());
        run(&mut ui, &mut shell, right);
        let (ghost, aside) = (shell.ghost.expect("a ghost while dragging"), pane(&shell, "a"));
        assert!(ghost.x > whole.x + whole.w * 0.4 && ghost.x + ghost.w == whole.x + whole.w && aside.x + aside.w <= ghost.x, "the open pane moves aside for it: {ghost:?} {aside:?}");
        assert_eq!(shell.grid, [["a"]], "and nothing is placed before the drop");
        (shell.sessions.drag, shell.sessions.dropped) = (None, Some("b".into()));
        run(&mut ui, &mut shell, right);
        assert!(shell.ghost.is_none() && shell.grid == [["a"], ["b"]], "{:?}", shell.grid);
        let rows: Vec<Rect> = ui.access.iter().filter(|n| n.key.starts_with("stats")).map(|n| n.rect).collect();
        let inside = |row: &Rect, id: &str| pane(&shell, id).intersect(row) == *row;
        assert!(rows.len() == 2 && rows.iter().any(|r| inside(r, "a")) && rows.iter().any(|r| inside(r, "b")), "each pane holds its own stats row: {rows:?}");
        assert!(ui.quads.iter().any(|q| q.border[..3] == super::super::IN_USE[..3] && q.rect[0] == pane(&shell, "b").x), "the pane in use has a blue outline");
        shell.notice = Some("A column holds 2 chats".into());
        run(&mut ui, &mut shell, None);
        let said = ui.access.iter().find(|n| n.key == "notice").expect("the notice").rect;
        let plate = ui.quads.iter().rposition(|q| q.params[2] == 2.0 && q.rect[1] < said.y && q.rect[0] < said.x).expect("a plate behind the notice");
        let tile = ui.quads.iter().rposition(|q| q.rect[2] > 300.0 && q.rect[3] > 200.0).unwrap();
        assert!(plate > tile && said.y + said.h <= shell.field.unwrap().0.y, "the notice sits on its own plate over the panes and above the bar");
    }

    #[test]
    fn a_pane_moves_by_its_title_and_fills_the_window_without_the_list_while_its_text_wraps_once() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        for id in ["a", "b"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
            store.apply(id, AgentEvent::Text(crate::agents::Message { text: "Words that wrap. ".repeat(60), ..Default::default() }));
        }
        shell.open_aimed(&mut ui, "a".into());
        let mut step = |shell: &mut Shell, at: Option<Vec2>, pressed: bool, down: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, pressed, down);
            shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        };
        (0..60).for_each(|_| step(&mut shell, None, false, false));
        shell.sessions.dropped = Some("b".into());
        let c = shell.berths["a"].cell;
        step(&mut shell, Some(Vec2::new(c.x + c.w - 20.0, c.y + c.h * 0.5)), false, false);
        (0..60).for_each(|_| step(&mut shell, None, false, false));
        assert_eq!(shell.grid, [["a"], ["b"]]);
        let title = |shell: &Shell, id: &str| shell.panels.iter().find(|p| p.aim.as_deref() == Some(id)).map(|p| Vec2::new(p.handle.x + 10.0, p.handle.y + p.handle.h * 0.5)).unwrap();
        let from = title(&shell, "a");
        step(&mut shell, Some(from), true, true);
        step(&mut shell, Some(from + 2.0), false, true);
        assert!(shell.sessions.drag.is_none(), "a press that barely moves drags nothing");
        step(&mut shell, Some(from + 2.0), false, false);
        assert_eq!(shell.grid, [["a"], ["b"]]);
        for (zone, want) in [(0.95, [["b"], ["a"]]), (0.5, [["a"], ["b"]])] {
            let (from, over) = (title(&shell, "a"), shell.berths["b"].cell);
            let to = Vec2::new(over.x + over.w * if want[0] == ["b"] { zone } else { 1.0 - zone }, over.y + over.h * 0.5);
            step(&mut shell, Some(from), true, true);
            (0..30).for_each(|_| step(&mut shell, Some(to), false, true));
            assert!(shell.ghost.is_some(), "the slot it will take is outlined");
            step(&mut shell, Some(to), false, false);
            (0..60).for_each(|_| step(&mut shell, None, false, false));
            assert!(shell.grid == want && shell.berths.len() == 2, "{:?}", shell.grid);
        }
        for open in [false, true] {
            shell.sessions.open = open;
            let mut widths: Vec<f32> = Vec::new();
            for _ in 0..40 {
                step(&mut shell, None, false, false);
                widths.push(shell.panels.iter().find(|p| p.aim.as_deref() == Some("a")).unwrap().text_w);
            }
            widths.dedup();
            assert!(widths.len() <= 2, "the text wraps again once, not on every frame: {widths:?}");
            let (a, b) = (shell.berths["a"].cell, shell.berths["b"].cell);
            assert_eq!((a.x, b.x + b.w), (if open { 12.0 + SIDEBAR + 8.0 } else { 12.0 }, 1268.0), "the panes take the room the list leaves");
        }
    }

    #[test]
    fn a_dragged_plus_places_a_new_chat_pane_that_becomes_the_chat_in_its_slot() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        let init = || AgentEvent::Init { source: Source::Spawned, folder: "/work/api".into(), model: "m".into(), mode: "manual".into() };
        store.apply("a", init());
        shell.open_aimed(&mut ui, "a".into());
        let step = |ui: &mut Ui, shell: &mut Shell, store: &Store, keys: Vec<Key>, at: Option<Vec2>, pressed: bool, down: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down, ui.input.keys) = (at, pressed, down, keys);
            let action = shell.build(ui, View { store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
            action
        };
        let rest = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..60).for_each(|_| drop(step(ui, shell, store, Vec::new(), None, false, false)));
        let drag = |ui: &mut Ui, shell: &mut Shell, store: &Store, x: f32| {
            let add = ui.access.iter().find(|n| n.key == "group-new:/work/api").map(|n| n.rect).unwrap();
            let cell = shell.berths["a"].cell;
            let to = Some(Vec2::new(cell.x + cell.w * x, cell.y + cell.h * 0.5));
            step(ui, shell, store, Vec::new(), Some(Vec2::new(add.x + 6.0, add.y + 6.0)), true, true);
            (0..30).for_each(|_| drop(step(ui, shell, store, Vec::new(), to, false, true)));
            assert!(shell.ghost.is_some() && shell.veil == 0.0, "the open chat stays and the slot is outlined");
            (0..2).for_each(|_| drop(step(ui, shell, store, Vec::new(), to, false, false)));
            rest(ui, shell, store);
        };
        rest(&mut ui, &mut shell, &store);
        drag(&mut ui, &mut shell, &store, 0.95);
        let empty = |shell: &Shell| shell.panels.iter().filter(|p| p.spot() == Some(FRESH) && !p.closing).count();
        assert_eq!((shell.grid.clone(), empty(&shell)), (vec![vec!["a".to_string()], vec![FRESH.to_string()]], 1));
        assert!(shell.veil == 0.0 && !shell.compose && shell.top().slotted && shell.config.folder.as_deref() == Some(Path::new("/work/api")));
        assert!(ui.access.iter().any(|n| n.key == "new-chat-close") && shell.sessions.grid() == [["a"]], "an empty pane is not kept for the next start");
        drag(&mut ui, &mut shell, &store, 0.05);
        assert_eq!((shell.grid.clone(), empty(&shell)), (vec![vec![FRESH.to_string()], vec!["a".to_string()]], 1), "a second drop moves the one empty pane");
        let cell = shell.berths[FRESH].cell;
        for key in ["prompt", "send", "dictate"] {
            let at = ui.access.iter().find(|n| n.key == key).map(|n| n.rect).unwrap();
            assert!(at.intersect(&cell) == at && at.y + at.h < cell.y + cell.h, "{key} is inside the new pane: {at:?} {cell:?}");
        }
        assert!(!ui.access.iter().any(|n| n.key == "compose"), "the bar offers no second box");
        step(&mut ui, &mut shell, &store, vec![Key::Text("build it".into())], None, false, false);
        let sent = step(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Enter)], None, false, false);
        assert!(matches!(sent, Some(Action::Launch(p)) if p == "build it"));
        rest(&mut ui, &mut shell, &store);
        assert_eq!(shell.berths[FRESH].cell.x, cell.x, "the slot waits for a chat that starts slowly");
        store.apply("b", init());
        shell.open_aimed_with(&mut ui, "b".into(), "");
        rest(&mut ui, &mut shell, &store);
        let now = shell.berths["b"].cell;
        assert!(shell.grid == [["b"], ["a"]] && (now.x, now.w) == (cell.x, cell.w), "the chat takes the slot: {:?}", shell.grid);
        store.apply("b2", init());
        shell.aim_at("b", "b2");
        rest(&mut ui, &mut shell, &store);
        assert_eq!(shell.grid, [["b2"], ["a"]], "a new session of the chat keeps the slot");
        shell.aim_at("b2", "b");
        rest(&mut ui, &mut shell, &store);
        drag(&mut ui, &mut shell, &store, 0.95);
        assert_eq!(shell.grid.len(), 3);
        step(&mut ui, &mut shell, &store, vec![Key::Named(NamedKey::Escape)], None, false, false);
        rest(&mut ui, &mut shell, &store);
        assert!(shell.grid == [["b"], ["a"]] && empty(&shell) == 0, "Esc gives the room back: {:?}", shell.grid);
        (shell.grid, shell.restore, shell.grid_wait) = (vec![vec!["gone".into()], vec!["b".into()], vec!["a".into()]], vec!["gone".into()], 30.0);
        drag(&mut ui, &mut shell, &store, 0.95);
        assert!(shell.grid == [["b"], ["a"], [FRESH]] && shell.restore.is_empty(), "a saved chat that has not come back leaves its room: {:?}", shell.grid);
    }

    #[test]
    fn the_preview_opens_beside_the_messages_and_its_divider_drags_while_the_text_wraps_once() {
        for layout in ["orbit", "console"] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
            let mut store = Store::default();
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
            store.apply("a", AgentEvent::Text(Message { text: "Words that wrap. ".repeat(60), ..Default::default() }));
            shell.open_aimed(&mut ui, "a".into());
            shell.panels.last_mut().unwrap().expanded = true;
            shell.previews.page("a").started = true;
            let step = |ui: &mut Ui, shell: &mut Shell, wide: f32, key: &str, at: Option<Vec2>, down: bool| {
                ui.begin(Vec2::new(wide, 800.0), 1.0, 0.016);
                ui.input.keys = if key.is_empty() { Vec::new() } else { vec![Key::Shortcut(key.into())] };
                (ui.input.cursor, ui.input.pressed, ui.input.down) = (at, at.is_some() && down && !ui.input.down, down);
                shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                ui.end();
            };
            let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| a.rect);
            (0..60).for_each(|_| step(&mut ui, &mut shell, 1280.0, "", None, false));
            let before = shell.top().rect.w;
            let mut widths = Vec::new();
            for i in 0..60 {
                step(&mut ui, &mut shell, 1280.0, if i == 0 { "Ctrl+6" } else { "" }, None, false);
                widths.push(shell.top().text_w);
            }
            widths.dedup();
            assert!(widths.len() <= 3, "{layout}: {widths:?}");
            let (row, page, card) = (at(&ui, "row:0").expect("the messages stay"), at(&ui, "preview-address").unwrap(), shell.top().rect);
            assert!(row.x + row.w < page.x && page.x + page.w < card.x + card.w, "{layout}: {row:?} {page:?} {card:?}");
            assert!((layout == "orbit") == (card.w > before), "an Orbit card grows, a pane keeps its place");
            if let Some((_, to, _)) = shell.field {
                assert!(to.x >= card.x && to.x + to.w < page.x, "the message box sits under the messages: {to:?}");
            }
            let left = at(&ui, "preview-close").unwrap();
            let sash = Vec2::new(shell.top().rect.x + ui.px(CARD_GLASS).round() + ui.px(S24) + shell.top().text_w + 20.0 - ui.px(CARD_GLASS).round(), left.y + 100.0);
            let share = shell.config.preview_share;
            step(&mut ui, &mut shell, 1280.0, "", Some(sash), false);
            assert_eq!(shell.resize, Vec2::X, "{layout}: the divider shows the resize cursor");
            step(&mut ui, &mut shell, 1280.0, "", Some(sash), true);
            step(&mut ui, &mut shell, 1280.0, "", Some(sash - Vec2::new(100.0, 0.0)), true);
            assert!(shell.config.preview_share > share && shell.divide.is_some(), "{layout}");
            step(&mut ui, &mut shell, 1280.0, "", Some(sash - Vec2::new(2000.0, 0.0)), true);
            step(&mut ui, &mut shell, 1280.0, "", None, false);
            step(&mut ui, &mut shell, 1280.0, "", None, false);
            assert!(shell.divide.is_none() && (shell.top().text_w - SIDE_LEAST).abs() < 1.5, "{layout}: the messages keep their least width: {}", shell.top().text_w);
            step(&mut ui, &mut shell, 1280.0, "Ctrl+4", None, false);
            (0..60).for_each(|_| step(&mut ui, &mut shell, 1280.0, "", None, false));
            assert!(shell.top().tab == 3 && at(&ui, "preview-address").is_some(), "{layout}: another view opens beside the page");
            step(&mut ui, &mut shell, 1280.0, "Ctrl+1", None, false);
            (0..60).for_each(|_| step(&mut ui, &mut shell, 560.0, "", None, false));
            assert!(at(&ui, "preview-address").is_some() && at(&ui, "row:0").is_none(), "{layout}: a narrow card shows the page alone");
            step(&mut ui, &mut shell, 560.0, "Ctrl+1", None, false);
            (0..60).for_each(|_| step(&mut ui, &mut shell, 560.0, "", None, false));
            assert!(at(&ui, "preview-address").is_none() && at(&ui, "row:0").is_some(), "{layout}: and goes back to the messages");
            step(&mut ui, &mut shell, 560.0, "Ctrl+6", None, false);
            step(&mut ui, &mut shell, 560.0, "", None, false);
            assert!(shell.previews.shows("a"));
            step(&mut ui, &mut shell, 560.0, "Ctrl+6", None, false);
            assert!(!shell.previews.shows("a"), "{layout}: the same key closes it");
        }
    }

    #[test]
    fn the_chrome_view_opens_on_first_use_and_stays_closed_once_closed() {
        for layout in ["orbit", "console"] {
            let line = |store: &mut Store, v: Value| store.apply_line("a", &v);
            let act = |store: &mut Store, id: &str| {
                line(store, serde_json::json!({"type": "assistant", "message": {"id": id, "content": [{"type": "tool_use", "id": id, "name": "mcp__claude-in-chrome__computer", "input": {"action": "left_click"}}]}}));
                line(store, serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": [{"type": "text", "text": "Tab Context:\n- Executed on tabId: 1\n  tabId 1: \"Shop\" (\"https://shop.example/\")"}]}]}}));
            };
            let step = |ui: &mut Ui, shell: &mut Shell, store: &Store, wide: f32, key: &str, press: &str| {
                let spot = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| Vec2::new(a.rect.x + a.rect.w * 0.5, a.rect.y + a.rect.h * 0.5));
                let at = (!press.is_empty()).then(|| spot(ui, press).unwrap_or_else(|| panic!("{layout}: {press} is not on screen")));
                let mut done = None;
                for i in 0..60 {
                    ui.begin(Vec2::new(wide, 800.0), 1.0, 0.016);
                    ui.input.keys = if i == 0 && !key.is_empty() { vec![Key::Shortcut(key.into())] } else { Vec::new() };
                    (ui.input.cursor, ui.input.pressed) = (at, at.is_some() && i == 0);
                    done = done.or(shell.build(ui, View { store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None }));
                    ui.end();
                }
                done
            };
            let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key.split('@').next() == Some(key));
            let start = |store: &Store| {
                let mut ui = Ui::new();
                let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
                shell.open_aimed(&mut ui, "a".into());
                shell.panels.last_mut().unwrap().expanded = true;
                step(&mut ui, &mut shell, store, 1280.0, "", "");
                (ui, shell)
            };
            let mut store = Store::default();
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
            store.apply("a", AgentEvent::Text(Message { text: "Hello".into(), ..Default::default() }));
            let (mut ui, mut shell) = start(&store);
            step(&mut ui, &mut shell, &store, 1280.0, "Ctrl+6", "");
            assert!(has(&ui, "preview-address") && !has(&ui, "aside:Chrome"), "{layout}: no switch before Chrome was used");
            step(&mut ui, &mut shell, &store, 1280.0, "Ctrl+6", "");

            act(&mut store, "t1");
            step(&mut ui, &mut shell, &store, 1280.0, "", "");
            assert!(shell.previews.shows("a") && has(&ui, "chrome-site") && has(&ui, "row:0"), "{layout}: it opens beside the messages by itself");
            assert!(ui.access.iter().any(|a| a.key.starts_with("chrome-doing") && a.label == "Clicking \u{b7} shop.example"), "{layout}");
            assert!(matches!(step(&mut ui, &mut shell, &store, 1280.0, "", "chrome-stop"), Some(Action::Stop(id)) if id == "a"), "{layout}");
            step(&mut ui, &mut shell, &store, 1280.0, "", "aside:Preview");
            assert!(has(&ui, "preview-address") && !has(&ui, "chrome-site"), "{layout}: the switch");
            step(&mut ui, &mut shell, &store, 1280.0, "", "aside:Chrome");
            step(&mut ui, &mut shell, &store, 1280.0, "", "chrome-close");
            act(&mut store, "t2");
            step(&mut ui, &mut shell, &store, 1280.0, "", "");
            assert!(!shell.previews.shows("a"), "{layout}: closed, it stays closed");
            step(&mut ui, &mut shell, &store, 1280.0, "", "card-preview");
            assert!(has(&ui, "chrome-site"), "{layout}: the globe opens it again");

            store.apply("a", AgentEvent::Status(Status::Waiting));
            let (_, shell) = start(&store);
            assert!(!shell.previews.shows("a"), "{layout}: an old chat that used Chrome does not open it");

            store.apply("a", AgentEvent::Status(Status::Working));
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
            shell.open_aimed(&mut ui, "a".into());
            shell.panels.last_mut().unwrap().expanded = true;
            step(&mut ui, &mut shell, &store, 560.0, "", "");
            assert!(!shell.previews.shows("a") && has(&ui, "row:0"), "{layout}: no room for both");
        }
    }

    #[test]
    fn the_simulator_view_shows_its_screen_beside_the_messages_and_lists_the_simulators() {
        let picture = std::env::temp_dir().join(format!("nova-phone-{}.png", std::process::id()));
        image::RgbImage::from_fn(60, 130, |x, y| image::Rgb([x as u8, y as u8, 90])).save(&picture).unwrap();
        for layout in ["orbit", "console"] {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { layout: layout.into(), ..Config::default() });
            let mut store = Store::default();
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
            store.apply("a", AgentEvent::Text(Message { text: "Hello".into(), ..Default::default() }));
            shell.open_aimed(&mut ui, "a".into());
            shell.panels.last_mut().unwrap().expanded = true;
            shell.previews.phones.demo(&picture);
            let at = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).map(|a| a.rect);
            let step = |ui: &mut Ui, shell: &mut Shell, key: &str, press: &str, wanted: &str| {
                let spot = (!press.is_empty()).then(|| at(ui, press).map(|r| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)).unwrap_or_else(|| panic!("{layout}: {press} is not on screen")));
                for i in 0..400 {
                    ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
                    ui.input.keys = if i == 0 && !key.is_empty() { vec![Key::Shortcut(key.into())] } else { Vec::new() };
                    (ui.input.cursor, ui.input.pressed) = (spot, spot.is_some() && i == 0);
                    shell.build(ui, View { store: &store, now: 0, hover: None, live: &|_| true, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
                    ui.end();
                    if i > 40 && at(ui, wanted).is_some() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(if i > 40 { 5 } else { 0 }));
                }
                panic!("{layout}: {wanted} never came");
            };
            step(&mut ui, &mut shell, "", "", "card-preview");
            step(&mut ui, &mut shell, "Ctrl+6", "", "simulator-screen");
            let (screen, words) = (at(&ui, "simulator-screen").unwrap(), at(&ui, "row:0").expect("the messages stay"));
            assert!(words.x + words.w < screen.x && (screen.w / screen.h - 60.0 / 130.0).abs() < 0.01, "{layout}: {screen:?}");
            assert!(at(&ui, "simulator-home").is_some() && at(&ui, "simulator-off").is_some() && at(&ui, "chrome-site").is_none());
            step(&mut ui, &mut shell, "", "simulator-pick", "simulator:00000002-0000-0000-0000-000000000000");
            assert!(at(&ui, "simulator-screen").is_none(), "{layout}: the list takes the picture's place");
            step(&mut ui, &mut shell, "", "simulator:00000002-0000-0000-0000-000000000000", "simulator-start");
            assert!(at(&ui, "simulator-home").is_none(), "{layout}: nothing to press on one that is off");
            step(&mut ui, &mut shell, "", "simulator-start", "simulator-pick");
            assert!(at(&ui, "simulator-start").is_none(), "{layout}: it is starting");
            step(&mut ui, &mut shell, "", "aside:Preview", "preview-address");
            step(&mut ui, &mut shell, "", "aside:Simulator", "simulator-pick");
            step(&mut ui, &mut shell, "", "simulator-close", "row:0");
            assert!(!shell.previews.shows("a"));
        }
        _ = std::fs::remove_file(&picture);
    }

    #[test]
    fn a_draft_shows_once_as_a_card_that_edits_in_place_and_inserts_the_edited_text() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        let draft = || AgentEvent::Text(crate::agents::Message { text: "Nice work".into(), draft: true, ..Default::default() });
        store.apply("a", draft());
        store.apply("a", draft());
        assert_eq!(store.get("a").unwrap().messages.len(), 1, "the tool call and the transcript name the same draft");
        shell.open_aimed(&mut ui, "a".into());
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w - 2.0, r.y + r.h - 2.0)), true);
            frame_with(ui, shell, Vec::new(), &store, true);
            ui.input.pressed = false;
        };
        press(&mut ui, &mut shell, "draft-text:0");
        frame_with(&mut ui, &mut shell, vec![Key::Text(", Ada".into()), Key::Named(NamedKey::Enter), Key::Text("Joe".into())], &store, true);
        assert!(ui.inputs[shell.top().input].text().is_empty() && ui.drafting(), "the message box stays empty");
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        assert!(!ui.drafting() && !shell.top().closing, "Escape only ends the edit");
        frame_with(&mut ui, &mut shell, vec![Key::Text("hi".into())], &store, true);
        assert_eq!(ui.inputs[shell.top().input].text(), "hi", "then typing goes to the message box again");
        #[cfg(windows)]
        {
            let page = shell.previews.page("a");
            page.open = true;
            page.tab().state.borrow_mut().url = "http://localhost:1/".into();
            (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
            press(&mut ui, &mut shell, "draft-insert:0");
            assert_eq!(shell.previews.page("a").tab().queued_text(), Some("Nice work, Ada\nJoe".into()));
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_new_preview_tab_takes_the_typing_and_the_strip_switches_closes_and_shares() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        let page = shell.previews.page("a");
        (page.open, page.started) = (true, true);
        page.tab().state.borrow_mut().url = "https://example.com/first".into();
        let first = page.tab().id;
        (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, key: &str| {
            let r = ui.access.iter().find(|a| a.key.split('@').next() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            frame_with(ui, shell, Vec::new(), &store, true);
            ui.input.pressed = false;
            frame_with(ui, shell, Vec::new(), &store, true);
        };
        press(&mut ui, &mut shell, "preview-share");
        assert_eq!(shell.previews.page("a").shared, Some(first));
        press(&mut ui, &mut shell, "preview-tab-new");
        frame_with(&mut ui, &mut shell, vec![Key::Text("localhost:1".into())], &store, true);
        let prompt = ui.inputs[shell.top().input].text();
        let page = shell.previews.page("a");
        assert!(page.tabs.len() == 2 && page.tab().editing && prompt.is_empty(), "{prompt:?}");
        let (second, input) = (page.tab().id, page.tab().input.unwrap());
        assert_eq!(ui.inputs[input].text(), "localhost:1");
        press(&mut ui, &mut shell, &format!("preview-tab:{first}"));
        assert_eq!((shell.previews.page("a").tab().id, shell.previews.page("a").shared), (first, Some(first)));
        press(&mut ui, &mut shell, "preview-share");
        press(&mut ui, &mut shell, &format!("preview-tab-close:{first}"));
        let page = shell.previews.page("a");
        assert_eq!((page.tab().id, page.tabs.len(), page.shared), (second, 1, None));
    }

    #[cfg(windows)]
    #[test]
    fn a_web_link_in_a_message_opens_in_the_preview_and_ctrl_or_the_switch_leaves_it_to_the_browser() {
        let click = |url: &str, ctrl: bool, inside: bool| {
            let mut store = Store::default();
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "auto".into() });
            store.apply("a", AgentEvent::Text(Message { text: url.into(), ..Default::default() }));
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config { links_in_preview: inside, ..Config::default() });
            shell.open_aimed(&mut ui, "a".into());
            shell.panels.last_mut().unwrap().expanded = true;
            (0..40).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
            let r = ui.access.iter().find(|a| a.key == "row:0").unwrap().rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + 10.0, r.y + 8.0)), true);
            ui.input.mods = if ctrl { winit::keyboard::ModifiersState::CONTROL } else { Default::default() };
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
            let url = shell.previews.page("a").tab().url();
            (ui.link.take(), shell.previews.shows("a").then_some(url))
        };
        let (site, own) = ("https://example.com/a", "https://claude.ai/code");
        assert_eq!(click(site, false, true), (None, Some(site.into())));
        assert_eq!(click(site, true, true), (Some(site.into()), None), "Ctrl+click opens the browser");
        assert_eq!(click(site, false, false), (Some(site.into()), None), "the switch is off");
        assert_eq!(click(own, false, true), (Some(own.into()), None), "nobody signs in to claude.ai in the preview");
    }

    #[test]
    fn dragging_the_edge_of_the_docked_session_list_resizes_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        (0..40).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let store = Store::default();
        let mut step = |shell: &mut Shell, x: f32, pressed: bool, down: bool| {
            ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
            (ui.input.cursor, ui.input.pressed, ui.input.down) = (Some(Vec2::new(x, 400.0)), pressed, down);
            shell.build(&mut ui, View { store: &store, now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
            ui.end();
        };
        step(&mut shell, 304.0, false, false);
        assert_eq!((shell.widths[0], shell.resize), (SIDEBAR, Vec2::X), "the gap beside the list shows the resize cursor");
        step(&mut shell, 304.0, true, true);
        step(&mut shell, 364.0, false, true);
        step(&mut shell, 364.0, false, false);
        assert_eq!((shell.widths[0], shell.sash.is_none()), (SIDEBAR + 60.0, true));
        step(&mut shell, 364.0, true, true);
        step(&mut shell, 2000.0, false, true);
        assert_eq!(shell.widths[0], 1280.0 * 0.45, "and it stops short of half the window");
    }

    #[test]
    fn a_new_install_chooses_its_layout_before_anything_else_takes_keys() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { first_run: true, ..Config::default() });
        frame(&mut ui, &mut shell, Vec::new());
        let said = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
        assert!(said(&ui, "layout:orbit").contains("recommended") && said(&ui, "layout:orbit").ends_with("selected") && !said(&ui, "layout:console").ends_with("selected"));
        frame(&mut ui, &mut shell, vec![Key::Text("/".into())]);
        assert!(!shell.prompt_open(), "nothing under the choice hears the keys");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowRight)]);
        assert!(shell.console() && shell.config.first_run, "the layout behind follows the tile in focus");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowLeft)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(!shell.console() && !shell.config.first_run);
        frame(&mut ui, &mut shell, Vec::new());
        assert!(said(&ui, "layout:orbit").is_empty(), "and it is not asked again");
    }

    #[test]
    fn the_visual_tab_groups_the_look_and_star_density_is_a_dropdown_of_three() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_settings(&mut ui);
        shell.settings_tab = 1;
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let heads: Vec<&str> = ui.access.iter().filter_map(|a| a.key.strip_prefix("heading:")).collect();
        assert_eq!(heads[..3], ["Layout", "Display", "Scene and bar"]);
        shell.panels.last_mut().unwrap().scroll.target = 120.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let key = |ui: &Ui, label: &str| ui.access.iter().find(|a| a.label == label && a.key.starts_with("toggle:")).map(|a| (a.key.clone(), a.value.clone().unwrap_or_default())).unwrap_or_else(|| panic!("{label} is not on screen"));
        let (blink, density) = (key(&ui, "Blinking stars"), key(&ui, "Star density"));
        assert_eq!((blink.1.as_str(), density.1.as_str(), shell.config.stars()), ("on", "Medium", 3000));
        assert!(matches!(click(&mut ui, &mut shell, &blink.0), Some(Action::Tray(TrayEvent::BlinkingStars))));
        let (space, strands) = (key(&ui, "Bend space under the pointer"), key(&ui, "Bend strands under the pointer"));
        assert_eq!((space.1.as_str(), strands.1.as_str()), ("on", "on"));
        assert!(matches!(click(&mut ui, &mut shell, &space.0), Some(Action::Tray(TrayEvent::BendSpace))));
        assert!(matches!(click(&mut ui, &mut shell, &strands.0), Some(Action::Tray(TrayEvent::BendStrands))));
        click(&mut ui, &mut shell, &density.0);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!((shell.config.star_density.as_str(), shell.config.stars()), ("high", 6000));
    }

    #[test]
    fn the_coordinator_hotkey_starts_one_in_the_bars_or_the_open_chats_project() {
        let mut ui = Ui::new();
        let project = |name: &str| crate::config::Project { name: name.into(), folder: format!("/work/{name}").into(), folders: vec![format!("/work/{name}-docs").into()], ..Default::default() };
        let mut shell = Shell::new(&mut ui, Config { projects: vec![project("api"), project("web")], ..Config::default() });
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work/web-docs".into(), model: "m".into(), mode: "auto".into() });
        let press = |shell: &mut Shell, ui: &mut Ui| match frame_with(ui, shell, vec![Key::Shortcut("Alt+L".into())], &store, true) {
            Some(Action::Coordinate(f)) => Some(f),
            _ => None,
        };
        assert!(press(&mut shell, &mut ui).is_none() && !shell.notice_ok && shell.notice.as_deref().is_some_and(|n| n.contains("project")), "no project folder is picked");
        shell.config.folder = Some("/work/api".into());
        assert_eq!(press(&mut shell, &mut ui), Some("/work/api".into()));
        shell.open_aimed(&mut ui, "a".into());
        assert_eq!(press(&mut shell, &mut ui), Some("/work/web".into()), "the open chat's project wins over the bar's folder");
    }

    #[test]
    fn running_a_shell_block_opens_a_terminal_in_the_messages_and_leaves_the_reader_where_they_were() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: std::env::temp_dir(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        let say = |store: &mut Store, text: String| store.apply("a", AgentEvent::Text(Message { user: false, text, ..Default::default() }));
        say(&mut store, "word\n\n".repeat(40));
        say(&mut store, "Try it:\n\n```sh\nnpm test\n```\n\nThen say how it went.".into());
        say(&mut store, "word\n\n".repeat(30));
        shell.open_aimed(&mut ui, "a".into());
        shell.panels.last_mut().unwrap().expanded = true;
        let settle = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..60).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
        settle(&mut ui, &mut shell, &store);
        let find = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key.starts_with(key)).map(|a| a.rect);
        for _ in 0..200 {
            if find(&ui, "run:").is_some_and(|r| r.y > 200.0) {
                break;
            }
            let row = find(&ui, "row:").unwrap();
            (ui.input.cursor, ui.input.scroll) = (Some(Vec2::new(row.x + 20.0, row.y + row.h * 0.5)), 1.0);
            settle(&mut ui, &mut shell, &store);
        }
        let run = find(&ui, "run:").expect("the block can be run");
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(run.x + 5.0, run.y + 5.0)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        settle(&mut ui, &mut shell, &store);
        assert_eq!(shell.top().tab, 0, "the messages stay open");
        assert_eq!(ui.runs.len(), 1);
        assert!(find(&ui, "run-head").is_some_and(|h| h.y > run.y));
        assert!((find(&ui, "run:").unwrap().y - run.y).abs() < 1.5, "the block does not move: {} to {}", run.y, find(&ui, "run:").unwrap().y);
        say(&mut store, "more".into());
        settle(&mut ui, &mut shell, &store);
        assert!((find(&ui, "run:").unwrap().y - run.y).abs() < 1.5 && ui.runs.len() == 1, "a new message moves nothing either");
        settle(&mut ui, &mut shell, &Store::default());
        assert!(ui.runs.is_empty(), "it ends with its chat");
    }

    #[test]
    fn a_plain_claude_chat_can_be_made_a_coordinator_from_its_menu_and_its_row() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { projects: vec![crate::config::Project { folder: "/work".into(), coordinator: "lead".into(), ..Default::default() }], ..Config::default() });
        shell.config.projects[0].add_thread("thread", "Job");
        let mut store = Store::default();
        for (id, model) in [("a", "claude-opus-5-5"), ("lead", "claude-opus-5-5"), ("thread", "claude-opus-5-5"), ("called", "claude-opus-5-5"), ("codex", "codex:gpt-6.3")] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: model.into(), mode: "auto".into() });
            store.apply(id, AgentEvent::Title(format!("Chat {id}")));
        }
        store.apply("a", AgentEvent::Subagent { id: "sub".into(), title: "Helper".into(), model: None });
        store.called.insert("called".into(), "a".into());
        let offered: Vec<&str> = store.agents.iter().filter(|a| shell.can_lead(&store, a)).map(|a| a.id.as_str()).collect();
        assert_eq!(offered, ["a", "codex"]);
        let at = Rect::new(300.0, 100.0, 1.0, 1.0);
        let run = |ui: &mut Ui, shell: &mut Shell, id: &str| {
            shell.card_menu = Some((id.into(), at, Menu { free: true, ..Menu::default() }));
            (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
            let r = ui.access.iter().find(|a| a.key.starts_with("menu:") && a.label.contains("Make coordinator")).map(|a| a.rect).expect("the menu offers it");
            assert!(!ui.access.iter().any(|a| a.key.starts_with("menu:") && a.label.contains("Diff")), "a chat that is not open has no views to switch");
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            let action = frame_with(ui, shell, Vec::new(), &store, true);
            ui.input.pressed = false;
            action
        };
        assert!(matches!(run(&mut ui, &mut shell, "a"), Some(Action::Promote(id)) if id == "a"));
        assert!(run(&mut ui, &mut shell, "codex").is_none() && !shell.notice_ok && shell.notice.as_deref().is_some_and(|n| n.contains("runs on Claude")), "another provider says why");
        shell.card_menu = None;
        shell.sessions.toggle(&mut ui);
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let row = ui.access.iter().find(|a| a.key == "session:a").map(|a| a.rect).expect("the chat has a row");
        (ui.input.cursor, ui.input.secondary) = (Some(Vec2::new(row.x + 20.0, row.y + row.h * 0.5)), true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert!(shell.card_menu.as_ref().is_some_and(|m| m.0 == "a"), "a right click on a row opens the chat's menu");
    }

    #[test]
    fn hovering_a_cut_off_chat_title_shows_all_of_it() {
        let hint = |title: &str| {
            let mut ui = Ui::new();
            let mut shell = Shell::new(&mut ui, Config::default());
            let mut store = Store::default();
            store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "auto".into() });
            store.apply("a", AgentEvent::Title(title.into()));
            shell.open_aimed(&mut ui, "a".into());
            (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
            let h = shell.top().handle;
            ui.input.cursor = Some(Vec2::new(h.x + 40.0, h.y + h.h * 0.5));
            (0..120).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
            ui.hint_from.is_some()
        };
        assert!(hint(&"A long title that does not fit ".repeat(8)));
        assert!(!hint("Short"));
    }

    #[test]
    fn the_terminal_shell_row_lists_found_shells_and_remembers_the_pick() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.toggle_settings(&mut ui);
        shell.panels.last_mut().unwrap().scroll.target = 9999.0;
        (0..120).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let row = ui.access.iter().find(|a| a.key == "shell").expect("the shell row");
        assert_eq!(row.value.as_deref(), crate::term::shells().iter().find(|s| s.1 == crate::term::chosen("")).map(|s| s.0));
        let editor = ui.access.iter().find(|a| a.key == "file-editor").expect("the editor row");
        assert_eq!((editor.label.as_str(), editor.value.as_deref()), ("Editor for file links", Some("System default")));
        click(&mut ui, &mut shell, "shell");
        assert!(shell.top().menu.is_some(), "the row opens a menu of shells");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowDown)]);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        let (list, at) = (crate::term::shells(), crate::term::shells().iter().position(|s| s.1 == crate::term::chosen("")).unwrap());
        assert_eq!(shell.config.terminal_shell, list[(at + 1) % list.len()].1);
    }
    #[test]
    fn an_unsent_draft_comes_back_when_its_chat_reopens() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "m".into(), mode: "auto".into() });
        shell.open_aimed(&mut ui, "a".into());
        frame_with(&mut ui, &mut shell, vec![Key::Text("half a thought".into())], &store, true);
        shell.dismiss();
        (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        assert!(shell.panels.is_empty());
        shell.open_aimed(&mut ui, "a".into());
        assert_eq!(ui.inputs[shell.top().input].text(), "half a thought");
    }

    #[test]
    fn panes_and_pins_outlast_a_switch_to_the_other_layout_and_back() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        let ids = ["a", "b", "c", "d", "e", "f", "g"];
        for id in ids {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "m".into(), mode: "manual".into() });
        }
        let rest = |ui: &mut Ui, shell: &mut Shell| (0..90).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        let turn = |ui: &mut Ui, shell: &mut Shell, to: &str| {
            shell.config.layout = to.into();
            rest(ui, shell);
        };
        let sorted = |shell: &Shell| {
            let mut all = shell.aims();
            all.sort();
            all
        };
        shell.grid_loaded = true;
        for id in ["a", "b"] {
            shell.open_aimed(&mut ui, id.into());
            shell.pane = None;
            rest(&mut ui, &mut shell);
        }
        assert_eq!(shell.grid, [["a"], ["b"]]);
        turn(&mut ui, &mut shell, "orbit");
        shell.dismiss();
        rest(&mut ui, &mut shell);
        assert!(shell.aims().is_empty(), "a click on the scene closes the cards there");
        turn(&mut ui, &mut shell, "console");
        assert_eq!((shell.grid.clone(), sorted(&shell)), (vec![vec!["a".to_string()], vec!["b".to_string()]], vec!["a".to_string(), "b".to_string()]), "the panes are back in their places");
        turn(&mut ui, &mut shell, "orbit");
        shell.panels.iter_mut().find(|p| p.aim.as_deref() == Some("a")).unwrap().closing = true;
        turn(&mut ui, &mut shell, "console");
        assert_eq!(shell.grid, [["b"]], "a chat closed by hand stays closed");

        turn(&mut ui, &mut shell, "orbit");
        for id in ids {
            shell.open_aimed(&mut ui, id.into());
            shell.panels.last_mut().unwrap().pinned = true;
        }
        rest(&mut ui, &mut shell);
        turn(&mut ui, &mut shell, "console");
        assert_eq!((shell.grid.iter().flatten().count(), shell.sessions.pinned_chats().len()), (6, 7), "a full grid holds six, and all stay pinned");
        turn(&mut ui, &mut shell, "orbit");
        assert!(sorted(&shell) == ids && shell.panels.iter().all(|p| p.pinned), "{:?}", sorted(&shell));
    }

    #[test]
    fn a_chat_that_moves_to_a_new_session_takes_only_its_own_card_along() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let aims = |shell: &Shell| shell.panels.iter().filter(|p| !p.closing).filter_map(|p| p.aim.clone()).collect::<Vec<_>>();
        shell.open_aimed(&mut ui, "worker".into());
        shell.panels.last_mut().unwrap().pinned = true;
        shell.open_aimed(&mut ui, "mine".into());
        shell.aim_at("other", "other-2");
        shell.follow(&mut ui, "other", "other-2");
        assert_eq!(aims(&shell), ["worker", "mine"], "a chat with no card leaves the open cards alone");
        shell.aim_at("worker", "worker-2");
        shell.follow(&mut ui, "worker-2", "worker-3");
        assert_eq!(aims(&shell), ["worker-3", "mine"]);
        shell.follow(&mut ui, "mine", "mine-2");
        assert_eq!(aims(&shell), ["worker-3", "mine-2"]);
    }

    #[test]
    fn an_unsent_new_prompt_survives_another_card_and_goes_once_it_is_sent() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let wait = |ui: &mut Ui, shell: &mut Shell| (0..60).for_each(|_| drop(frame(ui, shell, Vec::new())));
        let typed = |ui: &Ui, shell: &Shell| ui.inputs[shell.top().input].text();
        shell.open_prompt(&mut ui, "");
        frame(&mut ui, &mut shell, vec![Key::Text("half a plan".into())]);
        shell.toggle_settings(&mut ui);
        wait(&mut ui, &mut shell);
        assert_eq!(shell.panels.len(), 1, "only Settings is left");
        shell.open_prompt(&mut ui, "!");
        assert_eq!(typed(&ui, &shell), "half a plan!", "typing in the scene goes on with the draft");
        shell.dismiss();
        shell.open_prompt(&mut ui, "");
        assert_eq!((typed(&ui, &shell), shell.panels.iter().filter(|p| p.fresh()).count()), ("half a plan!".into(), 1), "also while the box is still fading");
        shell.dismiss();
        wait(&mut ui, &mut shell);
        shell.open_prompt(&mut ui, "/");
        assert_eq!((typed(&ui, &shell), shell.stashes[""].text.as_str()), ("/".into(), "half a plan!"), "a command puts the draft aside");
        shell.stashes.clear();
        ui.set_input(shell.top().input, "build it");
        assert!((0..3).any(|i| matches!(frame(&mut ui, &mut shell, if i == 0 { vec![Key::Named(NamedKey::Enter)] } else { Vec::new() }), Some(Action::Launch(p)) if p == "build it")));
        wait(&mut ui, &mut shell);
        shell.open_prompt(&mut ui, "");
        assert_eq!(typed(&ui, &shell), "", "a sent prompt does not come back");
    }

    #[test]
    fn escape_closes_whichever_of_the_session_list_and_a_card_opened_last() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let (list, esc) = (|s: &Shell| vec![Key::Shortcut(s.config.key("sessions").into())], || vec![Key::Named(NamedKey::Escape)]);
        shell.toggle_settings(&mut ui);
        frame(&mut ui, &mut shell, Vec::new());
        let keys = list(&shell);
        frame(&mut ui, &mut shell, keys);
        assert!(shell.sessions.open && shell.sessions_top, "the list opened last draws on top");
        frame(&mut ui, &mut shell, esc());
        assert!(!shell.sessions.open && !shell.top().closing);
        frame(&mut ui, &mut shell, esc());
        assert!(shell.top().closing);
        (0..60).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        let keys = list(&shell);
        frame(&mut ui, &mut shell, keys);
        shell.toggle_settings(&mut ui);
        frame(&mut ui, &mut shell, esc());
        assert!(shell.sessions.open && shell.top().closing, "the card opened after the list closes first");
        frame(&mut ui, &mut shell, esc());
        assert!(!shell.sessions.open);
    }

    #[test]
    fn a_click_on_the_scene_closes_the_session_list_unless_it_is_pinned() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut click_away = |shell: &mut Shell| {
            let keys = vec![Key::Shortcut(shell.config.key("sessions").into())];
            frame(&mut ui, shell, keys);
            assert!(shell.sessions.open && shell.sessions.searching());
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(900.0, 300.0)), true);
            frame(&mut ui, shell, Vec::new());
            (ui.input.cursor, ui.input.pressed) = (None, false);
            (shell.sessions.open, shell.sessions.searching())
        };
        assert_eq!(click_away(&mut shell), (false, false));
        shell.sessions.pinned = true;
        assert_eq!(click_away(&mut shell), (true, false), "a pinned list stays open and only gives up the keys");
    }

    #[test]
    fn the_more_menu_opens_usage_history_with_its_chart_projects_and_range_switch() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        shell.repos.demo = Some(crate::agents::demo::repo());
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowUp)]);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:2:Manage");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:history");
        settle(&mut ui, &mut shell);
        assert!(shell.top().history && shell.prompt_open());
        settle(&mut ui, &mut shell);
        let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone()).unwrap_or_default();
        assert!(label(&ui, "usage-chart").starts_with("Tokens per day, last 30 days: "));
        shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
        settle(&mut ui, &mut shell);
        assert!(label(&ui, "usage-provider:0").starts_with("Claude: ") && label(&ui, "usage-project:0").is_empty(), "the providers show first, without the projects");
        assert!(label(&ui, "usage-donut").starts_with("Share of sessions by provider: Claude "), "{}", label(&ui, "usage-donut"));
        shell.panels.last_mut().unwrap().scroll.target -= ui.px(150.0);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "usage-view:By project");
        assert!(label(&ui, "usage-donut").starts_with("Share of tokens by project: nova "), "{}", label(&ui, "usage-donut"));
        shell.panels.last_mut().unwrap().scroll.target = f32::MAX;
        settle(&mut ui, &mut shell);
        assert!(label(&ui, "usage-project:0").starts_with("nova: ") && label(&ui, "usage-provider:0").is_empty(), "the busiest project comes first");
        click(&mut ui, &mut shell, "usage-sort:tokens");
        settle(&mut ui, &mut shell);
        assert!(!label(&ui, "usage-project:0").starts_with("nova: ") && label(&ui, "usage-sort:tokens").ends_with("fewest first"), "a click on the sorted header turns the order around");
        click(&mut ui, &mut shell, "usage-sort:sessions");
        settle(&mut ui, &mut shell);
        assert_eq!(label(&ui, "usage-sort:sessions"), "Sorted by sessions, most first");
        click(&mut ui, &mut shell, "usage-range:7 days");
        settle(&mut ui, &mut shell);
        assert!(label(&ui, "usage-chart").starts_with("Tokens per day, last 7 days"));
        click(&mut ui, &mut shell, "usage-insights");
        assert_eq!(shell.notice.as_deref(), Some("The demo changes nothing"));
    }

    #[test]
    fn an_at_name_in_the_message_box_offers_the_subagents_and_relays_through_the_main_agent() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Subagent { id: "t1".into(), title: "Echo helper".into(), model: None });
        store.apply("t1", AgentEvent::AgentId("a1".into()));
        shell.open_aimed(&mut ui, "a".into());
        let input = shell.top().input;
        frame_with(&mut ui, &mut shell, vec![Key::Text("@ech".into())], &store, true);
        frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
        assert_eq!(shell.shown.first().map(String::as_str), Some("@Echo-helper\tworking"));
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Tab)], &store, true);
        assert_eq!(ui.inputs[input].text(), "@Echo-helper ");
        frame_with(&mut ui, &mut shell, vec![Key::Text("hi".into())], &store, true);
        let action = frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true);
        assert!(matches!(action, Some(Action::Send(id, text)) if id == "a" && crate::agents::relay::shown(&text).as_deref() == Some("to Echo helper: hi")));
    }

    #[test]
    fn leaving_with_agents_running_asks_first_and_holds_everything_under_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        for i in 0..6 {
            let id = format!("a{i}");
            store.apply(&id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
            store.apply(&id, AgentEvent::Title(format!("Task {i}")));
            store.apply(&id, AgentEvent::Status(Status::Working));
        }
        let label = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.label.clone());
        let settle = |ui: &mut Ui, shell: &mut Shell, store: &Store| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), store, true)));
        let press = |ui: &mut Ui, shell: &mut Shell, store: &Store, key: &str| {
            let r = ui.access.iter().find(|a| a.key == key).unwrap().rect;
            (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
            frame_with(ui, shell, Vec::new(), store, true)
        };

        shell.ask_leave(&mut ui, true);
        assert!(shell.wants_keys());
        settle(&mut ui, &mut shell, &store);
        assert!(label(&ui, "leave:title").unwrap().starts_with("6 agents are still running"));
        assert_eq!(label(&ui, "leave:agent:4").as_deref(), Some("and 2 more"));
        assert_eq!(label(&ui, "leave:yes").as_deref(), Some("Update anyway"));
        assert!(frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)], &store, true).is_none(), "Enter alone stops no agent");
        frame_with(&mut ui, &mut shell, vec![Key::Shortcut("Ctrl+K".into())], &store, true);
        assert!(label(&ui, "palette-search").is_none() && label(&ui, "leave:yes").is_some(), "hotkeys wait for the answer");
        frame_with(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)], &store, true);
        settle(&mut ui, &mut shell, &store);
        assert!(label(&ui, "leave:title").is_none() && !shell.wants_keys(), "Escape keeps the agents");

        shell.ask_leave(&mut ui, false);
        settle(&mut ui, &mut shell, &store);
        assert!(matches!(press(&mut ui, &mut shell, &store, "leave:yes"), Some(Action::Leave(false))));
        settle(&mut ui, &mut shell, &store);

        shell.ask_leave(&mut ui, true);
        (0..6).for_each(|i| store.apply(&format!("a{i}"), AgentEvent::Status(Status::Waiting)));
        settle(&mut ui, &mut shell, &store);
        assert_eq!(label(&ui, "leave:yes").as_deref(), Some("Update"), "the card follows agents that finish");
    }

    #[test]
    fn peek_shows_the_chat_of_a_strand_while_held_and_takes_no_clicks() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "/work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Title("Fix the parser".into()));
        (0..40).for_each(|n| store.apply("a", AgentEvent::Text(Message { text: format!("line {n}"), ..Default::default() })));
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
        let card = |ui: &Ui| ui.access.iter().find(|a| a.key == "peek").map(|a| (a.label.clone(), a.rect));
        settle(&mut ui, &mut shell);
        shell.peek("a", Vec2::new(5000.0, 5000.0));
        settle(&mut ui, &mut shell);
        let (label, r) = card(&ui).unwrap();
        assert!(label.starts_with("Peek at Fix the parser") && !ui.access.iter().any(|a| a.key.starts_with("row:")));
        assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= ui.size.x && r.y + r.h <= ui.size.y, "{r:?}");
        shell.peek("b", Vec2::ZERO);
        assert_eq!(shell.peeking(), Some("a"), "a repeating key keeps the first strand");
        shell.unpeek();
        settle(&mut ui, &mut shell);
        assert!(card(&ui).is_none() && shell.peeking().is_none());
        shell.peek("a", Vec2::ZERO);
        shell.open_prompt(&mut ui, "");
        settle(&mut ui, &mut shell);
        assert!(card(&ui).is_none(), "a card that takes the keys ends it");
    }

    #[test]
    fn the_palette_ranks_prefix_then_word_start_then_initials_then_inside_then_scattered() {
        assert_eq!(rank("Settings", "", "set"), Some(0));
        assert_eq!(rank("Usage history", "", "USAGE"), Some(0), "any case");
        assert_eq!(rank("Next model", "", "mod"), Some(1));
        assert_eq!(rank("Command palette", "", "cp"), Some(2));
        assert_eq!(rank("Background tasks", "", "ask"), Some(3));
        assert_eq!(rank("Session list", "", "ssnl"), Some(4));
        assert_eq!(rank("Connectors", "MCP servers", "mcp"), Some(5), "the description counts last");
        assert_eq!(rank("Connectors", "MCP servers", "xyz"), None);
    }

    #[test]
    fn ctrl_k_opens_the_command_palette_which_finds_and_runs_actions_settings_hotkeys_and_sessions() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        let mut store = Store::default();
        store.apply("a", AgentEvent::Init { source: Source::Spawned, folder: "C:\\work".into(), model: "claude-opus-5-5".into(), mode: "auto".into() });
        store.apply("a", AgentEvent::Title("Fix the parser".into()));
        store.apply("a", AgentEvent::Text(Message { text: "It drops the semicolon at the end".into(), ..Default::default() }));
        let step = |ui: &mut Ui, shell: &mut Shell, keys: Vec<Key>| {
            let action = frame_with(ui, shell, keys, &store, true);
            (0..30).for_each(|_| drop(frame_with(ui, shell, Vec::new(), &store, true)));
            action
        };
        let open = |ui: &mut Ui, shell: &mut Shell, typed: &str| {
            step(ui, shell, vec![Key::Shortcut("Ctrl+K".into())]);
            step(ui, shell, vec![Key::Text(typed.into())]);
        };
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        open(&mut ui, &mut shell, "");
        assert!(has(&ui, "palette-search") && has(&ui, "heading:More") && !has(&ui, "menu:0:More"), "an empty query lists the rows under headings, which take no selection");
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        assert!(!has(&ui, "palette-search"), "Escape closes it");

        open(&mut ui, &mut shell, "tasks");
        let first = ui.access.iter().find(|a| a.key.starts_with("menu:0:")).map(|a| (a.key.clone(), a.label.clone())).unwrap();
        assert!(first.0 == "menu:0:Background tasks" && first.1.ends_with(", Ctrl+J"), "{first:?}");
        assert!(!has(&ui, "heading:More"), "a query ranks the rows without headings");
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(shell.top().tasks && !has(&ui, "palette-search"), "Enter runs the More menu's own row and closes the palette");

        open(&mut ui, &mut shell, "next model");
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert_eq!(shell.replay.as_deref(), Some("Alt+M"), "a hotkey row presses its hotkey");

        open(&mut ui, &mut shell, "reduce motion");
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(shell.top().settings && ui.inputs[shell.search_input].text() == "Reduce motion" && shell.row == Some(HOTKEYS.len() + 1), "a setting opens Settings at its row");

        open(&mut ui, &mut shell, "parser");
        assert!(has(&ui, "menu:0:Fix the parser"));
        let r = ui.access.iter().find(|a| a.key == "menu:0:Fix the parser").map(|a| a.rect).unwrap();
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)), true);
        step(&mut ui, &mut shell, Vec::new());
        ui.input.pressed = false;
        assert!(matches!(step(&mut ui, &mut shell, Vec::new()), None) && shell.fly.take().is_some_and(|f| f.0 == "a"), "a click on a session flies to its strand");
        shell.open_aimed(&mut ui, "a".into());
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));

        open(&mut ui, &mut shell, "Semicolon");
        assert!(has(&ui, "heading:In messages") && has(&ui, "menu:1:Fix the parser"), "a word said in a chat finds the chat");
        let action = step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Enter)]);
        assert!(matches!(action, Some(Action::Open(ref id)) if id == "a") && shell.fly.take().is_some_and(|f| f.0 == "a"));
        shell.open_aimed(&mut ui, "a".into());
        assert!(shell.top().finding && ui.inputs[shell.find_input].text() == "semicolon", "the chat opens at the words that were searched");
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));

        open(&mut ui, &mut shell, "semi");
        let y = |ui: &Ui, key: &str| ui.access.iter().find(|a| a.key == key).map(|a| a.rect.y);
        let (said, other) = (y(&ui, "heading:In messages"), y(&ui, "heading:Other matches"));
        assert!(said.is_some() && other > said, "looser matches come after the words themselves");
        step(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        (0..30).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));

        open(&mut ui, &mut shell, "");
        assert!(has(&ui, "heading:Recent") && has(&ui, "menu:1:Fix the parser"), "what ran last comes first");
        assert!(has(&ui, "heading:This chat"), "the open chat's own menu is offered");
    }

    #[test]
    fn the_permission_rules_card_adds_refuses_edits_and_deletes_rules_with_undo() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { folder: Some(PathBuf::from("/work/api")), ..Config::default() });
        let settle = |ui: &mut Ui, shell: &mut Shell| (0..30).for_each(|_| drop(frame(ui, shell, Vec::new())));
        let on = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "more");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "menu:1:Library");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "group-tab:rules");
        settle(&mut ui, &mut shell);
        settle(&mut ui, &mut shell);
        assert!(shell.top().rules && on(&ui, "rules-note") && on(&ui, "rules-group:deny") && on(&ui, "rules-group:allow") && on(&ui, "rules-add-add"));
        let typed = |ui: &mut Ui, shell: &mut Shell, text: &str| {
            ui.set_input(shell.top().input, text);
            frame(ui, shell, vec![Key::Named(NamedKey::Enter)]);
        };
        click(&mut ui, &mut shell, "rules-add-add");
        settle(&mut ui, &mut shell);
        assert!(on(&ui, "rules-pattern") && ui.access.iter().any(|a| a.key == "rules-new-scope" && a.label.starts_with("In api")), "a new rule starts in the card's folder");
        typed(&mut ui, &mut shell, "Write(src/**)");
        assert!(!shell.notice_ok && shell.notice.as_deref() == Some("Use Edit(…): Edit rules cover every file change") && shell.rules.is_empty(), "an invalid pattern is refused with the reason");
        click(&mut ui, &mut shell, "rules-new-verdict");
        click(&mut ui, &mut shell, "rules-new-verdict");
        click(&mut ui, &mut shell, "rules-new-scope");
        typed(&mut ui, &mut shell, "Bash(cargo test:*)");
        settle(&mut ui, &mut shell);
        assert_eq!(shell.rules, [crate::rules::Rule { verdict: crate::rules::Verdict::Allow, pattern: "Bash(cargo test:*)".into(), folder: None }]);
        assert!(on(&ui, "rule:0") && on(&ui, "rules-add-add"));
        click(&mut ui, &mut shell, "rule:0-edit");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "rules-new-verdict");
        click(&mut ui, &mut shell, "rules-new-scope");
        typed(&mut ui, &mut shell, "Bash(rm:*)");
        assert_eq!(shell.rules, [crate::rules::Rule { verdict: crate::rules::Verdict::Deny, pattern: "Bash(rm:*)".into(), folder: Some(PathBuf::from("/work/api")) }], "editing replaces the rule");
        settle(&mut ui, &mut shell);
        click(&mut ui, &mut shell, "rule:0-delete");
        assert!(shell.rules.is_empty() && shell.notice.as_deref() == Some("Deleted the rule Bash(rm:*)"));
        shell.take_back(&mut ui);
        assert_eq!(shell.rules.len(), 1, "Undo puts it back");
    }

    #[test]
    fn a_console_pane_keeps_its_tile_while_one_chat_replaces_another() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config { layout: "console".into(), ..Config::default() });
        let mut store = Store::default();
        for id in ["a", "b", "c"] {
            store.apply(id, AgentEvent::Init { source: Source::Spawned, folder: "work".into(), model: "m".into(), mode: "manual".into() });
        }
        let tiles = |ui: &Ui| -> Vec<[f32; 2]> { ui.quads.iter().filter(|q| q.params[2] == 4.0 && q.rect[2] > 300.0 && q.rect[3] > 200.0).map(|q| [q.rect[3], q.params[3]]).collect() };
        shell.open_aimed(&mut ui, "a".into());
        (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        let whole = tiles(&ui)[0][0];
        shell.open_aimed(&mut ui, "b".into());
        for f in 0..40 {
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
            assert!(tiles(&ui).iter().any(|t| t[1] >= 0.999), "frame {f} of the switch dims the tile: {:?}", tiles(&ui));
            let gone: f32 = shell.panels.iter().map(|p| 1.0 - p.open_t).product();
            assert!(gone < 0.16, "frame {f} of the switch: the old chat fades faster than the new one shows, leaving {gone} of the pane bare");
        }
        shell.open_prompt(&mut ui, "");
        (0..60).for_each(|_| drop(frame_with(&mut ui, &mut shell, Vec::new(), &store, true)));
        shell.panels.last_mut().unwrap().closing = true;
        shell.open_aimed(&mut ui, "c".into());
        let mut least = 0.0;
        for f in 0..40 {
            frame_with(&mut ui, &mut shell, Vec::new(), &store, true);
            let top = tiles(&ui).iter().map(|t| t[1]).fold(0.0, f32::max);
            assert!(top >= least - 1e-3 && tiles(&ui).iter().all(|t| t[0] == whole), "frame {f} after a new chat: the tile dims or changes height: {:?}", tiles(&ui));
            least = top;
        }
        assert!(least >= 0.999);
    }

    #[test]
    fn an_enlarged_picture_takes_the_keys_and_esc_or_a_click_beside_it_closes_it() {
        let mut ui = Ui::new();
        let mut shell = Shell::new(&mut ui, Config::default());
        frame(&mut ui, &mut shell, Vec::new());
        let open = |ui: &mut Ui| ui.viewer = Some(crate::ui::media::Viewer::new(vec!["a.png".into(), "b.png".into()], 0));
        let has = |ui: &Ui, key: &str| ui.access.iter().any(|a| a.key == key);
        open(&mut ui);
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::ArrowRight), Key::Text("/".into())]);
        assert!(ui.viewer.as_ref().is_some_and(|v| v.at == 1) && has(&ui, "viewer") && has(&ui, "viewer-next") && has(&ui, "viewer-open"));
        assert!(!shell.prompt_open(), "what is typed does not reach the window behind");
        frame(&mut ui, &mut shell, vec![Key::Named(NamedKey::Escape)]);
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(ui.viewer.is_none() && !has(&ui, "viewer"), "Esc closes it");
        open(&mut ui);
        frame(&mut ui, &mut shell, Vec::new());
        ui.begin(Vec2::new(1280.0, 800.0), 1.0, 0.016);
        (ui.input.cursor, ui.input.pressed) = (Some(Vec2::new(20.0, 20.0)), true);
        shell.build(&mut ui, View { store: &Store::default(), now: 0, hover: None, live: &|_| false, tips: Vec::new(), folders: Vec::new(), maximized: false, nucleus: None });
        ui.end();
        (0..30).for_each(|_| drop(frame(&mut ui, &mut shell, Vec::new())));
        assert!(ui.viewer.is_none(), "and so does a click beside the picture");
    }
}
