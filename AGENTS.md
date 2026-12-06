# Open Parametric EQ

An eight-band parametric EQ plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                      # filter responses against the analytic formulas, glide, placement, analyzer
cargo xtask bundle parametric_eq --release    # target/bundled/<name>.vst3 and .clap
cargo run --release --bin parametric-eq-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP and the display maths.

## Where things are

- `src/filter.rs`: the TPT state-variable section and the design of every band type (ADR 0003, 0004). `response_db` is the exact digital response; the editor draws it and the tests compare it with the textbook formulas and with measured audio.
- `src/eq.rs`: eight bands in series, stereo placement (ADR 0005) and the per-sample coefficient glide.
- `src/lib.rs`: parameters and the audio path. `src/editor.rs`: the graph, handles and band strip, in a simple and an advanced view (ADR 0012).
- `src/presets.rs`: the factory presets (ADR 0011). Presets name parameters by ID, so the tests there catch a renamed or out-of-range one.
- `src/user_presets.rs`: user presets as JSON files, and the preset menu that shows them with the factory presets (ADR 0014). Copied unchanged from Open Lo-fi; a fix there goes into every plugin.
- `src/spectrum.rs`, `src/display.rs`: taken from Open Spectrum Analyzer (ADR 0006).
- `installer/`: the Windows wizard (`windows/`, ADR 0009), the macOS package (`macos/`, ADR 0013) and the Linux packages (`linux/build.sh`: .deb, .rpm and Arch, system-wide, ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate every buffer in `activate()`, and only ever `try_lock` the shared spectrum there. `assert_process_allocs` fails debug builds that allocate in `process`, so test with a debug build after touching that path.
- **Smooth changes:** never write coefficients straight into a running band; go through `Equalizer::set_band`, which glides them (ADR 0003). The `a_sudden_change_glides_instead_of_clicking` test guards this.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s (each band's get `_1` … `_8` appended), the `BandType`, `BandSlope`, `BandPlacement`, `AnalyzerMode` and `DisplayRange` variant `#[id]`s, the `advanced_view` persist key (ADR 0012), the `user-preset` persist key (ADR 0014), `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes in `au/CMakeLists.txt` (ADR 0010), the installer's `AppId` (ADR 0009) and the macOS package identifiers (ADR 0013) and the Linux package names (ADR 0015). Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0008). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
