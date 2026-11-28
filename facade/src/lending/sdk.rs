// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # Lending client
//!
//! Rust client for the Bank8:Lending service - products, schedule preview,
//! origination, disbursement, repayment, arrears and collections.
//! See `services/lending/DESIGN.md`.
//!
//! # Examples
//!
//! ```no_run
//! # use bank8::lending::{LendingClient, LendingError};
//! # async fn demo() -> Result<(), LendingError> {
//! let client = LendingClient::new("https://bank8-lending.ops.sys.local.sentin8.dev").build();
//! let loans = client.list_loans().await?;
//! # Ok(())
//! # }
//! ```

use rust_decimal::Decimal;
use uuid::Uuid;

use crate::lending::contracts::{
    Arrears, CollectionsEntry, Loan, LoanApplication, LoanProduct, LoanSchedulePeriod, MovementAck,
    SchedulePreview,
};
use crate::{prepare_request, ClientBuilder};

/// Lending client errors.
#[derive(Debug, thiserror::Error)]
pub enum LendingError {
    /// HTTP transport error.
    #[error("lending http error: {0}")]
    Http(String),
    /// Response decode error.
    #[error("lending decode error: {0}")]
    Decode(String),
    /// Non-success status code. `409` is a state conflict (an invalid
    /// transition); `422` is a refused input or a schedule that does not
    /// close.
    #[error("lending status {status}: {body}")]
    Status {
        /// HTTP status code.
        status: u16,
        /// Response body text.
        body: String,
    },
}

/// Lending client.
#[derive(Clone)]
pub struct LendingClient {
    base_url: String,
    auth_token: Option<String>,
    http_client: reqwest::Client,
}

/// Builder for [`LendingClient`].
pub struct LendingClientBuilder {
    base_url: String,
    auth_token: Option<String>,
    http_client: reqwest::Client,
}

impl ClientBuilder for LendingClientBuilder {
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

impl LendingClientBuilder {
    /// Finish the builder.
    pub fn build(self) -> LendingClient {
        LendingClient {
            base_url: self.base_url,
            auth_token: self.auth_token,
            http_client: self.http_client,
        }
    }
}

impl LendingClient {
    /// Create a builder seeded with `base_url`.
    // Deliberate builder pattern (doc example: `LendingClient::new(url).build()`).
    #[allow(clippy::new_ret_no_self)]
    pub fn new(base_url: impl Into<String>) -> LendingClientBuilder {
        LendingClientBuilder {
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
    ) -> Result<T, LendingError> {
        let req = prepare_request(
            &self.http_client,
            reqwest::Method::GET,
            &self.url(path),
            self.auth_token.as_deref(),
        );
        let resp = req
            .send()
            .await
            .map_err(|e| LendingError::Http(e.to_string()))?;
        Self::decode(resp).await
    }

    async fn post<B: serde::Serialize, T: for<'de> serde::Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, LendingError> {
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
            .map_err(|e| LendingError::Http(e.to_string()))?;
        Self::decode(resp).await
    }

    async fn decode<T: for<'de> serde::Deserialize<'de>>(
        resp: reqwest::Response,
    ) -> Result<T, LendingError> {
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(LendingError::Status { status, body });
        }
        resp.json()
            .await
            .map_err(|e| LendingError::Decode(e.to_string()))
    }

    // ── Products ──────────────────────────────────────────────────────

    /// `GET /v1/loan-products` - list lending products.
    pub async fn list_loan_products(&self) -> Result<Vec<LoanProduct>, LendingError> {
        self.get("/v1/loan-products").await
    }

    // ── Schedule preview ──────────────────────────────────────────────

    /// `POST /v1/loans/schedule/preview` - amortize without writing.
    ///
    /// A returned `closes_to_zero == false` should be treated as a failure,
    /// although the service refuses such a schedule rather than returning it.
    pub async fn preview_schedule(
        &self,
        product_version_id: Uuid,
        principal: Decimal,
        term_months: i32,
        start_date: chrono::NaiveDate,
    ) -> Result<SchedulePreview, LendingError> {
        let body = serde_json::json!({
            "product_version_id": product_version_id,
            "principal": principal.to_string(),
            "term_months": term_months,
            "start_date": start_date,
        });
        self.post("/v1/loans/schedule/preview", &body).await
    }

    // ── Origination ───────────────────────────────────────────────────

    /// `POST /v1/applications` - submit an application.
    pub async fn create_application(
        &self,
        customer_id: Uuid,
        loan_product_id: Uuid,
        requested_amount: Decimal,
        requested_term_months: i32,
    ) -> Result<LoanApplication, LendingError> {
        let body = serde_json::json!({
            "customer_id": customer_id,
            "loan_product_id": loan_product_id,
            "requested_amount": requested_amount.to_string(),
            "requested_term_months": requested_term_months,
        });
        self.post("/v1/applications", &body).await
    }

    /// `POST /v1/applications/{id}/approve`.
    pub async fn approve_application(
        &self,
        application_id: Uuid,
        reason: Option<&str>,
    ) -> Result<LoanApplication, LendingError> {
        let body = serde_json::json!({ "reason": reason });
        self.post(&format!("/v1/applications/{application_id}/approve"), &body)
            .await
    }

    /// `POST /v1/applications/{id}/reject`.
    pub async fn reject_application(
        &self,
        application_id: Uuid,
        reason: Option<&str>,
    ) -> Result<LoanApplication, LendingError> {
        let body = serde_json::json!({ "reason": reason });
        self.post(&format!("/v1/applications/{application_id}/reject"), &body)
            .await
    }

    // ── Loans ─────────────────────────────────────────────────────────

    /// `POST /v1/loans` - open a loan from an approved application.
    pub async fn open_loan(
        &self,
        application_id: Uuid,
        ledger_account_id: Option<Uuid>,
    ) -> Result<Loan, LendingError> {
        let body = serde_json::json!({
            "application_id": application_id,
            "ledger_account_id": ledger_account_id,
        });
        self.post("/v1/loans", &body).await
    }

    /// `GET /v1/loans` - list loans.
    pub async fn list_loans(&self) -> Result<Vec<Loan>, LendingError> {
        self.get("/v1/loans").await
    }

    /// `GET /v1/loans/{id}` - read one loan.
    pub async fn get_loan(&self, loan_id: Uuid) -> Result<Loan, LendingError> {
        self.get(&format!("/v1/loans/{loan_id}")).await
    }

    /// `GET /v1/loans/{id}/schedule` - the active schedule.
    pub async fn get_loan_schedule(
        &self,
        loan_id: Uuid,
    ) -> Result<Vec<LoanSchedulePeriod>, LendingError> {
        self.get(&format!("/v1/loans/{loan_id}/schedule")).await
    }

    /// `GET /v1/loans/{id}/arrears` - arrears from the schedule.
    pub async fn get_loan_arrears(&self, loan_id: Uuid) -> Result<Arrears, LendingError> {
        self.get(&format!("/v1/loans/{loan_id}/arrears")).await
    }

    // ── Money movement ────────────────────────────────────────────────

    /// `POST /v1/loans/{id}/disburse` - post principal to the borrower.
    pub async fn disburse_loan(
        &self,
        loan_id: Uuid,
        amount: Decimal,
        destination_account_id: Uuid,
    ) -> Result<MovementAck, LendingError> {
        let body = serde_json::json!({
            "amount": amount.to_string(),
            "destination_account_id": destination_account_id,
        });
        self.post(&format!("/v1/loans/{loan_id}/disburse"), &body)
            .await
    }

    /// `POST /v1/loans/{id}/repay` - apply a repayment.
    pub async fn repay_loan(
        &self,
        loan_id: Uuid,
        amount: Decimal,
        source_account_id: Uuid,
    ) -> Result<MovementAck, LendingError> {
        let body = serde_json::json!({
            "amount": amount.to_string(),
            "source_account_id": source_account_id,
        });
        self.post(&format!("/v1/loans/{loan_id}/repay"), &body)
            .await
    }

    /// `POST /v1/loans/{id}/write-off` - recognise the loss and close.
    pub async fn write_off_loan(
        &self,
        loan_id: Uuid,
        reason: &str,
        write_off_account_id: Uuid,
    ) -> Result<MovementAck, LendingError> {
        let body = serde_json::json!({
            "reason": reason,
            "write_off_account_id": write_off_account_id,
        });
        self.post(&format!("/v1/loans/{loan_id}/write-off"), &body)
            .await
    }

    // ── Collections ───────────────────────────────────────────────────

    /// `GET /v1/collections/queue` - loans in arrears, worst first.
    pub async fn collections_queue(&self) -> Result<Vec<CollectionsEntry>, LendingError> {
        self.get("/v1/collections/queue").await
    }
}
