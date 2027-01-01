use super::anim::{bezier, covered, stretched, Glide, Rubber, BASE, EASE, FAST, SLOW};
use super::ask::{self, Asked, Step};
use super::chrome_view;
use super::draft::{self, Draft, Outside};
use super::quote;
use super::editor::{self, FileView};
use super::inspect::{self, Tip};
use super::{run_box, term_view};
use super::{ACTION_FILL, CLOSE_HOVER, DIM, Font, HOVER, KEY_HOVER, Key, LINE, Menu, PALETTE, RED, Rect, SELECTED, Scroll, TEXT, Ui, veil, blend, ease, CONTENT_W, ROUND, ROUND_CARD, ROW, ROW_HEAD, ROW_LIST, S12, S16, S24, S32, S4, S8};
use accesskit::Role;
use crate::agents::diff::{self, Hunk};
use crate::agents::git::{self, Cache, Ci, DiffSource, Files, Refs};
use crate::agents::{Agent, Permission, Source, Status, Store, Touched, Usage, Window};
use crate::config::{Config, HOTKEYS, WORK_MODES};
use crate::platform::TrayEvent;
use crate::privacy;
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
#[path = "vault_card.rs"]
mod vault_card;
#[path = "sky_view.rs"]
mod sky_view;
#[path = "extra_rows.rs"]
mod extra_rows;
#[path = "vault_rows.rs"]
mod vault_rows;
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
#[path = "toasts.rs"]
mod toasts;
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
#[path = "lessons_card.rs"]
mod lessons_card;
#[path = "local_rows.rs"]
mod local_rows;
#[path = "remote_rows.rs"]
mod remote_rows;
#[path = "standard_rows.rs"]
mod standard_rows;
#[path = "design_rows.rs"]
mod design_rows;
#[path = "voice_rows.rs"]
mod voice_rows;
#[path = "handoff_ui.rs"]
mod handoff_ui;
#[path = "login_rows.rs"]
mod login_rows;
pub use login_rows::provider_name;
#[path = "schedules_card.rs"]
mod schedules_card;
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
#[path = "privacy_ui.rs"]
mod privacy_ui;
#[path = "issue_card.rs"]
mod issue_card;
#[path = "review_card.rs"]
mod review_card;
#[path = "worktrees_card.rs"]
mod worktrees_card;
#[path = "queue_rows.rs"]
mod queue_rows;
#[path = "controls.rs"]
mod controls;
pub(super) use controls::*;
#[path = "picks.rs"]
mod picks;
pub use picks::*;
#[path = "usage_rings.rs"]
mod usage_rings;
pub use usage_rings::*;
#[path = "find.rs"]
mod find;
use find::*;
#[path = "panes.rs"]
mod panes;
#[path = "drafts.rs"]
mod drafts;
#[path = "undo.rs"]
mod undo;
#[path = "connectors_card.rs"]
mod connectors_card;
use connectors_card::*;
#[path = "setup_card.rs"]
mod setup_card;
#[path = "remotes_card.rs"]
mod remotes_card;
#[path = "claude_card.rs"]
mod claude_card;
#[path = "tasks_card.rs"]
mod tasks_card;
#[path = "chat_menus.rs"]
mod chat_menus;
#[path = "palette.rs"]
mod palette;
use palette::*;
#[path = "bottom_bar.rs"]
mod bottom_bar;
use bottom_bar::*;
#[path = "panel.rs"]
mod panel;
use panel::*;
#[path = "settings.rs"]
mod settings;
use settings::*;

type Choices = [(&'static str, &'static str)];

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
const FIX_CI: &str = "CI is failing on this branch's pull request. Run `gh pr checks`, read the failing logs with `gh run view --log-failed`, fix the cause, check it locally where you can, then commit and push the fix.";
const COMMIT: &str = "Commit all current changes with a short, clear commit message. Do not push.";
const NEW_BRANCH: &str = "Create and switch to a new git branch with a short descriptive name for this work, keeping the current changes.";
const CREATE_PR: &str = "Push this branch and open a pull request with `gh pr create`, with a short title and a summary of the changes.";
const ULTRA_TIP: &str = "For very large or complex tasks. Uses many agents and far more tokens. Works best in a project's coordinator (Alt+L), which can run the work as threads you can review.";
pub const ULTRA_WARN: &str = "Ultracode uses many agents and many more tokens";
pub const AUTO_ULTRA: &str = "This task looks large, so it runs in ultracode: many agents and many more tokens";

const PERSIST: &str = "\u{E895}";
const LEAF: &str = "\u{E8BE}";
const NEEDS: &str = "\u{EA8F}";
const FEEDBACK: &str = "\u{ED15}";
pub(super) const CROSS: &str = "\u{E711}";
pub(super) const STOP_ICON: &str = "\u{E71A}";
const RECHECK_SECS: f32 = 3.0;
const NOTED: usize = 200;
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
const TOGGLES: [(&str, TrayEvent); 41] = [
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
    ("Privacy mode", TrayEvent::Privacy),
    (CHANNEL_ROW[0], TrayEvent::StatusChannel),
    ("Auto update", TrayEvent::AutoUpdate),
    ("Install updates automatically", TrayEvent::InstallUpdates),
    ("Launch at login", TrayEvent::Login),
    ("Vim keys in the message box", TrayEvent::VimKeys),
    ("Tool calls in the Messages tab", TrayEvent::ToolsInMessages),
    ("Expand thoughts, tool calls and hook notes", TrayEvent::ExpandSteps),
    ("Cost estimate", TrayEvent::CostEstimate),
    ("Open a new chat's card when you send it", TrayEvent::OpenOnSend),
    ("Open web links in Nova's preview", TrayEvent::LinksInPreview),
    ("Keep the PC awake while agents work", TrayEvent::KeepAwake),
    ("Layout", TrayEvent::Layout),
    ("Theme", TrayEvent::Theme),
    ("Zoom", TrayEvent::Zoom),
];
// no Launch at login: it starts Nova in the tray, which only Windows has
#[cfg(unix)]
const TOGGLES: [(&str, TrayEvent); 36] = [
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
    ("Privacy mode", TrayEvent::Privacy),
    (CHANNEL_ROW[0], TrayEvent::StatusChannel),
    ("Auto update", TrayEvent::AutoUpdate),
    ("Vim keys in the message box", TrayEvent::VimKeys),
    ("Tool calls in the Messages tab", TrayEvent::ToolsInMessages),
    ("Expand thoughts, tool calls and hook notes", TrayEvent::ExpandSteps),
    ("Cost estimate", TrayEvent::CostEstimate),
    ("Open a new chat's card when you send it", TrayEvent::OpenOnSend),
    ("Keep the computer awake while agents work", TrayEvent::KeepAwake),
    ("Layout", TrayEvent::Layout),
    ("Theme", TrayEvent::Theme),
    ("Zoom", TrayEvent::Zoom),
];
const LESSONS_ROW: usize = 20;
const OPEN_CHROME_ROW: usize = 22;
const LAUNCH: [(&str, &str); 23] = [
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
    ("Time estimates", "The agent now and then says how much working time it still needs, and the chat shows it when you rest the cursor on the time of its last message. A chat that started others adds what they still need. Applies to new and resumed chats"),
    (lessons_card::NAME, lessons_card::TIP),
    (lessons_card::AUTO, lessons_card::AUTO_TIP),
    ("Open Chrome when a chat needs it", "When a chat uses Claude in Chrome and no browser is connected, Nova opens Chrome. The Claude extension must be on in the profile that opens and signed in to the same claude.ai account as Claude Code"),
];
const AUTO_ULTRA_ROW: [&str; 2] = ["Auto ultracode", "A new chat whose task looks large, such as an audit, a migration or a prompt of many pages, starts in ultracode, and a notice says so. Only when no other mode is on"];
const NUMBERS: [[&str; 2]; 13] = [
    ["Finished strands fade after", "Type minutes; 0 means never"],
    ["Most strands in the scene", "Type a number; 0 means no limit"],
    ["Most turns for one message", "New agents stop after this many turns; 0 means no limit"],
    ["Spend cap for each agent", "New agents stop after spending this many dollars; 0 means no cap"],
    ["Added to the system prompt", "Text every new agent gets after Claude Code's own instructions"],
    ["Quiet hours", "Notifications wait during these hours, then arrive as one. Type them like 22-7 or 22:30-07:00; nothing turns them off"],
    ["Run size", "The most agents an ultracode chat runs at once; 0 leaves only Nova's limit of 20 chats"],
    ["Zoom", "The size of everything in the Console layout, from 50 to 200 percent. Orbit and Vault keep their own size"],
    ["Idle CPU target", "The most processor an app agents build may use while nothing happens, as a percent of the whole computer; 0 means they only measure it"],
    ["Memory target", "The most memory in MB an app agents build may use, child processes included; 0 means they only measure it"],
    ["Heavy commands at once", "How many builds and other heavy commands all chats on this PC run at the same time; the others wait in line. Chats follow it by agreement"],
    ["End idle chats after", "Closes the agent of a chat that has done nothing for this many minutes, which frees its memory; your next message brings it back. 0 means never"],
    ["CPU limit for agents", "The most processor all agents and what they start may use together, as a percent of the whole computer; 0 means no limit"],
];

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
const CHANNEL_ROW: [&str; 2] = ["Let other local apps show and answer chats", "A program signed in as you, such as Luma's taskbar, can list the chats Nova runs with their folder, status, usage limits and open question, answer it and open a chat. Nothing leaves this computer. Off ends every connection"];
const MERGE_ROW: usize = 8;
const COMPACT_ROW: usize = 15;
const STEP_ROW: [&str; 2] = ["Current step line shows", "The line above a collapsed chat's stats"];
const STEP_TEXTS: &Choices = &[("Task in progress, else latest tool", "auto"), ("Latest tool", "tool"), ("Latest file read or edited", "file"), ("Latest words", "text"), ("Latest error", "error"), ("Nothing", "off")];
const SHELL_ROW: [&str; 2] = ["Terminal shell", "The shell the Terminal tab starts. A terminal already open keeps its shell: type exit, then press Enter for the new one"];
const EDITOR_ROW: [&str; 2] = ["Editor for file links", "The editor a file link in a chat opens in, at the linked line. System default uses VISUAL or EDITOR when it is VS Code or a fork of it, else the file's default app"];
const RATE_ROW: [&str; 2] = ["Frame rate", "How often Nova draws. Adaptive draws less while nothing moves and at the display's rate while you work or zoom in close"];
const DENSITY_ROW: [&str; 2] = ["Star density", "How many stars the background shows"];
const LAYOUT_ROW: [&str; 2] = ["Layout", "Orbit shows agents as strands in space, Console is a flat window with panes, and Vault shows your long-term notes as stars"];
const THEME_ROW: [&str; 2] = ["Theme", "The colours of the Console layout. Orbit and Vault are always dark"];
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
const PINS_SHOWN: usize = 3;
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
            ("vault", vault_card::BOOK, "Notes"),
            ("lessons", lessons_card::LESSONS, "Lessons"),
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
    was: String,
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
    privacy_row: usize,
    theme_row: usize,
    layout_row: usize,
    zoom_row: usize,
    colors: usize,
    color_rows: Vec<(String, String)>,
    launch: usize,
    dirs: usize,
    limits: usize,
    away: Vec<remote_rows::Row>,
    rules: Vec<standard_rows::Row>,
    designs: Vec<design_rows::Row>,
    vaults: Vec<vault_rows::Row>,
    items: usize,
    known: usize,
    logins: Vec<login_rows::Row>,
    accounts_end: usize,
    rings_row: usize,
    switch_row: usize,
    ranks: Vec<String>,
    models_at: usize,
    servers_at: usize,
    model_rows: Vec<(String, String, bool)>,
    sections: [Vec<usize>; 9],
}

const CODE: &str = "\u{E943}";
const JSON_MODES: &Choices = &[("Auto", "auto"), ("Manual", "default"), ("Accept edits", "acceptEdits"), ("Plan", "plan")];
const SECRET_WORDS: [&str; 4] = ["KEY", "TOKEN", "SECRET", "PASSWORD"];

pub enum Action {
    Launch(String),
    Ping(Option<String>, Vec<crate::ping::Pick>, String),
    Second(String),
    Clip(String, String),
    Backup,
    Restore,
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
    SignIn(&'static str, Option<String>),
    UseLogin(&'static str, Option<String>),
    ChooseFolder,
    AddDir,
    AddRemoteFolder,
    AddProject,
    ProjectParent,
    ProjectFolder(PathBuf),
    NotesFolder(Option<PathBuf>),
    NotesNever,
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
    Task(PathBuf, String, crate::workflows::Act),
    Goal(String, crate::goal::Do),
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
    pace: super::pace::Pace,
    pub commands: HashMap<PathBuf, Vec<(String, String)>>,
    pub latest_commands: Vec<(String, String)>,
    pub want: Option<PathBuf>,
    pub notice: Option<String>,
    pub notice_ok: bool,
    pub resume_offer: Option<String>,
    pub reading: HashSet<String>,
    pub handoff: Option<String>,
    pub unrouted: bool,
    skip_rule: Option<String>,
    pub handoffs: crate::agents::handoff::Handoffs,
    pub dictation: Option<(usize, crate::voice::Dictation)>,
    ending: Vec<(usize, crate::voice::Dictation)>,
    talk: Option<Talk>,
    notice_at: (String, f32),
    toasts: toasts::Toasts,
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
    tucked: bool,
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
    pub goals: HashMap<String, crate::goal::Goal>,
    pub team: crate::team::Team,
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
    design_edit: Option<design_rows::Edit>,
    design_seen: (f32, PathBuf, Option<&'static str>),
    own_compact: (f32, compact::Own),
    sessions: super::sessions::Sessions,
    pub card: Option<Rect>,
    tip_card: Option<(String, Vec2, f32)>,
    pub resize: Vec2,
    pub pressed: Option<(String, bool, f32)>,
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
    pub sharing: Option<String>,
    learned: u64,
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
    pub(crate) queued: HashMap<String, String>,
    noted: Vec<crate::marks::Mark>,
    drafts: HashMap<String, Draft>,
    pub(crate) unborn: HashMap<String, crate::Unborn>,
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
    quote_menu: Option<(String, Rect, Menu, String, String)>,
    rewind_menu: Option<(String, String, Rect, Menu, Option<String>, Option<crate::agents::undo::Plan>)>,
    turned: Vec<(String, String, PathBuf, Vec<String>, crate::agents::undo::Saved, Vec<PathBuf>)>,
    accounts: (bool, Vec<crate::accounts::Account>),
    account_slot: Arc<Mutex<Option<(Vec<crate::accounts::Account>, Option<PathBuf>)>>>,
    clis: (f32, [bool; PROVIDERS.len()]),
    signed: (f32, Arc<Mutex<[bool; PROVIDERS.len()]>>),
    login_states: Arc<Mutex<HashMap<String, crate::accounts::State>>>,
    folds: std::collections::HashSet<u64>,
    login_models: HashMap<String, HashSet<String>>,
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
    context_counts: crate::context::Counts,
    context_dressed: Option<(PathBuf, Arc<crate::context::Uses>)>,
    pub vault: crate::vault::Shared,
    vault_input: usize,
    vault_view: vault_card::Card,
    pub lessons: crate::lessons::Shared,
    lessons_view: lessons_card::Card,
    pub sky: sky_view::Sky,
    transcript_paths: Cache<String, Option<PathBuf>>,
    pub costs: crate::cost::Costs,
    planning: Option<(String, String, std::sync::mpsc::Receiver<Option<crate::agents::undo::Plan>>)>,
    undoing: Option<(String, PathBuf, Vec<String>, bool, std::sync::mpsc::Receiver<Undone>)>,
    pub pilot: crate::pr::Pilot,
    pub joint: crate::joint::Joint,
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
    Design(PathBuf, Box<(crate::design::Fields, String, bool)>),
    Workflow(usize, crate::workflows::Rule),
    Rule(usize, crate::rules::Rule),
    Lesson(Box<crate::lessons::Lesson>),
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
    copied: Option<(u64, f32)>,
    images: Vec<PathBuf>,
    marks: Vec<crate::marks::Mark>,
    strip: Scroll,
    quotes: Vec<String>,
    quote_strip: Scroll,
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
    editing: Option<(String, Draft, Rect)>,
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
    pull: bool,
    issue: bool,
    worktrees: bool,
    vault: bool,
    lessons: bool,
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
    fn stop_typing(&mut self, ui: &mut Ui) {
        if self.typing.take().is_some() {
            ui.set_input(self.input, "");
        }
    }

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

    fn draft(&self, ui: &Ui) -> Draft {
        Draft { text: ui.inputs[self.input].text(), pastes: self.pastes.clone(), images: self.images.clone(), quotes: self.quotes.clone(), marks: self.marks.clone() }
    }

    fn put(&mut self, ui: &mut Ui, draft: Draft) {
        ui.set_input(self.input, &draft.text);
        (self.pastes, self.images, self.quotes, self.marks) = (draft.pastes, draft.images, draft.quotes, draft.marks);
    }

    fn bare(&self) -> bool {
        self.images.is_empty() && self.quotes.is_empty() && self.marks.is_empty()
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
            (self.vault, "vault"),
            (self.lessons, "lessons"),
            (self.remotes, "remotes"),
            (self.history, "history"),
            (self.system, "system"),
            (self.doctor, "doctor"),
            (self.about, "about"),
            (self.report.is_some(), "report"),
            (self.notes, "notes"),
            (self.dashboard, "dashboard"),
            (self.pull, "pull"),
            (self.issue, "issue"),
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
        self.settings || self.notes || self.dashboard || self.pull || self.issue || self.group().is_some()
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

pub(crate) fn elicit(p: &Permission, a: &Asked) -> Result<Value, String> {
    let answer = ask::elicited(p, a)?;
    if let Some(url) = p.input["url"].as_str().filter(|u| answer["action"] == "accept" && (u.starts_with("https://") || u.starts_with("http://"))) {
        crate::platform::browse(url);
    }
    Ok(answer)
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
        let (token, inner, end) = match (c == '"').then(|| text[i + 1..].find('"')).flatten() {
            Some(j) => (&text[i..i + j + 2], &text[i + 1..i + 1 + j], i + j + 2),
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

fn claude_dir(config: &Config) -> Option<PathBuf> {
    config.agent_env().into_iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v))
}

const CLOUD_DRAFT: &str = "/cloud";
const OLDER_AROUND: usize = 6;
const OLDER_PART: usize = 16;
const LOADED_MOST: usize = 4 * crate::agents::MESSAGES;

pub(super) fn stoppable(v: &View, a: &Agent) -> bool {
    let mut root = a;
    while let Some(p) = root.parent.as_deref().and_then(|p| v.store.get(p)) {
        root = p;
    }
    a.busy() && (v.live)(&root.id)
}

impl Shell {
    pub fn new(ui: &mut Ui, config: Config) -> Self {
        let sessions = super::sessions::Sessions::new(ui);
        let (moded, roled, goals) = (sessions.modes(), sessions.roles(), sessions.goals());
        let (accounts, config_dir) = (crate::accounts::list(), claude_dir(&config));
        let console_t = (config.layout == "console") as u8 as f32;
        let lit = config.light(false);
        Shell {
            want: Some(config.folder.clone().unwrap_or_default()),
            config,
            pace: Default::default(),
            commands: HashMap::new(),
            latest_commands: Vec::new(),
            notice: None,
            notice_ok: false,
            resume_offer: None,
            reading: HashSet::default(),
            handoff: None,
            unrouted: false,
            skip_rule: None,
            handoffs: Default::default(),
            dictation: None,
            ending: Vec::new(),
            talk: None,
            notice_at: (String::new(), 0.0),
            toasts: toasts::Toasts::default(),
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
            tucked: false,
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
            design_edit: None,
            design_seen: (f32::MIN, PathBuf::new(), None),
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
            goals,
            team: crate::team::Team::default(),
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
            sharing: None,
            learned: 0,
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
            noted: Vec::new(),
            drafts: HashMap::new(),
            unborn: HashMap::new(),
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
            quote_menu: None,
            rewind_menu: None,
            turned: Vec::new(),
            accounts: (false, accounts),
            account_slot: Arc::default(),
            sample: None,
            clis: (f32::MIN, [false; PROVIDERS.len()]),
            signed: (f32::MIN, Arc::default()),
            login_states: Arc::default(),
            folds: Default::default(),
            login_models: HashMap::new(),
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
            context_counts: Default::default(),
            context_dressed: None,
            vault: crate::vault::open(crate::config::dir().filter(|_| !cfg!(test) && !crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed)).map(|d| d.join("notes-proposals.json"))),
            vault_input: ui.new_input(),
            vault_view: Default::default(),
            lessons: crate::lessons::open(crate::config::dir().filter(|_| !cfg!(test) && !crate::config::DEMO.load(std::sync::atomic::Ordering::Relaxed)).map(|d| d.join("lessons.json"))),
            lessons_view: Default::default(),
            sky: sky_view::Sky::new(ui.new_input()),
            transcript_paths: Cache::default(),
            costs: Default::default(),
            planning: None,
            undoing: None,
            pilot: crate::pr::Pilot::default(),
            joint: Default::default(),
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
        self.holds_keys() || (self.sky.typing && self.in_vault())
    }

    fn holds_keys(&self) -> bool {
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

    fn sets_agents(&self) -> bool {
        !self.in_vault() || (self.open && self.panels.last().is_some_and(|p| !p.closing && !p.card()))
    }

    pub fn focus_bar(&mut self) {
        self.focus = Some(if self.in_vault() { 1 } else { 2 });
    }

    pub fn focus_key(&self) -> Option<String> {
        if self.open {
            return Some(match self.panels.last() {
                Some(p) if p.settings && p.adding.is_some() => "account-field".into(),
                Some(p) if (p.settings || p.projects) && p.typing.is_some() => "number-field".into(),
                Some(p) if p.settings && p.finding => "settings-search".into(),
                Some(p) if self.library.typing && p.group().is_some_and(|g| g.0 == library_card::LIBRARY) => "library-search".into(),
                Some(p) if p.notes && p.finding => "notes-search".into(),
                Some(p) if p.issue => self.code.issue.focus_key().into(),
                Some(p) if p.pull && self.code.review.typing_key().is_some() => self.code.review.typing_key().unwrap_or_default().into(),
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
        self.holds_keys() && !pinned
    }

    fn dismiss(&mut self) {
        let console = self.console();
        for p in self.panels.iter_mut().filter(|p| !p.closing && !p.pinned && !(console && (p.spot().is_some() || p.side()))) {
            p.closing = true;
            self.away.extend(p.aim.clone().filter(|id| self.grid.iter().flatten().any(|x| x == id)).map(|id| (id, false)));
        }
    }

    fn card_menus(&mut self) -> Vec<(&str, &mut Menu)> {
        let mut all = Vec::new();
        all.extend(self.card_menu.as_mut().map(|m| (m.0.as_str(), &mut m.2)));
        all.extend(self.git_menu.as_mut().map(|m| (m.0.as_str(), &mut m.2)));
        all.extend(self.handoff_menu.as_mut().map(|m| (m.0.as_str(), &mut m.2)));
        all.extend(self.rewind_menu.as_mut().map(|m| (m.0.as_str(), &mut m.3)));
        all.extend(self.quote_menu.as_mut().map(|m| (m.0.as_str(), &mut m.2)));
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
        Panel { input, pastes: draft.pastes, images: draft.images, quotes: draft.quotes, marks: draft.marks, ..new }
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
                let grow = if new.sized() { let [w, h] = if new.dashboard { [COLUMN, WIDE_CARD[1]] } else if new.pull { review_card::SIZE } else if new.issue { issue_card::SIZE } else { WIDE_CARD }; Vec2::new(ui.px(w - 640.0), ui.px(h - 240.0)) } else if new.card() { Vec2::new(-ui.px(160.0), f32::INFINITY) } else { new.aim.as_deref().map_or(Vec2::ZERO, |id| self.sessions.chat_size(id)) };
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
        let draft = p.draft(ui);
        if draft.is_empty() || !text.starts_with('/') {
            ui.set_input(p.input, &format!("{}{text}", draft.text));
        } else if !self.stashes.contains_key("") {
            (p.pastes, p.images, p.quotes, p.marks) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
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

    pub fn open_beside(&mut self, ui: &mut Ui, id: String) {
        self.adopt = true;
        self.open_aimed_with(ui, id, "");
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

    pub fn toggle_schedules(&mut self, ui: &mut Ui) {
        if let Some(p) = self.panels.last_mut().filter(|p| p.schedules && self.open) {
            (p.closing, self.open) = (true, false);
        } else {
            self.focus_on(ui, "", Panel { schedules: true, ..Panel::default() });
        }
    }

    pub fn demo_paste(&mut self, ui: &mut Ui, lines: usize) {
        let Some(p) = self.panels.last_mut() else { return };
        let text: String = (1..=lines).map(|i| format!("log line {i}\n")).collect();
        let token = draft::fold(&mut p.pastes, text.trim_end());
        let now = ui.inputs[p.input].text();
        ui.edit_input(p.input, &format!("{now}{token}"));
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

    pub fn read_usage(&self) {
        if self.repos.demo.is_none() {
            let roots = self.roots.iter().cloned().chain(crate::accounts::bases("codex")).collect();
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
        format!("{}{}", if glued { below(&typed) } else { "" }, super::input::path_text(path))
    }

    pub fn build(&mut self, ui: &mut Ui, mut v: View) -> Option<Action> {
        self.guard(v.store);
        self.vault_news();
        self.lessons_news();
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
        self.tend_pull(ui);
        self.tend_issue(ui);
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
            for f in p.file.iter().chain(&p.kept).filter(|f| f.edited) {
                (self.notice_ok, self.notice) = if self.vault_keep(ui, f) { (true, Some(vault_card::KEPT.into())) } else { (false, Some(format!("Closed without saving {}", f.name()))) };
            }
            if let Some(id) = p.draft_key() {
                let kept = p.draft(ui);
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
        self.design_settle();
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
        let sets = self.sets_agents();
        for (what, hotkey) in [(Pick::Model, "model"), (Pick::Effort, "effort"), (Pick::Mode, "mode")] {
            if shortcut(ui, self.config.key(hotkey)) && sets {
                let (list, now) = (what.choices(), self.setting(what, target));
                let at = list.iter().position(|c| c.1 == now).map_or(list.len() - 1, |i| i);
                let next = (1..=list.len()).map(|k| (at + k) % list.len()).find(|&i| what != Pick::Model || self.locked_for(target, list[i].1).is_none()).unwrap_or(at);
                action = self.choose(what, list[next].1, target).or(action);
            }
        }
        if shortcut(ui, self.config.key("folder")) && target.is_none() && sets {
            let c = &mut self.config;
            let next = c.folder.as_ref().and_then(|f| c.recent.iter().position(|r| r == f)).map_or(0, |i| (i + 1) % c.recent.len());
            if let Some(f) = c.recent.get(next).cloned() {
                c.folder = Some(f);
                c.save();
            }
        }
        if shortcut(ui, self.config.key("layout")) {
            action = Some(Action::Tray(TrayEvent::Layout));
        }
        if shortcut(ui, self.config.key("privacy")) {
            self.turn_privacy();
        }
        if shortcut(ui, self.config.key("theme")) {
            let light = self.config.light(self.system_light);
            self.config.theme = if light { "dark" } else { "light" }.into();
            self.config.save();
            self.wipe_from = None;
            if !self.console() {
                (self.notice_ok, self.notice) = (true, Some(format!("Console is {} now; Orbit and Vault are always dark", self.config.theme)));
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
        ui.steps_shut = !self.config.expand_steps;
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
        action = self.sky(ui, v.store).or(action);
        let listed = self.sessions.open;
        let roots = if self.pilot.demo { Vec::new() } else { self.roots.clone() };
        if shortcut(ui, self.config.key("sessions")) {
            self.sessions.toggle(ui);
            self.sessions_top |= self.sessions.open;
            self.focus.take_if(|_| self.sessions.open);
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
        let (usage, limits, names) = self.in_use(v.store, target);
        action = self.bar(ui, (usage, &limits, &names), v.now, (target, ran, mute), v.store.signed_out, tasks, &needs).or(action);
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
        if self.config.switch_on_limit || self.config.switch_login {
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
        self.quote_menu(ui);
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
        self.sky_menu(ui);
        if ui.input.pressed && !ui.input.cursor.is_some_and(|p| ui.over_ui(p) || self.sky_star(ui, p).is_some()) {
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
        action = action.or_else(|| self.next_queued(v.store));
        if let Some((centre, radius)) = v.nucleus.filter(|_| self.panels.is_empty() && self.config.empty_hint && self.config.layout == "orbit") {
            let (text, size) = ("Type to start an agent", ui.px(13.0));
            let w = ui.measure(text, size, Font::Text);
            let at = Rect::new((centre.x - w * 0.5).round(), (centre.y + radius + ui.px(S16)).round(), w, (size * LINE).round());
            ui.text(text, Vec2::new(at.x, at.y), size, DIM, Font::Text, None);
            ui.describe("empty-hint", Role::Label, text, at);
        }
        ui.alpha = (1.0 - ui.flat) * (1.0 - self.sky.t);
        self.labels = if self.zoom.is_some() || self.flat() || self.sky.t >= 1.0 { Vec::new() } else { inspect::labels(ui, std::mem::take(&mut v.tips), std::mem::take(&mut v.folders)) };
        ui.alpha = 1.0;
        self.sky_names(ui);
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
                self.focus.take_if(|_| self.sessions.open);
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
        self.privacy_sign(ui, Rect::new(ui.size.x - w * 4.0, 0.0, w, h));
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

    #[cfg(test)]
    fn top(&self) -> &Panel {
        self.panels.last().unwrap()
    }
}

#[cfg(test)]
mod tests;
