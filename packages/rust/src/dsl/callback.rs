//! The one shape every endpoint callback in the DSL takes.

use std::future::Future;
use std::sync::Arc;

use futures::future::BoxFuture;

use crate::error::AdminError;

/// An endpoint callback: async, fallible, shareable across requests.
///
/// Builders accept plain closures (`|ctx| async move { Ok(...) }`) and, where a
/// synchronous infallible shortcut exists, `|ctx| value`; both are stored as this type.
pub type Callback<A, R> = Arc<dyn Fn(A) -> BoxFuture<'static, Result<R, AdminError>> + Send + Sync>;

/// Wraps an async closure into a [`Callback`].
pub(crate) fn from_async<A, R, F, Fut>(f: F) -> Callback<A, R>
where
    F: Fn(A) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<R, AdminError>> + Send + 'static,
{
    Arc::new(move |arg| Box::pin(f(arg)))
}

/// Wraps a synchronous, infallible closure into a [`Callback`].
pub(crate) fn from_sync<A, R, F>(f: F) -> Callback<A, R>
where
    F: Fn(A) -> R + Send + Sync + 'static,
    R: Send + 'static,
{
    Arc::new(move |arg| {
        let out = f(arg);
        Box::pin(async move { Ok(out) })
    })
}
