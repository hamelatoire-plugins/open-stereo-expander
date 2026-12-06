# Open Stereo Expander

A mono-compatible stereo expander plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                # expander, filter, delay and meter tests on synthetic signals
cargo xtask bundle stereo_expander --release    # target/bundled/<name>.vst3 and .clap
cargo run --release --bin stereo-expander-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing and the meters.

## Rules the code depends on

- **The mono fold-down never changes:** the expander only adds to and scales the side, so `(L+R)/2` of the output equals that of the input (ADR 0003). `the_mono_sum_is_untouched_at_any_setting` checks it; keep it passing.
- **Real-time safe `process`:** the expander and the meters run on the audio thread (ADR 0004). Allocate every buffer when the plugin is created or the sample rate is set, and never lock there. `assert_process_allocs` fails debug builds that allocate in `process`, so test with a debug build after touching that path.
- **The meters show the stereo result:** the listen mode only changes what leaves the plugin (ADR 0005).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Listen` variant `#[id]`s, the `user-preset` persist key, `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes in `au/CMakeLists.txt` (ADR 0009), the installer's `AppId` (ADR 0008), the macOS package identifiers (ADR 0012) and the Linux package names (ADR 0014). User preset files also store `CLAP_ID` and sit in a folder named after `Plugin::NAME` (ADR 0013). Renaming any of them breaks saved sessions, installs or presets, so add new ones beside the old ones.
- **User presets stay off the audio thread:** `src/user_presets.rs` reads and writes files, so it's only used from the editor (ADR 0013). It's copied unchanged from open-lofi, so a fix there goes into every plugin.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0007). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
