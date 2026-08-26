use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Builder, Runtime};

use crate::error::ApiError;

/// The tokio runtime every network call runs on.
///
/// `reqwest`'s async client is built on hyper and needs a tokio reactor in
/// scope; GPUI's executor is not tokio, so awaiting a reqwest future directly on
/// a GPUI task panics with "no reactor running". Rather than push that problem
/// onto callers, this crate owns a small runtime and hands results back through
/// a channel the caller polls on whatever executor it already has.
static RUNTIME: OnceLock<Runtime> = OnceLock::new();

fn runtime() -> Result<&'static Runtime, ApiError> {
    if let Some(runtime) = RUNTIME.get() {
        return Ok(runtime);
    }

    // Two workers is plenty: this runtime only ever carries HTTP requests for a
    // single desktop session.
    let runtime = Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("ymapi-net")
        .enable_all()
        .build()
        .map_err(|error| {
            ApiError::Configuration(format!("the network runtime could not be started: {error}"))
        })?;

    Ok(RUNTIME.get_or_init(|| runtime))
}

/// Run a network task on this crate's runtime and await its result anywhere.
///
/// The returned future is a plain channel receiver, so polling it needs no
/// reactor — a GPUI foreground or background task can await it directly.
pub async fn run<F, T>(future: F) -> Result<T, ApiError>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let (sender, receiver) = tokio::sync::oneshot::channel();

    runtime()?.spawn(async move {
        // A closed receiver means the caller went away; dropping the value is
        // the correct response.
        let _ = sender.send(future.await);
    });

    receiver
        .await
        .map_err(|_| ApiError::Service("the request did not complete".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The point of the bridge: the result is awaited outside any tokio context.
    #[test]
    fn a_task_completes_when_awaited_off_the_runtime() {
        let value = futures_lite_block_on(run(async { 6 * 7 }));

        assert_eq!(value.expect("the task completed"), 42);
    }

    #[test]
    fn the_runtime_is_created_once_and_reused() {
        let first = runtime().expect("started") as *const Runtime;
        let second = runtime().expect("reused") as *const Runtime;

        assert_eq!(first, second);
    }

    /// A minimal executor, so this test proves the receiver needs no reactor.
    fn futures_lite_block_on<F: Future>(mut future: F) -> F::Output {
        use std::pin::Pin;
        use std::sync::Arc;
        use std::task::{Context, Poll, Wake, Waker};

        struct Noop;
        impl Wake for Noop {
            fn wake(self: Arc<Self>) {}
        }

        let waker = Waker::from(Arc::new(Noop));
        let mut cx = Context::from_waker(&waker);
        // SAFETY: `future` is owned by this frame and never moved afterwards.
        let mut future = unsafe { Pin::new_unchecked(&mut future) };

        loop {
            if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
                return value;
            }
            std::thread::yield_now();
        }
    }
}
