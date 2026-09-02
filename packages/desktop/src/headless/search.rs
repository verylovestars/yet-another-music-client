use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::time::Duration;
use ymapi::{AccessToken, ApiError, ContextRef};

use crate::model::{self, MoreState, SearchHistoryEntry, SearchHistoryStore, SearchState};
use crate::viewmodel::{
    AppVm, LikesBackend, LikesVm, PlayerVm, SearchBackend, SearchHistoryVm, SearchVm, SessionVm,
};
use crate::views::Search;

use super::support::{account, click_selector, fixture_cover_uri, probe_window, wired_player};

// --- Search ----------------------------------------------------------------

use super::likes::{liked_order, likes_for_search};

/// What a [`recording_backend`] saw: the query, the scope it went out under and
/// the page it asked for. All three, because all three are part of the request
/// and a test that could not see the page could not tell paging from repetition.
pub(super) type SeenRequests = Rc<RefCell<Vec<(String, ymapi::SearchScope, u32)>>>;

/// The page size every fixture answers at, matching what the service reports.
///
/// Fixtures are built against this rather than a literal so the short-page rule
/// is exercised at the boundary the application will actually meet.
const FIXTURE_PER_PAGE: u32 = 20;

/// A backend that records what it was asked for — the query, the scope *and*
/// the page — and answers with whatever the test set. No network: the debounce,
/// the cancellation, the chip, paging and the failure path are all reachable
/// without one.
pub(super) fn recording_backend(
    answer: impl Fn(String) -> Result<Vec<ymapi::TrackSummary>, ymapi::ApiError> + 'static,
) -> (SearchBackend, SeenRequests) {
    paging_backend(move |query, _page| answer(query).map(|tracks| full_page(0, tracks)))
}

/// The same seam, for a test that cares which page was asked for.
///
/// The answer is a whole [`ymapi::SearchPage`], so a test can choose its length
/// — and therefore whether the page is terminal — independently of its contents.
pub(super) fn paging_backend(
    answer: impl Fn(String, u32) -> Result<ymapi::SearchPage, ymapi::ApiError> + 'static,
) -> (SearchBackend, SeenRequests) {
    let seen = Rc::new(RefCell::new(Vec::new()));

    let backend = SearchBackend::new({
        let seen = seen.clone();
        move |query, scope, page| {
            seen.borrow_mut().push((query.clone(), scope, page));
            let result = answer(query, page);
            Box::pin(async move { result })
        }
    });

    (backend, seen)
}

/// The queries a [`recording_backend`] was asked for, without their scopes.
pub(super) fn queries_seen(seen: &SeenRequests) -> Vec<String> {
    seen.borrow()
        .iter()
        .map(|(query, _, _)| query.clone())
        .collect()
}

/// The pages a backend was asked for, in the order they were asked.
pub(super) fn pages_seen(seen: &SeenRequests) -> Vec<u32> {
    seen.borrow().iter().map(|(_, _, page)| *page).collect()
}

/// A page carrying whatever it was given, reported at the service's page size.
///
/// Whether it is terminal is then entirely a function of its length, which is
/// the rule under test.
pub(super) fn full_page(page: u32, tracks: Vec<ymapi::TrackSummary>) -> ymapi::SearchPage {
    ymapi::SearchPage {
        tracks,
        entities: Vec::new(),
        page,
        per_page: FIXTURE_PER_PAGE,
    }
}

/// `count` distinct tracks, tagged with the page they came from so an append
/// can be checked for order and for duplicates rather than only for length.
pub(super) fn page_of(page: u32, count: usize) -> ymapi::SearchPage {
    full_page(
        page,
        (0..count)
            .map(|index| ymapi::TrackSummary {
                id: format!("{page}-{index}"),
                title: format!("Трек {page}-{index}"),
                artists: "Лауд".to_string(),
                cover_uri: Some(fixture_cover_uri("42")),
                duration: Some(Duration::from_secs(84)),
                album_id: None,
                genre: None,
            })
            .collect(),
    )
}

/// The ids on show, in order.
pub(super) fn row_ids(state: &SearchState) -> Vec<String> {
    state.rows().iter().map(|track| track.id.clone()).collect()
}

pub(super) fn found(title: &str) -> Vec<ymapi::TrackSummary> {
    vec![ymapi::TrackSummary {
        id: "42".to_string(),
        title: title.to_string(),
        artists: "Лауд".to_string(),
        cover_uri: Some(fixture_cover_uri("42")),
        duration: Some(Duration::from_secs(84)),
        album_id: None,
        genre: None,
    }]
}

/// A page of album or playlist results.
pub(super) fn entity_page(page: u32, entities: Vec<ymapi::LibraryEntry>) -> ymapi::SearchPage {
    ymapi::SearchPage {
        tracks: Vec::new(),
        entities,
        page,
        per_page: FIXTURE_PER_PAGE,
    }
}

/// An album chip answers cards, and the cards open the albums they stand for.
#[gpui::test]
pub(super) async fn an_album_search_answers_entities_and_not_tracks(cx: &mut TestAppContext) {
    let (backend, seen) = paging_backend(|_, page| {
        Ok(entity_page(
            page,
            vec![ymapi::LibraryEntry {
                context: ContextRef::Album { id: 12_747_464 },
                title: "Пыль".to_string(),
                subtitle: Some("Aigel".to_string()),
                cover_uri: None,
                owned: false,
            }],
        ))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Albums, cx);
            vm.query_changed("aigel".to_string(), cx);
        })
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        seen.borrow().len(),
        1,
        "the album chip issued no request, or issued two"
    );
    assert_eq!(
        seen.borrow()[0].1,
        ymapi::SearchScope::Albums,
        "the request did not carry the album scope"
    );

    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "an album search did not reach the results state"
        );
        assert_eq!(vm.state().entities().len(), 1);
        assert!(
            vm.state().rows().is_empty(),
            "an album scope answered track rows"
        );
        assert_eq!(
            vm.state().entities()[0].context,
            ContextRef::Album { id: 12_747_464 }
        );
    });
}

/// An empty album search is empty, and is neither a failure nor the
/// not-implemented body an unwired chip draws.
#[gpui::test]
pub(super) async fn an_empty_album_search_is_empty_and_not_provisional(cx: &mut TestAppContext) {
    let (backend, _seen) = paging_backend(|_, page| Ok(entity_page(page, Vec::new())));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Albums, cx);
            vm.query_changed("нетничего".to_string(), cx);
        })
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Empty),
            "an empty album search landed in {:?}",
            vm.state()
        );
    });
}

/// The chip row's honesty rule, restated for the two chips that are still
/// unwired: the wrapper widened, and exactly the scopes it can now answer became
/// answerable.
#[gpui::test]
pub(super) async fn exactly_the_answerable_chips_are_wired(_cx: &mut TestAppContext) {
    for scope in [
        model::SearchScope::All,
        model::SearchScope::Tracks,
        model::SearchScope::Albums,
        model::SearchScope::Playlists,
    ] {
        assert!(
            scope.wired().is_some(),
            "{scope:?} stopped being answerable"
        );
    }

    for scope in [model::SearchScope::Artists, model::SearchScope::Podcasts] {
        assert!(
            scope.wired().is_none(),
            "{scope:?} became wired without the wrapper answering it"
        );
    }

    // Every chip is still present and none is disabled or hidden.
    assert_eq!(model::SearchScope::ALL.len(), 6);
}

/// Whitespace is not a query: nothing is spawned, so nothing can be issued.
#[gpui::test]
pub(super) async fn a_whitespace_query_issues_no_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("   ".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(!vm.has_task(), "a whitespace query spawned work");
        assert!(matches!(vm.state(), SearchState::Idle));
    });
    assert!(
        seen.borrow().is_empty(),
        "a request went out for whitespace"
    );
}

/// A burst of keystrokes inside the debounce window issues one request, for the
/// query as it stood after the last one.
#[gpui::test]
pub(super) async fn typing_debounces_into_a_single_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    for query in ["х", "хм", "хму", "хмур"] {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed(query.to_string(), cx)));
        // Well inside the 250 ms debounce.
        cx.executor().advance_clock(Duration::from_millis(40));
    }

    // Nothing yet: every timer but the last was cancelled by being replaced.
    assert!(seen.borrow().is_empty(), "a request went out mid-burst");
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Pending),
            "the pending state does not cover the debounce wait"
        );
    });

    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        queries_seen(&seen),
        vec!["хмур".to_string()],
        "the burst did not collapse into one request for the final query"
    );
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Results { .. }));
    });
}

/// A request made obsolete by more typing cannot land, whichever order the two
/// would have completed in. The single task field is the whole mechanism.
#[gpui::test]
pub(super) async fn a_superseded_search_result_never_renders(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|query| {
        if query == "хмурый" {
            Ok(found("Хмурый"))
        } else {
            Ok(Vec::new())
        }
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("х".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(50));

    // Supersede it before its timer fires.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        queries_seen(&seen),
        vec!["хмурый".to_string()],
        "the superseded query was still issued"
    );
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "the superseded empty answer overwrote the newer query's results"
        );
    });
}

/// A failure is a state. Nothing unwraps, and the rest of the app is untouched.
#[gpui::test]
pub(super) async fn a_failed_search_is_a_state_not_a_panic(cx: &mut TestAppContext) {
    let (backend, _) = recording_backend(|_| Err(ymapi::ApiError::Service("503".to_string())));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Failed(_)));
    });

    // And the retry control re-runs the same query.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry(cx)));
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Pending));
    });
}

/// Emptying the query — by deletion or by Escape, which travels the same
/// `Change` path — returns the route to its own discovery body and issues
/// nothing. There is no other route's content to come back to any more.
#[gpui::test]
pub(super) async fn clearing_the_query_returns_the_route_to_its_idle_body(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.state().has_query_body(), "the query body did not appear");
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed(String::new(), cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            !vm.state().has_query_body(),
            "clearing the query left a query body up instead of the discovery body"
        );
        assert_eq!(vm.query(), "");
    });
    assert_eq!(
        seen.borrow().len(),
        1,
        "clearing the query issued a request of its own"
    );
}

/// The query changes only through the command, and the command notifies, so a
/// view reading the state in `render` repaints.
#[gpui::test]
pub(super) async fn a_query_change_repaints_the_reading_view(cx: &mut TestAppContext) {
    let (backend, _) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).state().has_query_body();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("х".to_string(), cx)));
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "the query command did not repaint a view reading the state"
    );
}

/// A commit is not a submit: `committed_query` says what to record and issues
/// nothing, so Enter cannot cost a second request.
#[gpui::test]
pub(super) async fn a_commit_names_the_trimmed_query_or_nothing(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Кино")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    vm.read_with(cx, |vm, _| assert_eq!(vm.committed_query(), None));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("   ".to_string(), cx)));
    vm.read_with(cx, |vm, _| assert_eq!(vm.committed_query(), None));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("  кино  ".to_string(), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.committed_query(), Some("кино"));
    });

    // Reading it did not issue anything of its own; only the debounce did.
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(queries_seen(&seen), vec!["кино".to_string()]);
}

/// Enter records history and issues no second request: the debounced search for
/// that exact text has already run.
#[gpui::test]
pub(super) async fn pressing_enter_records_history_without_searching_again(
    cx: &mut TestAppContext,
) {
    let (backend, seen) = recording_backend(|_| Ok(found("Кино")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));
    let history = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::nowhere())));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    let committed = vm.read_with(cx, |vm, _| {
        vm.committed_query().map(str::to_string).expect("a query")
    });
    cx.update(|cx| {
        history.update(cx, |history, cx| {
            history.record(SearchHistoryEntry::Query { text: committed }, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        queries_seen(&seen),
        vec!["кино".to_string()],
        "Enter searched again"
    );
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "the commit disturbed the results"
        );
    });
    history.read_with(cx, |history, _| {
        assert_eq!(history.history().entries().len(), 1);
    });
}

/// The chip is part of the request, so changing it re-issues through the same
/// 250 ms debounce rather than a path of its own.
#[gpui::test]
pub(super) async fn a_scope_change_re_issues_through_the_same_debounce(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(seen.borrow().len(), 1);

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Tracks, cx)
        })
    });
    // Well inside the debounce: the chip does not skip the wait.
    cx.executor().advance_clock(Duration::from_millis(40));
    assert_eq!(
        seen.borrow().len(),
        1,
        "the chip issued before the debounce"
    );
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Pending));
    });

    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        &*seen.borrow(),
        &[
            // Both at page 0: a chip change is a new search, not an
            // extension of the old one.
            ("хмурый".to_string(), ymapi::SearchScope::All, 0),
            ("хмурый".to_string(), ymapi::SearchScope::Tracks, 0),
        ],
        "the chip did not reach the request exactly once"
    );
}

/// A chip the wrapper cannot answer for asks nothing. Not disabled, not hidden —
/// selectable, and honest about what it produced.
#[gpui::test]
pub(super) async fn an_unwired_chip_issues_no_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    let before = seen.borrow().len();

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Podcasts, cx)
        })
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Provisional));
        assert!(!vm.has_task(), "an unwired chip left work in flight");
        assert_eq!(vm.scope(), model::SearchScope::Podcasts, "the chip is lit");
    });
    assert_eq!(
        seen.borrow().len(),
        before,
        "an unwired chip issued a request"
    );
}

// --- Search history --------------------------------------------------------

/// Two commits in a row leave one write in flight, not two: reassigning the save
/// task cancels the previous one, which is correct for a whole-file save because
/// the later write carries the earlier one's list.
#[gpui::test]
pub(super) async fn two_records_leave_one_save_in_flight(cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join(format!("music-history-vm-saves-{}", std::process::id()));
    std::fs::remove_file(&path).ok();

    let vm = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::at(&path))));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
            vm.record(
                SearchHistoryEntry::Query {
                    text: "сплин".to_string(),
                },
                cx,
            );
        })
    });
    cx.run_until_parked();

    // The surviving write carries both entries, so cancelling the first lost
    // nothing.
    let written = SearchHistoryStore::at(&path).load();
    assert_eq!(written.entries().len(), 2);

    std::fs::remove_file(&path).ok();
}

/// `"Очистить"` rewrites the file. A clear that survives only until the next
/// launch is not a clear.
#[gpui::test]
pub(super) async fn clearing_the_history_rewrites_the_file(cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join(format!("music-history-vm-clear-{}", std::process::id()));
    std::fs::remove_file(&path).ok();

    let vm = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::at(&path))));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
        })
    });
    cx.run_until_parked();
    assert_eq!(SearchHistoryStore::at(&path).load().entries().len(), 1);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));
    cx.run_until_parked();

    assert!(
        SearchHistoryStore::at(&path).load().entries().is_empty(),
        "the clear left the entries in the file"
    );

    std::fs::remove_file(&path).ok();
}

/// A store with nowhere to write still moves the visible list, so a platform
/// that names no configuration directory loses persistence and nothing else.
#[gpui::test]
pub(super) async fn a_store_with_nowhere_to_write_still_moves_the_list(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::nowhere())));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
        })
    });
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.history().entries().len(), 1);
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.remove(0, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.history().entries().is_empty());
    });
}

// --- The Search route ------------------------------------------------------

/// Activating a history query row writes the text into the field and lets the
/// ordinary `Change` path run the search. One code path for "the query became
/// X", whatever caused it — there is no second search command for history.
#[gpui::test]
pub(super) async fn activating_a_query_row_runs_the_ordinary_change_path(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, seen) = recording_backend(|_| Ok(found("Кино")));

    // `InputState` reads the library's theme, which is a global its own `init`
    // installs.
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });

    let (vm, history, input) = cx.update(|_, cx| {
        let search = search.read(cx);
        (
            search.vm().clone(),
            search.history().clone(),
            search.input().clone(),
        )
    });

    cx.update(|_, cx| {
        history.update(cx, |history, cx| {
            history.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
        });
    });
    cx.run_until_parked();
    assert!(
        seen.borrow().is_empty(),
        "recording history issued a search"
    );

    let activate = cx
        .update(|_, cx| search.read(cx).history_activation_at(0, cx))
        .expect("the row that was just recorded");
    cx.update(|window, cx| activate(&gpui::ClickEvent::default(), window, cx));
    cx.run_until_parked();

    input.read_with(cx, |input, _| {
        assert_eq!(
            input.value(),
            "кино",
            "the row did not write into the field"
        );
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.query(),
            "кино",
            "the change path did not reach the query"
        );
        assert!(
            matches!(vm.state(), SearchState::Pending),
            "the ordinary debounced search was not scheduled"
        );
    });

    // And it is the ordinary debounced request, not an immediate one.
    assert!(seen.borrow().is_empty(), "the row skipped the debounce");
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(queries_seen(&seen), vec!["кино".to_string()]);
}

/// Each unwired chip puts the route in the provisional state and names *itself*
/// in the detail, rather than apologising in general.
#[gpui::test]
pub(super) async fn each_unwired_chip_names_itself_in_the_provisional_body(
    cx: &mut TestAppContext,
) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    let before = seen.borrow().len();

    let unwired = [model::SearchScope::Artists, model::SearchScope::Podcasts];

    let mut details = Vec::with_capacity(unwired.len());

    for scope in unwired {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.scope_changed(scope, cx)));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();

        vm.read_with(cx, |vm, _| {
            assert!(
                matches!(vm.state(), SearchState::Provisional),
                "{} did not reach the provisional body",
                scope.label()
            );
        });

        let detail = crate::views::provisional_detail(scope);
        assert!(
            detail.contains(scope.label()),
            "{detail:?} does not name {:?}",
            scope.label()
        );
        details.push(detail);
    }

    details.sort();
    details.dedup();
    assert_eq!(details.len(), unwired.len(), "two chips share a detail");
    assert_eq!(
        seen.borrow().len(),
        before,
        "an unwired chip issued a request"
    );
}

/// The property root ownership exists for: `AppLayout` builds the Search view
/// once, so navigating away and back finds the query, the chip and the results
/// where they were. A lazily built view dropped on leave would discard them.
#[gpui::test]
pub(super) async fn the_query_the_chip_and_the_results_survive_navigation(cx: &mut TestAppContext) {
    use crate::model::Route;

    let (player, _engine, _backend) = wired_player(cx);
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    // Held the way `AppLayout` holds it: built once, for the life of the shell.
    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });

    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Tracks, cx);
            vm.query_changed("хмурый".to_string(), cx);
        })
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    let issued = seen.borrow().len();
    assert_eq!(issued, 1);

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Home, cx)));
    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.query(), "хмурый", "the query did not survive");
        assert_eq!(
            vm.scope(),
            model::SearchScope::Tracks,
            "the chip did not survive"
        );
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "the results did not survive"
        );
    });
    assert_eq!(
        seen.borrow().len(),
        issued,
        "returning to the route issued a request of its own"
    );
}

// --- Paging ----------------------------------------------------------------

/// How long a [`delayed_backend`] holds an answer for.
///
/// Long enough that a test can supersede a request mid-flight and short enough
/// that advancing the clock past it is one line. The wall clock never runs: the
/// headless executor's timer is driven by `advance_clock`.
const SLOW: Duration = Duration::from_secs(10);

/// A backend that holds each answer for a delay the caller chooses per page.
///
/// The seam a cancellation test needs: a request can be left in flight while the
/// test issues the one that supersedes it. The executor comes from the test
/// rather than from a context inside the closure, which is what lets an answer
/// be held without blocking anything.
///
/// The delay is **per page** rather than fixed, and that is load-bearing. A
/// cancellation test has to arrange for the superseded answer to come due
/// *after* the answer that replaced it, or it proves nothing: a stale page that
/// lands while the new query is still `Pending` is discarded by
/// `SearchState::extended`'s no-rows guard whether the task was cancelled or
/// not, and the test would pass against a ViewModel that had never cancelled
/// anything.
pub(super) fn delayed_backend(
    executor: gpui::BackgroundExecutor,
    delay: impl Fn(u32) -> Duration + 'static,
    answer: impl Fn(String, u32) -> Result<ymapi::SearchPage, ymapi::ApiError> + 'static,
) -> (SearchBackend, SeenRequests) {
    let seen = Rc::new(RefCell::new(Vec::new()));

    let backend = SearchBackend::new({
        let seen = seen.clone();
        move |query, scope, page| {
            seen.borrow_mut().push((query.clone(), scope, page));
            let result = answer(query, page);
            let held = delay(page);
            let executor = executor.clone();

            Box::pin(async move {
                executor.timer(held).await;
                result
            })
        }
    });

    (backend, seen)
}

/// A delay that outlasts a whole new query, so a page held under it comes due
/// only after the query that superseded it has already drawn its results.
///
/// **This asymmetry is the test, not a detail of it.** The first version of the
/// cancellation tests below held every answer for the same `SLOW`, which put the
/// abandoned page in the queue *ahead* of the query that replaced it: it came
/// due while the new query was still `Pending`, where `SearchState::extended`'s
/// no-rows guard discards it whether or not the task was ever cancelled. Those
/// tests passed against a deliberately broken ViewModel that spawned the page
/// into a second field and cancelled nothing. Holding the page until after the
/// new results are on screen is the only arrangement in which the assertion can
/// fail — and it does fail, against that broken version.
pub(super) fn outlasts_a_new_query(page: u32) -> Duration {
    if page == 0 { SLOW } else { SLOW * 4 }
}

/// A page whose ids name the query that produced it, so a test can tell one
/// query's rows from another's rather than only counting them.
pub(super) fn tagged_page(query: &str, page: u32, count: usize) -> ymapi::SearchPage {
    full_page(
        page,
        (0..count)
            .map(|index| ymapi::TrackSummary {
                id: format!("{query}-{page}-{index}"),
                title: format!("Трек {index}"),
                artists: "Лауд".to_string(),
                cover_uri: Some(fixture_cover_uri("42")),
                duration: Some(Duration::from_secs(84)),
                album_id: None,
                genre: None,
            })
            .collect(),
    )
}

/// Let a debounced search complete against an immediate backend.
pub(super) fn settle(cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
}

/// The next page is fetched and appended, in order and without duplicates.
///
/// The defect this change closes: `YMApi::search` never called `.page(..)`, so
/// the application could only ever see the first twenty tracks of a result set
/// that the service measured at forty thousand.
#[gpui::test]
pub(super) async fn paging_appends_the_next_page_in_order(cx: &mut TestAppContext) {
    let (backend, seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 20);
        assert!(
            matches!(vm.state().more(), Some(MoreState::Available)),
            "a full first page reported no second one"
        );
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        let ids = row_ids(vm.state());
        assert_eq!(ids.len(), 40, "the second page was not appended");

        // In order, page 0 then page 1, and no id twice.
        assert_eq!(ids[0], "0-0");
        assert_eq!(ids[19], "0-19");
        assert_eq!(ids[20], "1-0");
        assert_eq!(ids[39], "1-19");

        let unique: std::collections::BTreeSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "a track was appended twice");
    });

    assert_eq!(
        pages_seen(&seen),
        vec![0, 1],
        "the backend was not asked for pages 0 and 1 exactly once each"
    );
}

/// **A superseded page never appends.** A page in flight when the query changes
/// is cancelled, so a late answer cannot land on a different query's results.
///
/// The mechanism is structural and there is nothing here to check it with: the
/// page request goes into the same `task` field `run_query` assigns, assigning
/// that field drops the previous task, and dropping a GPUI task cancels it. This
/// test passes with no sequence number and no generation counter anywhere in the
/// source — and fails if the page task is moved into a second field, because
/// then nothing drops it and the answer lands.
///
/// That last claim was checked rather than assumed, and checking it found a bug
/// in *this test* rather than in the code: see [`outlasts_a_new_query`] for why
/// the abandoned page has to be held until after the new query has drawn, and
/// why a uniform delay proved nothing at all.
#[gpui::test]
pub(super) async fn a_superseded_page_never_appends(cx: &mut TestAppContext) {
    let (backend, seen) = delayed_backend(cx.executor(), outlasts_a_new_query, |query, page| {
        Ok(tagged_page(&query, page, 20))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    // Page 1 goes out and is left in flight, held past the whole of the next
    // query — so if it were not cancelled it would land *onto* that query's
    // results rather than harmlessly onto a `Pending` screen.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();
    assert_eq!(pages_seen(&seen), vec![0, 1], "page 1 never went out");

    // A different query, while it is still unanswered.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("любовь".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        let ids = row_ids(vm.state());
        assert_eq!(ids.len(), 20);
        assert!(
            ids.iter().all(|id| id.starts_with("любовь-")),
            "the new query's own results did not arrive: {ids:?}"
        );
    });

    // Now past the point the abandoned page would have come due.
    cx.executor().advance_clock(SLOW * 4);
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        let ids = row_ids(vm.state());
        assert_eq!(ids.len(), 20, "the superseded page was appended anyway");
        assert!(
            !ids.iter().any(|id| id.starts_with("кино-")),
            "a page for the abandoned query landed on the new one's results"
        );
    });
}

/// The same guarantee across a chip change, which reaches `run_query` by the
/// same path a query change does. Neither knob can race the other, because
/// there is only ever one task.
#[gpui::test]
pub(super) async fn a_superseded_page_never_appends_across_a_scope_change(cx: &mut TestAppContext) {
    let (backend, seen) = delayed_backend(cx.executor(), outlasts_a_new_query, |query, page| {
        Ok(tagged_page(&query, page, 20))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();
    assert_eq!(pages_seen(&seen), vec![0, 1]);

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Tracks, cx);
        })
    });
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    // The new chip's own results are up. Now past the point the abandoned page
    // would have come due, had anything been left to deliver it.
    cx.executor().advance_clock(SLOW * 4);
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.state().rows().len(),
            20,
            "the page issued under the old chip landed under the new one"
        );
    });

    // Page 0 under `All`, page 1 under `All`, then page 0 again under `Треки` —
    // a chip change is a new search, not a continuation.
    assert_eq!(
        seen.borrow()
            .iter()
            .map(|(_, scope, page)| (*scope, *page))
            .collect::<Vec<_>>(),
        vec![
            (ymapi::SearchScope::All, 0),
            (ymapi::SearchScope::All, 1),
            (ymapi::SearchScope::Tracks, 0),
        ]
    );
}

/// **A short page is the last page**, and nothing is ever issued after one.
///
/// The rule is stated on `per_page` and hardcodes no page number, so it holds
/// wherever the result set ends and wherever the service decides to stop.
#[gpui::test]
pub(super) async fn a_short_page_ends_the_paging(cx: &mut TestAppContext) {
    let (backend, seen) =
        paging_backend(|_, page| Ok(page_of(page, if page == 0 { 20 } else { 6 })));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 26);
        assert!(matches!(vm.state().more(), Some(MoreState::Exhausted)));
    });

    // The second trigger issues nothing at all: `extend` is a no-op from
    // `Exhausted`, so a user parked at the end costs no requests however long
    // they sit there.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    assert_eq!(
        pages_seen(&seen),
        vec![0, 1],
        "a request went out after the terminal page"
    );
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 26, "the no-op moved the rows");
        assert!(
            matches!(vm.state().more(), Some(MoreState::Exhausted)),
            "the end re-opened itself"
        );
    });
}

/// An empty page is terminal too — and it is *not* `Empty`, which means the
/// query itself matched nothing. This is the shape the service produces for a
/// query that has run out, and the rows already fetched must survive it.
#[gpui::test]
pub(super) async fn an_empty_page_is_terminal_without_becoming_empty(cx: &mut TestAppContext) {
    let (backend, seen) =
        paging_backend(|_, page| Ok(page_of(page, if page == 0 { 20 } else { 0 })));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 20, "an empty page erased the rows");
        assert!(matches!(vm.state().more(), Some(MoreState::Exhausted)));
        assert!(
            !matches!(vm.state(), SearchState::Empty),
            "a query that ran out was reported as one that matched nothing"
        );
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();
    assert_eq!(pages_seen(&seen), vec![0, 1]);
}

/// **A failed page 2 does not destroy page 1.** The rows stay, the failure is a
/// flag on the results rather than the whole-screen failure state, and the retry
/// asks for the same page again.
#[gpui::test]
pub(super) async fn a_failed_page_keeps_the_rows_and_retries_the_same_page(
    cx: &mut TestAppContext,
) {
    // Flipped by the test once the failure has been observed, so the retry meets
    // a backend that answers.
    let healthy = Rc::new(std::cell::Cell::new(false));

    let (backend, seen) = paging_backend({
        let healthy = healthy.clone();
        move |_, page| {
            if page == 0 || healthy.get() {
                Ok(page_of(page, 20))
            } else {
                Err(ymapi::ApiError::Service("503".to_string()))
            }
        }
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.state().rows().len(),
            20,
            "a failed page 2 destroyed page 1"
        );
        assert!(matches!(vm.state().more(), Some(MoreState::Failed(_))));
        assert!(
            !matches!(vm.state(), SearchState::Failed(_)),
            "an extension failure became the whole-screen failure body"
        );
    });

    healthy.set(true);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry_extension(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 40, "the retry did not append");
        assert!(matches!(vm.state().more(), Some(MoreState::Available)));
    });

    // The *same* page, not the next one: a failure left `page` where it was.
    assert_eq!(
        pages_seen(&seen),
        vec![0, 1, 1],
        "the retry skipped the page that failed"
    );
}

/// **Reaching the true end is an ordinary terminal state, not a failure.**
///
/// The case the short-page rule cannot see, and the one paging most has to get
/// right. A query with more matches than the service will surface returns a
/// *full* page at `LAST_SEARCH_PAGE`, so length alone says there is more — and
/// the page after it is the one the service answers `400` to. Before the cap was
/// a stated condition, the user who scrolled to the end of a popular query was
/// shown a failure and a `"Повторить"` control that could never succeed.
///
/// The backend here refuses any page past the cap exactly as the service does,
/// and the assertion is that it is **never asked**: the guard has to stop the
/// request rather than recover from its answer.
#[gpui::test]
pub(super) async fn the_last_reachable_page_is_terminal_and_the_next_is_never_asked(
    cx: &mut TestAppContext,
) {
    let (backend, seen) = paging_backend(|_, page| {
        assert!(
            page <= ymapi::LAST_SEARCH_PAGE,
            "page {page} was requested; the service answers 400 for anything \
             past {}",
            ymapi::LAST_SEARCH_PAGE
        );

        // Every page full, which is what a result set larger than the reachable
        // depth returns — so nothing here is terminal by length.
        Ok(page_of(page, 20))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    // Scroll to the end, one page at a time. `extend` is a no-op once the state
    // is terminal, so this loop cannot run past it however many times it turns.
    for _ in 0..=ymapi::LAST_SEARCH_PAGE {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
        cx.run_until_parked();
    }

    let pages = pages_seen(&seen);
    assert_eq!(
        pages.len() as u32,
        ymapi::LAST_SEARCH_PAGE + 1,
        "pages 0..={} should each have been asked for exactly once",
        ymapi::LAST_SEARCH_PAGE
    );
    assert_eq!(pages.last(), Some(&ymapi::LAST_SEARCH_PAGE));
    assert!(
        !pages.contains(&(ymapi::LAST_SEARCH_PAGE + 1)),
        "the page the service refuses was requested"
    );

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.state().rows().len() as u32,
            (ymapi::LAST_SEARCH_PAGE + 1) * 20,
            "the full reachable depth was not fetched"
        );
        assert!(
            matches!(vm.state().more(), Some(MoreState::Exhausted)),
            "reaching the end left the list somewhere other than exhausted"
        );

        // The two states this must never be. `Failed` is what shipped before
        // the cap was stated, and it came with a retry that could not work.
        assert!(
            !matches!(vm.state().more(), Some(MoreState::Failed(_))),
            "reaching the end reported a failure"
        );
        assert!(
            !matches!(vm.state().more(), Some(MoreState::Loading)),
            "reaching the end left a loading footer up forever"
        );
    });

    // Parked at the end: further triggers cost nothing at all.
    for _ in 0..5 {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
        cx.run_until_parked();
    }
    assert_eq!(
        pages_seen(&seen).len(),
        pages.len(),
        "a user sitting at the end kept issuing requests"
    );
}

/// A burst of triggers costs one request. The scroll trigger fires on every
/// frame that comes within a viewport of the end, so the guard rather than the
/// caller is what keeps that from being a request per frame.
#[gpui::test]
pub(super) async fn a_burst_of_triggers_costs_one_request(cx: &mut TestAppContext) {
    let (backend, seen) = delayed_backend(cx.executor(), |_| SLOW, |_, page| Ok(page_of(page, 20)));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    for _ in 0..5 {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    }
    // The page is still in flight, so every trigger after the first met
    // `MoreState::Loading` and returned.
    cx.run_until_parked();

    assert_eq!(
        pages_seen(&seen),
        vec![0, 1],
        "five triggers issued more than one page request"
    );

    cx.executor().advance_clock(SLOW);
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert_eq!(vm.state().rows().len(), 40));
}

/// The per-frame row count stays bounded as the pages accumulate.
///
/// This is the only check that catches windowing silently regressing to a full
/// build, and it is the reason the list is windowed at all: at the service's
/// reachable ceiling of 2000 rows an un-windowed list would build 18,000 layout
/// nodes — 1.46× the count that measured 830.70 ms per frame on Collection.
#[gpui::test]
pub(super) async fn the_results_list_builds_a_bounded_number_of_rows(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    let at_20 = search.read_with(cx, |view, _| view.built_rows());
    assert!(
        at_20 > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );

    let mut measured = Vec::new();
    for target in [10usize, 20] {
        while vm.read_with(cx, |vm, _| vm.state().rows().len()) < target * 20 {
            cx.update(|_, cx| vm.update(cx, |vm, cx| vm.extend(cx)));
            cx.run_until_parked();
        }
        measured.push(search.read_with(cx, |view, _| view.built_rows()));
    }

    let (at_200, at_400) = (measured[0], measured[1]);
    assert!(
        at_400 < 60,
        "the list built {at_400} rows for a viewport that can show about a \
         dozen — the window bound is gone"
    );
    assert_eq!(
        at_200, at_400,
        "the loaded rows went from 200 to 400 and the per-frame row count went \
         from {at_200} to {at_400} — the cost is a function of the data rather \
         than of the viewport"
    );
}

/// Exactly one scroller per state, and the results state's is the list's.
///
/// The nested-scroll rule is real and unenforceable by the type system: GPUI's
/// scroll listener is bubble-phase with no `stop_propagation`, so a
/// self-scrolling list inside a scrolling ancestor applies one wheel event's
/// delta twice. What *is* checkable is that the results body goes through the
/// framing form, which takes no handle and therefore installs no scrolling —
/// the absence of the handle is the mode, so there is no second flag that could
/// disagree with this.
#[gpui::test]
pub(super) async fn the_results_body_installs_no_scroll_container_of_its_own(
    cx: &mut TestAppContext,
) {
    use crate::views::{BodyForm, body_form};

    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    // Idle: the scrolling column, which is the form that *does* scroll.
    vm.read_with(cx, |vm, _| {
        assert_eq!(body_form(vm.state()), BodyForm::Column);
    });
    assert!(
        ui::PageContent::new("search-body", &gpui::ScrollHandle::new()).scrolls_itself(),
        "the column form stopped scrolling, so the five design-length states \
         have no scroller at all"
    );

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            body_form(vm.state()),
            BodyForm::Framed,
            "the results state kept the scrolling column, so the windowed list \
             is nested inside a scroller and one notch moves two"
        );
    });
    assert!(
        !ui::PageContent::framed("search-body", &gpui::ScrollHandle::new()).scrolls_itself(),
        "the framing form grew a scroller of its own"
    );
}

/// A new query starts at the top of the new list.
///
/// The offset survives a body-form swap by design — it lives on the view, not in
/// element state — so without an explicit reset a user four hundred rows into
/// one query would land past the end of a twenty-row one.
#[gpui::test]
pub(super) async fn a_new_query_returns_the_body_to_the_top(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let input = cx.update(|_, cx| search.read(cx).input().clone());

    // Typed, so the reset travels the same `Change` path a real keystroke does.
    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_value("кино", window, cx));
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    cx.update(|_, cx| {
        search
            .read(cx)
            .scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-4000.)));
    });
    assert_ne!(
        search.read_with(cx, |view, _| view.scroll_offset_for_test()),
        gpui::Point::default()
    );

    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_value("любовь", window, cx));
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        search.read_with(cx, |view, _| view.scroll_offset_for_test()),
        gpui::Point::default(),
        "a new query kept the old query's scroll offset"
    );
}

/// Activating a search result's heart likes the track and does **not** start
/// it.
///
/// The same property `the_like_control_does_not_activate_the_row` pins inside
/// the widget, checked here through the route that supplies both handlers: the
/// heart is a sibling of the activate target rather than a child of it, so one
/// activation can only ever reach one of them. Search is where this matters
/// most, because unlike Collection the row's activation *plays* — a heart that
/// leaked through would start music the user did not ask for.
#[gpui::test]
pub(super) async fn liking_a_search_result_does_not_start_the_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    let likes_backend = likes_for_search(cx);

    // Authenticated, because that is the only session the heart is a control
    // in: an anonymous one has no library to put anything in, so the row is
    // built with no handler at all.
    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (search, cx) = cx.add_window_view({
        let player = player.clone();
        move |window, cx| {
            Search::with_parts(
                cx.new(|_| AppVm::new()),
                player,
                backend,
                SearchHistoryStore::nowhere(),
                window,
                cx,
            )
        }
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    // The heart of the row the route really built, clicked where it was
    // painted. A row built without `on_trailing_click` draws the same glyph
    // with nothing behind it, and that is exactly what this has to catch.
    click_selector(cx, "search-42-trailing");

    // Not vacuous: the handler really did fire, and the like really was asked
    // for. A test that only asserted the absence of playback would pass just as
    // well against a heart wired to nothing.
    assert_eq!(
        likes_backend.mutations(),
        vec![("42".to_string(), true)],
        "the heart did not ask for the like"
    );
    player.read_with(cx, |player, _| {
        assert!(
            player.track().is_none(),
            "liking a search result started playing it"
        );
    });
}

/// A likes backend whose id fetch always fails.
///
/// The only way to reach `TrackIdSet::Failed` through the real load path:
/// `FakeLikes` answers every fetch, and a state set by hand would not prove the
/// view reads the state the load path actually produced.
pub(super) struct FailingLikes;

impl LikesBackend for FailingLikes {
    fn liked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, ApiError>>>> {
        Box::pin(async { Err(ApiError::Service("refused".to_string())) })
    }

    fn set_liked(
        &self,
        _token: AccessToken,
        _track_id: String,
        _liked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), ApiError>>>> {
        Box::pin(async { Err(ApiError::Service("refused".to_string())) })
    }

    fn disliked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, ApiError>>>> {
        Box::pin(async { Err(ApiError::Service("refused".to_string())) })
    }

    fn set_disliked(
        &self,
        _token: AccessToken,
        _track_id: String,
        _disliked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), ApiError>>>> {
        Box::pin(async { Err(ApiError::Service("refused".to_string())) })
    }
}

/// Install a liked set whose fetch fails, leaving whatever session global is
/// already in place alone — the same division of labour [`likes_for_search`]
/// makes, and for the same reason.
pub(super) fn failing_likes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let likes = cx.new(|_| LikesVm::new(Rc::new(FailingLikes)));
        LikesVm::set_global(likes, cx);
    });
}

/// A search route with one result on screen, and the handle its rows are found
/// through.
///
/// Shared by the absence tests below, which differ only in the session and the
/// liked set they set up first.
/// Takes the player rather than building one, because the globals the route
/// reads have to be installed in order: `wired_player` installs the session,
/// the caller then installs the liked set and settles the session, and only
/// then may the window be opened — a `Search` that rendered before the likes
/// global existed would panic on the first row.
pub(super) fn search_with_one_result(
    cx: &mut TestAppContext,
    player: Entity<PlayerVm>,
) -> &mut VisualTestContext {
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    cx
}

/// An anonymous session gets no heart in search results — no heart at all, not
/// a heart without a handler.
///
/// Driven through the *rendered* row rather than through the builder, because
/// the defect this pins was invisible to a builder assertion: withholding the
/// callback removed the cursor and left the glyph, since `TrackRow` used to
/// paint its trailing control unconditionally. `TrackRow` paints a
/// `debug_selector` on that control, so the absence the guest-mode rule
/// requires — "absent from the layout … not a greyed-out heart, not an inert
/// heart" — is exactly the selector finding no bounds.
///
/// Not vacuous: the same selector is looked for again once the session is
/// authenticated and the set has loaded, and it must be found. A misspelled
/// selector or a route that drew no rows at all would fail that half.
#[gpui::test]
pub(super) async fn an_anonymous_search_result_draws_no_like_control(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["42"]);

    let cx = search_with_one_result(cx, player);

    assert!(
        cx.debug_bounds("search-42-trailing").is_none(),
        "an anonymous session was drawn a like control in search results"
    );

    // The other half of the same rule: signing in brings it back with no
    // restart and no re-navigation.
    let session = cx.update(|_, cx| SessionVm::global(cx));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("search-42-trailing").is_some(),
        "signing in did not bring the like control back, so the anonymous \
         assertion above proves nothing"
    );
}

/// A liked set that failed to load draws no heart in search results.
///
/// The defect this pins is a heart that is clickable and permanently dead:
/// `LikesVm::toggle` is a silent no-op against a set that is not `Loaded`, and
/// both `ensure_likes_loaded` guards return early once the set has `Failed`, so
/// one failed fetch used to leave every row for the rest of the session with a
/// pointer cursor, a hover ramp and a click that went nowhere. Absence is the
/// fix: a control that cannot act is not drawn.
#[gpui::test]
pub(super) async fn a_failed_liked_set_draws_no_like_control_in_search(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    failing_likes(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let cx = search_with_one_result(cx, player);

    // The route's own `ensure_likes_loaded` issued the fetch, and it failed.
    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().has_failed(),
            "the liked set did not reach its failed state, so this test is not \
             about a failed set"
        );
    });

    assert!(
        cx.debug_bounds("search-42-trailing").is_none(),
        "a failed liked set still drew a like control, which no click can act on"
    );
}

/// The same rule while the set is still on its way: a heart drawn over a
/// `Loading` set would swallow every click until the answer arrived.
#[gpui::test]
pub(super) async fn a_loading_liked_set_draws_no_like_control_in_search(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["42"]);
    // Long enough that the fetch is genuinely in flight while the rows are
    // drawn, rather than a task that never started.
    likes_backend.delay.set(Some(Duration::from_secs(5)));

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let cx = search_with_one_result(cx, player);

    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().is_loading(),
            "the liked set is not in flight, so this test is not about loading"
        );
    });
    assert!(
        cx.debug_bounds("search-42-trailing").is_none(),
        "a like control was drawn over a set that had not arrived"
    );

    // And it appears once the answer lands, in the same session and with no
    // re-navigation.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("search-42-trailing").is_some(),
        "the like control did not appear once the liked set loaded"
    );
}

/// A like made from search is a like everywhere.
///
/// Asserted on the shared set rather than on a rendered Collection row, and
/// deliberately: splicing a new row into an open list is out of scope, so what
/// is checkable — and what actually matters — is that the one answer to "is
/// this track liked" now says yes. Every surface reads that same set, so a
/// second copy of the truth is what this forbids.
///
/// It also pins the load: nothing here calls `ensure_loaded` by hand, so a set
/// that never left `Idle` would make `toggle` a no-op and fail this.
#[gpui::test]
pub(super) async fn a_like_made_from_search_lands_in_the_shared_set(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["7"]);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let (vm, likes) = cx.update(|_, cx| (search.read(cx).vm().clone(), LikesVm::global(cx)));

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    // The route asked for the set itself, with an authenticated session and
    // nobody calling the command.
    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            vec!["7".to_string()],
            "opening search with a signed-in session did not load the liked set"
        );
    });

    // Through the rendered row's own trailing control, so the like this asserts
    // is one a click on screen can really produce.
    click_selector(cx, "search-42-trailing");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("42"),
            "a like made from search is not in the set Collection reads"
        );
        // At the front, because the service's order is newest-first and the
        // track was just liked.
        assert_eq!(
            liked_order(likes),
            vec!["42".to_string(), "7".to_string()],
            "the new like did not land at the head of the order"
        );
    });
}
