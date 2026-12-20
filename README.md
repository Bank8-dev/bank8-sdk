# bank8-sdk - Bank8 Namespace Facade
[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](../LICENSE)
[![Docs](https://img.shields.io/badge/docs/read-3aa757.svg)](https://bank8.dev/docs/services/sdk)
[![Website](https://img.shields.io/badge/website-bank8.dev-1a73e8.svg)](https://bank8.dev/docs/sdk)

## 1. Summary

The Bank8 vertical's SDK workspace: one cargo workspace holding the
vertical's contracts crates and the `bank8` facade crate. Every
bank8 service (and external consumer) imports through the facade -
`use bank8::ledger::contracts::…` (namespace rule,
architecture-principles §2.1). Zero platform knowledge leaks the
other way: `sentin8` never references bank8 (§4.14).

## 2. Crates

| Crate | Purpose |
|---|---|
| `facade` (package `bank8`) | The namespace facade - every leaf crate nests under its service module; `bank8::peer` composes a peer's tenant-scoped base URL from the environment identity (`https://{service}.{env_slug}.{org_domain}` - never the platform-plane `*.ops.sys.*` host, which the TLS layer resolves to the system environment) |
| `crates/ledger/contracts` | Bank8:Ledger wire types - accounts, postings, statements |
| `crates/payments/contracts` | Bank8:Payments wire types - instructions, batches, calendars |
| `crates/regulatory/contracts` | Shared jurisdiction registry + report kinds (reporting/risk/compliance) |

Open banking is OpenFin8: the per-jurisdiction provider/recipient surfaces
and their SDK ship in the OpenFin8 vertical, not in this workspace.

## 3. Consumption

```toml
bank8 = { git = "https://github.com/Bank8-dev/bank8-sdk", tag = "bank8-v0.1.0" }
```

The facade pins the platform SDK (`sentin8` - shared plane only,
SDD §2.2); consumers inherit it transitively and never need a second
platform pin.

---

**Architecture & Design:** bank8:sdk and its underlying concepts were designed by [Hamid Jahanzad](https://www.linkedin.com/in/hamidjahanzad/).
