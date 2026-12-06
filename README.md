# Open Parametric EQ

An eight-band parametric EQ plugin in the style of a stock DAW EQ, in VST3 and CLAP formats
(plus Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

<img src="docs/screenshots/plugin-eq.png" alt="Open Parametric EQ's simple view with the Vocal Presence preset: a low cut, a low-mid dip and a presence and air lift on the curve, and under it each band's number, type, frequency, gain and Q" width="780">

- **Simple and advanced views.** The simple view (the default) has the curve and, for each
  band, its on/off, type, frequency, gain and Q. ADVANCED adds each band's slope and stereo
  placement, and the analyzer and graph range settings. Both have the preset menu and the output.
  The view only changes what's drawn: hidden controls keep working, and when one of them is
  shaping the sound the simple view names it in orange on the curve. Click that line to open
  the advanced view. The view is saved with the session
  ([ADR 0012](docs/adr/0012-simple-and-advanced-views.md)).

<img src="docs/screenshots/advanced.png" alt="The advanced view with the Mono Lows, Wide Top preset: each band also has its stereo placement, with bands 1 and 7 on the side, and its slope, and a second header row has the analyzer and graph range" width="780">


- **Eight bands**, each with its own on/off, type, frequency (20 Hz to 20 kHz), gain (±24 dB)
  and Q (0.1 to 18).
- **Types:** bell, low and high shelf, low and high cut at **6, 12, 24 or 48 dB/oct**, notch
  and band-pass. The steep cuts are Butterworth, and Q adds resonance at the corner.
- **Stereo placement per band:** both channels, mid, side, left or right, so one instance can
  work on the mid and the side separately.
- **Interactive curve:** drag a band's handle to set its frequency and gain, scroll over it
  (or anywhere, with a band selected) to change its Q, double-click it to switch it on or off,
  and double-click an empty spot to add a bell there. The selected band's own curve is filled
  in, and hovering a handle shows its settings.
- **Eight factory presets** in the header: Clean Up, Vocal Presence, Kick Punch, Bass Clarity,
  Acoustic Sparkle, Telephone, Master Air and Mono Lows, Wide Top. They're moderate starting
  points (hover one for what it does and what to adjust), they're undoable like any knob move,
  and they leave the output gain and the display settings alone. The menu reads "Custom" once
  you change a band.
- **User presets:** save the current settings under a name, load them from the same menu and
  delete them. Each is a JSON file in `Documents/Hamelatoire/Open Parametric EQ/Presets`, with a
  Folder button to open it ([ADR 0014](docs/adr/0014-user-presets.md)).
- **Live analyzer** behind the curve: the spectrum after the EQ, and before it in grey, or off.
- A graph range of ±6, ±12 or ±24 dB, an **output gain** of ±24 dB and an output peak readout.
- Every change glides: automation, dragging and switching bands on and off don't zipper or click.
- No latency. Drag the corner to resize the window. Drag a value field up or right to raise it,
  hold Shift for fine steps, and double-click to reset it.

## How it works

`src/filter.rs` builds each band from up to four trapezoidal (TPT) state-variable filter
sections, whose outputs mix into each shape. Their response is the bilinear transform of the
analog prototypes, the same as RBJ's Audio EQ Cookbook biquads, but they stay stable and quiet
while their coefficients change ([ADR 0003](docs/adr/0003-tpt-state-variable-filters.md)).
`src/eq.rs` runs the eight bands in series on the chosen part of the stereo signal, and glides
every coefficient toward its new value on every sample. `src/editor.rs` draws the curve from the
filters' exact response, over the analyzer taken from
[Open Spectrum Analyzer](https://github.com/hamelatoire-plugins/open-spectrum-analyzer)
(`src/spectrum.rs` and `src/display.rs`), which only measures while the window is open.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle parametric_eq --release
```

This writes `target/bundled/ParametricEQ.vst3` and `ParametricEQ.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `ParametricEQ.component`, an Audio Unit for Logic, GarageBand and
other hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal parametric_eq --release`. CI checks it with Apple's `auval`.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin parametric-eq-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to run it through
the EQ. If WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to
match the interface, such as `--sample-rate 44100 --period-size 1024`.

### Installing on Windows with the wizard

Download `open-parametric-eq-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-parametric-eq/releases/latest) and run
it. It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle parametric_eq --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on macOS with the installer

Download `open-parametric-eq-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-parametric-eq/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (the Audio Unit),
so the installer asks for an administrator password. Open a newer one to update.

The package isn't signed or notarized yet, so macOS refuses to open it at first:

- **macOS 15 Sequoia and later:** click **Done**, open **System Settings → Privacy & Security**,
  scroll down to the message about the package and click **Open Anyway**, then confirm with your
  password.
- **macOS 14 and earlier:** Control-click (or right-click) the package in Finder, choose
  **Open**, then **Open** again in the dialog.

Plugins installed by the package aren't quarantined, so they load without the `xattr` step the
zip needs. If you copied the plugin to `~/Library/Audio/Plug-Ins` before, delete that copy so
your host doesn't list it twice. macOS has no uninstaller for packages: to remove the plugin,
delete its bundles from the folders above, then forget its receipts:

```sh
pkgutil --pkgs | grep com.hamelatoire.open-parametric-eq
sudo pkgutil --forget com.hamelatoire.open-parametric-eq.vst3   # and .clap, .au
```

To build the package yourself on a Mac, bundle the plugin and the Audio Unit as above, then run
`./installer/macos/build.sh`. It writes the package to `target/installer/`. See
[ADR 0013](docs/adr/0013-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-parametric-eq/releases/latest):

- Debian and Ubuntu: `open-parametric-eq-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-parametric-eq-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-parametric-eq-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/ParametricEQ.vst3` and `/usr/lib/clap/ParametricEQ.clap`, where
hosts look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-parametric-eq`, `sudo dnf remove open-parametric-eq` or
`sudo pacman -R open-parametric-eq`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0015](docs/adr/0015-linux-packages.md).

## Tests

```sh
cargo test --lib
```

For every filter type, at a spread of frequencies, gains and Qs, the tests check the designed
response against the analytic magnitude of the analog prototype at the bilinear-warped frequency
(within 0.01 dB), and the response measured from audio run through the filters against the same
formula (within 0.02 dB). They also check the landmarks (a shelf is at half its gain at its
frequency, a Butterworth cut is 3 dB down and falls 6 dB/oct per order), that bands add up in
series, that each stereo placement shapes only its part of the signal, that a sudden jump in a
band's settings glides instead of clicking, and that disabled bands pass audio bit for bit. The
simple view's warning about hidden settings and the saved view have tests of their own.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-parametric-eq/releases), add a
label to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Unit in the macOS zip, the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0008](docs/adr/0008-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
