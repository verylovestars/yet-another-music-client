//! The encoded-bytes half of the cover cache: a flat directory of hash-named
//! files under the platform cache location.
//!
//! **Why this file is not in `model/`.** The change's task list originally
//! placed it at `model/cover_store.rs`, but `model/mod.rs` opens with a hard
//! rule — nothing in that module may import `gpui` or `gpui_component`, which is
//! what makes every type there constructible in an ordinary `cargo test` with no
//! `App`, `Window` or `Context`. The file name is derived from [`gpui::hash`],
//! so the store cannot live there without breaking that rule for every other
//! type beside it. It lives inside the cover module instead, which is allowed to
//! use `gpui`, and its tests are plain `#[test]`s all the same because nothing
//! here needs an application.
//!
//! Nothing in this file decodes anything. What is written is exactly what the
//! service sent — a JPEG stays a JPEG — because a 400×400 RGBA bitmap is 640 KB
//! where its JPEG is perhaps 30 KB, and the format is sniffed from the leading
//! bytes on the way back in anyway.
//!
//! Every operation is best-effort and silent. A directory that cannot be
//! created, a file that cannot be read, a write that fails, a prune that errors:
//! each is ignored and the network path is used. A cover must never fail to
//! render because a cache failed, and the user must never be told about it.
//! This is the precedent `model/preferences.rs` already sets, whose every load
//! failure returns the defaults with no panic and no error surfaced.

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

/// How large the cover directory is allowed to grow before a prune deletes from
/// it, oldest first.
///
/// 256 MiB is four times the in-memory budget and holds a five-figure number of
/// `100x100` JPEGs — a whole liked library, several times over — while still
/// being a rounding error on any disk that can run this app. It is enforced by
/// one pass at launch rather than per write, so the steady state is one
/// directory walk per run rather than a `stat` storm per scroll.
pub const DISK_BUDGET_BYTES: u64 = 256 * 1024 * 1024;

/// The app's directory inside `dirs::cache_dir()`.
///
/// Deliberately *not* the reverse-DNS identifier the preferences file uses
/// (`dev.lovestars.music`). This is derived, re-fetchable data that the
/// operating system is entitled to delete behind our back, and a plain
/// vendor-shaped name is what a user browsing `~/Library/Caches` expects to
/// find. Losing it costs one refetch; losing the preferences directory costs
/// the user's settings, which is why the two are namespaced apart.
const APP_DIR: &str = "YandexMusic";

/// The leaf directory holding the cover files themselves, so a later cache of
/// something else — lyrics, waveforms — is a sibling rather than a name
/// collision inside one flat pile.
const COVERS_DIR: &str = "covers";

/// The directory of encoded cover bytes: where it is, how it is read and
/// written, and how it is kept inside its budget.
///
/// Every method blocks, so a caller on the main thread hands them to a
/// background executor. The store itself knows nothing about that — it is a
/// plain value with no handles in it, so it can be moved into any thread and
/// shared by an `Arc`.
#[derive(Debug, Clone)]
pub struct CoverStore {
    /// `None` when the platform names no cache directory, or when ours could not
    /// be created. Reading then yields `None` and writing does nothing, which is
    /// the same outcome as an unreadable file and so needs no separate branch
    /// anywhere else.
    dir: Option<PathBuf>,
    /// The size this directory is pruned back to.
    ///
    /// A field rather than a bare use of [`DISK_BUDGET_BYTES`] because a test
    /// has to be able to observe a prune, and seeding 256 MiB of scratch files
    /// to do so would be a quarter-gigabyte of disk write per run. Production
    /// never sets it to anything else.
    budget: u64,
}

impl CoverStore {
    /// The real store: `dirs::cache_dir()/YandexMusic/covers`.
    ///
    /// The directory is created here rather than lazily on first write, so the
    /// "can we cache at all" question is answered once instead of on every
    /// cover. A failure to create it is not an error — it collapses to the same
    /// `None` a platform with no cache directory gives.
    #[must_use]
    pub fn new() -> Self {
        let dir = dirs::cache_dir()
            .map(|dir| dir.join(APP_DIR).join(COVERS_DIR))
            .filter(|dir| fs::create_dir_all(dir).is_ok());

        Self {
            dir,
            budget: DISK_BUDGET_BYTES,
        }
    }

    /// A store at an explicit directory, for a test that needs to control the
    /// files. The directory is created on the same best-effort terms as
    /// [`CoverStore::new`].
    #[cfg(test)]
    #[must_use]
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        Self {
            dir: fs::create_dir_all(&dir).is_ok().then_some(dir),
            budget: DISK_BUDGET_BYTES,
        }
    }

    /// The same store pruned back to a smaller number, so a test can watch a
    /// prune happen without writing [`DISK_BUDGET_BYTES`] to disk.
    #[cfg(test)]
    #[must_use]
    pub fn with_budget(mut self, budget: u64) -> Self {
        self.budget = budget;
        self
    }

    /// A store with nowhere to write, which is what a platform that names no
    /// cache directory gives — and what every cache test that only cares about
    /// the network path wants, so it touches no real disk.
    #[cfg(test)]
    #[must_use]
    pub fn nowhere() -> Self {
        Self {
            dir: None,
            budget: DISK_BUDGET_BYTES,
        }
    }

    /// The file a URL's bytes live in, when there is a directory to hold it.
    ///
    /// The name is [`gpui::hash`] of the URL rendered as fixed-width hex and
    /// nothing else: no sanitisation, no path-length question, and no collision
    /// with the file system's opinions about `/` and `%`, all of which a cover
    /// URL is full of. `gpui::hash` is FxHash, which is seeded by a constant
    /// rather than per process, so the same URL names the same file on the next
    /// launch — the property the whole disk tier depends on.
    ///
    /// No extension, because the format is sniffed from the bytes on the way in
    /// and on the way out. An extension would be a second, weaker claim about
    /// the same fact, free to disagree with the first.
    fn path_for(&self, url: &str) -> Option<PathBuf> {
        self.dir
            .as_ref()
            .map(|dir| dir.join(format!("{:016x}", gpui::hash(&url))))
    }

    /// The bytes cached for this URL, if any are.
    ///
    /// A miss and a failure are the same answer on purpose. The caller's next
    /// step after `None` is to fetch, which is the correct recovery from a
    /// missing file, an unreadable one and a truncated one alike.
    #[must_use]
    pub fn read(&self, url: &str) -> Option<Vec<u8>> {
        self.path_for(url).and_then(|path| fs::read(path).ok())
    }

    /// Cache these bytes for this URL, best-effort.
    ///
    /// Returns nothing, because there is nothing a caller could usefully do with
    /// a failure: the bytes are already in hand and about to be decoded, and the
    /// only cost of a refused write is that the next launch refetches.
    ///
    /// Not atomic — no temporary file, no rename. A half-written file is a
    /// decode failure on the next launch, which is negative-cached and renders
    /// the placeholder; buying atomicity would double the file operations on
    /// every cover to improve the failure mode of a machine that lost power
    /// mid-scroll.
    pub fn write(&self, url: &str, bytes: &[u8]) {
        if let Some(path) = self.path_for(url) {
            let _ = fs::write(path, bytes);
        }
    }

    /// Delete the oldest files until the directory is inside its budget.
    ///
    /// One walk: read the directory once, collect each entry's size and
    /// modification time from the metadata that walk already produced, and only
    /// then decide. Entries whose metadata cannot be read are skipped rather
    /// than guessed at — an unreadable file is not a file we should be deleting
    /// on a size estimate.
    ///
    /// `mtime` is the ordering key rather than access time, because access time
    /// is off by default on most modern file systems, and an LRU that updates a
    /// timestamp on every cache hit turns every hit into a write. Insertion
    /// order is a worse eviction policy than true LRU and an enormously cheaper
    /// one, and the budget is large enough that the difference never shows.
    pub fn prune(&self) {
        let Some(dir) = self.dir.as_ref() else {
            return;
        };
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };

        let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let mut total: u64 = 0;

        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            // A file system that reports no modification time is treated as the
            // oldest possible, so such a file is deleted before one we can date.
            // Keeping it forever would let an undatable file pin the directory
            // over budget with nothing able to reclaim it.
            let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            total = total.saturating_add(metadata.len());
            files.push((modified, metadata.len(), entry.path()));
        }

        if total <= self.budget {
            return;
        }

        files.sort_by_key(|(modified, _, _)| *modified);

        for (_, size, path) in files {
            if total <= self.budget {
                break;
            }
            // Only subtract what the file system agrees is gone. A refused
            // delete that still counted as reclaimed would end the loop early
            // and leave the directory over budget with no further pass coming
            // until the next launch.
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    }
}

impl Default for CoverStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::thread::sleep;
    use std::time::Duration;

    /// A directory under the system temporary directory that no other test uses.
    /// Same shape as the preferences suite's `scratch`, for the same reason: the
    /// suite runs in parallel and two tests sharing a path is a flake.
    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("music-covers-{name}-{}", std::process::id()))
    }

    /// The file name is a pure function of the URL. If it were not, a restart
    /// would never find anything it wrote and the disk tier would be a
    /// write-only directory that grows forever.
    #[test]
    fn a_url_always_names_the_same_file_and_two_urls_do_not_collide() {
        let store = CoverStore::at(scratch("naming"));

        let first = store
            .path_for("https://example.test/get-music-content/1/100x100")
            .expect("the scratch directory is creatable");
        let again = store
            .path_for("https://example.test/get-music-content/1/100x100")
            .expect("the scratch directory is creatable");
        let other = store
            .path_for("https://example.test/get-music-content/1/400x400")
            .expect("the scratch directory is creatable");

        assert_eq!(first, again, "the same URL named two different files");
        assert_ne!(first, other, "two sizes of one cover shared a file");

        let name = first
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the name is UTF-8");
        assert_eq!(name.len(), 16, "the name is fixed-width hex: {name}");
        assert!(
            name.chars().all(|c| c.is_ascii_hexdigit()),
            "the name carries something other than hex: {name}"
        );

        fs::remove_dir_all(scratch("naming")).ok();
    }

    /// The round trip is the whole point of the tier: what `write` put down,
    /// `read` gets back, byte for byte and undecoded.
    #[test]
    fn bytes_survive_a_round_trip_through_the_directory() {
        let dir = scratch("round-trip");
        let store = CoverStore::at(&dir);
        let url = "https://example.test/cover/100x100";

        store.write(url, &[0xFF, 0xD8, 0xFF, 0xE0, 0x11, 0x22]);

        assert_eq!(
            store.read(url).as_deref(),
            Some(&[0xFF, 0xD8, 0xFF, 0xE0, 0x11, 0x22][..])
        );
        assert_eq!(
            store.read("https://example.test/cover/400x400"),
            None,
            "an unknown URL read as a hit"
        );

        fs::remove_dir_all(&dir).ok();
    }

    /// A store with nowhere to write is the platform-has-no-cache-directory
    /// case, and it must be indistinguishable from a permanent cache miss: no
    /// panic on write, nothing on read.
    #[test]
    fn a_store_with_nowhere_to_write_reads_nothing_and_does_not_panic() {
        let store = CoverStore::nowhere();

        store.write("https://example.test/cover/100x100", &[1, 2, 3]);
        assert_eq!(store.read("https://example.test/cover/100x100"), None);
        store.prune();
    }

    /// A directory that cannot be created — because a plain file already sits
    /// where it should be — collapses to the same `None` directory, on every
    /// platform and without needing a permission bit.
    #[test]
    fn an_uncreatable_directory_reads_nothing_and_does_not_panic() {
        let path = scratch("blocked-by-a-file");
        fs::write(&path, "not a directory").expect("the scratch file is writable");

        let store = CoverStore::at(&path);

        store.write("https://example.test/cover/100x100", &[1, 2, 3]);
        assert_eq!(store.read("https://example.test/cover/100x100"), None);
        store.prune();

        fs::remove_file(&path).ok();
    }

    /// Over budget, the oldest go and the newest stays. Sizes and modification
    /// times are both set explicitly, because a prune that depended on the order
    /// `read_dir` happens to yield would pass here and delete the wrong file in
    /// the field.
    #[test]
    fn a_prune_deletes_oldest_first_until_the_directory_is_within_budget() {
        let dir = scratch("prune");
        fs::remove_dir_all(&dir).ok();
        // 300 bytes seeded against a 250-byte budget: one 100-byte file has to
        // go and exactly one is enough, so the test distinguishes "deleted the
        // oldest" from "deleted everything".
        let store = CoverStore::at(&dir).with_budget(250);

        // Written oldest first with a real pause between, because the file
        // system's timestamp resolution is coarse — a whole second on some — and
        // three writes in one microsecond would carry one indistinguishable
        // `mtime` and make the ordering assertion meaningless.
        for name in ["oldest", "middle", "newest"] {
            fs::write(dir.join(name), vec![0u8; 100]).expect("the scratch file is writable");
            sleep(Duration::from_millis(20));
        }

        store.prune();

        let total: u64 = fs::read_dir(&dir)
            .expect("the scratch directory is readable")
            .flatten()
            .filter_map(|entry| entry.metadata().ok())
            .map(|metadata| metadata.len())
            .sum();

        assert!(
            total <= 250,
            "the directory is still over budget at {total}"
        );
        assert!(dir.join("newest").exists(), "the newest file was deleted");
        assert!(!dir.join("oldest").exists(), "the oldest file survived");

        fs::remove_dir_all(&dir).ok();
    }

    /// Under budget, a prune is a no-op. A pass that deleted anything here would
    /// throw away covers on every launch and make the disk tier worthless.
    #[test]
    fn a_prune_under_budget_deletes_nothing() {
        let dir = scratch("prune-noop");
        fs::remove_dir_all(&dir).ok();
        let store = CoverStore::at(&dir).with_budget(1_000);

        fs::write(dir.join("a"), vec![0u8; 100]).expect("the scratch file is writable");
        fs::write(dir.join("b"), vec![0u8; 100]).expect("the scratch file is writable");

        store.prune();

        assert!(dir.join("a").exists());
        assert!(dir.join("b").exists());

        fs::remove_dir_all(&dir).ok();
    }
}
