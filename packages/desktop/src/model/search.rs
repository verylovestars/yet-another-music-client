use std::rc::Rc;

use ymapi::{ApiError, TrackSummary};

/// What the search surface has to show.
///
/// Five visible outcomes, and they are deliberately distinct: a search that
/// matched nothing is not a failure, one that is still running is neither, and
/// a filter the wrapper cannot answer for is none of the three.
///
/// `Rc` on both payloads so a view can take a cheap snapshot in `render` — a
/// clone per frame of a result list would be an allocation per frame.
#[derive(Debug, Clone)]
pub enum SearchState {
    /// No query. The route shows its own body.
    Idle,
    /// A query is set and no outcome has landed yet. Covers the debounce wait as
    /// well as the request, so it does not blink between keystrokes.
    Pending,
    Results(Rc<[TrackSummary]>),
    /// The search succeeded and matched nothing.
    Empty,
    /// The search did not complete. The `ApiError` is kept rather than reduced
    /// to a string: every failure has the same remedy today, so the UI shows one
    /// message, but a later change can split it without changing this shape.
    /// Stored, and read only by tests today: every failure has the same remedy,
    /// so the surface shows one message. `expect` rather than `allow` so the
    /// lint fires again if a later change starts splitting the message.
    Failed(
        #[cfg_attr(not(test), expect(dead_code, reason = "kept for a future split"))] Rc<ApiError>,
    ),
    /// A chip is selected that the wrapper cannot answer for, so no request was
    /// issued. Not a failure and not an empty result — nothing was asked.
    Provisional,
}

impl SearchState {
    /// Whether the route draws a query body rather than its discovery body.
    ///
    /// "Replaces the route's own body" is what this used to mean and stopped
    /// being true: there is no other body to replace. `views/search.rs` matches
    /// the state exhaustively rather than branching on this, so the predicate's
    /// only callers are the tests that assert the distinction directly.
    #[cfg(test)]
    #[must_use]
    pub fn has_query_body(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    /// The outcome of a completed request: results, or emptiness, or failure.
    pub fn for_result(result: Result<Vec<TrackSummary>, ApiError>) -> Self {
        match result {
            Ok(tracks) if tracks.is_empty() => Self::Empty,
            Ok(tracks) => Self::Results(tracks.into()),
            Err(error) => Self::Failed(Rc::new(error)),
        }
    }
}

/// Whether a typed string is a query at all. Whitespace is not.
#[must_use]
pub fn is_query(text: &str) -> bool {
    !text.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> TrackSummary {
        TrackSummary {
            id: "1".to_string(),
            title: title.to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
        }
    }

    #[test]
    fn only_idle_draws_the_discovery_body() {
        assert!(!SearchState::Idle.has_query_body());
        assert!(SearchState::Pending.has_query_body());
        assert!(SearchState::Empty.has_query_body());
        assert!(SearchState::Results(Rc::from(vec![])).has_query_body());
    }

    /// An empty success is its own state, not a failure and not "no results yet".
    #[test]
    fn an_empty_success_is_not_a_failure() {
        assert!(matches!(
            SearchState::for_result(Ok(Vec::new())),
            SearchState::Empty
        ));
    }

    #[test]
    fn results_are_carried_through() {
        let state = SearchState::for_result(Ok(vec![track("Хмурый")]));

        match state {
            SearchState::Results(tracks) => {
                assert_eq!(tracks.len(), 1);
                assert_eq!(tracks[0].title, "Хмурый");
            }
            other => panic!("expected results, got {other:?}"),
        }
    }

    /// The error survives, so a later change can tell failures apart without
    /// changing this shape.
    #[test]
    fn a_failure_keeps_the_error() {
        let state = SearchState::for_result(Err(ApiError::Service("500".to_string())));

        match state {
            SearchState::Failed(error) => {
                assert!(matches!(&*error, ApiError::Service(status) if status == "500"));
            }
            other => panic!("expected a failure, got {other:?}"),
        }
    }

    #[test]
    fn whitespace_is_not_a_query() {
        assert!(!is_query(""));
        assert!(!is_query("   "));
        assert!(!is_query("\t\n"));
        assert!(is_query("х"));
        assert!(is_query(" Хмурый "));
    }
}
