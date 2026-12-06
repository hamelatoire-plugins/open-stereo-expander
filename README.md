# Open Stereo Expander

A stereo expander plugin, in VST3 and CLAP formats (plus Audio Unit on macOS), written in Rust
with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui. It widens a band of the mid
into the side, so it works on mono sources too, and it never changes the mono fold-down.

<img src="docs/screenshots/plugin.png" alt="The expander's knobs, the band it widens, and the level and width meters before and after" width="720">

- **Depth** of the side it adds, built from a **band** of the mid between a **high pass** and a
  **low pass** (20 Hz to 20 kHz), with **resonance** at the band's edges. Drag the band's edges
  in the graph to move them, and drag between them to change the depth.
- **Delay** from 0.5 to 30 ms, and **delay depth**: a slow sweep that keeps the result from
  sounding static.
- **Width** from 0% (mono) to 200% for the input's own side, so it can also narrow.
- **Mono-compatible:** the added side cancels in mono, so `(L+R)/2` is exactly the input's.
- **Listen** to the result in stereo, as mono to check the fold-down, or to the side alone, with
  an **output** gain of ±24 dB.
- **Factory presets**, from Gentle Spread and Mono-Safe Lift (only widens above 600 Hz) to Haas
  Spread, Wide Pads and Extra Wide. They leave the output and listen mode where they are, and
  the menu shows a preset's name until a knob moves.
- **User presets:** save the current settings under a name, load them from the same menu and
  delete them. Each is a JSON file in `Documents\Hamelatoire\Open Stereo Expander\Presets` (on
  Linux, `~/Documents/Hamelatoire/Open Stereo Expander/Presets`; on macOS,
  `~/Library/Audio/Presets/Hamelatoire/Open Stereo Expander/Presets`), so you can copy or share
  them. The editor's Folder button opens it. See ADR 0013.
- Peak meters for the input and the output, with the highest level so far, and a **width** meter
  (side energy over mid energy) before and after.
- Takes a stereo or a mono input, with a stereo output.
- Drag the corner to resize the window. Drag a knob up or down to turn it, hold Shift for fine
  steps, and double-click to reset it.

## How it works

`src/expander.rs` runs on the audio thread. `Expander` splits the input into mid and side, runs
the mid through a high-pass and a low-pass state-variable filter and a delay line, and adds the
result to the side, scaled by the depth: the left channel gets it added and the right gets it
taken away. The two channels get complementary comb filters and sound wider, while their sum is
untouched. `StereoMeter` keeps the peaks and the width. `Listen` picks what the plugin plays.
`src/editor.rs` draws the knobs, the band graph and the meters. Measuring only happens while the
plugin window is open, and every buffer is allocated before playback starts, so the audio thread
never allocates.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle stereo_expander --release
```

This writes `target/bundled/StereoExpander.vst3` and `StereoExpander.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `StereoExpander.component`, an Audio Unit for Logic, GarageBand and other
hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal stereo_expander --release`. CI checks it with Apple's `auval`.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin stereo-expander-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to widen it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`.

### Installing on Windows with the wizard

Download `open-stereo-expander-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-stereo-expander/releases/latest) and run it.
It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle stereo_expander --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on macOS with the installer

Download `open-stereo-expander-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-stereo-expander/releases/latest) and open it.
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
pkgutil --pkgs | grep com.hamelatoire.open-stereo-expander
sudo pkgutil --forget com.hamelatoire.open-stereo-expander.vst3   # and .clap, .au
```

To build the package yourself on a Mac, bundle the plugin and the Audio Unit as above, then run
`./installer/macos/build.sh`. It writes the package to `target/installer/`. See
[ADR 0012](docs/adr/0012-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-stereo-expander/releases/latest):

- Debian and Ubuntu: `open-stereo-expander-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-stereo-expander-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-stereo-expander-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/StereoExpander.vst3` and `/usr/lib/clap/StereoExpander.clap`, where
hosts look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-stereo-expander`, `sudo dnf remove open-stereo-expander` or
`sudo pacman -R open-stereo-expander`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0014](docs/adr/0014-linux-packages.md).

## Tests

```sh
cargo test --lib
```

The tests feed synthetic signals to the expander and check that the mono sum is untouched at any
setting, that no depth and full width pass the input through, that a mono tone in the band comes
out wide and one outside it stays mono, and that the depth scales the added side. They also check
the filters, the delay line, the listen modes and the width meter, and that every preset names
real parameters in range, is recognised once applied, and leaves the mono sum untouched. The user preset
tests check that a preset round-trips through its file, that unknown and missing parameters are
handled, that bad files are skipped and that names are made safe for the file system.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-stereo-expander/releases), add a label
to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Unit in the macOS zip, the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0007](docs/adr/0007-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
