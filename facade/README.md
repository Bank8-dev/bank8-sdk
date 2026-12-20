# bank8 - namespace facade
[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](../../LICENSE)
[![Docs](https://img.shields.io/badge/docs/read-3aa757.svg)](https://bank8.dev/docs/sdk/facade)
[![Website](https://img.shields.io/badge/website-bank8.dev-1a73e8.svg)](https://bank8.dev/docs/sdk)

The unified entry point for the Bank8 vertical: SDK clients and
contracts for Bank8:Ledger and Bank8:Payments, imported as
`bank8::{service}::{…}`. Open banking is OpenFin8 - its SDK ships in the
OpenFin8 vertical, not here.

## 1. Summary

`bank8` is the workspace's namespace facade (architecture-principles
§2.1): every bank8 crate is reachable through this one crate, and
consumers never import a leaf crate directly. Each service module nests
its SDK client plus its contracts crate, giving applications one typed
client per backend service with correlation-ID propagation built in.

## 2. Motivation

Vertical consumers (apps, e2e tooling, internal services) need one
import surface that (a) hides the crate graph behind a stable namespace,
(b) enforces the same client conventions (builder pattern, bearer token,
correlation header) across all services, and (c) keeps zero vertical
knowledge inside the platform SDK (`sentin8` re-exports nothing
bank8-specific - architecture-principles §4.14).

## 3. Architecture & High-Level Design

```mermaid
graph TD
    APP["Consumers<br/>(apps, e2e, services)"] -->|"use bank8::ledger::…"| F["bank8 facade"]
    subgraph F["bank8 facade (sdk/rust/bank8)"]
        L["bank8::ledger<br/>LedgerClient + contracts"]
        P["bank8::payments<br/>PaymentsClient + contracts"]
    end
    L --> LC["bank8-ledger-contracts"]
    P --> PC["bank8-payments-contracts"]
    L -- "HTTPS /v1/*" --> LSVC["Bank8:Ledger service"]
    P -- "HTTPS /v1/*" --> PSVC["Bank8:Payments service"]
```

The facade's shared plumbing (`ClientBuilder`, `CORRELATION_ID_HEADER`,
`prepare_request`) gives every client the same wire discipline:
a fresh UUID v4 correlation id per request and bearer auth when a token
is attached.

## 4. Key Traits and Data Structures

- `trait ClientBuilder` - the uniform builder contract every service
  client implements: `with_base_url`, `with_token`, `with_http_client`.
  Clients are cheap to clone (an inner `reqwest::Client` is reused).
- `LedgerClient` / `PaymentsClient` - typed async clients over each
  service's REST surface. Every method maps 1:1 to an endpoint, decodes
  into the contracts types, and returns the service's error enum
  (`LedgerError` / `PaymentsError`: transport, decode, and status
  variants).
- `CORRELATION_ID_HEADER` / `generate_correlation_id()` - the
  cross-service tracing convention: callers may propagate a correlation
  id upstream; the client always injects one when absent.
- `bank8::peer` - tenant-scoped peer addressing. `env_peer_base(service,
  env_id, sys_workload)` returns the peer's TENANT base URL
  (`https://{service}.{env_slug}.{org_domain}`) from the environment
  identity the service's `-sys` workload reads through Sys's
  tenant-snapshot API; `tenant_base_url`, `EnvIdentity` and
  `peer_label` are the pure pieces. The platform-plane host
  (`{label}.ops.sys.{domain}`) is never a tenant address: the TLS
  context middleware resolves it to the SYSTEM environment and
  overrides the caller's `x-sentin8-env-id` marker, so a tenant read
  sent there answers from the wrong environment. The system environment
  composes to that host naturally (`ops` within `sys.{domain}`), so the
  helper is total; an unreadable identity yields `None` and the caller
  refuses rather than addressing the wrong environment.

## 5. Rationale, Trade-offs, and Alternatives

- **Facade over direct leaf imports**: `bank8::{svc}` imports survive
  crate reorganizations behind the facade, and the workspace enforces
  the namespace rule mechanically - a consumer importing
  `bank8_ledger_contracts::…` directly is visible in review.
- **Method-per-endpoint over a generic HTTP caller**: the typed methods
  give compile-checked paths and decode types; a generic
  `get::<T>(path)` would re-introduce stringly-typed drift the contracts
  crates exist to prevent.
- **`reqwest` under the hood**: clients dial through Sentin8:Proxy with
  the platform TLS stack; `with_http_client` exists for tests (mockito)
  and for callers that need a custom TLS configuration.
- **Rejected: dynamic service discovery inside the client** - base URLs
  come from the caller (config/service discovery), keeping the SDK
  side-effect-free and unit-testable without a live platform.

## 6. Internal Implementation & Invariants

- Every request passes through `prepare_request` - no client method may
  bypass the correlation-id injection.
- Error enums never expose reqwest types; transport failures are mapped
  to the client's own `Http(String)` variant so consumers depend only
  on the facade.
- Doctests run against the real builder signatures (`no_run`) so the
  documented quick-start cannot rot.

## 7. Unresolved Questions / Future Designs

- Streaming/SSE helpers (ledger event streams, FDX notifications) are not
  in the SDK yet; consumers use the bus/`sse_consume` surface directly
  today. Decision rule, not a TODO: the first SDK consumer that must
  consume a bank8 event stream in-process triggers the helper crate.

---

**Architecture & Design:** bank8 (facade) and its underlying concepts were designed by [Hamid Jahanzad](https://www.linkedin.com/in/hamidjahanzad/).
