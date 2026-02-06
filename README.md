# Agent Desktop Monorepo

MVP desktop app for installing/configuring/running/updating OpenClaw.

## Structure

- `apps/agent-desktop`: Tauri v2 + React + TypeScript app.
- `packages/shared`: Shared TypeScript types used by frontend.

## Prerequisites

- Node.js 22.12+ is auto-managed by the app installer (portable runtime download fallback)
- Rust 1.83+ (recommended: latest stable via `rustup`)
- Tauri system prerequisites for your OS

## Run in dev mode

```bash
npm install
npm run dev
```

This starts Vite and `tauri dev` for the desktop shell.

## Build installers

```bash
npm run build
```

This runs `tauri build` from `apps/agent-desktop`.

## MVP status

Implemented now:

- App shell with routes: Home, Model Setup, Logs
- Persistent app config in app data directory (`config.json`)
- Encrypted-at-rest API key fallback (`secret_provider_api.enc` + local key)
- `EngineAdapter` abstraction + replaceable `OpenClawAdapter`
- Install flow with source download strategy (`git clone` first, release zip fallback) + dependency install attempt
- Start/Stop/Open UI backed by Rust process manager
- Dummy server flow for process and log validation (current start command target)
- Ollama detection + model pull API calls
- Tauri updater wiring enabled in config
- Tests:
  - TS unit tests for install state machine
  - Rust smoke test for process spawn

Next integration pass:

- Replace dummy start command with real OpenClaw server start command and add health endpoint validation gates.
- Add keychain-backed secret storage (current fallback is encrypted-at-rest local secret files).
- Add richer install step error mapping and step-level retry/resume UI.
