<p align="center">
  <img src="assets/banner.webp" alt="Nova">
</p>

<p align="center">
  <a href="https://github.com/joezhuo2/nova/releases/latest"><img src="https://img.shields.io/github/v/release/joezhuo2/nova?logo=github&color=orange" alt="release"></a>
  <a href="https://github.com/joezhuo2/nova/releases"><img src="https://img.shields.io/github/downloads/joezhuo2/nova/total?logo=github&color=blue" alt="downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey" alt="platform: Windows, macOS, Linux">
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-wgpu-DEA584?logo=rust&logoColor=white" alt="Rust, wgpu"></a>
</p>

<p align="center">
  <a href="#install">Install</a> •
  <a href="#features">Features</a> •
  <a href="#a-few-shortcuts">Shortcuts</a> •
  <a href="#documentation">Documentation</a> •
  <a href="#development">Development</a> •
  <a href="#privacy">Privacy</a> •
  <a href="#license">License</a>
</p>

> Nova is a native app for managing AI coding agents from Claude, Codex, Gemini, and other providers in one window, with both a visual Orbit scene and a classic Console layout. Orchestrate multi-agent projects with a coordinator and live shared memory, cut token spend with Eco and Feather modes, and handle diffs, live previews, and PRs without touching a terminal.

<p align="center">
  <img src="assets/demo.webp" alt="Nova demo at 60 frames a second: hovering a strand, opening a chat's card with its tool calls, the card's menu, allowing a permission request, then zooming back out to the strands" width="720">
</p>

<p align="center">
  <img src="assets/constellation.webp" alt="Strands for twelve agents in four project folders" width="32%">
  <img src="assets/card.webp" alt="A strand's card with a permission request and Allow and Deny buttons" width="32%">
  <img src="assets/chat.webp" alt="A chat showing a Markdown message with a code block and a table" width="32%">
</p>

<p align="center"><sub>The demo and screenshots show placeholder agents from <code>nova --demo</code>.</sub></p>

> [!IMPORTANT]
> Nova drives the Claude Code CLI. If it is missing or signed out, the
> **Installation** tab opens on start and installs it and signs you in, with no
> terminal.

## Install

Get the latest installer from
[Releases](https://github.com/joezhuo2/nova/releases/latest).

- Run the installer, then open Nova from the Start menu.
- The installer and `nova.exe` are code signed from v0.8.8 on. To check a
  download, right-click it and pick **Properties > Digital Signatures**.
- Nova adds a tray icon.

> [!IMPORTANT]
> Closing the window does not quit Nova. It hides to the tray and agents keep
> running. Click the tray icon to bring it back, or right-click it and pick
> Quit. Nova tells you this once, the first time you close it.

On macOS and Linux, unpack the `.tar.gz` from the same page and run `./nova`.
There is no tray there, and a few features are Windows only:
[docs/macos-linux.md](docs/macos-linux.md) lists what differs and the libraries
Linux needs.

## Features

| | What it does |
|---|---|
| **[The scene](docs/features.md#what-you-see)** | Every agent as a strand of light, coloured by model and as long as its context, with its status at the tip |
| **[Three layouts](docs/features.md#console-layout)** | Orbit, the space scene, Console, a flat grey window with a session list, split chat panes and side cards, or [Vault](docs/features.md#vault-layout), your long-term notes as stars; `Alt+Shift+O` switches live |
| **[Launching](docs/features.md#launch-agents)** | A prompt bar with slash commands and `@` files, a prompt box over any app, git worktrees, and the model, effort and permission mode per chat |
| **[Modes](docs/modes.md)** | Fast for quicker answers, Persistent for long jobs, and Eco and Feather to spend less: 33% and 57% cheaper in tests |
| **[Specializations](docs/specializations/README.md)** | One job per chat: Bug hunt, Review, Security review, UI review, Performance, Ideas only or Ship, each measured against the same agent without it |
| **[Lessons](docs/specializations/lessons.md)** | Learns from your corrections: agents repeated 14% of the mistakes they were corrected on, against 87% without it |
| **[Chats](docs/features.md#inspect-and-talk)** | Messages back to the first one, tool calls, files, diffs with comments, a terminal and a live web preview |
| **[Projects](docs/features.md#projects)** | Folders with their own instructions, files and defaults, and a [coordinator](docs/features.md#coordinator-and-threads) that splits work into threads and keeps you updated |
| **[Providers](docs/features.md#launch-agents)** | Codex, opencode, Kiro, GitHub Copilot, Gemini, Qwen, Antigravity and Grok beside Claude, local models through Ollama or your own server, several accounts and handoff between them |
| **[Pull requests](docs/features.md#inspect-and-talk)** | Auto-fix CI, auto-merge when green and review comments sent to the agent |
| **[Away from the desk](docs/features.md#inspect-and-talk)** | Remote control, dispatch from your phone, cloud sessions and [scheduled prompts](docs/features.md#settings) |
| **[Voice](docs/features.md#inspect-and-talk)** | Dictation and hands-free voice chat, transcribed on your PC |
| **[Computer use](docs/features.md#inspect-and-talk)** | On Windows, agents on any provider can see your screen and work in your apps, with rules for what they may touch and Esc twice to stop |
| **[Other machines](docs/features.md#ssh-and-wsl)** | Chats on SSH hosts and WSL distros, and [sessions started outside Nova](docs/features.md#external-sessions) |
| **[Alerts](docs/features.md#alerts)** | Notifications with Allow and Deny, quiet hours, and switches for both in the [tray menu](docs/features.md#usage-and-tray) |
| **[Claude Code setup](docs/features.md#settings)** | Settings, permission rules, connectors, skills, plugins, memory files and sign-in, all without a terminal |
| **[Usage](docs/features.md#usage-and-tray)** | Limit rings on the bar and token history for every provider |

> [!TIP]
> `Ctrl+K` searches every menu row, setting, hotkey, session and message in one box.

## A few shortcuts

| Action | Input |
|---|---|
| Show or hide Nova, from any app | `Ctrl+Alt+N` |
| Start a chat from any app | `Ctrl+Alt+Space` |
| Select the next strand, then open it | `Alt+N`, `Enter` |
| Open the next agent that needs you | `Alt+U` |
| Allow or deny a permission | `Ctrl+Y`, `Ctrl+N` |
| Session list | `Ctrl+B` |

The rest are in [docs/hotkeys.md](docs/hotkeys.md), and you can change them in
Settings > Hotkeys.

## Documentation

| File | What it covers |
|---|---|
| [docs/features.md](docs/features.md) | Every feature in detail |
| [docs/modes.md](docs/modes.md) | Fast, Persistent, Eco and Feather mode: when to use each, and measured results |
| [docs/specializations](docs/specializations/README.md) | What each specialization and Lessons were measured to do, on every test project |
| [docs/hotkeys.md](docs/hotkeys.md) | Mouse controls and keyboard shortcuts |
| [docs/macos-linux.md](docs/macos-linux.md) | What differs on macOS and Linux |
| [docs/privacy.md](docs/privacy.md) | What Nova stores, reads and sends |
| [docs/development.md](docs/development.md) | Building, command line flags, how it works, performance and source layout |
| [docs/architecture.md](docs/architecture.md), [docs/design.md](docs/design.md) | Technical and interface design |
| [APP-MAP.md](APP-MAP.md) | Which source file draws each part of the screen |
| [CHANGELOG.md](CHANGELOG.md) | What changed in each release |

## Development

Nova is written in Rust and drawn with wgpu. You need stable Rust 1.85 or
later; on Linux, also a C toolchain.

```bash
git clone https://github.com/joezhuo2/nova.git
cd nova
cargo build --release
cargo test
```

`nova --demo` runs it with placeholder agents. More is in
[docs/development.md](docs/development.md).

## Privacy

Nova talks to the agent CLIs on your PC and keeps no session data of its own.
Tokens are never logged or sent anywhere but Anthropic, and dictation stays on your
PC. [docs/privacy.md](docs/privacy.md) lists every file it keeps and everything it
downloads.

## License

[MIT](LICENSE)
