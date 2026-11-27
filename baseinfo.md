# BaseInfo — /workspace/projects/nim-proxy

**Scanned:** 175 files  
**Root:** `/workspace/projects/nim-proxy`

## File Structure

```
.env (1227 bytes)
.github/ISSUE_TEMPLATE/bug_report.yml (2786 bytes)
.github/ISSUE_TEMPLATE/config.yml (402 bytes)
.github/ISSUE_TEMPLATE/feature_request.yml (1456 bytes)
.github/PULL_REQUEST_TEMPLATE.md (4153 bytes)
.github/codeql/codeql-config.yml (719 bytes)
.github/dependabot.yml (1631 bytes)
.github/release.yml (670 bytes)
.github/workflows/audit.yml (1207 bytes)
.github/workflows/ci.yml (25372 bytes)
.github/workflows/codeql.yml (2385 bytes)
.github/workflows/fuzz.yml (2669 bytes)
.github/workflows/release.yml (14711 bytes)
.github/workflows/scorecard.yml (1557 bytes)
.gitleaks.toml (631 bytes)
AGENTS.md (7283 bytes)
CHANGELOG.md (37659 bytes)
CLAUDE.md (7283 bytes)
CODE_OF_CONDUCT.md (5695 bytes)
CONTRIBUTING.md (8224 bytes)
Cargo.lock (54244 bytes)
Cargo.toml (3086 bytes)
Dockerfile (2798 bytes)
README.md (29026 bytes)
SECURITY.md (6704 bytes)
SUPPORT.md (710 bytes)
deny.toml (1025 bytes)
docker-compose.dev.yml (733 bytes)
docker-compose.yml (802 bytes)
docs/plans/agent-instructions-okf-memory-implementation.md (41415 bytes)
docs/plans/v0.6.6-foundation-implementation.md (304234 bytes)
docs/plans/v0.6.6-presentation-layer-rationalization.md (19593 bytes)
docs/plans/v0.6.6-v0.6.7-stabilization-design.md (38038 bytes)
docs/superpowers/plans/2026-08-08-v0.6.6-change-aware-ci.md (19463 bytes)
docs/superpowers/plans/2026-08-08-v0.6.6-issue-134-history-availability.md (13215 bytes)
docs/superpowers/plans/2026-08-08-v0.6.6-issue-135-history-mode.md (16461 bytes)
docs/superpowers/plans/2026-08-08-v0.6.6-issue-136-compaction-temp-cleanup.md (19256 bytes)
docs/superpowers/plans/2026-08-08-v0.6.6-issue-139-history-health.md (25211 bytes)
docs/superpowers/plans/2026-08-08-v0.6.6-issue-140-history-clock-clamp.md (17639 bytes)
docs/superpowers/plans/2026-08-08-v0.6.6-phase-0-baseline-reconciliation.md (19675 bytes)
docs/superpowers/specs/2026-08-08-v0.6.6-change-aware-ci-design.md (15842 bytes)
docs/superpowers/specs/2026-08-08-v0.6.6-history-durability-workstream-design.md (15371 bytes)
docs/superpowers/specs/2026-08-08-v0.6.6-remediation-program-design.md (14846 bytes)
examples/README.md (3930 bytes)
examples/opencode.json (751 bytes)
fuzz/Cargo.toml (671 bytes)
fuzz/fuzz_targets/config_roundtrip.rs (277 bytes)
fuzz/fuzz_targets/sanitize_label.rs (304 bytes)
fuzz/fuzz_targets/sse_scan.rs (256 bytes)
fuzz/seeds/config_roundtrip/minimal.json (13 bytes)
fuzz/seeds/config_roundtrip/store.json (544 bytes)
knowledge/architecture/client-auth.md (6909 bytes)
knowledge/architecture/dashboard.md (16337 bytes)
knowledge/architecture/dispatcher.md (1432 bytes)
knowledge/architecture/governor.md (3427 bytes)
knowledge/architecture/http-trust-boundary-map.md (13884 bytes)
knowledge/architecture/index.md (784 bytes)
knowledge/architecture/key-pool.md (2669 bytes)
knowledge/architecture/metrics-history.md (13925 bytes)
knowledge/architecture/nim-observations.md (4015 bytes)
knowledge/architecture/presentation-layer.md (7427 bytes)
knowledge/architecture/streaming-pipeline.md (3241 bytes)
knowledge/decisions/auth-posture-and-dashboard-password.md (5949 bytes)
knowledge/decisions/dashboard-operator-console-redesign.md (7052 bytes)
knowledge/decisions/dependency-update-cooldown.md (1841 bytes)
knowledge/decisions/distroless-scratch-image.md (2486 bytes)
knowledge/decisions/explicit-request-deadline.md (3034 bytes)
knowledge/decisions/global-fifo-dispatcher.md (1746 bytes)
knowledge/decisions/history-retention-days-not-size.md (3169 bytes)
knowledge/decisions/index.md (1108 bytes)
knowledge/decisions/input-sanitizing-and-xss.md (2790 bytes)
knowledge/decisions/intl-formatting.md (5518 bytes)
knowledge/decisions/lane-cooldown-naming.md (3174 bytes)
knowledge/decisions/locale-guards.md (7740 bytes)
knowledge/decisions/message-catalog-and-escaping.md (8955 bytes)
knowledge/decisions/no-estimated-savings-metric.md (3381 bytes)
knowledge/decisions/okf-query-ingest-lint.md (5975 bytes)
knowledge/decisions/plural-categories-not-ternaries.md (5350 bytes)
knowledge/decisions/render-gate.md (15305 bytes)
knowledge/decisions/request-shape-metrics.md (4282 bytes)
knowledge/decisions/reset-aware-dashboard-history.md (6081 bytes)
knowledge/decisions/sliding-window-not-token-bucket.md (1474 bytes)
knowledge/decisions/sse-heartbeats-for-rate-waits.md (1839 bytes)
knowledge/decisions/standard-vocabulary.md (8918 bytes)
knowledge/decisions/sticky-affinity-with-spillover.md (2081 bytes)
knowledge/decisions/typed-responses-and-generated-openapi.md (9817 bytes)
knowledge/decisions/ui-managed-config-store.md (9893 bytes)
knowledge/decisions/usage-injection-auto-fallback.md (1973 bytes)
knowledge/decisions/window-jitter-margin.md (2004 bytes)
knowledge/index.md (8470 bytes)
knowledge/log.md (87807 bytes)
knowledge/ops/capacity-math.md (1747 bytes)
knowledge/ops/configure-env.md (5376 bytes)
knowledge/ops/deploy-docker.md (3725 bytes)
knowledge/ops/index.md (363 bytes)
knowledge/ops/nim-response-capture.md (7705 bytes)
knowledge/ops/release.md (6834 bytes)
knowledge/ops/sharing-with-friends.md (3041 bytes)
knowledge/research/index.md (299 bytes)
knowledge/research/nim-free-tier-40rpm-no-credits.md (1838 bytes)
knowledge/research/nim-kv-cache-reuse.md (1540 bytes)
knowledge/research/nim-models-endpoint-schema.md (1162 bytes)
knowledge/testing/index.md (150 bytes)
knowledge/testing/test-strategy.md (27522 bytes)
openapi.json (68829 bytes)
rust-toolchain.toml (464 bytes)
scripts/capture_nim.py (84417 bytes)
scripts/check_agent_guide.py (9364 bytes)
scripts/check_i18n.py (62786 bytes)
scripts/formatter_fixture.js (5645 bytes)
scripts/gen_pseudolocale.py (5162 bytes)
scripts/loadtest.py (19995 bytes)
scripts/locale_v1.py (18152 bytes)
scripts/mock_nim.py (9005 bytes)
scripts/render_check.js (318059 bytes)
scripts/sanitize_nim_capture.py (82416 bytes)
scripts/test_release_contract.py (1816 bytes)
src/api.rs (98230 bytes)
src/auth.rs (32088 bytes)
src/config.rs (43412 bytes)
src/dispatch.rs (7692 bytes)
src/governor.rs (11177 bytes)
src/history/codec.rs (10400 bytes)
src/history/store.rs (112014 bytes)
src/history.rs (143622 bytes)
src/lib.rs (29880 bytes)
src/main.rs (186 bytes)
src/observation.rs (65911 bytes)
src/pool.rs (17266 bytes)
src/presentation.rs (10231 bytes)
src/proxy.rs (48428 bytes)
src/router.rs (18411 bytes)
src/routes.rs (17833 bytes)
src/settings.rs (66318 bytes)
src/web/dashboard.html (16877 bytes)
src/web/dashboard.js (67363 bytes)
src/web/locales/en-US.json (74929 bytes)
src/web/login.html (1385 bytes)
src/web/login.js (3883 bytes)
src/web/noscript.css (258 bytes)
src/web/operator.css (23835 bytes)
src/web/public.css (5161 bytes)
src/web/settings.js (45542 bytes)
src/web/setup.html (4655 bytes)
src/web/setup.js (12384 bytes)
src/web/shared.js (47906 bytes)
tests/e2e.rs (302095 bytes)
tests/fixtures/api/README.md (2509 bytes)
tests/fixtures/api/config.json (1215 bytes)
tests/fixtures/api/dashboard-now.json (67558 bytes)
tests/fixtures/formatters-en-US.txt (2622 bytes)
tests/fixtures/history-v1/duplicate-semantic-series.json (380 bytes)
tests/fixtures/history-v1/non-finite-number.json (278 bytes)
tests/fixtures/history-v1/reordered-object-fields.json (195 bytes)
tests/fixtures/history-v1/state-null-on-boot.json (173 bytes)
tests/fixtures/history-v1/truncated-json.json (35 bytes)
tests/fixtures/history-v1/unknown-format.json (163 bytes)
tests/fixtures/history-v1/unknown-record-kind.json (161 bytes)
tests/fixtures/history-v1/unknown-state-kind.json (276 bytes)
tests/fixtures/history-v1/unknown-version.json (160 bytes)
tests/fixtures/history-v1/valid-boot.json (160 bytes)
tests/fixtures/history-v1/valid-checkpoint.json (166 bytes)
tests/fixtures/history-v1/valid-sample.json (351 bytes)
tests/fixtures/history-v1/wrong-scalar-type.json (162 bytes)
tests/fixtures/locales/README.md (2182 bytes)
tests/fixtures/locales/REMAINING.md (1212 bytes)
tests/fixtures/locales/_source-en-US.json (500 bytes)
tests/fixtures/locales/bad-formatter-syntax.json (480 bytes)
tests/fixtures/locales/entity-html.json (519 bytes)
tests/fixtures/locales/frozen-token-dropped.json (484 bytes)
tests/fixtures/locales/inline-dropped.json (474 bytes)
tests/fixtures/locales/missing-key.json (396 bytes)
tests/fixtures/locales/orphan-key.json (559 bytes)
tests/fixtures/locales/placeholder-mismatch.json (487 bytes)
tests/fixtures/locales/public-en-US.json (3105 bytes)
```

## Key File Previews

### `README.md`

```
<div align="center">

<img src="docs/assets/logo.png" alt="nim-proxy" width="140">

# nim-proxy

**A tiny, rate-limit-aware OpenAI-compatible proxy for the [NVIDIA NIM API](https://build.nvidia.com).**
One job: obey the NIM speed limit so your client never sees it.

[![CI](https://github.com/miztertea/nim-proxy/actions/workflows/ci.yml/badge.svg)](https://github.com/miztertea/nim-proxy/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/miztertea/nim-proxy)](https://github.com/miztertea/nim-proxy/releases/latest)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/miztertea/nim-proxy/badge)](https://scorecard.dev/viewer/?uri=github.com/miztertea/nim-proxy)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/13484/badge)](https://www.bestpractices.dev/projects/13484)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Container: GHCR](https://img.shields.io/badge/container-ghcr.io-2496ED?logo=docker&logoColor=white)](https://github.com/miztertea/nim-proxy/pkgs/container/nim-proxy)

<img src="docs/assets/dashboard-overview.png" alt="The nim-proxy dashboard: Overview tab" width="850">

</div>

---

NIM's free tier has no credits and no token caps — just a ~40 requests-per-minute limit per API key. When a client (OpenCode, Codex, n8n, or anything else that speaks the OpenAI API) hits that limit, the upstream returns a 429 and most clients simply abort the task. nim-proxy sits in between and makes the limit invisible:

```
OpenCode ─┐
Codex     ├──► nim-proxy ──► integrate.api.nvidia.com
n8n       ┘    │
               ├─ paces requests to 40 RPM per key (sliding window)
               ├─ load-balances across all your keys (5 keys = 200 RPM)
               ├─ pins each conversation to one key (prefix-cache affinity)
               ├─ rides out 429/5xx with retries + Retry-After
               ├─ adapts to NIM's per-model worker-concurrency ceiling
               ├─ keeps client connections alive with SSE heartbeats
               ├─ answers /v1/models from cache (catalog polls cost nothing)
               └─ dashboard + Prometheus metrics for everything above
```

This tool is **not** designed to circumvent NVIDIA's terms of service. It maximizes your own API keys — or a shared pool of keys owned by you and your friends — while *respecting* NVIDIA's speed limits. Every key holds to its 40 RPM; the proxy just makes agents patient enough to live within that budget. Load-tested to prove it: 100 concurrent clients, zero upstream rate violations.

```

### `Cargo.toml`

```
[package]
name = "nim-proxy"
version = "0.6.6"
edition = "2021"
description = "Rate-limit-aware OpenAI-compatible proxy for NVIDIA NIM with multi-key load balancing"
license = "MIT"
repository = "https://github.com/miztertea/nim-proxy"
homepage = "https://github.com/miztertea/nim-proxy"
readme = "README.md"
# Measured with `cargo msrv find` and verified with --all-targets; CI's
# `msrv` job builds with exactly this toolchain so the claim can't rot.
rust-version = "1.87"
keywords = ["proxy", "openai", "rate-limiting", "nvidia", "llm"]
categories = ["network-programming", "web-programming::http-server"]

# `--cfg fuzzing` is set by cargo-fuzz for the whole build graph; teach the
# unexpected_cfgs lint about it so -D warnings stays clean in normal builds.
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ["cfg(fuzzing)"] }

[dependencies]
axum = "0.8"
tokio = { version = "1", features = ["rt-multi-thread", "macros", "signal", "time", "sync"] }
reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "stream", "gzip"] }
# derive adds zero new crates: the proc-macro stack is already in the tree.
serde = { version = "1", features = ["derive"] }
serde_json = "1"
metrics = "0.24"
metrics-exporter-prometheus = { version = "0.18", default-features = false }
bytes = "1"
futures-util = "0.3"
tokio-stream = "0.1"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
dotenvy = "0.15"
# Auth: HMAC-signed session cookies + constant-time secret comparison.
hmac = "0.12"
sha2 = "0.10"
subtle = "2"
getrandom = "0.2"
```

### `docker-compose.yml`

```
# Runs the published image. To build from source instead, layer the dev file:
#   docker compose -f docker-compose.yml -f docker-compose.dev.yml up -d --build
services:
  bkg-nim-proxy:
    image: ghcr.io/miztertea/nim-proxy:latest
    restart: unless-stopped
    ports:
      # Bound to loopback by default — reachable only from this host. To expose
      # it, complete the first-run setup wizard (creates the superuser; keep the
      # /v1 API in keyed mode), put TLS in front (nginx/Caddy or your platform's
      # edge) with TRUST_PROXY=true, then set PUBLISH_HOST=0.0.0.0 in .env.
      - "${PUBLISH_HOST:-0.0.0.0}:7070:7070"
    env_file: .env
    read_only: true
    cap_drop: [ ALL ]
    security_opt:
      - no-new-privileges:true
    volumes:
      - history:/data

volumes:
  history:
```

### `.env`

```
# nim-proxy deployment-level config. Everything else — NIM keys, client API
# keys, the open/keyed API mode, users, limits, history retention, model
# limits — is configured in the dashboard on first run (a
# setup wizard) and stored in DATA_DIR/config.json. Legacy app-level env vars
# (NIM_API_KEYS, PROXY_API_KEYS, ADMIN_PASSWORD, INSECURE_NO_AUTH, …) are
# ignored, with a one-line boot warning if any are still set.

# Host interface where Docker Compose publishes port 8000. This is consumed by
# Compose, not the proxy process; keep the loopback default unless the setup is
# protected for LAN/public access as described in the deployment guide.
PUBLISH_HOST=0.0.0.0

# Bind address / port the proxy listens on.
HOST=0.0.0.0
PORT=7070

# Where the config store and history.jsonl live. The Docker image sets /data
# (volume-backed). Must be writable — an unwritable dir is a hard boot error
# (the store holds credentials). Outside Docker it defaults to ./data.
DATA_DIR=data

# Set true when a reverse proxy / platform terminates TLS in front of you: the
# session cookie is then marked Secure (requires X-Forwarded-Proto: https).
TRUST_PROXY=true

# Log verbosity, e.g. nim_proxy=debug
RUST_LOG=nim_proxy=debug
```

### `.github/ISSUE_TEMPLATE/bug_report.yml`

```
name: Bug report
description: Something in nim-proxy isn't working as documented
title: "[bug] "
labels: ["bug"]
body:
  - type: markdown
    attributes:
      value: |
        Thanks for filing a bug! Please do **not** report security
        vulnerabilities here — see [SECURITY.md](../blob/main/SECURITY.md) for
        private reporting.

        Never paste real API keys, `ADMIN_PASSWORD`, or session cookies into
        this form.
  - type: textarea
    id: what-happened
    attributes:
      label: What happened?
      description: What did you observe, and what did you expect instead?
      placeholder: The harness aborted with a 429 even though the proxy was running...
    validations:
      required: true
  - type: textarea
    id: repro
    attributes:
      label: Steps to reproduce
      description: A minimal sequence — a curl one-liner, config, or load-harness invocation is ideal.
      placeholder: |
        1. Run with `NIM_API_KEYS=... INSECURE_NO_AUTH=true cargo run --release`
        2. curl http://localhost:8000/v1/chat/completions -d '...'
        3. ...
    validations:
      required: true
  - type: dropdown
    id: auth-mode
    attributes:
      label: Auth mode
      description: How was the proxy running?
      options:
        - Open mode (INSECURE_NO_AUTH=true)
```

### `.github/ISSUE_TEMPLATE/config.yml`

```
blank_issues_enabled: false
contact_links:
  - name: Security vulnerability
    url: https://github.com/miztertea/nim-proxy/security/advisories/new
    about: Please report security issues privately, not as public issues. See SECURITY.md.
  - name: Question or usage help
    url: https://github.com/miztertea/nim-proxy/discussions
    about: Ask setup, configuration, or "how do I..." questions here.
```

### `.github/ISSUE_TEMPLATE/feature_request.yml`

```
name: Feature request
description: Suggest an improvement to nim-proxy
title: "[feature] "
labels: ["enhancement"]
body:
  - type: markdown
    attributes:
      value: |
        Thanks for the idea! nim-proxy is deliberately small and focused —
        keeping an agent harness within NIM's per-key rate limit. Proposals that
        sharpen that job (or make it safer/faster/easier to run) fit best.
  - type: textarea
    id: problem
    attributes:
      label: What problem does this solve?
      description: Describe the use case or pain point, not just the solution.
      placeholder: When I run N harnesses against K keys, I can't tell whether...
    validations:
      required: true
  - type: textarea
    id: proposal
    attributes:
      label: Proposed solution
      description: What would you like nim-proxy to do? A new env var, metric, dashboard view, endpoint behavior?
    validations:
      required: true
  - type: textarea
    id: alternatives
    attributes:
      label: Alternatives considered
      description: Other approaches you weighed, or existing workarounds.
    validations:
      required: false
  - type: checkboxes
    id: scope
    attributes:
      label: Fit
      options:
        - label: This keeps the proxy focused on its rate-limit-aware job (not a general-purpose gateway).
          required: false
```

### `.github/PULL_REQUEST_TEMPLATE.md`

```
<!--
Thanks for contributing to nim-proxy! Before opening this PR:
  • Read CONTRIBUTING.md and AGENTS.md — they define the required checks and the
    "knowledge base in lockstep" rule that CI and review enforce.
  • Keep the scope tight — nim-proxy is deliberately small. One thing done well
    beats many things done partway.

Fill in every section below. Keep the headings even if a section is short; put
"None" / "N/A" rather than deleting one. In the checklist, tick every box that
applies and ~~strike through~~ any that genuinely don't with a one-line reason —
an unexplained blank box reads as "not done", not "not applicable".
-->

## Summary

<!-- What does this change, in 2-4 sentences? Lead with the outcome. -->

## Type of change

<!-- Tick all that apply. -->

- [ ] Bug fix (no behavior change beyond the fix)
- [ ] New feature / behavior change
- [ ] Performance / rate-limiting
- [ ] Security / hardening
- [ ] Refactor (no behavior change)
- [ ] Docs / knowledge base only
- [ ] CI / build / release infrastructure
- [ ] Release (version bump)

## Related issues

<!-- "Fixes #123" / "Closes #123" / "Relates to #123", or "None". For anything
beyond a small fix, an issue should exist first (see CONTRIBUTING.md). -->

## What & why

<!-- The reasoning, not just the diff. What problem does this solve, and what
alternatives did you weigh? If it changes a decision recorded under
knowledge/decisions/, link that page (or add a new one — see the checklist). -->
```

## Debate Seed

*Automatically derived from scan — first debate will focus on:*

- **Topic:** <div align="center">
- **Method:** StandardMethod
- **Participants:** Analyst, Critic, Architect
- **Rounds:** 3
