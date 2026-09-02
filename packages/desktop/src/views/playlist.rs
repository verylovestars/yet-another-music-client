use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Corner, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, SharedString, Size,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, img, px, size, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{IconNamed as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use ui::{
    AppIcon, BODY_GAP, BODY_PADDING_BOTTOM, BODY_PADDING_X, ContextMenu, EmptyState, PageContainer,
    PageContent, PageHeader, PillButton, SKELETON_ROWS, SkeletonList, TRACK_ROW_HEIGHT, TrackRow,
    TrailingControl, TypeScaleExt as _, theme,
};
use ymapi::{ContextKind, ContextRef, CoverSize};

use super::{EntityMenuActions, MenuState, TrackMenuContext, entity_menu_items, track_menu_items};
use crate::copy::{CONNECTION_HINT, RETRY};
use crate::model::{LikedTracks, matching, track_count};
use crate::viewmodel::{AppVm, LikesVm, PlayerVm, PlaylistVm, SessionVm};

/// Page titles and the kicker, from `Screen - Playlist` (`Nxmf4`).
const PLAYLIST_TITLE: &str = "Плейлист";
const ALBUM_TITLE: &str = "Альбом";
const PLAYLIST_KICKER: &str = "ПЛЕЙЛИСТ";
const ALBUM_KICKER: &str = "АЛЬБОМ";
const PLAY: &str = "Слушать";
const FILTER_PLACEHOLDER: &str = "Поиск трека в плейлисте";

/// Copy this change adds beyond the design, recorded in its `design.md`.
const FAILED_TITLE: &str = "Не удалось загрузить";
const EMPTY_TITLE: &str = "Здесь пока нет треков";
const NO_MATCHES: &str = "Ничего не нашлось";
const UNTITLED: &str = "Без названия";

/// Every Russian string this view draws, for the copy audit.
#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    PLAYLIST_TITLE,
    ALBUM_TITLE,
    PLAYLIST_KICKER,
    ALBUM_KICKER,
    PLAY,
    FILTER_PLACEHOLDER,
    FAILED_TITLE,
    CONNECTION_HINT,
    EMPTY_TITLE,
    NO_MATCHES,
    UNTITLED,
    RETRY,
];

/// Hero geometry, from the design: a 152 px square cover beside the info column.
///
/// The hero's height is **declared**, not derived, because it is item 0 of a
/// windowed list and `v_virtual_list` is told every item's height before it
/// builds any of them. Every child inside it is therefore given a height it
/// cannot exceed — which is also why the description is one line that ellipses
/// rather than a paragraph that wraps: a two-line description would silently
/// overflow the size the list was promised.
const HERO_SIZE: Pixels = px(152.);
/// The filter field, `h 36` like every other field in the app, at the design's
/// radius 18.
const FILTER_HEIGHT: Pixels = px(36.);
const FILTER_RADIUS: Pixels = px(18.);
/// Action pill radius (design: 17, half of the 34 px pill).
const PILL_RADIUS: Pixels = px(17.);

/// The hero's «⋯», 34 px (`Board - Collection Hover States`, state 3).
const HERO_MORE: Pixels = px(34.);

/// The key the hero's own menu is open under. A constant rather than a formatted
/// id because there is exactly one hero on the screen; a row's key is its track,
/// and this is not a row.
const HERO_MENU: &str = "playlist-hero";

/// Item 0's height: the hero, the gap, the filter field, and the gap before the
/// first row. Both children have declared heights, so this is exact rather than
/// an estimate that would drift as copy changes.
const HEADER_HEIGHT: Pixels = px(152. + 19. + 36. + 19.);

pub struct Playlist {
    vm: Entity<PlaylistVm>,
    app: Entity<AppVm>,
    /// Retained for the row menus, which route `Слушать далее` at the player.
    /// The ViewModel holds its own handle for playback; this one exists so the
    /// menu does not have to reach through it for a command that is not the
    /// screen's.
    player: Entity<PlayerVm>,
    /// The focus an open row menu takes, so Escape reaches it.
    menu_focus: FocusHandle,
    /// Which row's context menu is open.
    menu: MenuState,
    /// The filter's editing buffer. A `gpui_component` entity, not a ViewModel:
    /// the query it produces is forwarded to a command, which is what the rest of
    /// the screen renders from.
    input: Entity<InputState>,
    /// The windowed list's own offset. One scroller on this screen, so there is
    /// no second handle to keep in step.
    scroll: VirtualListScrollHandle,
    item_sizes: ItemSizes,
    /// Retained: dropping it stops the filter from reaching the ViewModel, and
    /// the field would then look like it worked.
    _typing: gpui::Subscription,
}

/// The windowed list's per-item sizes, memoised on the shape they describe.
#[derive(Default)]
struct ItemSizes {
    rows: usize,
    sizes: Rc<Vec<Size<Pixels>>>,
}

impl ItemSizes {
    fn get(&mut self, rows: usize) -> Rc<Vec<Size<Pixels>>> {
        if self.sizes.is_empty() || self.rows != rows {
            let mut sizes = Vec::with_capacity(rows + 1);
            // Item 0 is the hero and the filter, so both scroll away with the
            // list exactly as the design's scroll area draws them.
            sizes.push(size(px(0.), HEADER_HEIGHT));
            sizes.extend(std::iter::repeat_n(size(px(0.), TRACK_ROW_HEIGHT), rows));

            self.rows = rows;
            self.sizes = Rc::new(sizes);
        }

        Rc::clone(&self.sizes)
    }
}

impl Playlist {
    pub fn new(
        app: Entity<AppVm>,
        player: Entity<PlayerVm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let vm = cx.new(|_| PlaylistVm::new(player.clone()));

        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(FILTER_PLACEHOLDER)
                // Escape empties the buffer, which emits `Change`, so Escape and
                // deleting the last character travel the same path.
                .clean_on_escape()
        });

        let typing = cx.subscribe(&input, {
            let vm = vm.clone();

            move |this: &mut Self, input: Entity<InputState>, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }

                let query = input.read(cx).value().to_string();
                vm.update(cx, |vm: &mut PlaylistVm, cx| vm.set_query(query, cx));

                // The list about to render is a different list, so the previous
                // offset describes nothing — a user two hundred rows into a
                // playlist would otherwise land past the end of a three-row
                // filter.
                this.scroll.set_offset(Point::default());
            }
        });

        Self {
            vm,
            app,
            player,
            menu: MenuState::default(),
            menu_focus: cx.focus_handle(),
            input,
            scroll: VirtualListScrollHandle::new(),
            item_sizes: ItemSizes::default(),
            _typing: typing,
        }
    }

    /// Command: show an entity. Called by the shell when the route becomes one.
    pub fn open(&mut self, context: ContextRef, window: &mut Window, cx: &mut Context<Self>) {
        // The field is cleared with the state it filtered: a query left over from
        // the previous entity would hide most of this one on arrival.
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        // And the menu. An arrival that came from a press elsewhere has already
        // dismissed it — the press landed outside the popup — but an arrival is
        // not always a press: `back`, and any route change made from a keystroke,
        // reach here with the menu still open, pointing at the entity that just
        // left and holding focus in a popup the new hero never drew.
        self.menu.close_after_action(window, cx);
        self.scroll.set_offset(Point::default());
        self.vm.update(cx, |vm, cx| vm.open(context, cx));
    }

    #[cfg(test)]
    pub(crate) fn vm(&self) -> &Entity<PlaylistVm> {
        &self.vm
    }

    fn header(&self, title: &'static str) -> PageHeader {
        let app = self.app.clone();

        PageHeader::new(title).back(move |_, _, cx| {
            app.update(cx, |app, cx| app.back(cx));
        })
    }
}

impl Render for Playlist {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The hearts these rows draw answer from the shared set, so it has to be
        // on its way before the first of them is built.
        self.ensure_likes_loaded(cx);

        // Reading the ViewModel here is the subscription: a command's notify
        // repaints this screen.
        let (detail, query) = {
            let vm = self.vm.read(cx);
            (vm.detail().clone(), vm.query().to_string())
        };

        let title = match detail.detail().map(|detail| detail.kind) {
            Some(ContextKind::Album) => ALBUM_TITLE,
            // A pending or failed screen is captioned `Плейлист`: the route knows
            // which kind it is, but the caption is the less wrong of the two for
            // a screen with nothing on it yet, and it never contradicts loaded
            // content because it is replaced the moment the answer lands.
            _ => PLAYLIST_TITLE,
        };

        let Some(detail) = detail.detail().cloned() else {
            // Loading and failed are the only two states with no detail, and
            // they render nothing alike, so the branch below asks which one it
            // is rather than treating "not loaded" as one thing.
            let state = self.vm.read(cx).detail();
            let loading = state.is_loading();
            debug_assert!(
                loading || state.has_failed(),
                "a detail-less state that is neither loading nor failed reached the body"
            );
            let retry_vm = self.vm.clone();

            // Not windowed: this body is a fixed amount of content, and
            // `render-performance` requires exactly the surfaces whose length a
            // service decides to be windowed — no more.
            return PageContainer::new()
                .child(self.header(title))
                .child(
                    PageContent::framed("playlist-body").child(
                        v_flex()
                            .size_full()
                            .px(BODY_PADDING_X)
                            .pb(BODY_PADDING_BOTTOM)
                            .map(|this| {
                                if loading {
                                    // The tracks in the shape they will land in
                                    // (design §12.1). The hero cannot be drawn
                                    // yet — nothing is known about the entity —
                                    // so the skeleton stands for the list alone.
                                    this.child(SkeletonList::new(
                                        "playlist-skeleton",
                                        SKELETON_ROWS,
                                    ))
                                } else {
                                    // `cloud-off` and a retry (design §12.4).
                                    // The header above stays rendered, so the
                                    // back control is still there to leave by.
                                    this.child(
                                        EmptyState::new(AppIcon::CloudOff, FAILED_TITLE)
                                            .detail(CONNECTION_HINT)
                                            .action(
                                                PillButton::primary("playlist-retry", RETRY)
                                                    .on_click(cx.listener(move |_, _, _, cx| {
                                                        retry_vm.update(cx, |vm, cx| vm.retry(cx));
                                                    })),
                                            ),
                                    )
                                }
                            }),
                    ),
                )
                .into_any_element();
        };

        let visible = matching(&detail.tracks, &query);
        let sizes = self.item_sizes.get(visible.len());
        let scroll = self.scroll.clone();
        let visible = Rc::<[usize]>::from(visible);
        let detail = Rc::new(detail);

        PageContainer::new()
            .child(self.header(title))
            .child(
                PageContent::framed("playlist-body").child(
                    v_virtual_list(cx.entity(), "playlist-tracks", sizes, {
                        let visible = Rc::clone(&visible);
                        let detail = Rc::clone(&detail);

                        move |this, range, _window, cx| {
                            // Hoisted out of the per-row build: this closure runs
                            // once per frame but its body builds one element per
                            // visible row, and a global read inside that loop is
                            // an entity borrow per row.
                            let (liked, likeable) = Self::like_state(cx);

                            range
                                .map(|index| {
                                    if index == 0 {
                                        return this.hero(&detail, cx);
                                    }

                                    let Some(&position) = visible.get(index - 1) else {
                                        return div().into_any_element();
                                    };

                                    let track = &detail.tracks[position];

                                    this.row(
                                        track,
                                        position,
                                        liked.contains(&track.id),
                                        likeable,
                                        cx,
                                    )
                                })
                                .collect::<Vec<_>>()
                        }
                    })
                    .px(BODY_PADDING_X)
                    .pb(BODY_PADDING_BOTTOM)
                    .track_scroll(&scroll),
                ),
            )
            .when(visible.is_empty(), |this| {
                // A filter that matches nothing, or an entity with no tracks at
                // all: said outright rather than rendered as an empty scroller,
                // and never as a failure — there is nothing to retry.
                this.child(
                    div()
                        .px(BODY_PADDING_X)
                        .pb(BODY_PADDING_BOTTOM)
                        .map(|this| {
                            if detail.tracks.is_empty() {
                                // The entity itself is empty (design §12.4),
                                // with no action: nothing failed, and nothing
                                // this screen offers would put a track in it.
                                this.child(EmptyState::new(AppIcon::ListMusic, EMPTY_TITLE))
                            } else {
                                // A filter that matched nothing is not an empty
                                // screen: the list is right there behind the
                                // field, and one line says so without pushing it
                                // off the page.
                                this.child(
                                    div()
                                        .type_scale(theme::TEXT_BODY)
                                        .text_color(theme::tokens(cx).text_secondary)
                                        .child(NO_MATCHES),
                                )
                            }
                        }),
                )
            })
            .into_any_element()
    }
}

impl Playlist {
    /// One track row, carrying its position in the **entity** rather than in the
    /// filtered view — so activating it queues the whole entity from that track.
    ///
    /// `liked` and `likeable` are passed in rather than read here, and for the
    /// reason `render-performance` gives: this runs inside the windowed list's
    /// builder, once per visible row per frame, so a global read here would be
    /// one entity borrow per row. Both are read once for the whole frame in
    /// [`Render::render`]'s builder, and that read is what subscribes this view
    /// to the liked set — an explicit observation beside it would be dead code.
    ///
    /// `likeable` is the *surface's* answer, not the track's: the session is
    /// authenticated **and** the liked set is loaded. Both halves are required,
    /// because `LikesVm::toggle` is a silent no-op against a set that is `Idle`,
    /// `Loading` or `Failed`, and an anonymous session has no library to put
    /// anything in. When it does not hold the control is *absent* — not dimmed
    /// and not drawn without a handler, since a heart painted where it cannot
    /// act is the defect.
    fn row(
        &self,
        track: &ymapi::TrackSummary,
        position: usize,
        liked: bool,
        likeable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row_id = SharedString::from(format!("track-{}", track.id));
        // The album action is dropped on the album screen itself: an item that
        // navigates to where the user already is is not an action.
        let on_album_screen = self
            .vm
            .read(cx)
            .detail()
            .detail()
            .is_some_and(|detail| detail.kind == ContextKind::Album);
        let menu = track_menu_items(
            &row_id,
            track,
            TrackMenuContext {
                likeable,
                player: &self.player,
                app: (!on_album_screen).then_some(&self.app),
            },
        );
        let menu_row = row_id.clone();
        let dismiss_row = row_id.clone();
        let open = self.menu.is_open(&row_id);
        let menu_focus = self.menu_focus.clone();
        let view = cx.entity();

        let row = TrackRow::new(row_id, track.title.clone())
            .artist(track.artists.clone())
            .duration(track.duration)
            .cover(
                track
                    .cover_uri
                    .as_deref()
                    .and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)),
            )
            .on_activate(cx.listener(move |this, _, _, cx| {
                this.vm.update(cx, |vm, cx| vm.play_from(position, cx));
            }))
            .menu(menu)
            .menu_open(open)
            .on_menu(cx.listener(move |this, _, window, cx| {
                this.toggle_menu(menu_row.clone(), window, cx);
            }))
            .on_menu_dismiss({
                let view = view.clone();
                move |window, cx| {
                    view.update(cx, |this, cx| this.close_menu(&dismiss_row, window, cx));
                }
            })
            .on_menu_activated(move |window, cx| {
                view.update(cx, |this, cx| this.close_menu_after_action(window, cx));
            })
            .menu_focus(menu_focus);

        if !likeable {
            return row.trailing(TrailingControl::Absent).into_any_element();
        }

        // The one answer to "is this liked", the same one Collection, search and
        // the player bar read — so a track cannot disagree with itself across
        // two surfaces. The toggle is a sibling of the activate target rather
        // than a child of it, which is what keeps liking a row from playing it.
        let id = track.id.clone();

        row.liked(liked)
            .on_trailing_click(move |_, _, cx| {
                let id = id.clone();
                LikesVm::global(cx).update(cx, |likes, cx| likes.toggle(&id, cx));
            })
            .into_any_element()
    }

    /// Make sure the liked set is on its way, so the hearts drawn this frame
    /// answer from a real set rather than from `Idle`.
    ///
    /// The same shape as search's, and deliberately the same: only from `Idle`,
    /// because [`LikesVm::ensure_loaded`] treats a previous `Failed` as
    /// retryable and calling it unconditionally from `render` would turn one
    /// failed fetch into one request per frame. Through `cx.defer`, because this
    /// runs inside `render` and updating another entity there is a mutation
    /// during the draw phase.
    ///
    /// It exists because a session restored before this view was ever built
    /// leaves nothing else to ask: without it, opening an album would draw every
    /// heart unliked until Collection happened to be visited.
    fn ensure_likes_loaded(&self, cx: &mut Context<Self>) {
        if !SessionVm::global(cx).read(cx).is_authenticated() {
            return;
        }

        let likes = LikesVm::global(cx);
        let state = likes.read(cx).state();

        if state.is_loaded() || state.is_loading() || state.has_failed() {
            return;
        }

        cx.defer(move |cx| {
            likes.update(cx, |likes, cx| likes.ensure_loaded(cx));
        });
    }

    /// Both halves of the one condition a heart is drawn under, plus the set the
    /// membership answer comes from.
    ///
    /// Read once per frame from the list's builder rather than once per row:
    /// cloning the set is a refcount bump — the ids and the membership both live
    /// behind an `Rc` — and each row's answer is then a hash lookup.
    fn like_state(cx: &mut Context<Self>) -> (LikedTracks, bool) {
        let liked = LikesVm::global(cx).read(cx).state().clone();
        let likeable = SessionVm::global(cx).read(cx).is_authenticated() && liked.is_loaded();

        (liked, likeable)
    }

    /// Command: the trigger's own click, which is a toggle.
    ///
    /// Takes the window because opening moves focus to the popup: Escape is
    /// dispatched from the focused element outwards, and a row inside a
    /// windowed list is not on that path otherwise.
    /// The hero's «⋯» and the menu it opens (design: `Board - Collection Hover
    /// States` state 3, `Board - Context Menus` state 3).
    ///
    /// Three actions, not the design's seven: «Скачать» has no offline
    /// subsystem behind it, «Добавить в плейлист» has no picker, «Не
    /// рекомендовать» has no model for a container, and this screen never learns
    /// whether the account likes the entity — `ContextDetail` does not say — so
    /// it offers no library item either. The rest of the boards' items are
    /// absent rather than inert.
    fn hero_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme::tokens(cx);
        let key = SharedString::from(HERO_MENU);
        let open = self.menu.is_open(&key);
        let toggle_key = key.clone();
        let dismiss_key = key.clone();
        let view = cx.entity();

        let action = |run: fn(&mut PlaylistVm, &mut Context<PlaylistVm>)| {
            let vm = self.vm.clone();
            Rc::new(move |cx: &mut gpui::App| {
                vm.update(cx, run);
            }) as Rc<dyn Fn(&mut gpui::App)>
        };

        let items = entity_menu_items(
            HERO_MENU,
            EntityMenuActions {
                play_next: action(PlaylistVm::play_next_all),
                shuffle: action(PlaylistVm::shuffle_all),
                share: action(|vm, cx| {
                    vm.share(cx);
                }),
                unlike: None,
            },
        );

        div()
            .relative()
            .flex_none()
            .child(
                div()
                    .id("playlist-hero-more")
                    .debug_selector(|| "playlist-hero-more".to_string())
                    .flex_none()
                    .size(HERO_MORE)
                    .rounded(HERO_MORE / 2.)
                    .flex()
                    .items_center()
                    .justify_center()
                    // Raised while the menu is open, and raised on hover: the
                    // control has to stay visibly *the* control the popup came
                    // from once the pointer has left it for the items.
                    .bg(if open {
                        tokens.surface_raise
                    } else {
                        tokens.bg_sunken
                    })
                    .hover(|this| this.bg(tokens.surface_raise))
                    .cursor_pointer()
                    .child(
                        svg()
                            .path(AppIcon::Ellipsis.path())
                            .size(px(16.))
                            .flex_none()
                            .text_color(if open {
                                tokens.text_primary
                            } else {
                                tokens.text_secondary
                            }),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_menu(toggle_key.clone(), window, cx);
                    })),
            )
            .when(open && !items.is_empty(), |this| {
                let menu_focus = self.menu_focus.clone();

                this.child(
                    div()
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .w(px(0.))
                        .h(px(0.))
                        .child(
                            deferred(
                                anchored()
                                    .anchor(Corner::TopRight)
                                    .snap_to_window_with_margin(theme::SPACE_S)
                                    .child(
                                        div()
                                            .track_focus(&menu_focus)
                                            .on_mouse_down_out({
                                                let view = view.clone();
                                                let key = dismiss_key.clone();
                                                move |_, window, cx| {
                                                    view.update(cx, |this, cx| {
                                                        this.close_menu(&key, window, cx);
                                                    });
                                                }
                                            })
                                            .on_key_down(move |event, window, cx| {
                                                if event.keystroke.key == "escape" {
                                                    view.update(cx, |this, cx| {
                                                        this.close_menu(&dismiss_key, window, cx);
                                                    });
                                                }
                                            })
                                            .debug_selector(|| "playlist-hero-menu".to_string())
                                            .child(ContextMenu::new(items).on_activate({
                                                let view = cx.entity();
                                                Rc::new(
                                                move |window: &mut Window, cx: &mut gpui::App| {
                                                    view.update(cx, |this, cx| {
                                                        this.close_menu_after_action(window, cx);
                                                    });
                                                },
                                            )
                                            })),
                                    ),
                            )
                            .with_priority(1),
                        ),
                )
            })
            .into_any_element()
    }

    fn toggle_menu(&mut self, row: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.menu_focus.clone();
        if self.menu.toggle_focused(row, &focus, window, cx) {
            cx.notify();
        }
    }

    /// Command: close this row's menu, for a press outside it or an Escape.
    fn close_menu(&mut self, row: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.close_row(row, window, cx) {
            cx.notify();
        }
    }

    /// Command: close the open menu because one of its items was chosen.
    ///
    /// Not [`Self::close_menu`]: that one stamps the row so its own trigger does
    /// not reopen what the press dismissed, and an item is not that press.
    fn close_menu_after_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.close_after_action(window, cx) {
            cx.notify();
        }
    }

    /// Whether the hero's own menu is open.
    ///
    /// Test-only. The painted popup is not a reliable witness here: a toggle
    /// that answers "nothing changed" — which is exactly what a press on an open
    /// menu's own trigger does, having already been dismissed by that press —
    /// schedules no frame, so the last drawn frame still holds the popup.
    #[cfg(test)]
    pub(crate) fn hero_menu_is_open(&self) -> bool {
        self.menu.is_open(&SharedString::from(HERO_MENU))
    }

    /// The hero and the filter field: item 0 of the list, so both scroll away
    /// with it exactly as the design's scroll area draws them.
    fn hero(&self, detail: &ymapi::ContextDetail, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme::tokens(cx);
        let play_vm = self.vm.clone();

        let kicker = match detail.kind {
            ContextKind::Playlist => PLAYLIST_KICKER,
            ContextKind::Album => ALBUM_KICKER,
        };

        v_flex()
            .w_full()
            .gap(BODY_GAP)
            .child(
                h_flex()
                    .w_full()
                    .h(HERO_SIZE)
                    .items_end()
                    .gap(theme::SPACE_L)
                    .child(
                        // The cover square: its own loading, failed and absent
                        // state all at once, gaining a child only once there is
                        // an address. `overflow_hidden` is the crop — a box's
                        // radius shapes its quad and clips nothing.
                        div()
                            .flex_none()
                            .size(HERO_SIZE)
                            .rounded(theme::RADIUS_L)
                            .overflow_hidden()
                            .bg(tokens.cover_placeholder)
                            .when_some(
                                detail
                                    .cover_uri
                                    .as_deref()
                                    .and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)),
                                |this, url| {
                                    this.child(img(url).size_full().rounded(theme::RADIUS_L))
                                },
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_end()
                            .gap(theme::SPACE_S)
                            .child(
                                div()
                                    .type_scale(theme::TEXT_MICRO)
                                    .text_color(tokens.text_tertiary)
                                    .child(kicker),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .type_scale(theme::TEXT_HERO)
                                    .text_color(tokens.text_primary)
                                    .child(if detail.title.is_empty() {
                                        SharedString::from(UNTITLED)
                                    } else {
                                        SharedString::from(detail.title.clone())
                                    }),
                            )
                            // Omitted rather than substituted: an album has no
                            // description, and a playlist may have none.
                            .when_some(detail.description.clone(), |this, description| {
                                this.child(
                                    div()
                                        .w_full()
                                        // One line, because the hero's height is
                                        // declared to a windowed list and a
                                        // second line would overflow it.
                                        .truncate()
                                        .type_scale(theme::TEXT_BODY)
                                        .text_color(tokens.text_secondary)
                                        .child(SharedString::from(description)),
                                )
                            })
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_tertiary)
                                    .child(SharedString::from(meta_line(detail))),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(theme::SPACE_S)
                                    .child(
                                        h_flex()
                                            .id("playlist-play")
                                            .flex_none()
                                            .items_center()
                                            .gap(theme::SPACE_XS)
                                            .px(px(18.))
                                            .py(px(9.))
                                            .rounded(PILL_RADIUS)
                                            .bg(tokens.accent)
                                            .cursor_pointer()
                                            .hover(|this| this.opacity(0.9))
                                            .child(
                                                svg()
                                                    .path(AppIcon::Play.path())
                                                    .size(px(15.))
                                                    .flex_none()
                                                    // `accent` is
                                                    // theme-independent, so its
                                                    // foreground has to be too.
                                                    .text_color(
                                                        theme::Tokens::light().text_primary,
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .type_scale(theme::TEXT_BODY_STRONG)
                                                    .text_color(theme::Tokens::light().text_primary)
                                                    .child(PLAY),
                                            )
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                play_vm.update(cx, |vm, cx| vm.play_all(cx));
                                            })),
                                    )
                                    // The like count is *data*, not a control.
                                    // The endpoint behind it is wrapped now, but
                                    // `ContextDetail` never says whether *this*
                                    // account likes the entity, so a heart here
                                    // would be drawing a state nobody knows —
                                    // the same rule that keeps the card's heart
                                    // off Home and Search. No cursor and no
                                    // hover: a control is clickable exactly when
                                    // it does something.
                                    .when_some(detail.likes, |this, likes| {
                                        this.child(
                                            h_flex()
                                                .flex_none()
                                                .items_center()
                                                .gap(theme::SPACE_XS)
                                                .px(px(14.))
                                                .py(px(9.))
                                                .rounded(PILL_RADIUS)
                                                .bg(tokens.bg_sunken)
                                                .child(
                                                    svg()
                                                        .path(AppIcon::Heart.path())
                                                        .size(px(15.))
                                                        .flex_none()
                                                        .text_color(tokens.text_secondary),
                                                )
                                                .child(
                                                    div()
                                                        .type_scale(theme::TEXT_BODY_STRONG)
                                                        .text_color(tokens.text_secondary)
                                                        .child(SharedString::from(grouped(likes))),
                                                ),
                                        )
                                    })
                                    .child(self.hero_menu(cx))
                                    // What «Поделиться» left to say, beside the
                                    // controls rather than under them: the
                                    // hero's height is declared as item 0 of a
                                    // windowed list, and a line that appeared
                                    // below would have to be declared with it.
                                    .when_some(self.vm.read(cx).notice(), |this, notice| {
                                        this.child(
                                            div()
                                                .type_scale(theme::TEXT_SMALL)
                                                .text_color(tokens.text_tertiary)
                                                .child(notice),
                                        )
                                    }),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(FILTER_HEIGHT)
                    .items_center()
                    .gap(theme::SPACE_S)
                    .px(px(14.))
                    .rounded(FILTER_RADIUS)
                    .bg(tokens.bg_sunken)
                    .child(
                        svg()
                            .path(AppIcon::Search.path())
                            .size(px(15.))
                            .flex_none()
                            .text_color(tokens.text_tertiary),
                    )
                    .child(Input::new(&self.input)),
            )
            .into_any_element()
    }
}

/// `Яндекс Музыка · 100 треков · 5 ч 32 мин`, built from whatever the service
/// actually stated and nothing else.
///
/// Every part is optional and an absent part is dropped rather than filled in,
/// so a playlist with no duration reads `Музыкальная редакция · 162 трека`
/// instead of quoting a zero nobody sent.
fn meta_line(detail: &ymapi::ContextDetail) -> String {
    let mut parts: Vec<String> = Vec::new();

    if let Some(subtitle) = detail.subtitle.clone() {
        parts.push(subtitle);
    }
    if let Some(count) = detail.track_count {
        parts.push(track_count(count as usize));
    }
    if let Some(total) = detail.total {
        parts.push(duration_line(total));
    }
    if let Some(year) = detail.year {
        parts.push(year.to_string());
    }

    parts.join(" · ")
}

/// `5 ч 32 мин`, or `32 мин` under an hour. Not `m:ss`: a playlist's total is
/// hours long, and `332:14` is not a number anybody reads.
fn duration_line(total: std::time::Duration) -> String {
    let minutes = total.as_secs() / 60;

    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} мин"),
        (hours, 0) => format!("{hours} ч"),
        (hours, minutes) => format!("{hours} ч {minutes} мин"),
    }
}

/// `206 163` — grouped with the narrow no-break space Russian typography uses,
/// which is what the design draws.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(digit);
    }

    out
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_total_reads_in_hours_and_minutes() {
        assert_eq!(duration_line(Duration::from_secs(31_244)), "8 ч 40 мин");
        assert_eq!(duration_line(Duration::from_secs(1_920)), "32 мин");
        assert_eq!(duration_line(Duration::from_secs(7_200)), "2 ч");
        assert_eq!(duration_line(Duration::ZERO), "0 мин");
    }

    #[test]
    fn a_like_count_is_grouped_by_thousands() {
        assert_eq!(grouped(206_163), "206\u{202F}163");
        assert_eq!(grouped(422), "422");
        assert_eq!(grouped(1_000), "1\u{202F}000");
    }
}
