# Security Policy

## Supported Versions

Security fixes are applied to the latest release on the `main` branch of `BryceCanyonCounty/scout-ide`.

## Security Design Principles
- **BYOK API Keys Stay in RAM Only:** Cloud provider API keys (Anthropic, OpenAI, OpenRouter, Gemini, Custom) are never written to disk, logs, or `localStorage`.
- **Local-First Execution:** The RedLookup 29,967-entry database, Lua 5.4 Simulator, RedM Linter, and optional local `Scout 1.0` model run 100% locally on your machine.
- **Safe Agent Checkpoints:** Scout Agent automatically snapshots every file before editing so any modification can be visually diffed and reverted in 1 click.

## Reporting a Vulnerability
Please **do not** open a public GitHub issue for security vulnerabilities.
Instead, use GitHub's **Private Vulnerability Reporting** on `BryceCanyonCounty/scout-ide` (Security → Advisories → Report a vulnerability) and include reproduction steps and affected version.
