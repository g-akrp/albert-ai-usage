# macOS behavior baseline

## Purpose

Capture implemented macOS behavior at git tag `v1.18.0` (`fc0ad870`). This is a traceable baseline, not a roadmap. Windows behavior is out of scope. Evidence is limited to tracked source, docs, provider JSON, and `CoreChecks` at that tag.

## Requirements

### Requirement: Platform and architecture

- The macOS app MUST require macOS 13 or later.
- The app MUST use Swift/AppKit with no SwiftUI, third-party package, helper daemon, or cross-platform GUI framework.
- The app MUST run as a menu bar app without a Dock icon.
- The app MUST use one schedule timer: 30 s normally, 10 s when refresh interval is 10 s or 30 s. Icon cycling uses a separate presentation timer only when Cycle Menu Bar is active.

#### Scenario: Launch on supported macOS

- **WHEN** the app launches on a supported Mac
- **THEN** it appears in the menu bar without a Dock icon

### Requirement: Provider report mapping

- The app MUST obtain usage by running each configured provider's own CLI and mapping its JSON/report output to plan, access/availability flags, meters, windows, used percent, reset time, duration, and optional count.
#### Scenario: Provider report

- **WHEN** a configured provider runs successfully
- **THEN** its report becomes mapped usage data

### Requirement: Shipped providers

- Shipped providers MUST be Claude Code, Codex, GitHub Copilot, and Antigravity.

#### Scenario: Shipped provider

- **WHEN** shipped provider configs load
- **THEN** Claude Code, Codex, GitHub Copilot, and Antigravity are available

### Requirement: Provider protocol mapping

- Claude Code MUST run its `get_usage` stdio exchange and expose session (`five_hour`) and weekly (`seven_day`) windows.
- Codex MUST run `codex app-server --stdio`, initialize it, request `account/rateLimits/read`, and expose primary/session and secondary/weekly windows.

#### Scenario: Claude and Codex protocol

- **WHEN** Claude Code or Codex runs
- **THEN** its session and weekly report windows become visible

### Requirement: Copilot and Antigravity protocols

- GitHub Copilot MUST discover successful `github.com` accounts through `gh`, run once per account, and show each account as a distinct run/card.
- Antigravity MUST run `agy -p /usage --output-format json`, expose one meter per model group, and expose one window per bucket.

#### Scenario: Provider protocol

- **WHEN** Claude Code, Codex, Copilot, or Antigravity runs
- **THEN** provider-specific report windows become visible

### Requirement: Copilot meter filtering

- Copilot Chat and Completions MUST be omitted when `has_quota` is false or `unlimited` is true.
- Copilot Premium Interactions MUST be omitted when `entitlement` is zero or `unlimited` is true; `has_quota` MUST NOT suppress a nonzero entitlement.
- Copilot Premium Interactions MUST expose `entitlement - quota_remaining` as optional count, with unit `credits` only when `token_based_billing` is true. Count overage MUST remain unclamped.

#### Scenario: Copilot meter filtering

- **WHEN** Copilot report contains unavailable or unlimited meters
- **THEN** those meters are omitted while nonzero Premium Interactions entitlement remains visible

### Requirement: Provider configuration

- A provider config MUST be JSON data. User config at `~/.config/ai-usage/providers/<id>.json` MUST replace shipped config with the same id. Configs MUST reload on Refresh Now; invalid configs MUST appear with their load reason.

#### Scenario: User provider config

- **WHEN** Refresh Now reloads a matching user config
- **THEN** valid user JSON replaces shipped config and invalid JSON shows its load reason

### Requirement: Provider process isolation

- Provider processes MUST launch directly, from an empty temporary folder, in their own process group, with stderr discarded. Timeout MUST kill the whole process group.
- Provider execution MUST enforce configured output limits and MUST use a minimal environment. `GITHUB_TOKEN` and `GH_TOKEN` MUST NOT be inherited into provider execution.

#### Scenario: Provider timeout

- **WHEN** provider process exceeds its timeout
- **THEN** its whole process group is killed

### Requirement: Provider scheduling

- A provider that is off MUST NOT run. At most two provider runs MAY execute concurrently.
- Refresh interval choices MUST be 10 s, 30 s, 1 min, and 5 min; default MUST be 5 min. Failure retry delays MUST be 1, 2, 4, … minutes, capped at 30 min. Refresh Now MUST run all enabled providers.

#### Scenario: Provider refresh

- **WHEN** app starts or a provider becomes due
- **THEN** enabled provider runs at the selected schedule, with failure backoff, while disabled providers do not run

#### Scenario: Copilot accounts

- **WHEN** multiple successful `github.com` accounts exist
- **THEN** each account gets its own provider run, card, icon label sequence, and persisted card state

#### Scenario: Missing provider executable

- **WHEN** configured CLI cannot be found
- **THEN** provider failure/configuration reason appears in the panel and no usage chart is fabricated

### Requirement: Credentials and privacy

- The app MUST NOT read or store provider credentials.
- The app MUST rely on each provider CLI's existing login state.
- Copilot account authentication material MUST remain limited to the provider child process and MUST NOT be persisted by AI Usage.
- AI Usage MUST NOT send data itself; external communication MAY occur only through provider CLIs.

#### Scenario: Collect usage for an enabled provider

- **WHEN** a configured provider is refreshed
- **THEN** AI Usage relies on the provider CLI account state and does not persist provider credentials

### Requirement: Menu bar icon content

- The icon MUST use two pixel-font rows: provider/limit label above, headline percent below.
- Provider labels and brand colors MUST come from provider config, with documented fallbacks. Multiple Copilot accounts MUST use `GH1`, `GH2`, etc.

#### Scenario: Provider icon label

- **WHEN** provider config supplies label and brand color
- **THEN** icon uses configured values and account labels use `GH1`, `GH2`, etc.

### Requirement: Menu bar headline

- Headline selection MUST prefer session, then weekly, then Premium Interactions, then the highest used window. A pinned limit MUST use that limit's highest window.
- Value color MUST use the provider's highest used percent: green below 70%, orange from 70%, red from 90%.

#### Scenario: Headline selection

- **WHEN** provider has session, weekly, and Premium Interactions windows
- **THEN** icon selects first available in that order and colors by highest provider percent

### Requirement: Menu bar status

- A failed pinned run MUST show red `ERR`; unfinished pinned data MUST show gray `--`; no enabled provider MUST show gray `AI` over `--`.
- A valid pin MUST persist across launches. Missing, invalid, or disabled pins MUST resolve to the first enabled provider in panel order; Antigravity MUST resolve to its first group.

#### Scenario: Pinned status

- **WHEN** pinned run fails or has unfinished data
- **THEN** icon shows red `ERR` or gray `--`; no enabled provider shows gray `AI` over `--`

### Requirement: Menu bar accessibility and modes

- The icon MUST expose provider/limit/value in accessibility text and tooltip.
- The app MUST support Most Urgent and Cycle Menu Bar modes in addition to a manual pin.

#### Scenario: Pin recovery

- **WHEN** persisted pin no longer resolves to an enabled provider or limit
- **THEN** pin falls back to first enabled panel-order target and persists valid state

### Requirement: Panel cards and settings

- Clicking the icon MUST open a panel with one card per visible enabled provider run, including one card per Copilot account.
- The panel MUST show configuration errors, provider cards, Refresh Now, update state, Refresh Every, Providers, Hidden Cards when applicable, Launch at Login, Open Providers Folder…, version, credit line, and Quit.
- Refresh Every, Providers, and Hidden Cards MUST expand in place and retain panel focus. Refresh Every choices MUST apply immediately to all providers.

#### Scenario: Open panel

- **WHEN** user clicks icon
- **THEN** panel opens with visible enabled provider-run cards and settings rows

### Requirement: Provider and card state
- Provider switches MUST persist across launches. Disabled providers MUST be hidden and never run.
- Cards MUST support hide/show, pin, collapse/expand, retry, and move up/down. Hide MUST affect individual runs, including one Copilot account, while hidden providers continue running.
- Hidden card ids, collapsed card ids, card order, and pin MUST persist across launches.

#### Scenario: Card persistence

- **WHEN** user changes provider or card state
- **THEN** state persists across launches and disabled providers remain hidden and idle

### Requirement: Card ordering

- Card order MUST default to Claude Code, Codex, Antigravity, Copilot, then other ids; saved order MUST win for existing runs and new runs MUST follow default order.

#### Scenario: Card state

- **WHEN** user hides one visible card
- **THEN** card leaves panel, provider execution continues, and `Hidden Cards` offers `Show <name>`

### Requirement: Panel usage display
- Cards MUST show loading, failure, no-data, access, availability, plan, reset, relative-time, percent-pill, count, stale, and usage-limit notices when applicable.
- Rings MUST prioritize session, then weekly, then remaining windows; at most four rings per chart. Extra windows/groups MUST remain listed as text.

#### Scenario: Usage states

- **WHEN** provider report has loading, failure, or usage-limit state
- **THEN** applicable card notice appears

### Requirement: Provider-specific charts

- Antigravity MUST render one chart per model group and permit group pins. Copilot's unlabeled single-window meters MUST merge into one chart with Premium Interactions, Chat, then Completions order.

#### Scenario: Usage chart

- **WHEN** provider has more than four windows
- **THEN** chart prioritizes session and weekly, limits rings to four, and lists remaining windows as text

### Requirement: Panel interaction
- The panel MUST close on outside click, Escape, icon click, or focus transfer. Every non-Quit/non-folder card or row action MUST leave it open.
- Keyboard navigation MUST support Command-R, Command-Q, Up, Down, Return, and Space as documented. Rows MUST expose accessibility roles/state.
- Reduce Motion MUST make animation durations zero. Otherwise panel/card transitions MUST animate from current on-screen values.

#### Scenario: Panel action

- **WHEN** user performs non-Quit/non-folder row action
- **THEN** panel remains open and row exposes documented accessibility state

### Requirement: Reset display

- Reset times MUST display in local time with relative time. Past resets MUST show `resetting…`; absent reset times MUST omit reset text.

#### Scenario: Quota reset

- **WHEN** window reset time is in the future
- **THEN** panel shows local reset time plus relative countdown

### Requirement: Failure and loading states
- A provider failure after a successful read MUST retain last-known values and show a `Stale:` notice. A failure without prior success MUST show an error card without a chart.
- Loading MUST show `Loading…`; a successful report without limits MUST show `No usage data`.
- Codex access denial MUST show `Usage limit reached`; Claude unavailable plan limits MUST show `Plan limits don't apply to this account`.

#### Scenario: Stale usage

- **WHEN** a provider previously succeeded and its next run fails
- **THEN** last-known values remain visible with a `Stale:` notice and retry backoff applies

### Requirement: Refresh indication and snapshot
- Refresh Now MUST visually indicate in-progress refresh until all started providers finish. Scheduled refreshes MUST not use that dimming behavior.
- The app MUST write the latest snapshot to `~/Library/Application Support/AIUsage/usage.json` after polling.

#### Scenario: Snapshot after polling

- **WHEN** polling completes
- **THEN** latest snapshot is written and Refresh Now dimming ends after started providers finish

### Requirement: Quota overage

- The app MUST display the full used count even when it exceeds the entitlement.

#### Scenario: Quota overage

- **WHEN** count remaining is below zero
- **THEN** count displays unclamped used amount above entitlement while percent/ring/icon rules remain unchanged

### Requirement: Snapshot contents

- Snapshot output MUST include generated time, age, stale state, provider status, optional message, tightest-window percent/reset, all windows, counts, durations, and elapsed percent when derivable.
- Snapshot stale state MUST be true when age exceeds three times the current refresh interval.

#### Scenario: Snapshot staleness

- **WHEN** snapshot age exceeds three times current refresh interval
- **THEN** snapshot stale state is true

### Requirement: JSON snapshot command

- `--json` MUST read only the snapshot file, print JSON, exit `0` on success, and exit `1` with an error object when missing/corrupt.

#### Scenario: JSON snapshot

- **WHEN** `--json` reads a valid current snapshot
- **THEN** it returns snapshot-derived JSON without starting provider CLIs

### Requirement: MCP snapshot tool

- `--mcp` MUST expose one stdio `usage` tool reading only the snapshot file. It MUST NOT run provider CLIs or read credentials.

#### Scenario: MCP snapshot

- **WHEN** MCP `usage` reads a valid current snapshot
- **THEN** it returns snapshot-derived provider data without starting provider CLIs

#### Scenario: Snapshot missing

- **WHEN** snapshot file is absent or corrupt
- **THEN** `--json` exits `1` with `{"error": ...}` and MCP returns an error result

### Requirement: Release build

- Release artifacts MUST be built through the tracked release process, which sets app versions, runs `swift run CoreChecks`, builds an ad hoc signed DMG, and writes a SHA-256 file.
- Version numbers MUST be semantic versions and MUST be changed by the release script, not hand-edited.

#### Scenario: Package a macOS release

- **WHEN** the macOS release script completes successfully
- **THEN** the versioned DMG and its SHA-256 checksum are produced

### Requirement: Release installation

- Distribution MUST document Homebrew cask and DMG installation, ad hoc signing/Open Anyway, checksum verification, and installing a new DMG over the old app after quitting it.
- The installed version MUST appear at the bottom of the panel.

#### Scenario: Installed release

- **WHEN** user installs a released DMG
- **THEN** documented installation and checksum steps apply, and installed version appears at panel bottom

## Traceability

Source/docs/tests below are from `v1.18.0` only:

- Provider configs: `Resources/providers/{claude,codex,copilot,antigravity}.json`.
- Core behavior: `Sources/AIUsageCore/` (`ProviderConfig`, `ProviderRunner`, `ProviderStore`, `Report`, `MenuModel`, `PanelModel`, `UsageSnapshot`, `SnapshotFile`, `Schedule`, `StatusIcons`).
- App behavior: `Sources/AIUsage/` (`StatusController`, `Poller`, `PanelController`, `CardView`, `RowView`).
- Checks: `Sources/CoreChecks/{ModelChecks,RunnerChecks,UsageChecks,PanelChecks}.swift`; run command documented as `swift run CoreChecks`.
- Behavior docs: `docs/specs/data-source/*.md`, `docs/specs/menubar/*.md`, `docs/specs/release/*.md`, `docs/specs/tech-stack.md`, `README.md`.

## Caveats

- No macOS widget target or widget UI was found at this tag; widgets are outside this baseline.

- `docs/specs/menubar/menubar-icon.md` and `docs/specs/menubar/menubar-panel.md` say cycle mode was removed, but tag source still contains `Cycle Menu Bar`, cycle state, a 3-second cycle timer, menu rows, and `CoreChecks` cycle assertions. This baseline follows the tagged source for the implemented behavior.
- The tag's checks include legacy cycle expectations alongside newer panel behavior. They are trace evidence, not proof that every check passes without the macOS toolchain.
- No live provider calls, live account data, credentials, Windows files/specs, or historical revisions were inspected.
