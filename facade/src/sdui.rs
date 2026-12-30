// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! Shared admin UI page definitions for the Bank8 vertical.
//!
//! Every Bank8 service mounts the shared Shield policy-admin API
//! (`/v1/admin/relations`, `/v1/admin/attributes`) and declares the matching
//! admin pages in its registration. The platform SDK's
//! `sentin8::sdui::policy_page` supplies the Policy Studio pages (policy sets,
//! the set editor, policy decisions), but the ReBAC and ABAC pages are not
//! part of it - so without this module the declared `relations` and
//! `attributes` routes answer `404 Unknown admin UI page`.
//!
//! The definitions live here, once, for the same reason the money allocation
//! does: a page copied into eight services is a page that gets fixed in one of
//! them. They carry no service-specific data - the rows come from the
//! service's own `/v1/admin/relations` and `/v1/admin/attributes` endpoints.
//!
//! Both pages are read-only tables. The shared list endpoints return no `id`
//! per row (the renderer's `{id}` row-action token has nothing to substitute)
//! and the Bank8 services mount only `DELETE /v1/admin/relations` and
//! `DELETE /v1/admin/attributes` with the tuple in the query string, not the
//! single-segment `{id}/delete` POST alias. A row action that cannot resolve
//! would fail on click, so the pages show the data without one.

use sentin8::sdui::page::{AdminPage, AdminUiPage};
use sentin8::sdui::widget::{SduiWidget, WidgetDataTable, WidgetDataTableColumn};

/// One data-table column.
fn col(key: &str, label: &str) -> WidgetDataTableColumn {
    WidgetDataTableColumn {
        key: key.into(),
        label: label.into(),
        sortable: true,
        width: None,
        format: None,
    }
}

/// A read-only data table.
///
/// `endpoint` is ADMIN-RELATIVE (`/relations`): the renderer prepends
/// `/v1/admin` itself.
fn table(columns: Vec<WidgetDataTableColumn>, endpoint: &str) -> SduiWidget {
    SduiWidget::DataTable(WidgetDataTable {
        columns,
        data_endpoint: endpoint.into(),
        sortable: true,
        filterable: true,
        page_size: 20,
        empty_message: Some("No data.".into()),
        row_link: None,
        row_actions: vec![],
    })
}

/// `relations` - the ReBAC relation tuples for this service's env.
pub fn relations_page() -> AdminUiPage {
    AdminPage::new("Relations (ReBAC)")
        .widget(table(
            vec![
                col("subject_type", "Subject Type"),
                col("subject_id", "Subject ID"),
                col("relation", "Relation"),
                col("object_type", "Object Type"),
                col("object_id", "Object ID"),
                col("origin", "Origin"),
            ],
            "/relations",
        ))
        .build()
}

/// `attributes` - the ABAC principal attributes for this service's env.
pub fn attributes_page() -> AdminUiPage {
    AdminPage::new("Principal Attributes (ABAC)")
        .widget(table(
            vec![
                col("subject_id", "Subject ID"),
                col("attr_key", "Attribute"),
                col("attr_value", "Value"),
                col("origin", "Origin"),
            ],
            "/attributes",
        ))
        .build()
}
