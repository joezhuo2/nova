# Contributing

Bug reports and pull requests are welcome.

## Reporting a bug

Open an issue with the bug report template. Include your Nova version (from the release you installed), your Windows version, and your GPU if it is relevant.

## Build and test

Nova is a Windows desktop app. You need Windows 10 or 11 (x64) and Rust stable, edition 2024 (1.85 or newer).

```bash
cargo build --release
cargo test
```

## Pull requests

Branch from `main` and open a pull request back into `main`. Keep changes small and focused, and keep commits small too.

Before opening a PR:

- Run `cargo fmt` and `cargo test`.
- Add an entry under a `## [x.y.z]` section in `CHANGELOG.md` for anything a user would notice.
- Make sure no secrets, tokens or personal paths are committed.

## Code style

- Format with `cargo fmt`.
- Do not add explanatory comments. Use a one-line comment only for a non-obvious why.
- Mark known shortcuts with `// shortcut: <limit>, <when to upgrade>`.
- New logic gets a small test.
