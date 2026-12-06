# Security Policy

## Supported versions

Only the latest release is supported. Fixes are made on `main` and shipped in a new release.

## Reporting a vulnerability

Do not open a public issue for security problems. Report them privately with GitHub private vulnerability reporting:

https://github.com/joezhuo2/nova/security/advisories/new

Include:

- The Nova version and Windows version.
- Steps to reproduce, or a proof of concept.
- The impact you expect.

Response is best effort. You should get an acknowledgement within a week. Confirmed issues are fixed in a new release and credited in the advisory unless you ask not to be.

## Scope

In scope:

- Nova's handling of the `claude` child processes it starts and the Claude Code session transcripts it reads under `~/.claude`.
- The self-update path, which downloads and runs an installer from GitHub Releases.

Out of scope:

- Claude Code itself and the Anthropic API. Report those to their respective vendors.
- Issues that require an attacker to already have local access to the user's account.
