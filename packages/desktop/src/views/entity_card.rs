//! What an album's or a playlist's card can *do*, wired once.
//!
//! `ui::ShelfCard` draws the hover cluster — the play control, the heart and the
//! «⋯» — and `views::entity_menu` decides what the popup lists. What is left is
//! the wiring: which commands those controls reach, which menu is open, and
//! where the popup takes focus. Three surfaces draw such a card (the `Альбомы`
//! grid, the `Плейлисты` grid and the Overview's playlist shelf), and a copy per
//! surface would be three chances for a card to open one entity and play
//! another.
//!
//! Generic over the view, because the three surfaces are not one view: the two
//! grids that scroll themselves are their own entities. What they have in common
//! is a [`MenuState`], and that is exactly what [`MenuHost`] asks for.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{App, Entity, FocusHandle, SharedString};
use ui::ShelfCard;
use ya_music::TracklistId;

use super::{EntityMenuActions, MenuState, entity_menu_items};
use crate::model::Route;
use crate::viewmodel::{AppVm, CollectionVm, PlayerVm};

/// A view that owns one open-menu answer.
///
/// One method rather than three commands, because every command below is the
/// same two lines — ask [`MenuState`], notify if it said something changed — and
/// three trait methods would be three places for a surface to forget the notify.
pub(crate) trait MenuHost: 'static {
    fn menu_state(&mut self) -> &mut MenuState;
}

/// The handles one card's controls reach.
///
/// Cloned rather than borrowed: a windowed grid's builder closure outlives the
/// frame that made it, so nothing here may borrow the view.
pub(crate) struct EntityCardWiring<V: MenuHost> {
    pub vm: Entity<CollectionVm>,
    pub player: Entity<PlayerVm>,
    pub app: Entity<AppVm>,
    /// The surface itself, for the menu's open/close, which is view state.
    pub view: Entity<V>,
    /// Which card's menu is open, read per card.
    pub menu: MenuState,
    /// The focus an open popup takes, so Escape reaches it.
    pub menu_focus: FocusHandle,
    /// Which entity's play control is waiting on its tracks, if any.
    pub pending: Option<TracklistId>,
}

impl<V: MenuHost> EntityCardWiring<V> {
    /// Every control on one card: open, play, unlike, and the menu.
    ///
    /// `key` names the card *and* its popup, so the two cannot disagree about
    /// which entity is open. It is derived from the identity and never from the
    /// title: two playlists may share a title, and with hover carrying visible
    /// controls a collision shows one card's play button over another's artwork.
    ///
    /// `removable` is the account's own copy of the entity. A liked album has
    /// one and so does a saved playlist — but a playlist the account *created*
    /// is in the tab because it was created, not because it was liked, and
    /// asking the likes endpoint to remove one succeeds and changes nothing. So
    /// an own playlist keeps play, «Слушать далее», «Перемешать» and
    /// «Поделиться», and offers no library action at all, which is the honest
    /// menu until «Удалить плейлист» arrives with something to confirm it.
    pub fn wire(
        &self,
        card: ShelfCard,
        key: SharedString,
        context: TracklistId,
        removable: bool,
    ) -> ShelfCard {
        let entity_action = |run: fn(&EntityCardWiring<V>, TracklistId, &mut App)| {
            let vm = self.vm.clone();
            let player = self.player.clone();
            let app = self.app.clone();
            let view = self.view.clone();
            let menu = self.menu.clone();
            let menu_focus = self.menu_focus.clone();
            let pending = self.pending;
            Rc::new(move |cx: &mut App| {
                let wiring = EntityCardWiring {
                    vm: vm.clone(),
                    player: player.clone(),
                    app: app.clone(),
                    view: view.clone(),
                    menu: menu.clone(),
                    menu_focus: menu_focus.clone(),
                    pending,
                };
                run(&wiring, context, cx);
            }) as Rc<dyn Fn(&mut App)>
        };

        let menu = entity_menu_items(
            &key,
            EntityMenuActions {
                play_next: entity_action(|this, context, cx| {
                    let player = this.player.clone();
                    this.vm
                        .update(cx, |vm, cx| vm.play_next_entity(context, &player, cx));
                }),
                shuffle: entity_action(|this, context, cx| {
                    let player = this.player.clone();
                    this.vm
                        .update(cx, |vm, cx| vm.shuffle_entity(context, &player, cx));
                }),
                share: entity_action(|this, context, cx| {
                    this.vm.update(cx, |vm, cx| vm.share_entity(context, cx));
                }),
                unlike: removable.then(|| {
                    entity_action(|this, context, cx| {
                        this.vm.update(cx, |vm, cx| vm.unlike_entity(context, cx));
                    })
                }),
            },
        );

        let menu_open = self.menu.is_open(&key);
        let app = self.app.clone();
        let play_vm = self.vm.clone();
        let play_player = self.player.clone();
        let like_vm = self.vm.clone();

        let toggle_view = self.view.clone();
        let toggle_focus = self.menu_focus.clone();
        let toggle_key = key.clone();
        let dismiss_view = self.view.clone();
        let dismiss_key = key.clone();
        let activated_view = self.view.clone();

        card.on_activate(move |_, _, cx| {
            app.update(cx, |app, cx| app.navigate(Route::Context(context), cx));
        })
        // Play, not open: the route stays where it is, and what plays is what
        // the entity's own screen would play.
        .on_play(move |_, _, cx| {
            let player = play_player.clone();
            play_vm.update(cx, |vm, cx| vm.play_entity(context, &player, cx));
        })
        .pending(self.pending == Some(context))
        // The heart, and the menu item it duplicates. Both act on the library
        // and both go through the one command, so a card unliked from the heart
        // and one unliked from the menu are the same operation.
        .when(removable, move |card| {
            card.on_like(true, move |_, _, cx| {
                like_vm.update(cx, |vm, cx| vm.unlike_entity(context, cx));
            })
        })
        .menu(menu)
        .menu_open(menu_open)
        .menu_focus(self.menu_focus.clone())
        .on_menu(move |_, window, cx| {
            toggle_view.update(cx, |this, cx| {
                if this
                    .menu_state()
                    .toggle_focused(toggle_key.clone(), &toggle_focus, window, cx)
                {
                    cx.notify();
                }
            });
        })
        // Not a click handler: a dismissal carries no click event.
        .on_menu_dismiss(move |window, cx| {
            dismiss_view.update(cx, |this, cx| {
                if this.menu_state().close_row(&dismiss_key, window, cx) {
                    cx.notify();
                }
            });
        })
        // Choosing an action ends the menu, which is what every popup does and
        // what a user who has just acted expects to see.
        .on_menu_activated(move |window, cx| {
            activated_view.update(cx, |this, cx| {
                if this.menu_state().close_after_action(window, cx) {
                    cx.notify();
                }
            });
        })
    }
}
