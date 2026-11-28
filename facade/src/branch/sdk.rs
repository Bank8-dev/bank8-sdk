// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # Branch client
//!
//! Rust client for the Bank8:Branch service - offices, tellers, cashier
//! sessions, cash movements, shift summaries and vault transfers.
//! See `services/branch/DESIGN.md`.
//!
//! # Examples
//!
//! ```no_run
//! # use bank8::branch::{BranchClient, BranchError};
//! # async fn demo() -> Result<(), BranchError> {
//! let client = BranchClient::new("https://bank8-branch.ops.sys.local.sentin8.dev").build();
//! let offices = client.list_offices(None).await?;
//! # Ok(())
//! # }
//! ```

use rust_decimal::Decimal;
use uuid::Uuid;

use crate::branch::contracts::{
    CashierSession, CashMovementAck, Office, ShiftSummary, Teller, VaultTransfer,
};
use crate::{prepare_request, ClientBuilder};

/// Branch client errors.
#[derive(Debug, thiserror::Error)]
pub enum BranchError {
    /// HTTP transport error.
    #[error("branch http error: {0}")]
    Http(String),
    /// Response decode error.
    #[error("branch decode error: {0}")]
    Decode(String),
    /// Non-success status code.
    #[error("branch status {status}: {body}")]
    Status {
        /// HTTP status code.
        status: u16,
        /// Response body text.
        body: String,
    },
}

/// Branch client.
#[derive(Clone)]
pub struct BranchClient {
    base_url: String,
    auth_token: Option<String>,
    http_client: reqwest::Client,
}

/// Builder for [`BranchClient`].
pub struct BranchClientBuilder {
    base_url: String,
    auth_token: Option<String>,
    http_client: reqwest::Client,
}

impl ClientBuilder for BranchClientBuilder {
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

impl BranchClientBuilder {
    /// Finish the builder.
    pub fn build(self) -> BranchClient {
        BranchClient {
            base_url: self.base_url,
            auth_token: self.auth_token,
            http_client: self.http_client,
        }
    }
}

impl BranchClient {
    /// Create a builder seeded with `base_url`.
    // Deliberate builder pattern (doc example: `BranchClient::new(url).build()`).
    #[allow(clippy::new_ret_no_self)]
    pub fn new(base_url: impl Into<String>) -> BranchClientBuilder {
        BranchClientBuilder {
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
    ) -> Result<T, BranchError> {
        let req = prepare_request(
            &self.http_client,
            reqwest::Method::GET,
            &self.url(path),
            self.auth_token.as_deref(),
        );
        let resp = req
            .send()
            .await
            .map_err(|e| BranchError::Http(e.to_string()))?;
        Self::decode(resp).await
    }

    async fn post<B: serde::Serialize, T: for<'de> serde::Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, BranchError> {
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
            .map_err(|e| BranchError::Http(e.to_string()))?;
        Self::decode(resp).await
    }

    async fn decode<T: for<'de> serde::Deserialize<'de>>(
        resp: reqwest::Response,
    ) -> Result<T, BranchError> {
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(BranchError::Status { status, body });
        }
        resp.json()
            .await
            .map_err(|e| BranchError::Decode(e.to_string()))
    }

    // ── Offices ───────────────────────────────────────────────────────

    /// `GET /v1/offices` - list offices, optionally one subtree.
    pub async fn list_offices(&self, under: Option<Uuid>) -> Result<Vec<Office>, BranchError> {
        let path = match under {
            Some(id) => format!("/v1/offices?under={id}"),
            None => "/v1/offices".to_string(),
        };
        self.get(&path).await
    }

    /// `POST /v1/offices` - create an office.
    pub async fn create_office(
        &self,
        code: &str,
        name: &str,
        parent_id: Option<Uuid>,
    ) -> Result<Office, BranchError> {
        let body = serde_json::json!({
            "code": code,
            "name": name,
            "parent_id": parent_id,
        });
        self.post("/v1/offices", &body).await
    }

    // ── Tellers ───────────────────────────────────────────────────────

    /// `GET /v1/tellers` - list tellers.
    pub async fn list_tellers(&self) -> Result<Vec<Teller>, BranchError> {
        self.get("/v1/tellers").await
    }

    /// `POST /v1/tellers` - create a teller.
    pub async fn create_teller(
        &self,
        office_id: Uuid,
        name: &str,
        drawer_account_id: Option<Uuid>,
        txn_limit: Option<Decimal>,
    ) -> Result<Teller, BranchError> {
        let body = serde_json::json!({
            "office_id": office_id,
            "name": name,
            "drawer_account_id": drawer_account_id,
            "txn_limit": txn_limit.map(|l| l.to_string()),
        });
        self.post("/v1/tellers", &body).await
    }

    // ── Cashier sessions ──────────────────────────────────────────────

    /// `POST /v1/cashiers/{teller_id}/open` - open a shift.
    pub async fn open_session(&self, teller_id: Uuid) -> Result<CashierSession, BranchError> {
        self.post(&format!("/v1/cashiers/{teller_id}/open"), &())
            .await
    }

    /// `POST /v1/cashiers/{session_id}/close` - count out and record variance.
    ///
    /// `counted_total` is the physical count; expected cash is computed
    /// server-side from the recorded movements.
    pub async fn close_session(
        &self,
        session_id: Uuid,
        counted_total: Decimal,
    ) -> Result<CashierSession, BranchError> {
        let body = serde_json::json!({ "counted_total": counted_total.to_string() });
        self.post(&format!("/v1/cashiers/{session_id}/close"), &body)
            .await
    }

    /// `GET /v1/cashiers/{session_id}/shift-summary` - the server-generated
    /// record of a shift.
    pub async fn shift_summary(&self, session_id: Uuid) -> Result<ShiftSummary, BranchError> {
        self.get(&format!("/v1/cashiers/{session_id}/shift-summary"))
            .await
    }

    // ── Cash movements ────────────────────────────────────────────────

    /// `POST /v1/cash-transactions` - record one cash movement.
    pub async fn record_cash_movement(
        &self,
        session_id: Uuid,
        kind: &str,
        amount: Decimal,
        counterparty_account_id: Uuid,
    ) -> Result<CashMovementAck, BranchError> {
        let body = serde_json::json!({
            "session_id": session_id,
            "kind": kind,
            "amount": amount.to_string(),
            "counterparty_account_id": counterparty_account_id,
        });
        self.post("/v1/cash-transactions", &body).await
    }

    // ── Vault ─────────────────────────────────────────────────────────

    /// `POST /v1/vault/transfers` - move cash into transit.
    pub async fn create_vault_transfer(
        &self,
        source_vault_id: Uuid,
        amount: Decimal,
        source_account_id: Uuid,
        suspense_account_id: Uuid,
    ) -> Result<VaultTransfer, BranchError> {
        let body = serde_json::json!({
            "source_vault_id": source_vault_id,
            "amount": amount.to_string(),
            "source_account_id": source_account_id,
            "suspense_account_id": suspense_account_id,
        });
        self.post("/v1/vault/transfers", &body).await
    }

    /// `POST /v1/vault/transfers/{id}/receive` - land the funds.
    pub async fn receive_vault_transfer(
        &self,
        transfer_id: Uuid,
        suspense_account_id: Uuid,
        destination_account_id: Uuid,
    ) -> Result<VaultTransfer, BranchError> {
        let body = serde_json::json!({
            "suspense_account_id": suspense_account_id,
            "destination_account_id": destination_account_id,
        });
        self.post(&format!("/v1/vault/transfers/{transfer_id}/receive"), &body)
            .await
    }
}
