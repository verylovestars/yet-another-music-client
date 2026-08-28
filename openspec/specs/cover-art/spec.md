# cover-art Specification

## Purpose
TBD - created by archiving change image-loading-cache. Update Purpose after archive.
## Requirements
### Requirement: A cover URI is resolved to a URL in exactly one place

The service returns cover art as a size-templated path carrying a literal `%%` and no scheme. That
template SHALL be resolved by `packages/ymapi` and by nothing else. The crate SHALL expose a named
size set and a resolver that substitutes the template and produces an absolute `https` URL, and no
other package SHALL construct a cover URL, substitute `%%`, or prepend a scheme. A resolver given a
value it cannot turn into a URL SHALL return nothing rather than a broken URL.

#### Scenario: A templated path is resolved

- **WHEN** the resolver is given `avatars.yandex.net/get-music-content/1/2/3/%%` and a size
- **THEN** it returns `https://avatars.yandex.net/get-music-content/1/2/3/<size>`
- **AND** the size appears in the URL in the service's own `WxH` form

#### Scenario: A path with no template is left alone

- **WHEN** the resolver is given a cover path containing no `%%`
- **THEN** it returns that path with a scheme prepended and no substitution performed

#### Scenario: An unusable value resolves to nothing

- **WHEN** the resolver is given an empty or whitespace-only cover path
- **THEN** it returns nothing
- **AND** the caller renders the cover's fallback rather than requesting anything

#### Scenario: The template is written down once

- **WHEN** any package other than `packages/ymapi` is inspected for cover URL construction
- **THEN** none of them substitutes the template, prepends a scheme, or names a size in a URL
- **AND** the only occurrences of the literal `%%` elsewhere are prose describing what the
  resolver does

### Requirement: Cover bytes are fetched through the crate that already owns the network

Cover bytes SHALL be fetched by `packages/ymapi` over its existing pooled HTTP client and its
existing tokio bridge. The workspace SHALL NOT gain a second HTTP client stack, a second TLS
stack, or a third tokio runtime for this purpose. GPUI's own HTTP seam SHALL be left unused: the
application SHALL NOT register an `HttpClient`, and no cover SHALL be fetched by GPUI's asset
loader.

#### Scenario: A cover is fetched

- **WHEN** a cover URL is requested
- **THEN** the request is issued by `packages/ymapi` on its own runtime
- **AND** the result is awaited on a GPUI task without a tokio reactor in scope

#### Scenario: GPUI is never asked to fetch

- **WHEN** the application is constructed
- **THEN** no HTTP client is registered with it
- **AND** no cover reaches GPUI's asset loader as a remote resource

#### Scenario: A failed fetch is a value

- **WHEN** a cover request fails for any reason — refused, not found, timed out, unreachable
- **THEN** the failure is returned as a value
- **AND** nothing panics and nothing is unwrapped

### Requirement: Decoded covers live in a bounded in-memory cache

Decoded cover bitmaps SHALL be held in a cache with a declared byte budget. The cache SHALL account
for a bitmap's cost from its own pixel dimensions and frame count rather than from the size of the
bytes it was decoded from. When admitting a bitmap would exceed the budget, the cache SHALL evict
least-recently-used entries until it fits, and each eviction SHALL release the entry's GPU texture
as well as its host memory. The cache SHALL NOT be unbounded, and it SHALL NOT rely on GPUI's
default asset memoisation, which is never evicted.

#### Scenario: The budget is enforced

- **WHEN** admitting a decoded cover would take the cache over its byte budget
- **THEN** least-recently-used entries are evicted until the new entry fits
- **AND** each evicted entry's texture is dropped, not merely forgotten

#### Scenario: A long scroll does not grow without limit

- **WHEN** far more distinct covers are requested than the budget can hold
- **THEN** the cache's accounted size stays at or below its budget
- **AND** the number of resident entries stops growing

#### Scenario: The budget exceeds any single frame's working set

- **WHEN** the budget is compared against the largest number of covers that can be laid out in one
  frame at their largest requested size
- **THEN** the budget is larger by a stated margin
- **AND** the margin is recorded, so an entry cannot be evicted and immediately re-requested in the
  same frame

#### Scenario: A second request for a resident cover costs nothing

- **WHEN** a cover already in the cache is requested again
- **THEN** the resident bitmap is returned
- **AND** no fetch, no disk read and no decode is started

### Requirement: Encoded covers persist across runs in a bounded disk cache

Fetched cover bytes SHALL be written to a cache directory under the platform cache location, keyed
so that the same cover at the same size resolves to the same file. On a later request the bytes
SHALL be read from disk instead of fetched. The directory SHALL have a declared size budget and
SHALL be pruned to it, oldest first. All disk work — reading, writing, pruning and sizing — SHALL
run off the main thread. A disk cache that is missing, unreadable, unwritable or corrupt SHALL
degrade to the network path and SHALL NOT surface an error or prevent a cover from rendering.

#### Scenario: A cover survives a restart

- **WHEN** a cover fetched in a previous run is requested again after a restart
- **THEN** its bytes are read from the disk cache
- **AND** no network request is issued

#### Scenario: The directory is pruned to its budget

- **WHEN** the cache directory exceeds its size budget
- **THEN** entries are deleted oldest first until it is within budget
- **AND** the pruning runs off the main thread

#### Scenario: A broken disk cache is not a failure

- **WHEN** the cache directory cannot be created, read or written, or a cached file is corrupt
- **THEN** the cover is fetched from the network and rendered
- **AND** no error is shown to the user and no panic occurs

#### Scenario: No disk work happens on the main thread

- **WHEN** any cover is read from, written to, or pruned from the disk cache
- **THEN** the file system call happens on a background task

### Requirement: A cover is requested only when something is drawing it

A cover request SHALL be caused by an element that is actually being laid out, and by nothing else.
No view, ViewModel or command SHALL pre-fetch covers for data that is not on screen. In a windowed
list this means only the rows the list builds for the current range cause requests.

#### Scenario: A windowed list requests only what it builds

- **WHEN** a windowed list of many tracks shows a window of a few rows
- **THEN** only the covers of the rows in that window are requested
- **AND** scrolling to a new range requests that range's covers and no others

#### Scenario: Nothing is fetched ahead of the screen

- **WHEN** a collection is loaded into state
- **THEN** no cover request is issued by the load itself
- **AND** the first request happens when a cover is first laid out

#### Scenario: A surface that opts out fetches nothing

- **WHEN** a surface renders track rows without supplying a cover — the queue popover, or
  designed placeholder content
- **THEN** those rows render their fallback fill
- **AND** no cover request is issued for them

### Requirement: Concurrent fetches are capped and failures are cached

The number of cover fetches in flight at once SHALL be capped at a declared number, with further
requests queued rather than issued. A cover whose fetch failed SHALL be recorded as failed and
SHALL NOT be re-requested while that record is resident, so a missing cover costs one request
rather than one request per frame.

#### Scenario: A burst of requests does not become a burst of connections

- **WHEN** more covers are requested in one frame than the concurrency cap allows
- **THEN** at most the capped number of fetches are in flight
- **AND** the rest are issued as earlier ones complete

#### Scenario: A missing cover is requested once

- **WHEN** a cover's fetch fails and the same cover is laid out again on the next frame
- **THEN** no second request is issued
- **AND** the fallback continues to render

#### Scenario: A failure is retried after eviction

- **WHEN** a failed record is evicted and the cover is laid out again
- **THEN** the fetch is attempted again

### Requirement: A cover has a loading state, a failed state and an empty state, and they all look like the placeholder

Every cover slot SHALL render the box it renders today — the designed size, radius and placeholder
fill — and the image SHALL be drawn inside that box. While a cover is loading, has failed, or was
never supplied, the box SHALL render its fill alone. There SHALL be no spinner, no fade and no
transition, because the app has none: a cover appears drawn or not at all. A cover SHALL NOT change
the size of the element that holds it, and SHALL NOT change any declared row or card height.

#### Scenario: A cover is loading

- **WHEN** a cover has been requested and has not arrived
- **THEN** the box renders its placeholder fill at its designed size and radius
- **AND** no spinner, progress indicator or animation is shown

#### Scenario: A cover failed

- **WHEN** a cover's fetch or decode failed
- **THEN** the box renders the same placeholder fill it renders while loading
- **AND** the failure is not described to the user

#### Scenario: A cover arrives

- **WHEN** a cover finishes loading
- **THEN** the image replaces the fill inside the same box, cropped to fill it and clipped to its
  radius
- **AND** the element's size is unchanged

#### Scenario: Geometry is unaffected

- **WHEN** any list or card renders covers in every state at once — loaded, loading, failed, absent
- **THEN** every row or card has the same height it has with no covers at all

### Requirement: The cover cache is not observable state and is not a ViewModel

The cover cache SHALL be reachable by drawing elements and by nothing else. It SHALL NOT be a
ViewModel, SHALL NOT be read inside any `Render::render`, and SHALL NOT be registered as a global.
Mutating it during a frame therefore mutates nothing any view is subscribed to. The redraw that a
completed load requires SHALL be requested after the frame that discovered the work, never during
it. `packages/ui` SHALL NOT reference the cache, the fetcher or the disk store; its widgets SHALL
accept an optional cover address and nothing else.

#### Scenario: No view subscribes to the cache

- **WHEN** the workspace is searched for a `render` that reads the cover cache
- **THEN** there are no hits

#### Scenario: A completed load redraws after the frame

- **WHEN** a cover finishes loading
- **THEN** the redraw is requested on a later frame rather than during the frame that started the
  load

#### Scenario: The ui package stays ignorant

- **WHEN** `packages/ui` is inspected
- **THEN** it contains no HTTP, no file system access and no reference to the cache type
- **AND** its cover-bearing widgets take an optional address and hand it to an image element

### Requirement: One cache serves every surface, mounted once

The cache SHALL be mounted once, on the shell's root element, so that every image drawn anywhere
beneath it resolves through the same cache. Individual widgets and views SHALL NOT each carry their
own cache or their own mount. The cache SHALL also serve images that are compiled into the binary
rather than fetched, since it intercepts every image below the mount, and those SHALL NOT be
evicted by cover pressure.

#### Scenario: One mount

- **WHEN** the code that ships in a binary is searched for cache mounts
- **THEN** there is exactly one, on the shell's root element
- **AND** any further mount exists only in a test that has to draw in order to reach the cache

#### Scenario: Bundled images still render

- **WHEN** an element draws an image that is embedded in the binary rather than fetched — the
  default avatar
- **THEN** it renders as it does today
- **AND** it is not evicted to make room for a cover

#### Scenario: A new surface inherits covers

- **WHEN** a new view is added under the shell that draws a cover-bearing widget
- **THEN** its covers load with no additional wiring

### Requirement: The requested cover size matches the size it is drawn at

Each cover slot SHALL request the named size closest to, and not smaller than, the size it is drawn
at on a high-density display. A slot SHALL NOT request a size it cannot use. The requested size
SHALL be part of the cache key, so the same artwork at two sizes is two entries rather than one
resized one.

#### Scenario: A small slot requests a small cover

- **WHEN** a 40 px track row cover is requested
- **THEN** the size requested is the smallest named size that still covers 40 px at 2× density

#### Scenario: A large slot requests a large cover

- **WHEN** a shelf card cover of 140 px or more is requested
- **THEN** a larger named size is requested, sufficient for 2× density

#### Scenario: Size is part of the key

- **WHEN** the same artwork is drawn in a track row and in a shelf card
- **THEN** two cache entries exist, one per size
- **AND** neither request is served by the other's bitmap

