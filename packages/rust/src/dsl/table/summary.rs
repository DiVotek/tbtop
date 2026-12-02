//! Column summaries (`summaries[]` of a table column).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Custom summary over the current page's rows. Synchronous: it runs on loaded rows.
pub type SummaryCustomFn = Arc<dyn Fn(&[Map<String, Value>]) -> Value + Send + Sync>;

/// Aggregate a column summary computes (`structure.schema.json` `summaries[].type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SummaryKind {
    /// Sum of the column.
    Sum,
    /// Average of the column.
    Avg,
    /// Smallest value.
    Min,
    /// Largest value.
    Max,
    /// Row count.
    Count,
    /// Computed by [`Summary::using`].
    Custom,
}

impl SummaryKind {
    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Avg => "avg",
            Self::Min => "min",
            Self::Max => "max",
            Self::Count => "count",
            Self::Custom => "custom",
        }
    }
}

/// Column summary definition (`Summary::sum`, `avg`, `min`, `max`, `count`, `using`).
#[must_use]
#[derive(Clone, Serialize)]
pub struct Summary {
    /// The aggregate.
    #[serde(rename = "type")]
    pub kind: SummaryKind,
    /// Label shown before the value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Custom computation (`SummaryKind::Custom`).
    #[serde(skip)]
    pub custom_fn: Option<SummaryCustomFn>,
}

impl std::fmt::Debug for Summary {
    // `custom_fn` is a closure.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Summary")
            .field("kind", &self.kind)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Summary {
    const fn of(kind: SummaryKind) -> Self {
        Self {
            kind,
            label: None,
            custom_fn: None,
        }
    }

    /// Sum of the column.
    pub const fn sum() -> Self {
        Self::of(SummaryKind::Sum)
    }

    /// Average of the column.
    pub const fn avg() -> Self {
        Self::of(SummaryKind::Avg)
    }

    /// Smallest value.
    pub const fn min() -> Self {
        Self::of(SummaryKind::Min)
    }

    /// Largest value.
    pub const fn max() -> Self {
        Self::of(SummaryKind::Max)
    }

    /// Row count.
    pub const fn count() -> Self {
        Self::of(SummaryKind::Count)
    }

    /// Custom computation over the page's rows.
    pub fn using(f: impl Fn(&[Map<String, Value>]) -> Value + Send + Sync + 'static) -> Self {
        Self {
            custom_fn: Some(Arc::new(f)),
            ..Self::of(SummaryKind::Custom)
        }
    }

    /// Label shown before the value.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Serializes the summary into its wire object.
    #[must_use]
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Summary serialization is infallible")
    }
}
