// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! Tenant-scoped peer addressing for bank8 services.
//!
//! A bank8 service reaching a peer on a tenant's data addresses the peer's
//! TENANT host: `https://{service}.{env_slug}.{org_domain}` (the env FQDN).
//! The platform-plane host (`{service}.ops.sys.{domain}`) is not that host:
//! the TLS context middleware resolves `{label}.ops.sys.{domain}` statically
//! to the SYSTEM environment and re-injects `x-sentin8-env-id` from the Host,
//! so a tenant read or write sent there is served from the system environment
//! - the caller's own `x-sentin8-env-id` marker is stripped first. That is
//! how a credit line came back `503 the ledger must have exactly one active
//! line-of-credit account`: the ledger's internal-accounts read ran against
//! the system env and found none.
//!
//! # Why the env FQDN and not a header
//!
//! The request's tenant is derived at the TLS layer from the Host, so a
//! tenant-scoped outbound call must carry the tenant in its address. This is
//! the same derivation `sentin8-bff` (`resolve_env_service_url`) and the
//! OpenFin8 vertical use. Lending and the ledger already read Sys's
//! tenant-snapshot API (`GET /v1/tenants/{env_id}`) for the operator lane -
//! the snapshot carries `env_slug` and `org_domain`, which is exactly the
//! env FQDN.
//!
//! # The system environment composes to the platform host
//!
//! `env_slug = ops`, `org_domain = sys.{domain}` gives `ops.sys.{domain}`, so
//! a call for the system environment resolves to `{service}.ops.sys.{domain}`
//! - the platform host. The helper is total: a call always addresses the
//! environment it names, and the system environment keeps the host it had.
//!
//! # Fail closed
//!
//! An env whose identity cannot be read (Sys unreachable, env unknown) yields
//! `None` and the caller refuses the call. Falling back to the platform host
//! would silently address the wrong environment, which is the failure this
//! module exists to remove.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

use sentin8::config::Sentin8Config;
use uuid::Uuid;

/// How long an env identity is cached before Sys is asked again.
///
/// An env's slug and its org's domain change only on a tenant rename; the
/// TTL bounds staleness without a round trip per call on the money path.
const IDENTITY_TTL: Duration = Duration::from_secs(60);

/// The environment identity fields an env FQDN needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvIdentity {
    /// The environment's slug within its organisation (`demo`, `prod`).
    pub env_slug: String,
    /// The organisation's domain (`loon8.com`).
    pub org_domain: String,
}

impl EnvIdentity {
    /// The environment's FQDN: `{env_slug}.{org_domain}`.
    pub fn env_domain(&self) -> String {
        format!("{}.{}", self.env_slug, self.org_domain)
    }
}

/// A cached identity with its fetch time.
struct Cached {
    identity: EnvIdentity,
    fetched_at: Instant,
}

/// The per-process identity cache, keyed by environment id.
fn cache() -> &'static RwLock<HashMap<Uuid, Cached>> {
    static CACHE: OnceLock<RwLock<HashMap<Uuid, Cached>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// The peer's DNS label for a bank8 service identity.
///
/// `bank8:ledger` and the legacy `bank8-ledger` both name `bank8-ledger` -
/// the registry's own `subdomain` for the service (the dash form of the
/// colon identity). Computing it here keeps the helper free of a database
/// read: the registry row is a constant, and the SDK holds no pool.
pub fn peer_label(service: &str) -> String {
    let canonical = sentin8::config::canonical_service_type(service);
    sentin8::config::service_dash_form(&canonical)
}

/// Compose a peer's tenant base URL for an environment identity.
///
/// `https://{label}.{env_slug}.{org_domain}`, trailing slash stripped. Pure:
/// the caller supplies the identity it resolved.
pub fn tenant_base_url(service: &str, identity: &EnvIdentity) -> String {
    format!("https://{}.{}", peer_label(service), identity.env_domain())
}

/// Read an environment's identity from Sys's tenant-snapshot API
/// (`GET /v1/tenants/{env_id}`) through the calling service's `-sys`
/// workload certificate.
///
/// `sys_workload` is the caller's own cert-bound workload name (for example
/// `bank8:lending-sys`) - its `sentin8:sys:tenants:read` grant lives in the
/// service's registration, and the SDK cannot guess the name. `Ok(None)` is
/// a 404 (unknown env): the caller fails closed. `Err` is transport/5xx -
/// also fail-closed.
pub async fn fetch_identity(
    env_id: Uuid,
    sys_workload: &str,
) -> Result<Option<EnvIdentity>, String> {
    let cfg = Sentin8Config::from_env();
    let ca_path = sentin8::auth::m2m::platform_ca_path();
    let cert = sentin8::auth::m2m::ensure_workload_certificate(
        &cfg.sentin8_auth_issuer(),
        sys_workload,
        &ca_path,
    )
    .await
    .map_err(|e| format!("workload certificate: {e}"))?;
    let mtls = sentin8::middleware::mtls::MtlsConfig::new(
        &cert.ca_cert_path,
        &cert.cert_path,
        &cert.key_path,
    );
    let http = sentin8::middleware::mtls::build_mtls_client(&mtls)
        .map_err(|e| format!("transport: {e}"))?;
    let url = format!(
        "{}/v1/tenants/{}",
        cfg.sentin8_sys_url().trim_end_matches('/'),
        env_id
    );
    let resp = http
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("sys snapshot fetch: {e}"))?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(format!("sys snapshot: {status}"));
    }
    let data: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("sys snapshot decode: {e}"))?;
    let env_slug = data["env_slug"].as_str().unwrap_or_default().to_string();
    let org_domain = data["org_domain"].as_str().unwrap_or_default().to_string();
    if env_slug.is_empty() || org_domain.is_empty() {
        return Err(format!(
            "sys snapshot for {env_id} carried no env_slug/org_domain"
        ));
    }
    Ok(Some(EnvIdentity {
        env_slug,
        org_domain,
    }))
}

/// The cached identity for an environment, fetched on a miss.
pub async fn identity(env_id: Uuid, sys_workload: &str) -> Result<Option<EnvIdentity>, String> {
    if let Ok(guard) = cache().read() {
        if let Some(entry) = guard.get(&env_id) {
            if entry.fetched_at.elapsed() < IDENTITY_TTL {
                return Ok(Some(entry.identity.clone()));
            }
        }
    }
    let fetched = fetch_identity(env_id, sys_workload).await?;
    if let Some(ref identity) = fetched {
        if let Ok(mut guard) = cache().write() {
            guard.insert(
                env_id,
                Cached {
                    identity: identity.clone(),
                    fetched_at: Instant::now(),
                },
            );
        }
    }
    Ok(fetched)
}

/// The tenant-scoped base URL of a peer bank8 service for `env_id`.
///
/// The one call a service makes instead of `platform_domain(peer)`: it reads
/// (or reuses) the environment's identity and composes
/// `https://{peer}.{env_slug}.{org_domain}`. `None` when the identity cannot
/// be read - the caller refuses rather than addressing the wrong environment.
pub async fn env_peer_base(service: &str, env_id: Uuid, sys_workload: &str) -> Option<String> {
    let identity = identity(env_id, sys_workload).await.ok().flatten()?;
    Some(tenant_base_url(service, &identity))
}

/// Forget one environment's cached identity (a test helper, and the hook a
/// rename handler would call).
pub fn forget_identity(env_id: Uuid) {
    if let Ok(mut guard) = cache().write() {
        guard.remove(&env_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tenant_peer_is_addressed_on_the_env_fqdn() {
        let identity = EnvIdentity {
            env_slug: "demo".into(),
            org_domain: "loon8.com".into(),
        };
        assert_eq!(identity.env_domain(), "demo.loon8.com");
        assert_eq!(
            tenant_base_url("bank8:ledger", &identity),
            "https://bank8-ledger.demo.loon8.com"
        );
        assert_eq!(
            tenant_base_url("bank8:payments", &identity),
            "https://bank8-payments.demo.loon8.com"
        );
    }

    #[test]
    fn the_system_env_composes_to_the_platform_host() {
        // The system env's identity is `ops` within `sys.{domain}`, so the
        // helper is total: the system environment keeps its platform host.
        let identity = EnvIdentity {
            env_slug: "ops".into(),
            org_domain: "sys.local.sentin8.dev".into(),
        };
        assert_eq!(
            tenant_base_url("bank8:ledger", &identity),
            "https://bank8-ledger.ops.sys.local.sentin8.dev"
        );
    }

    #[test]
    fn the_peer_label_is_the_dash_form_of_both_identities() {
        assert_eq!(peer_label("bank8:ledger"), "bank8-ledger");
        assert_eq!(peer_label("bank8-ledger"), "bank8-ledger");
        assert_eq!(peer_label("bank8:payments"), "bank8-payments");
    }
}
