# Releasing Wingy

Use the gated release workflow below. Library, example and benchmark locks stay
local and ignored; generate and validate them without adding them to Git.


The publisher inspects each archive before uploading. LICENSE and README must
contain actual file contents, never link stubs such as `../LICENSE`. Preserve
Git symlink and executable modes when renaming paths. A reversible archive check
is available as `python scripts/release.py --check-package wingy-core`.

`release.json` is the explicit dependency order and namespace allowlist. Wingy and its platform packages use the version in `[workspace.package]` in the root `Cargo.toml`. Support packages with independent versions retain their own versions.

1. Choose an unpublished version. Update the workspace version, exact internal dependencies, source, release notes and local Cargo.lock resolution. Run CI and `python scripts/release.py`.
2. Commit the release changes and tag the exact clean commit with the `wingy-v<version>` tag printed by the script. Check that the tag does not already exist.
3. Push the tag. Release reuses the full CI workflow before publishing dependency-first.
4. `CARGO_REGISTRY_TOKEN` must allow publishing and creation of these crate names.
5. Confirm registry versions and GitHub release artifacts before updating consumers and the README dependency example.

Namespaced tags preserve inherited upstream tags without moving their historical references.
Already-published versions are never overwritten. Cross-target packages require the successful
platform jobs of the same Actions release run before host verification may be skipped.

On Windows, all Cargo homes, targets and compiler temporary files belong under D:/BuildCache.
The daily/manual sync workflow updates only `upstream-main`, never maintained `main`.

To retry an existing tag after a workflow-only repair, dispatch Release from main
with that tag. Checks and publication both use its frozen commit; the tag is not
moved. The initial archive gate checks the dependency-free DPI package; the
publisher checks every remaining archive after its prerequisites are published.
Windows checkouts preserve tracked symlinks so archives contain real license
and README contents. All platform jobs remain required in the same release run.
