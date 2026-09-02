//! The `Плейлисты` tab's body: a windowed grid of cards, and the dialog that
//! creates one.
//!
//! Its own view rather than another arm inside `views/collection.rs`, because it
//! owns three things the Overview does not: a windowed list with its own scroll
//! position, the memoised item sizes that list consumes, and a modal dialog.
//! `views/collection.rs` reaches it at exactly one point — the arm that chooses
//! the body for [`CollectionTab::Playlists`].

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::{Input, InputState};
use gpui_component::{VirtualListScrollHandle, WindowExt as _, h_flex, v_flex, v_virtual_list};
use ui::{
    AxisLockedScroll as _, BODY_GAP, BODY_PADDING_BOTTOM, BODY_PADDING_X, BorderedButton,
    CreateCard, EmptyState, PillButton, ScrollAxis, ShelfCard, Skeleton, TypeScaleExt as _,
    VerticalOnly as _, theme,
};
use ymapi::{ContextRef, CoverSize};

use crate::copy::{CONNECTION_HINT, RETRY};
use crate::model::{self, PlaylistCell, track_count};
use crate::viewmodel::{AppVm, CollectionVm, LibraryVm, PlayerVm, PlaylistCreateVm, SessionVm};
use crate::windowed::ItemSizes;

use super::{EntityCardWiring, MenuHost, MenuState};

/// The design's card width for this grid (`Screen - Collection`,
/// Section - Playlists).
const CARD: Pixels = px(128.);

/// The design's copy, verbatim.
const CREATE_TITLE: &str = "Создать плейлист";
const CREATE_DETAIL: &str = "Соберите свою подборку";
const DIALOG_TITLE: &str = "Новый плейлист";
const TITLE_PLACEHOLDER: &str = "Название плейлиста";
const CONFIRM: &str = "Создать";
const CANCEL: &str = "Отмена";

/// Copy this change adds beyond the design.
const EMPTY_TITLE: &str = "В коллекции пока нет плейлистов";
const FAILED_TITLE: &str = "Не удалось загрузить плейлисты";
const ANONYMOUS_TITLE: &str = "Войдите, чтобы увидеть свои плейлисты";
const SIGN_IN: &str = "Войти";

/// The dialog's own width. Narrower than gpui-component's 480 default, because
/// it holds one single-line field and nothing else.
const DIALOG_WIDTH: Pixels = px(360.);

/// How many skeleton cards the loading state draws. A shape, not a count: the
/// snapshot has not said how many there are.
const SKELETONS: usize = 8;

/// The `Плейлисты` tab.
pub struct CollectionPlaylists {
    /// **Read**, not owned. Reading it in `render` is the subscription, so a
    /// snapshot landing or a creation settling repaints the grid with no
    /// observation registered anywhere.
    library: Entity<LibraryVm>,
    create: Entity<PlaylistCreateVm>,
    /// The navigator a card activates.
    app: Entity<AppVm>,
    /// The commands a card's play control and its «⋯» reach.
    vm: Entity<CollectionVm>,
    player: Entity<PlayerVm>,
    /// Which card's menu is open. View state, not the library's: signing out or
    /// refetching has no opinion about an open popup.
    menu: MenuState,
    /// The focus an open popup takes, so Escape reaches it.
    menu_focus: FocusHandle,
    /// The windowed list's own scroll position. A windowed list handles its own
    /// wheel events, so it must not sit inside a scrolling ancestor.
    list_scroll: VirtualListScrollHandle,
    /// Item sizes for the windowed list, memoised on what they describe:
    /// rebuilding the vector every frame would be an allocation per row.
    item_sizes: ItemSizes,
    /// The scroll position of the four bodies that are *not* the grid. Each is a
    /// fixed amount of content, so they take an ordinary scrolling column —
    /// `render-performance` requires windowing for the surfaces whose length a
    /// service decides, and no more.
    scroll_handle: ScrollHandle,
}

impl CollectionPlaylists {
    pub fn new(
        library: Entity<LibraryVm>,
        app: Entity<AppVm>,
        vm: Entity<CollectionVm>,
        player: Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            library,
            create: PlaylistCreateVm::global(cx),
            app,
            vm,
            player,
            menu: MenuState::default(),
            menu_focus: cx.focus_handle(),
            list_scroll: VirtualListScrollHandle::new(),
            item_sizes: ItemSizes::default(),
            scroll_handle: ScrollHandle::new(),
        }
    }

    /// The windowed grid's handle, for the frame around this view: the frame
    /// draws the scrollbar and the return-to-top control from it, and tracks
    /// nothing with it.
    pub fn list_scroll(&self) -> &VirtualListScrollHandle {
        &self.list_scroll
    }

    /// Send both bodies back to the top.
    ///
    /// Called by `Collection` on a tab switch and on a session change, which are
    /// exactly the cases where the previous offset describes nothing.
    pub fn reset_scroll(&mut self) {
        self.scroll_handle.set_offset(gpui::Point::default());
        self.list_scroll
            .scroll_to_item(0, gpui::ScrollStrategy::Top);
    }
}

impl Render for CollectionPlaylists {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let signed_in = SessionVm::global(cx).read(cx).is_authenticated();

        if !signed_in {
            // Removal, not a disabled body: the account-bound content is absent,
            // an invitation takes its place, **no Create card is drawn** — a
            // guest has no account to create a playlist on — and no request of
            // any kind was issued to draw this.
            return self.column(vec![
                v_flex()
                    .w_full()
                    .items_start()
                    .gap(theme::SPACE_S)
                    .child(
                        div()
                            .type_scale(theme::TEXT_BODY_MEDIUM)
                            .text_color(tokens.text_primary)
                            .child(ANONYMOUS_TITLE),
                    )
                    .child(
                        BorderedButton::new("playlists-sign-in", SIGN_IN).on_click(cx.listener(
                            |_, _, _, cx| {
                                SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
                            },
                        )),
                    )
                    .into_any_element(),
            ]);
        }

        let (own, liked, created) = {
            let library = self.library.read(cx);
            (
                library.own_playlists().clone(),
                library.liked_playlists().clone(),
                library.created_playlists().to_vec(),
            )
        };
        // One notice row for both sources: a creation that failed, and whatever
        // the last command on a card had to say. One line, because the screen
        // has one place to say something and two rows would fight for it.
        let notice = self
            .create
            .read(cx)
            .notice()
            .or_else(|| self.vm.read(cx).notice());

        // Two parts, one verdict, because the grid is one list built from both:
        // a failure in either leaves the grid unable to state its own order.
        if own.has_failed() || liked.has_failed() {
            return self.column(vec![
                EmptyState::new(ui::AppIcon::CloudOff, FAILED_TITLE)
                    .detail(CONNECTION_HINT)
                    .action(
                        PillButton::primary("playlists-retry", RETRY).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.library.update(cx, |library, cx| library.retry(cx));
                                this.reset_scroll();
                            },
                        )),
                    )
                    .into_any_element(),
            ]);
        }

        if !own.is_loaded() || !liked.is_loaded() {
            // The shape the grid will take, and only that.
            return self.column(vec![
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(theme::SPACE_L)
                    .flex_wrap()
                    .children((0..SKELETONS).map(|_| Skeleton::block(CARD, CARD, theme::RADIUS_L)))
                    .into_any_element(),
            ]);
        }

        let cells = model::cells(
            &created
                .iter()
                .cloned()
                .chain(own.items().iter().cloned().map(PlaylistCell::Playlist))
                .collect::<Vec<_>>(),
            liked.items(),
            model::account_uid(own.items()),
        );

        if cells.is_empty() {
            // Genuinely empty, and the Create card is still drawn — an account
            // with no playlists is exactly who that card is for. No retry:
            // nothing failed.
            return self.column(vec![
                notice_line(notice, &tokens),
                h_flex()
                    .w_full()
                    .items_start()
                    .child(create_card())
                    .into_any_element(),
                EmptyState::new(ui::AppIcon::ListMusic, EMPTY_TITLE).into_any_element(),
            ]);
        }

        // The Create card is cell 0 of row 0 rather than an element above the
        // grid: the design draws it inline, and lifting it out would make row 0
        // one card narrower than every other row.
        let slots: Vec<Option<PlaylistCell>> = std::iter::once(None)
            .chain(cells.into_iter().map(Some))
            .collect();

        // The shell's chrome, the content card's border and the body's own
        // horizontal inset, summed in one place so no two tabs derive a
        // different width for the same window.
        let columns = model::grid_columns(
            f32::from(crate::body_content_width(window.viewport_size().width)),
            f32::from(CARD),
            f32::from(theme::SPACE_L),
        );
        // The row count, not the rows: a windowed list touches only the rows in
        // view, so the slots stay one list and each row is a slice of it.
        let grid_rows = model::grid_rows(slots.len(), columns);

        // Every row is the same height whatever its cards' text, which is what
        // makes the list windowable at all. The vertical gap is folded into the
        // row's own height: a virtual list has no flex `gap` to set.
        let row_height = ShelfCard::height(CARD, true) + theme::SPACE_L;
        let leading: Vec<Pixels> = notice
            .map(|_| vec![theme::TEXT_SMALL.leading() + BODY_GAP])
            .unwrap_or_default();
        let sizes = self.item_sizes.get(&leading, grid_rows, row_height, &[]);

        let list_scroll = self.list_scroll.clone();
        let has_notice = notice.is_some();
        let account_uid = model::account_uid(own.items());
        // Cloned before the builder closure, which outlives the frame that made
        // it and therefore cannot borrow the view.
        let wiring = EntityCardWiring {
            vm: self.vm.clone(),
            player: self.player.clone(),
            app: self.app.clone(),
            view: cx.entity(),
            menu: self.menu.clone(),
            menu_focus: self.menu_focus.clone(),
            pending: self.vm.read(cx).playing(),
        };

        v_virtual_list(
            cx.entity(),
            "collection-playlists-grid",
            sizes,
            move |_this, range, _window, cx| {
                range
                    .map(|index| {
                        if has_notice && index == 0 {
                            return notice_line(notice, &theme::tokens(cx));
                        }

                        let at = if has_notice { index - 1 } else { index };
                        let row = model::grid_row(&slots, at, columns);

                        if row.is_empty() {
                            return div().into_any_element();
                        }

                        h_flex()
                            .w_full()
                            .items_start()
                            .gap(theme::SPACE_L)
                            .children(row.iter().map(|slot| match slot {
                                None => create_card(),
                                Some(cell) => playlist_card(cell, &wiring, account_uid),
                            }))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            },
        )
        // The padding a scrolling column would have applied. It lives on the
        // list so the list's own scrollbar sits at the edge of the card rather
        // than inside the inset.
        .px(BODY_PADDING_X)
        .pb(BODY_PADDING_BOTTOM)
        .track_scroll(&list_scroll)
        .vertical_only()
        .into_any_element()
    }
}

impl CollectionPlaylists {
    /// The four bodies that are not the grid, in an ordinary scrolling column.
    ///
    /// It carries the padding and the gap itself, because the frame this view
    /// renders into supplies neither — that is the framing form's contract
    /// (`ui::PageContent`).
    fn column(&self, children: Vec<AnyElement>) -> AnyElement {
        v_flex()
            .id("collection-playlists-body")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .lock_scroll_axis(ScrollAxis::Vertical, &self.scroll_handle)
            .gap(BODY_GAP)
            .px(BODY_PADDING_X)
            .pb(BODY_PADDING_BOTTOM)
            .items_start()
            .children(children)
            .into_any_element()
    }
}

/// The one line a failed creation states, or nothing at all.
fn notice_line(notice: Option<&'static str>, tokens: &theme::Tokens) -> AnyElement {
    match notice {
        None => div().into_any_element(),
        Some(notice) => div()
            .w_full()
            .type_scale(theme::TEXT_SMALL)
            .text_color(tokens.text_tertiary)
            .child(notice)
            .into_any_element(),
    }
}

/// The design's `Создать плейлист` card, wired to the dialog.
fn create_card() -> AnyElement {
    CreateCard::new("playlists-create", CREATE_TITLE)
        .detail(CREATE_DETAIL)
        .width(CARD)
        .on_activate(open_create_dialog)
        .into_any_element()
}

/// One playlist's card.
///
/// The second line is the owner's name for a playlist this account does not own,
/// the Russian track count for one it does, and **nothing at all** when neither
/// is known — a blank line would read as a rendering fault.
fn playlist_card(
    cell: &PlaylistCell,
    wiring: &EntityCardWiring<CollectionPlaylists>,
    account_uid: Option<u64>,
) -> AnyElement {
    if cell.is_provisional() {
        // No identity: a card the service has not confirmed. Drawn in the
        // provisional treatment and with **no** activation, so `ShelfCard`'s own
        // rule gives it no pointer cursor and no hover fill.
        return ShelfCard::new(
            ElementId::Name(SharedString::from(format!(
                "playlist-provisional-{}",
                cell.title()
            ))),
            cell.title().to_string(),
        )
        .width(CARD)
        .provisional(true)
        .into_any_element();
    }

    let (PlaylistCell::Playlist(playlist), Some(ContextRef::Playlist { uid, kind })) =
        (cell, cell.context())
    else {
        // `PlaylistCell::Playlist` always carries a playlist route by
        // construction, so this is a defect rather than a state: it draws
        // nothing instead of a card that opens somewhere wrong.
        return div().into_any_element();
    };

    // The owner's name for a playlist this account does not own, its track
    // count for one it does, and — when neither is known — nothing at all,
    // because a blank second line reads as a rendering fault.
    let counted = playlist
        .track_count
        .map(|count| track_count(count as usize));
    let named = playlist.owner_name.clone();
    let subtitle = if owned_by(account_uid, uid) {
        counted.or(named)
    } else {
        named.or(counted)
    };

    let context = playlist.context;
    let key = SharedString::from(format!("playlist-{uid}-{kind}"));

    let card = ShelfCard::new(key.clone(), playlist.title.clone())
        .width(CARD)
        .single_line()
        .subtitle(subtitle)
        .cover(
            playlist
                .cover_uri
                .as_deref()
                .and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)),
        );

    // Activation opens the playlist and the cluster does the rest. A playlist
    // the account *created* offers no library action: see `EntityCardWiring`.
    wiring
        .wire(card, key, context, !owned_by(account_uid, uid))
        .into_any_element()
}

/// Whether a playlist belongs to the signed-in account.
///
/// `None` — no own playlist has arrived to say what this account's uid is —
/// means nothing can be claimed as owned, so every card takes the not-owned
/// branch and falls back to its count.
fn owned_by(account_uid: Option<u64>, uid: u64) -> bool {
    account_uid == Some(uid)
}

/// Open the create dialog, unless one is already open.
///
/// The field's `InputState` is built **here**, when the dialog opens, and never
/// in `render`: a redraw requested during the draw phase is silently discarded,
/// and `render` may not mutate state.
fn open_create_dialog(_: &ClickEvent, window: &mut Window, cx: &mut App) {
    let vm = PlaylistCreateVm::global(cx);

    if !vm.update(cx, |vm, cx| vm.open(cx)) {
        // Already open. Nothing happens, and the title already typed is not
        // disturbed.
        return;
    }

    // What failed last time, so a retry does not require retyping it. Empty
    // after a success.
    let kept = vm.read(cx).kept_title().to_string();
    let state = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(TITLE_PLACEHOLDER)
            .default_value(kept)
    });
    state.update(cx, |state: &mut InputState, cx| state.focus(window, cx));

    window.open_dialog(cx, move |dialog, _window, _cx| {
        let footer_state = state.clone();
        let ok_state = state.clone();
        let cancel_vm = PlaylistCreateVm::global(_cx);
        let ok_vm = cancel_vm.clone();

        dialog
            .title(DIALOG_TITLE)
            .w(DIALOG_WIDTH)
            .child(Input::new(&state))
            .footer(move |_ok, _cancel, _window, cx| {
                // gpui-component's own buttons are styled by *its* theme, while
                // every other button in this app is `ui::PillButton` /
                // `ui::BorderedButton`. The default renderers are therefore
                // ignored and the footer is built from the app's widgets.
                //
                // The confirm action is **absent** while the trimmed value is
                // blank — not dimmed, not greyed. A control that is drawn is a
                // control that works.
                let value = footer_state.read(cx).value();
                let mut footer: Vec<AnyElement> = vec![
                    BorderedButton::new("playlist-create-cancel", CANCEL)
                        .on_click(|_, window, cx| {
                            PlaylistCreateVm::global(cx).update(cx, |vm, cx| vm.cancel(cx));
                            window.close_dialog(cx);
                        })
                        .into_any_element(),
                ];

                if !value.trim().is_empty() {
                    footer.push(
                        PillButton::primary("playlist-create-confirm", CONFIRM)
                            .on_click({
                                let state = footer_state.clone();
                                move |_, window, cx| {
                                    let title = state.read(cx).value().to_string();
                                    PlaylistCreateVm::global(cx)
                                        .update(cx, |vm, cx| vm.create(&title, cx));
                                    window.close_dialog(cx);
                                }
                            })
                            .into_any_element(),
                    );
                }

                footer
            })
            // `enter` fires this whatever the footer drew, so the blank-title
            // rule is stated here too: returning `false` keeps the dialog open,
            // issues no request and reports no failure — the user has not
            // finished, rather than done something wrong.
            .on_ok(move |_, _window, cx| {
                let title = ok_state.read(cx).value().to_string();

                if title.trim().is_empty() {
                    return false;
                }

                ok_vm.update(cx, |vm, cx| vm.create(&title, cx));
                true
            })
            // Every way out is the same way out: the cancel action, the dismiss
            // key and an overlay click all land here.
            .on_cancel(move |_, _window, cx| {
                cancel_vm.update(cx, |vm, cx| vm.cancel(cx));
                true
            })
    });
}

#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    CREATE_TITLE,
    CREATE_DETAIL,
    DIALOG_TITLE,
    TITLE_PLACEHOLDER,
    CONFIRM,
    CANCEL,
    EMPTY_TITLE,
    FAILED_TITLE,
    ANONYMOUS_TITLE,
    SIGN_IN,
    CONNECTION_HINT,
    RETRY,
];

impl MenuHost for CollectionPlaylists {
    fn menu_state(&mut self) -> &mut MenuState {
        &mut self.menu
    }
}
