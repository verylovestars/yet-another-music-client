## Context

GPUI constraints that shape everything below: there is no z-index, no `position: sticky` and no
backdrop filter, elements are rebuilt from scratch every frame, and `svg()` is an alpha mask tinted
by the element's own computed text colour rather than by an inherited one. A windowed list
(`gpui_component::v_virtual_list`) handles its own wheel events and must not be nested inside a
scrolling ancestor, because GPUI's scroll listeners are bubble-phase without `stop_propagation`
(`openspec/changes/render-performance/specs/render-performance/spec.md:57-68`,
`packages/desktop/src/views/page.rs:21-45`).

The Tracks tab already renders through `windowed_route_page` + `v_virtual_list`, with item 0 carrying
the toolbar, the gap below it and the unlike-failed notice, and one item per row after it
(`packages/desktop/src/views/collection.rs:213-293`, `344-373`).

## Decision 1 — the field is part of the windowed list's header item, not the page header

The design puts the field inside the scroll area, between the toolbar and the list, at the same inset
and width as both. The shipped requirement *"Toolbar is not pinned"* already forbids lifting the
toolbar out of the scrolling content, and the field sits below the toolbar; lifting only the field
would reorder the design. So it joins item 0, whose height becomes
`TOOLBAR_HEIGHT + BODY_GAP + FILTER_HEIGHT + BODY_GAP (+ NOTICE_HEIGHT)`.

**What this costs:** scrolling far enough down unmounts item 0, which unmounts the `Input` element.
The buffer is unaffected — it lives in an `Entity<InputState>` the view owns, not in element state —
but keyboard focus is dropped for an element that was not rendered last frame. Scrolling away from a
field you are typing into and expecting to keep typing into it is not a real gesture, and the
alternative costs more: pinning the field would need a second scroll container above a self-scrolling
list, which is exactly the nesting the render-performance rule forbids, or a header slot that
`page-header` spec'd away when Search moved to its own route (`packages/desktop/src/views/page.rs:5-9`).

**Rejected:** making the field its own item above the toolbar item. `v_virtual_list` derives its item
count from the size vector, so every extra item widens the range arithmetic and the header would be
split across two items for no gain — item 0 is already a composite by design.

## Decision 2 — the filter is state on the ViewModel; the buffer is never written by code

`InputEvent::Change` is the only writer of the filter, exactly as Search wires it
(`packages/desktop/src/views/search.rs:248-262`). Nothing writes back into the buffer, and no code
path calls `InputState::set_value`.

That is a deliberate boundary rather than an omission. `set_value` needs a `&mut Window`
(`gpui-component-0.5.1/src/input/state.rs:599-604`), and the two places that would want to clear the
filter — the session observer and a reload — have a `Context` and no `Window`
(`packages/desktop/src/views/collection.rs:147-170`). Code that cleared the ViewModel's filter from
there without clearing the buffer would leave the field displaying a query that is not applied, which
is worse than either. So the filter survives a tab switch, a sign-out and a reload, and the field
survives with it, still displaying the text that is still in force. Escape empties the buffer
(`clean_on_escape`), which emits `Change`, which clears the filter through the one path.

**Consequence, accepted:** signing out and back in leaves the previous filter applied. The field is
rendered and shows the query, so nothing is hidden; and the alternative — a second writer of the
buffer — is what makes a field and its state drift apart.

## Decision 3 — the visible set is memoised, and an empty filter allocates nothing

The measured rule in this codebase is that anything per-row inside `render` is paid every frame
during a scroll: `queue_ids` exists because copying the id list per row cost ~1.88 million string
allocations a frame at 1370 rows (`packages/desktop/src/model/library.rs:45-61`), and `ItemSizes`
exists because a row-count-sized `Vec` per frame is not acceptable either
(`packages/desktop/src/views/collection.rs:96-134`).

So `CollectionVm` holds the visible rows and their queue ids as `Rc` handles, recomputed on exactly
two triggers — the filter changed, or the library was replaced (load, batch, unlike, restore, clear)
— and `render` clones the handles. **With an empty filter the memo holds the library's own handles**,
so the unfiltered screen, which is the common one, does no filtering work and allocates nothing.

**Rejected:** computing the filter inside the windowed builder for the visible range only. It sounds
cheaper and is wrong: the item count comes from the size vector, which needs the *total* number of
matches before any range exists.

## Decision 4 — matching rule: trimmed, case-insensitive, `ё`-folded, over title and artists

A field placed above a list of "title / artist" rows is read as searching what those rows show, so
both fields are matched and nothing else — not the duration, not the id.

`ё` is folded to `е` on both sides because the catalogue is Russian and both spellings are in live
use: `Ёлка`, `Всё как у людей`. A user who types `елка` and is told their collection has no such
track has been told something false by a rounding decision. The fold is one `char` replacement in the
same pass as the lowercasing, applied identically to the query and to the row, so it cannot make the
two sides disagree.

Lowercasing is `to_lowercase`, not `to_ascii_lowercase`: the latter is a no-op on Cyrillic, which is
the alphabet this screen is mostly filled with.

**Rejected:** fuzzy or subsequence matching. It changes what "no matches" means — a subsequence
matcher answers almost every short query with almost every row — and the design draws no ranking,
no score and no highlight to make the result legible.

## Decision 5 — with a filter, the count and the pill describe the visible rows

The shipped requirement derives the count from loaded ids and pins it stable while metadata
hydrates, so the number does not creep upward as batches land. Both properties are right for an
unfiltered list and neither survives a filter: the ids include tracks that do not match, and the
matched *rows* are exactly what hydration reveals.

With a non-empty filter the count states the number of matched rows and the Play-All pill queues
those rows' ids in the displayed order. The Russian agreement rule is untouched — it is applied to a
different number, not replaced. The count *does* climb as batches land while a filter is active, and
that is the honest reading: it is the number of matches found so far, and it is the number of tracks
the pill will play.

**Rejected:** leaving the toolbar unfiltered. `"Слушать всё"` beside `"128 треков"` above three rows
either lies about the count or plays 125 tracks the user filtered away.

## Decision 6 — no matches is a state of its own

Three surfaces already share the "two lines" shape — unimplemented, empty collection, anonymous
(`packages/desktop/src/views/collection.rs:592-615`) — and this is a fourth: `"Ничего не найдено"` over
`"Попробуйте изменить запрос"`. Copy is beyond the design, which draws no such state, and is recorded
here for that reason.

It must not reuse `"В коллекции пока нет треков"`: the collection is not empty, and telling someone
their library is empty because they typed four characters is the same class of error as rendering a
network failure as an empty list — the error `LibraryState`'s four variants exist to prevent.

The field stays rendered in this state. It is the only control that can leave it.

## Decision 7 — the field is drawn only where there is something to filter

It renders on `Треки`, and only when the library is loaded and non-empty — including when the filter
currently matches nothing, since it is the way out of that state. Loading, failed, genuinely empty,
anonymous and the three unimplemented tabs draw no field, on the same reasoning the toolbar's actions
cluster is absent rather than disabled when there is nothing to play.

## Decision 8 — a filter change resets the scroll offset; nothing else new does

`reset_scroll` is called from exactly three places today — a tab switch, a session change and a retry
— because those are the cases where the previous offset describes a list that no longer exists
(`packages/desktop/src/views/collection.rs:188-197`). A filter change is a fourth: the list length
changes under the reader, and an offset 400 rows into an unfiltered library would land past the end
of a three-row match set. Hydration batches still do not reset it, filtered or not.
