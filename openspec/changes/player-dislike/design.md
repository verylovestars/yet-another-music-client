## Context

`LikesVm` (`packages/desktop/src/viewmodel/likes_vm.rs`) is a finished shape, and the dislike is the
same shape a second time. It holds `LikedTracks` (`model/likes.rs:21`) — a four-variant state whose
`Loaded` arm carries the service order *and* a `HashSet` for membership, both from one fetch; a
`LikesBackend` seam (`likes_vm.rs:27`) whose production impl is `LiveLikes` (`:38`) and whose test
impl is `FakeLikes` (`headless.rs:10074`); `ensure_loaded` (`:151`) with `Loading` as its in-flight
guard; `watch_session` (`:190`) reacting to *transitions* so an unrelated `SessionVm` notify cannot
re-fetch; `clear` (`:211`) dropping tasks so a previous account's response cannot land on the next;
`set_liked` (`:262`) mutating-notifying-emitting before the first await and keying its task by id so
a repeat activation is latest-wins; and `revert` (`:320`) putting one id back at its own index from
a `RemovedLike` record (`model/likes.rs:124`).

Two consumers already listen to what it emits. `LikedVm` takes a row out of the Liked screen on
`LikeChanged { liked: false }` (`liked_vm.rs:651`) and puts it back on
`LikeRefused { attempted: false }` (`:668`). That pair of subscriptions is the single most important
fact in this design: **the liked set already has a working "this id stopped being liked, and here is
how to undo that" broadcast**, and a dislike's side effect on the liked set is precisely that event.

`packages/ymapi` wraps the like trio at `client.rs:344`, `:400`, `:427`, all three sharing one guard
pair — `require_account()` (`:163`) for "is there an account at all", then the
`Auth::Account { uid: Some(uid) }` match (`:98`) for "has account status been read", because the
library endpoints are addressed by uid and a client that has not asked does not know it. The
vendored crate carries the dislike endpoints unused: `GetDislikedTracksOptions` →
`GET users/{uid}/dislikes/tracks` returning the same `Library` shape `get_liked_tracks` returns,
`AddDislikedTracksOptions` → `POST users/{uid}/dislikes/tracks/add-multiple` with a comma-joined
`track-ids` form field, and `RemoveDislikedTracksOptions` →
`POST users/{uid}/dislikes/tracks/remove` — note the missing `-multiple`, which is the vendor's
transcription of the service and not a typo to correct.

The design draws the Dislike button in one place only: the transport, 32 × 32, `heart-off` 19, left
of Shuffle, in `$text-on-dark-dim`. It draws no second state for it — the board has four player
states and none of them has a track the account dislikes. `player-bar-layout` fixes that geometry
and renders the glyph inert, stating that dislike and shuffle "SHALL be wired by the changes that
own their behaviour, each by adding a handler to one existing call site without altering any
geometry this specification fixes" (its *The bar names actions it does not yet perform*). This
change is that wiring for dislike, and it therefore adds a requirement rather than rewriting one.

## Goals / Non-Goals

**Goals.** A disliked-track set that is fetched once per session, answers membership in O(1) per
row, survives sign-out, and can be toggled optimistically with a per-id revert — all the guarantees
`track-likes` already gives, for the other opinion. Mutual exclusion that cannot be violated by
construction. One place that decides whether disliking skips. The bar's button and the menu's item
performing the same operation.

**Non-Goals.** A dislikes *screen* or any surface that lists what the account disliked — the service
answers the list and this change fetches it, but only to answer "is this one disliked". A dislike
control in a `TrackRow`, on an entity card or in the queue panel. Filtering disliked tracks out of
search results, the wave or any queue. Undo affordances or toasts: the reverted glyph is the report,
as `track-likes` already states. Any change to the like glyphs, the like fetch, or the like toggle's
own semantics.

## Decisions

### 1. One ViewModel holds both sets; the model's set type is renamed, not duplicated

`LikesVm` gains `disliked: TrackIdSet` beside `liked: TrackIdSet`, a second `Task` for the second
fetch, and the commands `ensure_loaded` already implies. `model::LikedTracks` becomes
`model::TrackIdSet` and `model::RemovedLike` becomes `model::RemovedId`, in a file renamed
`model/track_id_set.rs` — a mechanical rename across roughly forty sites that the compiler checks
completely and that changes no behaviour, no variant and no method body.

The reason is mutual exclusion. A dislike must, in **one** command, before **one** `cx.notify()` and
before the first await: add to the disliked set, remove from the liked set, and remember enough to
undo both if the request is refused. With one owner that is four lines and one borrow. With two
entities it is `DislikesVm` reaching into `LikesVm::global(cx).update(..)` mid-command — legal in
GPUI (nesting an update on a *different* entity is fine, AGENTS.md *Failures that are silent*) but
it splits one invariant across two revert paths that can disagree, and it puts the pair of them in
an order that has to be got right twice.

The second reason is that the broadcast already exists. Emitting `LikeChanged { liked: false }` from
the command that records the dislike is what makes the Liked screen drop the row, and
`LikeRefused { attempted: false }` is what makes it come back — both handlers already written and
already tested (`liked_vm.rs:651-680`). A separate `DislikesVm` would either re-emit those events
from a second entity, so `LikedVm` would need a second subscription to the same two event types, or
invent a parallel pair that means the same thing.

*Alternative rejected — a `DislikesVm` mirroring `LikesVm`.* Around four hundred lines duplicated,
including the parts that are subtle rather than long: `prune_finished_tasks`'s no-op-waker poll
(`likes_vm.rs:354`), the session-watch transition edge, the restore-at-index record. A duplicate of
a subtle thing is a second place for it to be subtly wrong, and the tests would have to be written
twice to notice.

*Alternative rejected — a generic `OpinionVm<K>` over a marker type.* It buys nothing the second
field does not: there are exactly two opinions, the service is not going to grow a third, and the
generic would have to carry two globals, two event types and two backend methods anyway — a type
parameter over a set of size two.

*Alternative rejected — keeping the name `LikedTracks` for both sets.* `disliked: LikedTracks` is a
field whose type contradicts its name at every use site. The rename is the cheap half of this
decision; the compiler finds every site and none of them changes meaning.

The ViewModel keeps the name `LikesVm`. The service's own noun for the pair is likes/dislikes under
one umbrella, and renaming the entity would touch every call site in `headless.rs` for no
correctness gain. Its doc comment says it owns both.

### 2. Two sets, two guards, one `ensure_loaded` and one `clear`

`ensure_loaded` starts both fetches; each is guarded by its own state's `is_loaded() || is_loading()`
and each lands in its own state, so a failed dislike fetch cannot present as an empty dislike set
*or* disturb the likes. `clear` empties both and drops both tasks. `watch_session` is unchanged —
it already calls exactly those two commands, so the disliked set follows the account for free and no
second subscription is registered.

Two requests per session rather than one is the cost. It is one extra GET, issued alongside a fetch
that already happens, guarded so it happens once; the alternative — fetching dislikes lazily when
the bar first needs them — puts a request in the frame a track starts playing and makes the button's
first appearance depend on a round trip.

### 3. The skip lives on `PlayerVm`, and both surfaces route through it

```rust
// viewmodel/player_vm.rs
pub fn set_track_disliked(&mut self, track_id: &str, disliked: bool, cx: &mut Context<Self>) {
    // `set_disliked` answers whether it *applied*: it is a no-op against a set
    // that never loaded and against an id already in the asked-for state.
    let applied = LikesVm::global(cx)
        .update(cx, |likes, cx| likes.set_disliked(track_id, disliked, cx));

    // The **loaded** track, not the queue's cursor: `show_track` moves one
    // without the other, and the track the user is looking at is the one the
    // control is about. The queue is asked separately, because a queue standing
    // elsewhere has nothing to advance past.
    let is_loaded_track = self.track.as_ref().is_some_and(|track| track.id == track_id);

    if applied && disliked && is_loaded_track && self.queue.current_id() == Some(track_id) {
        self.next_track(cx);
    }
}

pub fn toggle_track_disliked(&mut self, track_id: &str, cx: &mut Context<Self>) { .. }
```

`LikesVm` cannot make this decision: it has no queue, and `PlayerVm` is not a global it could read
even if it wanted one — the track menu is handed the player entity explicitly
(`views/track_menu.rs:240`). A view could make it, but then the bar's button and the menu's item
would each carry a copy of the rule and could drift; the whole reason `track_menu_items` exists is
that five surfaces deciding the same thing is five chances to disagree (`track_menu.rs:1-6`).

The four conjuncts are four different facts and none of them implies another. `applied` is the
service-facing one: skipping on an unrecorded dislike takes the music away and leaves nothing behind
to show for it, and it is also what makes `Не нравится` on an already-disliked track move nothing.
`disliked` keeps a removal from advancing. `is_loaded_track` is what the transport's own control is
about. The queue check is what makes the advance meaningful at all.

`next_track` (`player_vm.rs:552`) already stops at the end of the queue unless repeat says to wrap,
and stopping is explicitly not a failure there. So "skip when there is an upcoming track" needs no
extra condition: disliking the last track of a non-repeating queue stops playback, which is the
right answer — the user just said they do not want to hear it. Disliking a track that is *not* the
loaded one, from a menu three screens away, moves nothing.

*Alternative rejected — no skip.* The reference app skips, and a dislike that leaves the disliked
track playing is a control that agrees with the user and then ignores them.

*Alternative rejected — skip only when `upcoming_count() > 0`.* It re-derives, in a second place,
the rule `Queue::next_index(repeat)` already owns, and it gets repeat wrapping wrong.

### 4. The disliked button's second colour is `text-on-dark`, not a red

The design draws only the off state, so the on state is chosen here. `text-on-dark` is what this
exact cluster already means by "this mode is on": Repeat is `text-on-dark-dim` at rest and
`text-on-dark` in an active mode, in the same row at the same size (`player-bar`, *The Output
cluster owns repeat, volume and the queue*). The glyph stays `heart-off` in both states, so the
control does not change silhouette, jump or resize when it toggles — the same rule the like control
is held to.

*Alternative rejected — `like-active` (the red).* `track-likes` states that red means liked, on
every surface, in both appearances. A red `heart-off` beside a red `heart-filled` in the same 6 px
gap is two opposite opinions in one colour.

*Alternative rejected — `accent`.* Already means transport and active-element elsewhere in this bar;
the play button and the progress fill are both `accent` and sit centimetres away.

### 5. `Не нравится` becomes the dislike

The item's label has always been the reference app's word for the dislike. It is currently wired to
`set_liked(id, false)` (`track_menu.rs:263-266`), which is the un-like. Rewiring it to
`set_track_disliked(id, true)` makes it perform its label, and mutual exclusion means it still
satisfies what `track-likes` promised — the track ends up not liked — while also doing the thing the
user asked for. `Нравится` stays `set_liked(id, true)`, which now also clears any dislike.

The pair splits its condition. `Нравится` keeps `context.likeable` — the liked set's own
loaded-ness, the condition the row's heart is drawn under. `Не нравится` gets a second one,
`context.dislikeable`: an `Authenticated` session **and** a loaded *disliked* set.

The first draft of this section argued the pair could keep one condition, on the grounds that
`Не нравится` is a named outcome rather than a toggle and so needs no current state to be correct.
That is true of the *label* and false of the *command*. `LikesVm::set_disliked` records nothing
against a set that is `Idle`, `Loading` or `Failed`, because `TrackIdSet::with` answers `None` for
every arm but `Loaded` — and §2 exists precisely so the two sets can be in different arms. A menu
gated on the likes alone therefore listed an item that, after a failed dislike fetch, wrote nothing
down; on the loaded track it also *skipped* it, because the skip was keyed to the caller's intent.
Two independently guarded sets get two conditions, which is the same rule §2 states for the fetches
applied to the surfaces that read them.

The skip is keyed to what the command did, not to what the caller asked for: `set_disliked` answers
`bool` — whether the set moved and a request went out — and `PlayerVm::set_track_disliked` advances
only on `true`. The condition on the menu item and the condition on the skip are then two answers to
the same question, and neither is load-bearing alone.

### 6. The ymapi trio is three copies of an existing method, and the paths are pinned

The three new methods are the like three with the vendor's options types swapped. Nothing about a
call whose whole effect is remote can be observed inside `cargo test`, so what the tests pin is what
is pinnable: the guards (anonymous → `RequiresAccount`; authenticated-but-unread →
`RequiresAccount`) and the addresses, read straight off the vendored `Endpoint::path()` impls the
way `the_like_calls_build_the_documented_paths` (`client.rs:1822`) reads `likes_path`. The removal
address is `dislikes/tracks/remove` where every sibling is `…-multiple`; a test that asserts the
symmetric form would pass against a wrong constant, so the test asserts the vendor's own `path()`
output and would fail loudly if a crate update changed it under us.

## GPUI constraints that shape this

- **Commands mutate and notify; views forward intent.** The whole optimistic flip — both sets, the
  notify and both emits — happens in `LikesVm::set_disliked` before the first await, so the two
  glyphs answer in the frame the click happened in. The bar's handler calls
  `player.update(cx, |p, cx| p.toggle_track_disliked(&id, cx))` and nothing else.
- **A dropped `Task` cancels the work, a dropped `Subscription` stops delivery.** The second load
  task is a named field, not a `_` binding; the per-id mutation map is the existing one and stays
  keyed by id, so a dislike of A cannot cancel a like of B.
- **Reading in `render` is the subscription.** The bar reads `LikesVm::global(cx).read(cx)` for the
  disliked answer the same way it reads it for the liked one; no observation is registered and none
  is needed.
- **Re-entrancy.** `PlayerVm::set_track_disliked` updates `LikesVm` — a *different* entity — from
  inside its own update, which is allowed, using the inner context from the closure. It must not
  then read `LikesVm` back through the outer context in the same command.
- **Alpha-mask svg tinting.** `heart-off` is drawn by `player-bar-layout`; this change only sets
  `text_color` on the glyph element itself for the two states, because an `svg` with no colour on
  itself paints nothing and does not inherit one.
- **No z-index, no sticky, no backdrop filter** — nothing here stacks or overlays.

## Risks / Trade-offs

- [Three pending changes touch `player-bar`'s transport] → this one's delta is **ADDED only** and
  restates none of `player-bar-layout`'s geometry
  (`openspec/changes/player-bar-layout/specs/player-bar/spec.md:107`), so the merged spec is the
  union in any archive order and `player-shuffle-mode` can wire the shuffle glyph the same way.
  `player-bar-layout`'s absence scenario keys the dislike control to the *liked* set loading; this
  change's requirement keys it to the *disliked* set. The two coincide in practice because one
  `ensure_loaded` starts both fetches (§2), and the merged spec says so — but if the fetches ever
  diverge, the disliked-set condition is the binding one, because it is what the control reads.
- [The rename touches files this change has no other business in] → it is compiler-checked, lands in
  its own task (§2.1) with no behaviour change, and `git diff` for it is name-only.
- [Mutual exclusion is asserted locally but enforced remotely] → if the service ever stops removing
  the like when a dislike is added, the local sets would be right about intent and wrong about the
  account until the next session. The same end-to-end gap `LikesVm::toggle`'s doc comment already
  records for double activations (`likes_vm.rs:227-238`); closing it needs a read-back the service
  does not offer.
- [Disliking the playing track both mutates and skips, so one click makes two visible changes] →
  it is what the reference app does and what the user asked for; the skip is conditional on the
  disliked id actually being the loaded one, so a menu dislike from a list never moves the music.
- [Two extra requests per session] → one GET at sign-in, guarded once, beside a fetch that already
  happens.

## Open Questions

None blocking. One deliberate omission: nothing lists the disliked tracks back to the user, because
the design draws no surface for it; the fetched order is kept only so the set answers membership and
so a refused un-dislike can restore an id at its own index.
