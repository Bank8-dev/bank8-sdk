// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # Accounting client
//!
//! Rust client for the Bank8:Accounting service - chart of accounts,
//! activity mapping, journal reads, trial balance, statements, periods, FX
//! and revaluation. See `services/accounting/DESIGN.md`.
//!
//! # Examples
//!
//! ```no_run
//! # use bank8::accounting::{AccountingClient, AccountingError};
//! # async fn demo() -> Result<(), AccountingError> {
//! let client = AccountingClient::new("https://bank8-accounting.ops.sys.local.sentin8.dev").build();
//! let tb = client.trial_balance("2026-11").await?;
//! assert!(tb.balanced, "a broken book fails closed");
//! # Ok(())
//! # }
//! ```

use uuid::Uuid;

use crate::accounting::contracts::{
    BalanceSheet, FxRate, GlAccount, GlPeriod, JournalEntry, MappingRule, ProfitLoss,
    RevaluationRun, TrialBalance,
};
use crate::{prepare_request, ClientBuilder};

/// Accounting client errors.
#[derive(Debug, thiserror::Error)]
pub enum AccountingError {
    /// HTTP transport error.
    #[error("accounting http error: {0}")]
    Http(String),
    /// Response decode error.
    #[error("accounting decode error: {0}")]
    Decode(String),
    /// Non-success status code. `409` here means the book does not balance.
    #[error("accounting status {status}: {body}")]
    Status {
        /// HTTP status code.
        status: u16,
        /// Response body text.
        body: String,
    },
}

/// Accounting client.
#[derive(Clone)]
pub struct AccountingClient {
    base_url: String,
    auth_token: Option<String>,
    http_client: reqwest::Client,
}

/// Builder for [`AccountingClient`].
pub struct AccountingClientBuilder {
    base_url: String,
    auth_token: Option<String>,
    http_client: reqwest::Client,
}

impl ClientBuilder for AccountingClientBuilder {
    fn with_base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into().trim_end_matches('/').to_string();
        self
    }

    fn with_token(mut self, token: impl Into<String>) -> Self {
        self.auth_token = Some(token.into());
        self
    }

    fn with_http_client(mut self, client: reqwest::Client) -> Self {
        self.http_client = client;
        self
    }
}

impl AccountingClientBuilder {
    /// Finish the builder.
    pub fn build(self) -> AccountingClient {
        AccountingClient {
            base_url: self.base_url,
            auth_token: self.auth_token,
            http_client: self.http_client,
        }
    }
}

impl AccountingClient {
    /// Create a builder seeded with `base_url`.
    // Deliberate builder pattern (doc example: `AccountingClient::new(url).build()`).
    #[allow(clippy::new_ret_no_self)]
    pub fn new(base_url: impl Into<String>) -> AccountingClientBuilder {
        AccountingClientBuilder {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            auth_token: None,
            http_client: reqwest::Client::new(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    async fn get<T: for<'de> serde::Deserialize<'de>>(
        &self,
        path: &str,
    ) -> Result<T, AccountingError> {
        let req = prepare_request(
            &self.http_client,
            reqwest::Method::GET,
            &self.url(path),
            self.auth_token.as_deref(),
        );
        let resp = req
            .send()
            .await
            .map_err(|e| AccountingError::Http(e.to_string()))?;
        Self::decode(resp).await
    }

    async fn post<B: serde::Serialize, T: for<'de> serde::Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, AccountingError> {
        let req = prepare_request(
            &self.http_client,
            reqwest::Method::POST,
            &self.url(path),
            self.auth_token.as_deref(),
        );
        let resp = req
            .json(body)
            .send()
            .await
            .map_err(|e| AccountingError::Http(e.to_string()))?;
        Self::decode(resp).await
    }

    async fn decode<T: for<'de> serde::Deserialize<'de>>(
        resp: reqwest::Response,
    ) -> Result<T, AccountingError> {
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(AccountingError::Status { status, body });
        }
        resp.json()
            .await
            .map_err(|e| AccountingError::Decode(e.to_string()))
    }

    // ── Chart of accounts ─────────────────────────────────────────────

    /// `GET /v1/gl-accounts` - list the chart of accounts.
    pub async fn list_gl_accounts(
        &self,
        active_only: bool,
    ) -> Result<Vec<GlAccount>, AccountingError> {
        let path = if active_only {
            "/v1/gl-accounts?active_only=true"
        } else {
            "/v1/gl-accounts"
        };
        self.get(path).await
    }

    /// `GET /v1/gl-accounts/{id}` - read one account.
    pub async fn get_gl_account(&self, id: Uuid) -> Result<GlAccount, AccountingError> {
        self.get(&format!("/v1/gl-accounts/{id}")).await
    }

    /// `POST /v1/gl-accounts/{id}/deactivate` - retire an unused account.
    pub async fn deactivate_gl_account(&self, id: Uuid) -> Result<GlAccount, AccountingError> {
        self.post(&format!("/v1/gl-accounts/{id}/deactivate"), &())
            .await
    }

    // ── Mapping ───────────────────────────────────────────────────────

    /// `GET /v1/mapping-rules` - list activity mappings.
    pub async fn list_mapping_rules(&self) -> Result<Vec<MappingRule>, AccountingError> {
        self.get("/v1/mapping-rules").await
    }

    /// `GET /v1/mapping-rules/resolve` - resolve the effective rule for a pair.
    pub async fn resolve_mapping_rule(
        &self,
        product_type: &str,
        instruction_type: &str,
    ) -> Result<MappingRule, AccountingError> {
        self.get(&format!(
            "/v1/mapping-rules/resolve?product_type={product_type}&instruction_type={instruction_type}"
        ))
        .await
    }

    // ── Journal ───────────────────────────────────────────────────────

    /// `GET /v1/journal-entries?period=` - projected entries for a period.
    pub async fn list_journal_entries(
        &self,
        period: &str,
    ) -> Result<Vec<JournalEntry>, AccountingError> {
        self.get(&format!("/v1/journal-entries?period={period}"))
            .await
    }

    /// `GET /v1/journal-entries/{id}` - one projected entry with lines.
    pub async fn get_journal_entry(&self, id: Uuid) -> Result<JournalEntry, AccountingError> {
        self.get(&format!("/v1/journal-entries/{id}")).await
    }

    // ── Statements ────────────────────────────────────────────────────

    /// `GET /v1/trial-balance?period=`.
    ///
    /// A `409` surfaces as [`AccountingError::Status`] with status `409`:
    /// that is the service refusing to present an unbalanced book.
    pub async fn trial_balance(&self, period: &str) -> Result<TrialBalance, AccountingError> {
        self.get(&format!("/v1/trial-balance?period={period}"))
            .await
    }

    /// `GET /v1/statements/profit-loss?period=`.
    pub async fn profit_loss(&self, period: &str) -> Result<ProfitLoss, AccountingError> {
        self.get(&format!("/v1/statements/profit-loss?period={period}"))
            .await
    }

    /// `GET /v1/statements/balance-sheet?period=`.
    pub async fn balance_sheet(&self, period: &str) -> Result<BalanceSheet, AccountingError> {
        self.get(&format!("/v1/statements/balance-sheet?period={period}"))
            .await
    }

    // ── Periods ───────────────────────────────────────────────────────

    /// `GET /v1/periods` - list accounting periods.
    pub async fn list_periods(&self) -> Result<Vec<GlPeriod>, AccountingError> {
        self.get("/v1/periods").await
    }

    // ── FX + revaluation ──────────────────────────────────────────────

    /// `GET /v1/fx-rates?base=&quote=` - the effective-dated catalogue.
    pub async fn list_fx_rates(
        &self,
        base: Option<&str>,
        quote: Option<&str>,
    ) -> Result<Vec<FxRate>, AccountingError> {
        let path = match (base, quote) {
            (Some(b), Some(q)) => format!("/v1/fx-rates?base={b}&quote={q}"),
            _ => "/v1/fx-rates".to_string(),
        };
        self.get(&path).await
    }

    /// `POST /v1/revaluation/run` - compute (and optionally post) period-end
    /// revaluation.
    pub async fn run_revaluation(
        &self,
        period: &str,
        dry_run: bool,
    ) -> Result<RevaluationRun, AccountingError> {
        let body = serde_json::json!({ "period": period, "dry_run": dry_run });
        self.post("/v1/revaluation/run", &body).await
    }
}
