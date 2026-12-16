# Contributing to ui-behaviors

This guide covers setting up a checkout, what each check proves, and how a change lands.

## Prerequisites

- **Rust through rustup.** `rust-toolchain.toml` pins Rust 1.99.1 with rustfmt, clippy and the
  `wasm32-unknown-unknown` target for the gallery's web build, and `rustup toolchain install` in
  the checkout installs it. `scripts/msrv.sh` also installs Rust 1.88 and 1.98, the oldest each
  crate names.
- **mise** for the other tools. [mise](https://mise.jdx.dev) installs them at the versions
  `mise.toml` pins: hk, release-plz, cargo-semver-checks, cargo-deny, actionlint, ShellCheck and
  mbx, the build cache. The gallery's web build also needs Python and the wasm-bindgen CLI, which
  mise pins too.
- **git and a network** for the first build, which fetches Rune from GitHub.

Where it works:

- Every check runs on macOS on Apple Silicon, and CI runs them on Linux arm64. Windows is untested.
- The tests are headless and need no GPU. They drive each widget through Rune's `Runtime` and read
  its accessibility tree.
- The gallery's window (`cargo gallery`) draws with Rune's Metal backend, so it runs on macOS only.
  On other systems `scripts/check.sh` lints and tests the gallery without its window.
- On Linux, Rune loads the libraries its README lists under "Linux system packages" when it runs:
  `libxkbcommon0` and `libwayland-client0` on Debian and Ubuntu.
- On Linux arm64 the adapter's tests need the LLD linker, as `.github/workflows/ci.yml` sets it.
  GNU's fails on them with "relocation truncated to fit".

## Setup

```sh
mise install        # the tools mise.toml pins
mise run setup      # the git hooks from hk.pkl
```

The hooks run rustfmt, the licence check, actionlint and ShellCheck before each commit, and check
that the commit message follows [Conventional Commits](https://www.conventionalcommits.org).

### Build through mbx

[mbx](https://mr-boxington.jdx.dev) keeps one store of compiler outputs for every checkout on
the machine and restores matching ones instead of compiling them again, so a new worktree's first
build reuses what another one compiled. It also collects build outputs no build uses any more. CI's
Linux arm64 and gallery jobs run their Cargo commands through it. Using it locally is optional,
and needs no change outside the checkout:

```sh
MISE_ENV=mbx mise run check     # one command
export MISE_ENV=mbx             # every mise task and hook in this shell, and a bare `cargo`
                                # where mise is activated
```

`MISE_ENV=mbx` loads `mise.mbx.toml`, which has mise run `cargo` as mbx's Cargo shim. Rust comes
from rustup, so it uses mise's Cargo wrapper, not the `mr_boxington` option of mise's Rust tool.
`mbx doctor` checks the setup, and `mbx stats` reports what the cache saved. Rune's web build
skips any `cargo` wrapper on `PATH` unless `CARGO` names one, so `mise run gallery-web` builds
without mbx unless `CARGO` names mbx's shim. Without mise, run `mbx` in place of `cargo`, as in
`mbx test --workspace`. CI's outputs never reach a local store.

## Everyday commands

Times are wall-clock times on an Apple M3 Pro, with nothing changed since the last run ("warm").

| Command | What it checks | Time |
| --- | --- | --- |
| `mise run check` | Everything a change must pass, in order: `mise run lint`, clippy with `-D warnings` (with the gallery's window on macOS), every test and doctest, the doc gate, `mise run msrv` and the consumer app. CI runs it on Linux arm64. | About 3 min after a change, mostly the tests. |
| `mise run lint` | What needs no build: the licence copies (`scripts/license.sh`), `cargo fmt --check`, actionlint on the workflows and ShellCheck on every tracked script. | 2 s |
| `mise run deny` | Every crate in `Cargo.lock` against `deny.toml`: its licence, its source and known vulnerabilities. | 1 s |
| `mise run msrv` | `ui-behaviors` on Rust 1.88 and `rune-ui-behaviors` on 1.98, the `rust-version` each names. | 3 s |
| `scripts/consumer.sh` | `examples/consumer`, an app in a workspace of its own: rustfmt, clippy and its tests. One runs the WAI-ARIA tabs check on its tabs, and one holds the README's Rune revision and patches to the workspace's. | Under a minute |
| `cargo gallery` | Opens the gallery on macOS. | |
| `mise run gallery-web` | Builds the gallery for the web into `out/gallery-web` with Rune's `scripts/web-build.sh`, in release. `mise run gallery-serve` serves it on localhost. | About 1.5 min with an empty target folder, 30 s after a change to the gallery. |

The doc gate is `RUSTDOCFLAGS="-D warnings -D missing_docs" cargo doc --no-deps -p ui-behaviors
-p rune-ui-behaviors`. It fails on a broken doc link and on a public item with no doc comment.

## Workspace layout

| Path | What it is |
| --- | --- |
| `ui-behaviors` | The state machines, with no dependencies. Each widget's module holds its state, its inputs and the outcome a host carries out. `Overlays` owns every popup's phase in a window. |
| `rune-ui-behaviors` | The Rune adapter, the only crate that depends on Rune. `testing` holds the WAI-ARIA pattern checks. |
| `gallery` | Rune's Playground with a story for each widget, a pattern check and a screen reader's view beside it. Not released. |
| `gallery/web` | The gallery's web page and `build.sh`, which `mise run gallery-web` runs. |
| `examples/consumer` | An app in a workspace of its own that builds on `rune-ui-behaviors` as the README says. |
| `scripts/` | The scripts behind the mise tasks and CI. |

## How a change lands

1. Branch from `main`, and commit in Conventional Commits: `fix:`, `feat:`, `docs:` and so on,
   with `!` or a `BREAKING CHANGE:` footer for a breaking change. release-plz reads them for the
   version bump and the changelog, and a CI job checks every commit of a pull request.
2. Add a test for the behavior you change. The pattern checks in `rune-ui-behaviors` take their
   expected values from the app's description and the pattern's rules, never from `ui-behaviors`,
   so that they don't share its mistakes. Keep it that way. The integration tests of
   `rune-ui-behaviors` and of the gallery each build as one binary, `tests/adapter` and
   `tests/playground`, so that Rune links once: a new file there needs a `mod` line in the
   folder's `main.rs`. `cargo test -p rune-ui-behaviors --test adapter area_pattern::` runs one
   file's tests.
3. Run `mise run check`, and open a pull request. CI must pass, and merging requires its
   `Linux arm64` job and the commit message check. A pull request that changes only Markdown
   files or `docs/` skips the build, except one that changes `README.md`, which the consumer app's
   test reads.
4. After a merge, release-plz opens or updates a release pull request with the next version and
   the changelog. Merging it tags `v<version>` and makes the GitHub release.

### The API rules

- Every public item has a doc comment, which the doc gate enforces.
- A public enum or struct that the library hands out, and that could gain a variant or field an
  app may ignore, is `#[non_exhaustive]`. Examples are errors, close reasons, inputs, policies,
  and the views and reports the adapter gives an app. Types that tell a host what to do stay
  exhaustive, since a new variant or field there is one every host must act on: outcomes,
  `Escaped`, `FocusMove`, `ReturnTarget` and the like. So do types an app builds from a struct
  literal, such as configs, policies, key presses and pattern descriptions.
- cargo-semver-checks runs on every release pull request, so a breaking change costs a minor
  version while the crates are 0.x.
- `ui-behaviors` stays free of Rune and of any other dependency, so another toolkit can host it.

### Moving the Rune pin

Rune's revision appears in the workspace's `Cargo.toml` for the `rune` dependency and its
patches, in `examples/consumer/Cargo.toml` and in the README.

1. Check Rune's root `Cargo.toml` at the new revision for its `[patch.crates-io]` table. The
   workspace and consumer app patch the crates their dependency graphs use. The README shows
   the whole table for apps with other features enabled.
2. Change the revision everywhere it appears, then run `mise run check`. The consumer app's test
   fails if the README or the app still names the old revision, or patches a different set.
3. Rerun `mise run msrv`, since Rune bounds `rune-ui-behaviors`' oldest Rust.

## License

By contributing, you agree that your contributions are licensed under the [MIT license](LICENSE),
as the rest of the project is.
