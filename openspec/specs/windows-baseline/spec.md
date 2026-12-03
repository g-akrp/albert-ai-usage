# Windows behavior baseline

## Purpose

Capture implemented Windows AI Usage v0.2.0 behavior, including the approved tray raster and panel resize integration based on `67a1242`. This is a traceable baseline, not a roadmap. Tray, flyout, settings, process, and packaging behavior is Windows-native and independent of the macOS capability. Evidence includes source, synthetic tests, and isolated native smoke checks; live provider sessions are not assumed.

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

### Requirement: Approved Windows tray raster

- At 16×16 the icon MUST match the approved tight preview: three equal logical columns across two bands, 5/4/5-pixel ink widths at x=0/6/11, one-pixel interior gutters, no horizontal outer margins for three-character rows, and a transparent separator at y=8.

#### Scenario: Lay out the 16-pixel raster

- **WHEN** a three-character two-band tray icon is rendered at 16×16
- **THEN** ink columns, gutters, and the y=8 separator follow the approved layout

### Requirement: Tray glyphs, colors, and scaling

- Glyphs MUST preserve bold block forms, distinguish D from O, use a straight 7, and right-align single-digit percentages. A displayed 100% MUST use `FULL` in one lower band spanning x=0..15, y=9..15.
- Provider and usage colors MUST remain unchanged. Larger icons MUST nearest-neighbor scale the approved raster without interpolation; a DPI size change MUST replace the native icon even when text and colors are unchanged.

#### Scenario: Render approved synthetic usage

- **WHEN** synthetic Codex usage is 7% or 47%, or Claude usage is 100%
- **THEN** all 256 BGRA pixels match the corresponding approved fixture, including transparency and colors

#### Scenario: Resize an unchanged tray icon

- **WHEN** the requested tray raster changes from 16 to 24 pixels with unchanged content
- **THEN** the native HICON is rebuilt at 24×24 with exact nearest-neighbor pixels and no blend between different sizes

### Requirement: Flyout panel

- Clicking the tray icon MUST open a native anchored flyout with one visible card per enabled provider run, including separate Copilot account runs.
- The flyout MUST support collapse, pin, hide, retry, move up/down, Refresh Now, Providers, Hidden Cards, Open Providers Folder, version, and Quit.
- Non-Quit/non-folder actions MUST keep flyout open and focus on the action; Escape, outside click, icon activation, folder, and Quit MUST close it.

#### Scenario: Operate provider card

- **WHEN** user pins, hides, collapses, retries, or moves a card
- **THEN** flyout updates in place and retains control focus

### Requirement: Windows panel resize motion

- A visible panel size change MUST ease its physical bounds over 180 ms, preserve the nearest tray corner where the work area permits, and remain within the work area.
- Interrupted resize MUST start from the last displayed bounds; repeated targets MUST NOT restart motion or reposition an idle window.

#### Scenario: Retarget an expanding panel

- **WHEN** a synthetic panel begins expanding and receives a smaller target before completion
- **THEN** it shrinks from its last displayed bounds without jumping, overshooting, or extending motion for repeated identical targets

### Requirement: Panel resize snapping

- Initial placement, DPI/work-area changes, and reduced motion MUST snap to target bounds. Enabling reduced motion during animation MUST finish active panel motion immediately.

#### Scenario: Disable motion or change display geometry

- **WHEN** reduced motion is enabled or DPI/work-area geometry changes during resize
- **THEN** panel bounds snap to the new clamped target and completed motion requires no further animation ticks

### Requirement: Panel focus and resize lifecycle

- Surviving keyboard actions MUST retain focus across relayout. Scrolling MUST keep the focus outline visible during shrink and card reflow; hit testing MUST follow displayed card positions and reject points outside the client viewport.
- Resize MUST use the existing transient animation timer, stop it when motion and visible activity finish, and resize the Direct2D target with the native client area.

#### Scenario: Keep keyboard focus visible while shrinking

- **WHEN** a surviving focused control would fall below a shrinking viewport or moves with an animated card
- **THEN** focus remains on that action and scrolling keeps its outline inside the viewport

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
- `windows/core/tests/{tray_raster,panel_resize,motion}.rs` cover approved pixel fixtures, scaled pixels, resize interruption, anchoring, and reduced motion. Fixture provenance is in `windows/core/tests/fixtures/tray-raster.md`.
- `windows/app/src/panel_tests.rs` exercises an invisible native window, Direct2D resize, moving hit targets, focus visibility, idle positioning, and timer shutdown with synthetic data and an isolated settings folder.
- `windows/app/src/platform.rs` tests native HICON dimensions and BGRA readback at 16/20/24/28/32/40/48/64 pixels, unchanged-content DPI updates, and reduced-motion opacity completion. Shell notification registration is mocked.

Implemented: native tray/flyout, settings persistence, launch-at-login control, provider loading/mapping, bounded runs, refresh/backoff, quota/reset/error display, snapshots, `--json`, MCP, portable build/package scripts.

Not present: macOS menu bar/Dock behavior, Homebrew/DMG workflow, cross-platform GUI, helper daemon, live account database, credential handling by AI Usage.

Not runtime-verified: live provider sessions, interactive keyboard/theme behavior, real taskbar DPI transitions, Explorer restart, ARM64 runtime, memory endurance, portable GUI smoke, MSI build/install/upgrade/uninstall. Native smoke does not establish full desktop behavior. WiX EULA acceptance remains pending.

Verification scope: source/tests/docs, isolated native smoke, and local x64 release build. The sibling panel-animation worktree was read only to import its verified uncommitted Windows diff. No live provider calls, credentials, account data, production install, commit, push, merge, or publication.
