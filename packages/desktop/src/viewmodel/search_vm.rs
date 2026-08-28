use std::cell::RefCell;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Task};
use ymapi::{ApiError, TrackSummary, YMApi};

use crate::model::{self, SearchState, is_query};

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
pub struct SearchBackend(Rc<dyn Fn(String, ymapi::SearchScope) -> SearchFuture>);

impl SearchBackend {
    pub fn new(search: impl Fn(String, ymapi::SearchScope) -> SearchFuture + 'static) -> Self {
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

        Self::new(move |query, scope| {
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

                client.search(&query, scope).await
            })
        })
    }
}

impl fmt::Debug for SearchBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SearchBackend(..)")
    }
}

/// The query, the selected chip and their outcome.
///
/// Root-owned by `AppLayout`, not by the route's view, so leaving the Search
/// route and coming back finds the query, the chip and the results where they
/// were. That is the point of search being a destination: a screen that erases
/// what you typed the moment you check something on Home cannot be used to
/// compare two things.
#[derive(Debug)]
pub struct SearchVm {
    query: String,
    state: SearchState,
    backend: SearchBackend,
    /// The selected chip. Part of the request, so changing it re-issues through
    /// the same debounce the query does and the two cannot race.
    scope: model::SearchScope,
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
            scope: model::SearchScope::All,
            backend,
            task: None,
        }
    }

    /// The query the ViewModel has acted on, untrimmed.
    ///
    /// The field is the source of truth for what is *displayed* and this is the
    /// source of truth for what was *searched*. The route seeds a history entry
    /// from [`Self::committed_query`], which trims, so this raw form has only
    /// test callers — they read it to pin that the field and the ViewModel stay
    /// in step.
    #[cfg(test)]
    pub fn query(&self) -> &str {
        &self.query
    }

    #[must_use]
    pub fn scope(&self) -> model::SearchScope {
        self.scope
    }

    /// The query to record when the user commits, or `None` when there is
    /// nothing to record.
    ///
    /// Reading it issues nothing. `query_changed` early-returns on an identical
    /// query, so the debounced search for this exact text has already run or is
    /// already scheduled — Enter is a commit, not a submit.
    #[must_use]
    pub fn committed_query(&self) -> Option<&str> {
        is_query(&self.query).then(|| self.query.trim())
    }

    pub fn state(&self) -> &SearchState {
        &self.state
    }

    // --- Commands ---------------------------------------------------------

    /// Command: the field's text changed.
    ///
    /// Whitespace-only text is not a query: no request goes out and the route
    /// returns to its discovery body. Otherwise the pending state is visible
    /// immediately, before anything awaits.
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

        self.run_query(cx);
    }

    /// Command: run the current query again, for the retry control.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if !is_query(&self.query) {
            return;
        }

        self.run_query(cx);
    }

    /// Command: the user picked a different chip.
    ///
    /// The scope is part of the request, so a change re-issues through the same
    /// 250 ms debounce the query does — the two knobs cannot race, because there
    /// is only ever one task.
    pub fn scope_changed(&mut self, scope: model::SearchScope, cx: &mut Context<Self>) {
        if self.scope == scope {
            return;
        }

        self.scope = scope;

        if !is_query(&self.query) {
            // No query to re-issue. The chip is recorded and the discovery body
            // stays, so the selection is visible before anything is typed.
            cx.notify();
            return;
        }

        self.run_query(cx);
    }

    /// Issue the current query under the current scope, or say why not.
    ///
    /// The one place the honesty rule is applied, so the three commands that
    /// reach it cannot disagree: an unwired chip has no `ymapi::SearchScope` to
    /// pass, so there is nothing to ask and the surface says so instead.
    fn run_query(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.scope.wired() else {
            // Dropping the task cancels a request issued under the previous
            // chip, whose answer would otherwise land under this one.
            self.task = None;
            self.state = SearchState::Provisional;
            cx.notify();
            return;
        };

        self.state = SearchState::Pending;
        cx.notify();
        self.spawn_search(scope, cx);
    }

    fn spawn_search(&mut self, scope: ymapi::SearchScope, cx: &mut Context<Self>) {
        let query = self.query.trim().to_string();
        let backend = self.backend.clone();

        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;

            let result = backend.0(query, scope).await;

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
