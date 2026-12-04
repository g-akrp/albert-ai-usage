# Windows behavior baseline

## Purpose

Capture implemented Windows AI Usage v0.2.0 behavior at commit `de89d6e`. This is a traceable baseline, not a roadmap. Shared behavior follows the macOS organization where implemented; tray, flyout, settings, process, and packaging behavior is Windows-native. Evidence is limited to tracked source, tests, provider JSON, docs, and commands run in this worktree. Live provider calls, credentials, and runtime UI behavior are not assumed.

## Requirements

### Requirement: Native Windows application

- The app MUST use Rust, Win32, Direct2D, and DirectWrite without a web view, GUI framework, helper daemon, async runtime, or third-party date library.
- The app MUST use a notification-area icon, stay out of the taskbar, enforce one instance, and restore its icon after Explorer restarts.

#### Scenario: Start application

- **WHEN** user starts the Windows executable
- **THEN** one native tray application owns the flyout and provider workers

### Requirement: Tray icon and modes

- The tray icon MUST show provider or pinned-group label plus headline percentage, with green below 70%, orange from 70%, and red from 90%.
- The app MUST support Pinned, Cycle, and Most Urgent modes; Cycle MUST advance every 3 seconds through visible card order.
- Loading MUST show `--`; errors MUST show `ERR`; no usable target MUST show the neutral placeholder.

#### Scenario: Select tray presentation

- **WHEN** user changes tray mode or a provider result arrives
- **THEN** tray content updates using persisted pin, cycle order, or highest visible usage

### Requirement: Flyout panel

- Clicking the tray icon MUST open a native anchored flyout with one visible card per enabled provider run, including separate Copilot account runs.
- The flyout MUST support collapse, pin, hide, retry, move up/down, Refresh Now, Providers, Hidden Cards, Open Providers Folder, version, and Quit.
- Non-Quit/non-folder actions MUST keep flyout open and focus on the action; Escape, outside click, icon activation, folder, and Quit MUST close it.

#### Scenario: Operate provider card

- **WHEN** user pins, hides, collapses, retries, or moves a card
- **THEN** flyout updates in place and retains control focus

### Requirement: Settings and launch at login

- Settings MUST persist pin, hidden cards, disabled providers, collapsed cards, card order, tray mode, refresh interval, and overflow-hint state in `%APPDATA%\ai-usage\settings.json`.
- Settings writes MUST use an atomic replacement; malformed or oversized settings MUST fall back safely.
- Launch at Login MUST toggle the current-user Run registration; provider settings MUST remain user-scoped.

#### Scenario: Persist preferences

- **WHEN** user changes card, provider, tray, refresh, or login settings
- **THEN** settings survive restart through the user settings file

### Requirement: Provider configuration

- Shipped providers MUST be Claude Code, Codex, GitHub Copilot, and Antigravity.
- Provider definitions MUST load shared JSON, then Windows overrides, then matching user files from `%APPDATA%\ai-usage\providers\`; later matching files replace earlier files.
- Invalid provider files MUST become visible configuration errors without blocking valid providers.

#### Scenario: Reload provider definitions

- **WHEN** user selects Refresh Now
- **THEN** provider files reload and valid matching user definitions replace shipped definitions

### Requirement: Provider protocols and mapping

- Claude Code MUST use its configured stream JSON exchange; Codex MUST use `codex app-server --stdio` and `account/rateLimits/read`; Antigravity MUST use `agy -p /usage --output-format json`.
- Windows Copilot MUST discover `github.com` accounts through `gh`, run one account per card, and use its PowerShell adapter with `AI_USAGE_ACCOUNT`.
- Reports MUST map plan, access/availability, meters, windows, used percentage, reset time, duration, and optional counts.

#### Scenario: Map provider report

- **WHEN** configured provider output maps successfully
- **THEN** its provider or account run exposes mapped usage windows and metadata

### Requirement: Provider process isolation

- Each capture MUST use a fresh empty temporary folder, direct executable lookup with Windows PATH/PATHEXT rules, bounded output, discarded stderr, and a whole-run timeout.
- Each provider process tree MUST belong to an owned Job Object killed on timeout or quit; at most two captures MAY run concurrently.
- Provider execution MUST strip inherited `GH_TOKEN` and `GITHUB_TOKEN`, never store credentials, and avoid exposing raw provider output.

#### Scenario: Stop unsafe provider run

- **WHEN** provider capture times out, is cancelled, or exceeds output limits
- **THEN** owned process tree stops and bounded error state reaches the card

### Requirement: Refresh scheduling

- The app MUST use one schedule timer with 10 s ticks for 10 s or 30 s intervals and a 30 s tick otherwise; selectable intervals MUST be 10 s, 30 s, 1 min, and 5 min, defaulting to 5 min.
- Disabled providers MUST not run. Failed runs MUST back off with increasing delays capped at 30 min. A refresh while running MUST queue at most one follow-up.
- Antigravity's configured interval MUST be 10 min where its provider definition requires it.

#### Scenario: Refresh providers

- **WHEN** app starts, a provider is due, or user selects Refresh Now
- **THEN** enabled providers run within concurrency limits and completion updates tray, panel, and snapshot

### Requirement: Usage display and quota states

- Cards MUST show loading, failure, unavailable, access, plan, no-data, usage-limit, reset, relative-time, percentage, count, and stale states when applicable.
- Rings MUST prioritize session, then weekly, then remaining windows, cap at four, and keep extra windows as text; Antigravity MUST render one chart per model group.
- Counts MUST preserve unclamped used values, limits, and conditional units such as `credits`.

#### Scenario: Show quota state

- **WHEN** report contains quota, reset, unavailable, access, or failure data
- **THEN** card shows corresponding notice, chart, count, reset text, or error without fabricating usage

### Requirement: Reset and stale behavior

- Future resets MUST show local date/time plus compact relative time; past resets MUST show `resetting…`; absent resets MUST omit reset text.
- A successful report followed by failure MUST retain last-known values and show `Stale: <reason>`; failure without prior success MUST show no chart.
- Snapshot stale MUST become true when age exceeds three times its stored refresh interval.

#### Scenario: Cross reset or transient failure

- **WHEN** reset passes or a previously successful provider fails
- **THEN** UI shows `resetting…` or retained values with a stale notice

### Requirement: Usage snapshot

- After polling, the app MUST atomically write visible-provider snapshot to `%APPDATA%\ai-usage\usage.json`.
- Snapshot MUST include generated time, interval, provider status/message, tightest remaining percentage/reset, all windows, counts, durations, and derivable elapsed percentage.
- `--demo` MUST use isolated `%LOCALAPPDATA%\ai-usage\demo\` paths.

#### Scenario: Publish snapshot

- **WHEN** provider completion updates application state
- **THEN** latest visible-provider data is written to snapshot without credentials or raw provider output

### Requirement: JSON and MCP export

- `ai-usage.exe --json` MUST read only snapshot, print JSON, exit 0 on valid data, and exit 1 with an error object when snapshot is missing or corrupt.
- `ai-usage.exe --mcp` MUST expose newline-delimited JSON-RPC `initialize`, `tools/list`, and read-only `usage`; it MUST read only snapshot and never start provider CLIs.

#### Scenario: Read exported usage

- **WHEN** client invokes `--json` or MCP `usage`
- **THEN** client receives snapshot-derived data or an explicit error without provider execution

### Requirement: Build and portable packaging

- Native builds MUST target x64 and ARM64 through tracked PowerShell scripts; portable ZIPs MUST contain the statically linked executable and `SHA256SUMS`.
- Release version changes MUST flow through `windows/scripts/release.ps1`; scripts MUST not commit, push, publish, install, or accept WiX terms.
- MSI source MUST remain build-time WiX 7 only and MUST preserve user settings/providers on uninstall when packaging is used.

#### Scenario: Build portable artifact

- **WHEN** maintainer runs tracked build and portable package scripts
- **THEN** architecture-specific ZIPs and checksum file are produced locally

## Traceability

Source evidence:

- App: `windows/app/src/main.rs`, `windows/app/src/platform.rs`, `windows/app/src/settings.rs`.
- Core: `windows/core/src/{card_model,card_order,child_env,config,exe_lookup,json,mcp,motion,panel_layout,pixel_icon,process,relative_time,report,runner,schedule,settings_model,snapshot,store,tray_event}.rs`.
- Provider data: `Resources/providers/{claude,codex,antigravity,copilot}.json`, `Resources/providers-windows/copilot.json`.
- Docs: `docs/specs/windows/{icon,panel,runner,release}.md`, `docs/changes/windows-tray-app.md`, `docs/changes/windows-parity.md`.
- Packaging: `windows/installer/Package.wxs`, `windows/scripts/{build,package,release}.ps1`.

Test evidence:

- `windows/core/tests/{config,copilot_adapter,environment,mcp,models,motion,panel_layout,pixels,report,runner,schedule,snapshot,store,time,tray_event,tray_size,unavailable_card,windows_defaults}.rs`.
- Tests cover provider mapping, Copilot adapter, token filtering, process bounds, schedules, card/panel models, tray rendering, snapshots, MCP, reset formatting, settings defaults, and unavailable usage.

Implemented: native tray/flyout, settings persistence, launch-at-login control, provider loading/mapping, bounded runs, refresh/backoff, quota/reset/error display, snapshots, `--json`, MCP, portable build/package scripts.

Not present: macOS menu bar/Dock behavior, Homebrew/DMG workflow, cross-platform GUI, helper daemon, live account database, credential handling by AI Usage.

Not runtime-verified: live provider sessions, full keyboard/focus/scroll/theme/DPI/endurance behavior, Explorer restart, ARM64 runtime, memory endurance, portable GUI smoke, MSI build/install/upgrade/uninstall. WiX EULA acceptance remains pending.

Verification scope: source/tests/docs only; no live provider calls, credentials, account data, other worktrees, CI, release, install, commit, push, merge, or publish actions.
