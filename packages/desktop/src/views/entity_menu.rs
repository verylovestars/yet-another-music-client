//! The «⋯» menu an album or a playlist opens (design: `Board - Context Menus`).
//!
//! One builder for every surface that draws one, for the reason
//! [`super::track_menu_items`] is one for tracks: the items, their order and the
//! groups the dividers fall out of are a property of the *entity*, not of the
//! page it is drawn on. A second copy on the playlist screen would be the same
//! menu with a different order the first time either was edited.
//!
//! What differs between surfaces is only what each action reaches for — a
//! `CollectionVm` on the card, a `PlaylistVm` on the hero — so the surface hands
//! over closures and this module decides nothing but the menu.

use std::rc::Rc;

use gpui::{App, SharedString};
use ui::{AppIcon, ContextMenuItem};

const PLAY_NEXT: &str = "Слушать далее";
const SHUFFLE: &str = "Перемешать";
const UNLIKE: &str = "Убрать из любимых";
const SHARE: &str = "Поделиться";

type Action = Rc<dyn Fn(&mut App)>;

/// What a surface can actually do to the entity in front of it.
///
/// Every field is an action the caller already has a command for; an action it
/// cannot perform is simply absent, and the item is then not drawn. That is the
/// same rule the track menu follows, and it is what keeps the design's four
/// unbacked items — pin, download, add-to-playlist, edit — from appearing as
/// controls that do nothing.
pub struct EntityMenuActions {
    /// «Слушать далее» — the whole entity queued after the current track.
    pub play_next: Action,
    /// «Перемешать».
    pub shuffle: Action,
    /// «Поделиться» — the address on the clipboard.
    pub share: Action,
    /// «Убрать из любимых». `None` where the surface does not *know* whether
    /// the entity is in the library — Home and Search never learn it, and a menu
    /// item that offers to remove something that may not be there is a worse
    /// answer than no item (`design.md` decision 6).
    pub unlike: Option<Action>,
}

/// The actions this surface can perform for this entity, in the design's order.
///
/// `key` prefixes every item's element id, so two cards' menus — or a card's and
/// the hero's — never collide.
#[must_use]
pub fn entity_menu_items(key: &str, actions: EntityMenuActions) -> Vec<ContextMenuItem> {
    let mut items = Vec::new();

    // Group 1: what to do with the tracks. Both are always offered, because both
    // need nothing but the entity's own tracks, which is the same request the
    // card's play control already makes.
    for (suffix, label, icon, action) in [
        ("play-next", PLAY_NEXT, AppIcon::PlayNext, actions.play_next),
        ("shuffle", SHUFFLE, AppIcon::Shuffle, actions.shuffle),
    ] {
        items.push(ContextMenuItem::new(
            SharedString::from(format!("{key}-menu-{suffix}")),
            icon,
            label,
            1,
            move |_, _, cx| action(cx),
        ));
    }

    // Group 2: the library. The filled heart, because the item leaves a state
    // rather than entering one — it is the same silhouette the card's own
    // control is drawing while the menu is open.
    if let Some(unlike) = actions.unlike {
        items.push(ContextMenuItem::new(
            SharedString::from(format!("{key}-menu-unlike")),
            AppIcon::HeartFilled,
            UNLIKE,
            2,
            move |_, _, cx| unlike(cx),
        ));
    }

    // Group 3.
    let share = actions.share;
    items.push(ContextMenuItem::new(
        SharedString::from(format!("{key}-menu-share")),
        AppIcon::Share,
        SHARE,
        3,
        move |_, _, cx| share(cx),
    ));

    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn actions(unlike: bool) -> EntityMenuActions {
        let nothing: Action = Rc::new(|_: &mut App| {});
        EntityMenuActions {
            play_next: Rc::clone(&nothing),
            shuffle: Rc::clone(&nothing),
            share: Rc::clone(&nothing),
            unlike: unlike.then(|| Rc::clone(&nothing)),
        }
    }

    /// The full menu is the three the app can back plus the library item, and
    /// the design's remaining items are absent rather than inert.
    #[test]
    fn a_full_menu_is_four_actions_in_three_groups() {
        let items = entity_menu_items("card", actions(true));

        assert_eq!(items.len(), 4);
        assert_eq!(
            items.iter().map(ContextMenuItem::group).collect::<Vec<_>>(),
            [1, 1, 2, 3]
        );
    }

    /// A surface that cannot answer whether the entity is liked drops the item,
    /// and the rule that survives with it is the divider derivation: two groups
    /// remain, so one rule is drawn rather than two.
    #[test]
    fn a_surface_that_does_not_know_the_like_state_offers_no_library_item() {
        let items = entity_menu_items("card", actions(false));

        assert_eq!(items.len(), 3);
        assert_eq!(
            items.iter().map(ContextMenuItem::group).collect::<Vec<_>>(),
            [1, 1, 3]
        );
    }

    /// Two entities' menus must not share element ids: GPUI keys interaction
    /// state by id, and a collision would route one card's click to another's.
    #[test]
    fn the_key_prefixes_every_item() {
        let first = entity_menu_items("collection-album-1", actions(true));
        let second = entity_menu_items("collection-album-2", actions(true));

        for (a, b) in first.iter().zip(second.iter()) {
            assert_ne!(a.id(), b.id());
        }
    }

    /// Building the menu performs none of it.
    ///
    /// Named for what it checks and no more: it cannot see *which* closure ended
    /// up on which item, because an item's action is only reachable through a
    /// click. That half is pinned where a click exists —
    /// `headless::track_rows::a_card_menu_item_runs_the_action_it_was_given`.
    #[test]
    fn building_the_menu_runs_none_of_it() {
        let ran = Rc::new(Cell::new(false));
        let flag = Rc::clone(&ran);
        let nothing: Action = Rc::new(|_: &mut App| {});
        let items = entity_menu_items(
            "card",
            EntityMenuActions {
                play_next: Rc::new(move |_| flag.set(true)),
                shuffle: Rc::clone(&nothing),
                share: Rc::clone(&nothing),
                unlike: None,
            },
        );

        assert_eq!(items.len(), 3);
        assert!(!ran.get(), "the action ran while the menu was being built");
    }
}
