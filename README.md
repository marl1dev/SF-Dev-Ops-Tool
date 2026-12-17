# Relay — Salesforce DevOps desktop app

Relay is a local-first Tauri desktop application for comparing, validating, scheduling, approving, and deploying Salesforce metadata. Its interface is inspired by release platforms such as Copado: a left navigation, environment pipeline, component picker, status panels, guided deployment workflow, schedules, and downloadable audit logs.

## Architecture

```text
React + TypeScript (WebView)
  │ typed Tauri invoke commands / progress events
  ▼
Tauri Rust application
  ├── Commands & validation        src-tauri/src/commands.rs
  ├── Deployment orchestration     src-tauri/src/deployment.rs
  ├── Due-job scheduler            src-tauri/src/scheduler.rs
  ├── OAuth 2.0 + PKCE             src-tauri/src/oauth.rs
  ├── Salesforce integration       src-tauri/src/salesforce.rs
  ├── OS credential vault          src-tauri/src/credentials.rs
  └── SQLite repository            src-tauri/src/database.rs
           │                         │
           ▼                         ▼
  Salesforce CLI v2             OS keychain + local files
  (Metadata API source           logs, rollback snapshots,
   retrieve/deploy/poll)         relay.db
           
  Salesforce REST Tooling API for read-only Tooling queries
```

### Technology choices

- **React + TypeScript** fits a complex, stateful desktop UI and has mature testing and accessibility tooling. React 19, Vite, and strict TypeScript keep the frontend small and strongly typed. Tauri uses the system WebView rather than bundling Chromium.
- **Rust** owns credentials, OAuth callbacks, SQLite writes, subprocesses, scheduler state, and deployment orchestration. The WebView never receives OAuth tokens.
- **SQLite via `rusqlite`** provides transactional schedule claiming, relational audit history, foreign keys, WAL journaling, and a zero-service local database.
- **Salesforce CLI v2 (`sf`)** performs source-format retrieve/deploy operations, which use Salesforce Metadata API under the hood. Rust generates `package.xml`, starts asynchronous deployments, and polls job status. Read-only Tooling queries use REST directly.
- **Tokio** runs asynchronous deployment jobs and a five-second scheduler loop. SQLite access is short and serialized through a mutex; long Salesforce operations never hold the database lock.

## Run the project

Prerequisites:

1. Node.js 20.19+ (or 22.12+), npm, and a Rust toolchain supported by Tauri 2.
2. The [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/), including WebView2 on Windows.
3. Salesforce CLI v2: `sf --version`.
4. A Salesforce external client app/connected app with OAuth, `api` and `refresh_token` scopes, PKCE, and this exact callback:
   `http://127.0.0.1:1717/oauth/callback`.

```bash
npm install
npm run dev              # browser preview with clearly labeled sample data
npm run tauri dev        # desktop app with live Tauri commands
npm run build            # strict TypeScript + production frontend build
npm test                 # Vitest component and time-zone tests
cd src-tauri && cargo test
```

The browser preview exercises the UI with in-memory sample data. Live org connections, deployment commands, persistence, and notifications require the Tauri desktop runtime.

## Project structure

```text
.
├── index.html
├── package.json
├── vite.config.ts
├── src/
│   ├── App.tsx                       # shell, navigation, events, workspace state
│   ├── styles.css                    # responsive UI, focus and contrast rules
│   ├── types.ts                      # shared frontend data contracts
│   ├── components/
│   │   ├── DeploymentWizard.tsx      # four-step deployment workflow
│   │   ├── ScheduleForm.tsx          # time-zone-aware schedule create/edit form
│   │   ├── MetadataPicker.tsx        # browse/select exact API names
│   │   ├── PipelineEditor.tsx        # stages, org mappings, and gates
│   │   ├── DeploymentTable.tsx       # progress, approval, rollback, and logs
│   │   └── ConnectOrgModal.tsx       # OAuth connection workflow
│   ├── pages/                        # overview, orgs, diff, pipelines, jobs, history
│   └── lib/
│       ├── api.ts                    # Tauri IPC boundary and browser preview adapter
│       └── dates.ts                  # IANA zone conversion and DST-gap detection
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    └── src/
        ├── lib.rs                    # plugins, state, command registration
        ├── commands.rs               # validated Tauri API surface
        ├── scheduler.rs              # polling, misfire handling, notifications
        ├── deployment.rs             # retrieve → snapshot → deploy → poll
        ├── salesforce.rs             # CLI, REST, diff, package generation
        ├── oauth.rs                  # loopback OAuth, state, PKCE
        ├── credentials.rs            # OS keychain integration
        ├── database.rs               # schema, repositories, scheduler tests
        ├── models.rs                 # org/deployment/schedule/pipeline models
        ├── error.rs                  # serializable application errors
        └── state.rs                  # shared application state
```

## Data model

All timestamps are RFC 3339 UTC strings at the IPC and database boundaries. JSON snapshots preserve the exact deployment request used by a schedule.

| Table/model | Important fields | Purpose |
|---|---|---|
| `orgs` | `id`, `name`, `alias`, `instance_url`, `username`, `org_type`, `oauth_client_id`, `token_expires_at`, `is_active` | Connected environments. Tokens are excluded. Disconnect is soft so history retains org names. |
| `pipelines` | `id`, `name`, `description` | User-defined promotion paths. |
| `pipeline_stages` | `pipeline_id`, `name`, `position`, `target_org_id`, `requires_approval`, `requires_check_only` | Ordered environments and quality gates. |
| `deployments` | source/target IDs, components JSON, test level, check-only flag, status, CLI job ID, log/rollback paths, error, timestamps | Immutable execution inputs plus lifecycle and audit results. |
| `schedules` | `name`, `deployment_json`, `run_at`, `timezone`, `status`, `catch_up_window_seconds`, `last_error` | One-time scheduled requests and misfire policy. |
| `approvals` | `deployment_id`, `status`, `approver`, `note`, decision timestamp | Local approval audit trail for mapped protected stages. |

Deployment statuses are `queued`, `awaiting_approval`, `retrieving`, `snapshotting`, `deploying`, `succeeded`, `failed`, `cancelled`, and `rolled_back`. Schedule statuses are `active`, `paused`, `running`, `completed`, `failed`, `missed`, and `cancelled`.

## Scheduler design

`src-tauri/src/scheduler.rs` starts with the application and polls every five seconds using Tokio with missed ticks coalesced.

1. A single immediate SQLite transaction selects active jobs whose UTC `run_at` is due and changes each to `running`. The status predicate makes claiming atomic and prevents duplicate submission.
2. If downtime exceeded the job's catch-up window, the job becomes `missed` and produces a notification; it never deploys unexpectedly days later.
3. A due job inside its window is submitted once with its frozen component/test/org snapshot. One-time schedules then become `completed`; submission failures become `failed` with the error retained.
4. On startup, an interrupted `running` schedule becomes eligible for the same catch-up evaluation. Nonterminal deployments from a crashed process become `failed` with an explicit interruption reason.
5. UI commands create, edit, pause, resume, and cancel jobs. Deployment and schedule events refresh the interface, while completion/failure uses native notifications.

The scheduler works while Relay is running. It is not an operating-system service: after shutdown, work is recovered only when Relay starts again, subject to each catch-up window. A future always-on service is called out in the roadmap.

## Deployment, comparison, and rollback

`trigger_deployment` validates source/target, components, specified tests, and production test policy. If the selected pipeline maps the target to an approval-gated stage, it records an approval request instead of starting Salesforce work. Approval starts the same stored request.

Execution performs these steps:

1. Retrieve selected metadata from the source with a generated manifest.
2. For a real deployment, retrieve the same components from the target into Relay's rollback directory. A snapshot failure stops the release before target changes.
3. Start an asynchronous `sf project deploy start`, optionally with `--dry-run`, the selected Apex test level, and specified test classes.
4. Poll `sf project deploy report`, persist the job ID and JSON result, emit status, and record a downloadable log.

Comparison retrieves the selected metadata from both orgs, hashes relative files with SHA-256, and reports added, removed, changed, or unchanged files. Bundle-based types are compared as complete file bundles.

Rollback deploys a successful deployment's target snapshot back to that org and writes a separate audit record. It is intentionally bounded:

- Only selected metadata is restored; Salesforce records and unrelated configuration are untouched.
- A component newly added by the original deployment has no old file in the snapshot. Removing it needs a reviewed `destructiveChanges.xml` package, which belongs in the enhanced rollback workflow.
- Some metadata has dependencies, order constraints, or org-specific behavior that prevents an automatic revert. Validation-only jobs have no rollback action.

## Security

- OAuth authorization-code flow uses **PKCE S256**, a cryptographically random `state`, a loopback-only listener, a three-minute timeout, and HTTPS login URLs. No client secret is embedded in the desktop app.
- Access and refresh tokens are serialized only into the **operating system credential vault** through `keyring`: Windows Credential Manager, macOS Keychain, or the available Linux Secret Service. SQLite contains no token fields.
- The Salesforce CLI receives the access token through `SF_ACCESS_TOKEN`, not a command-line argument. Relay does not print credentials. The CLI also maintains its own standard encrypted/authenticated org cache.
- Refresh occurs before expiry; an org without a usable refresh token must be reconnected. Disconnect deletes the keychain entry and soft-deletes the org record to preserve history.
- Tooling commands accept read-only `SELECT` queries. Manifest XML values are escaped. Metadata types and deployment inputs are validated in Rust rather than trusting the WebView.
- Tauri's CSP restricts content to the application and IPC. External Salesforce setup/documentation links use the system browser.
- Logs and snapshots can contain proprietary source code. They remain in the current user's application-data directory; device disk encryption, OS account isolation, signed installers, and an organizational retention policy are recommended for production use.
- Local approvals provide an audit trail for a single-user workstation. Enterprise multi-user authorization needs centralized identity, signed approval records, and server-side policy enforcement.

## Salesforce and platform constraints

- **API and concurrent-job limits:** Metadata retrieve/deploy and Tooling REST calls consume org capacity and can be throttled. Large organizations need package chunking, bounded concurrency, exponential backoff for retryable API responses, and per-org queues. Do not blindly retry a deployment whose async status is unknown; query its job ID first.
- **Package limits:** Metadata API archive/file/count limits vary by API version and operation. This foundation uses one manifest per deployment; split large releases according to current Salesforce documentation and validate each package's dependency order.
- **Apex rules:** Production deployments require appropriate tests and Salesforce coverage requirements. `NoTestRun` is rejected for orgs marked Production. Salesforce may still reject a valid-looking request because of coverage, dependencies, locked metadata, or org licenses.
- **Long-running work:** CLI operations can exceed a UI action's lifetime. Jobs run in Rust and poll asynchronously, but the current polling timeout is 30 minutes. A production enhancement should resume polling known Salesforce job IDs after app restart instead of only marking interrupted local work failed.
- **CLI behavior:** The exact `sf` v2 commands must be installed and kept current. Relay API version defaults to 61.0 in `salesforce.rs`; align it with the orgs and CLI used by your team.
- **Metadata semantics:** Wildcards, folders, managed-package permissions, destructive changes, and some org-specific metadata need special handling. The picker deliberately uses explicit type/member API names.
- **Desktop timing:** Sleep, shutdown, clock changes, and OS notification permissions affect local scheduling. UTC persistence avoids wall-clock storage errors; IANA conversion handles DST gaps and offset changes at scheduling time.

## Testing strategy

### Unit tests

- Rust: due-job claiming exactly once, downtime/misfire policy, manifest generation/escaping, file comparison, deployment validation, and model transitions.
- TypeScript: IANA zone conversion, DST offset handling and gaps, request validation, status mapping, and form behavior.
- Current suites live beside `database.rs`, `salesforce.rs`, `dates.test.ts`, and `ScheduleForm.test.tsx`.

### Integration tests

Use a temporary SQLite file and fake `sf` executable on `PATH` (or `RELAY_SF_CLI_PATH`) to return recorded JSON for login, retrieve, async deploy, and report. Verify the full command sequence, approval gate, log persistence, retry-safe schedule claiming, failed-test parsing, and rollback source path without requiring a live org. Add loopback OAuth tests with a local authorization/token server for state mismatch, denied sign-in, token refresh, and keychain failures.

Use dedicated Salesforce scratch orgs/sandboxes for a small opt-in live suite. Never run deployment tests against production. Cover successful check-only deployment, Apex failure, added/changed/removed metadata, token expiry, and API throttling.

### UI and end-to-end tests

- Vitest + Testing Library covers guided steps, schedule create/edit/cancel, validation errors, logs, approvals, and rollback confirmation.
- Add Playwright browser E2E for the preview adapter and Tauri WebDriver tests on each supported OS for native IPC and notifications.
- Run keyboard-only journeys, visible-focus checks, modal focus trapping, screen-reader smoke tests, zoom/reflow at 200%, and automated axe checks. The UI includes semantic tables/forms, status text in addition to color, a skip link, reduced-motion support, and responsive layouts; a formal WCAG AA audit is still required before release.

## Phased roadmap

### Phase 1 — MVP foundation (this repository)

- OAuth org management, keychain tokens, SQLite persistence.
- Metadata browse/select and source-target comparison.
- User-defined multi-stage pipelines and local approval gates.
- Guided check-only/real deployments, Apex test selection, async progress, logs.
- One-time schedules with IANA zones, edit/pause/cancel, native notifications, catch-up windows.
- Selected-component target snapshots and bounded rollback.
- Responsive accessible UI foundations and unit/component tests.

### Phase 2 — Release hardening

- Per-org execution queues, retry/backoff, chunked packages, deployment cancellation, and restart-resumable job polling.
- Reviewed destructive-change packages and enhanced deletion rollback.
- Full diff viewer, dependency analysis, saved component sets, validation-before-promotion evidence, and pipeline promotion links.
- Playwright/Tauri E2E, automated accessibility audits, signed installers, auto-update, log retention controls, and CI for Windows/macOS/Linux.

### Phase 3 — Team DevOps

- Optional central service for SSO, RBAC, multi-user approvals, shared audit history, webhooks, and policy enforcement.
- Git branches, pull requests, work-item links, conflict resolution, scratch-org pooling, and CI quality gates.
- Recurring schedules, blackout windows, release calendars, and an optional always-on scheduler service.
- Slack/Teams/email notifications, metrics, audit export, and enterprise credential broker support.

## Assumptions

Relay currently targets a trusted, single-user desktop workstation with direct access to Salesforce and the `sf` CLI. Orgs permit OAuth refresh tokens and source-format Metadata API operations. Users know their connected-app configuration and have permission to deploy the selected metadata. The default local approval trail is suitable for MVP workflows, not a substitute for centralized enterprise controls.
