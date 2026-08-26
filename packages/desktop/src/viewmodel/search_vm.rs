use std::cell::RefCell;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Task};
use ymapi::{ApiError, TrackSummary, YMApi};

use crate::model::{SearchState, is_query};

/// How long typing has to pause before a request goes out.
///
/// A competent typist emits a character every 120–200 ms, so 250 ms fires once
/// per pause rather than once per keystroke, and still lands inside the window
/// where the answer feels like a direct consequence of typing.
const DEBOUNCE: Duration = Duration::from_millis(250);

type SearchResult = Result<Vec<TrackSummary>, ApiError>;
type SearchFuture = Pin<Box<dyn Future<Output = SearchResult>>>;

/// Where results come from.
///
/// A seam, so the debounce, the cancellation and the failure path are testable
/// without a network. Production is [`SearchBackend::live`]; a test supplies its
/// own closure.
#[derive(Clone)]
pub struct SearchBackend(Rc<dyn Fn(String) -> SearchFuture>);

impl SearchBackend {
    pub fn new(search: impl Fn(String) -> SearchFuture + 'static) -> Self {
        Self(Rc::new(search))
    }

    /// The real endpoint. `GET /search` needs no token, so this client is
    /// anonymous whatever the session is — search is never gated on an account.
    pub fn live() -> Self {
        // One client for the session. `YMApi::anonymous` builds a reqwest client,
        // and building one per keystroke would throw the connection pool away
        // each time. Built on first use so construction failure is a search
        // failure rather than a panic at startup, and a `RefCell` because GPUI
        // foreground tasks are single-threaded.
        let api: Rc<RefCell<Option<Rc<YMApi>>>> = Rc::new(RefCell::new(None));

        Self::new(move |query| {
            let api = api.clone();

            Box::pin(async move {
                let client = {
                    let mut slot = api.borrow_mut();
                    match slot.as_ref() {
                        Some(client) => client.clone(),
                        None => {
                            let client = Rc::new(YMApi::anonymous()?);
                            *slot = Some(client.clone());
                            client
                        }
                    }
                };

                client.search(&query).await
            })
        })
    }
}

impl fmt::Debug for SearchBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SearchBackend(..)")
    }
}

/// The query and its outcome, for one route.
///
/// Route-scoped: navigating away drops the route's view, this ViewModel with it,
/// and the query and results go too. Nothing about search outlives a route, so
/// nothing about search is rooted.
#[derive(Debug)]
pub struct SearchVm {
    query: String,
    state: SearchState,
    backend: SearchBackend,
    /// One field, holding the debounce timer and the request together.
    ///
    /// Assigning it drops the previous task, and dropping a GPUI task cancels
    /// it. That single fact buys the debounce, latest-wins cancellation, and the
    /// guarantee that a stale response cannot overwrite a newer query — with no
    /// sequence numbers and no comparing a response against the current query.
    task: Option<Task<()>>,
}

impl SearchVm {
    pub fn new(backend: SearchBackend) -> Self {
        Self {
            query: String::new(),
            state: SearchState::Idle,
            backend,
            task: None,
        }
    }

    /// The query the ViewModel has acted on.
    ///
    /// The field is the source of truth for what is displayed and this is the
    /// source of truth for what was searched, so nothing renders it today; the
    /// tests read it to pin that the two stay in step.
    #[cfg_attr(not(test), expect(dead_code, reason = "the field displays the query"))]
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn state(&self) -> &SearchState {
        &self.state
    }

    // --- Commands ---------------------------------------------------------

    /// Command: the field's text changed.
    ///
    /// Whitespace-only text is not a query: no request goes out and the route's
    /// own body comes back. Otherwise the pending state is visible immediately,
    /// before anything awaits.
    pub fn query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }

        self.query = query;

        if !is_query(&self.query) {
            // Dropping the task cancels an in-flight request for the text the
            // user has just cleared.
            self.task = None;
            self.state = SearchState::Idle;
            cx.notify();
            return;
        }

        self.state = SearchState::Pending;
        cx.notify();
        self.spawn_search(cx);
    }

    /// Command: run the current query again, for the retry control.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if !is_query(&self.query) {
            return;
        }

        self.state = SearchState::Pending;
        cx.notify();
        self.spawn_search(cx);
    }

    fn spawn_search(&mut self, cx: &mut Context<Self>) {
        let query = self.query.trim().to_string();
        let backend = self.backend.clone();

        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;

            let result = backend.0(query).await;

            this.update(cx, |this, cx| {
                this.state = SearchState::for_result(result);
                cx.notify();
            })
            .ok();
        }));
    }
}

#[cfg(test)]
impl SearchVm {
    /// Whether a command left work in flight.
    pub fn has_task(&self) -> bool {
        self.task.is_some()
    }
}
