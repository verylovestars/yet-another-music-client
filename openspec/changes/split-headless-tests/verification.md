# Verification

- Pre-split inventory: 338 headless tests. See `test-inventory-before.txt`.
- Post-split inventory: 338 headless tests. See `test-inventory-after.txt`.
- Function-name and test-macro pairs: exact match; no missing or duplicate tests.
- `cargo check -p desktop`: passed.
- `cargo check -p desktop --tests`: passed.
- `cargo fmt --all --check`: passed.
- `cargo clippy -p desktop --all-targets -- -D warnings`: passed.
- `cargo test -p desktop`: 641 passed, 0 failed.
- Domain filters passed: `reactivity`, `collection`, `session`, `theme`, `search`, `player`, `home`, `settings`, `likes`, `playlists`, `track_rows`, `liked`, and `library`.
- `openspec validate split-headless-tests --strict`: passed.
- Cargo manifests and lockfile: unchanged.
