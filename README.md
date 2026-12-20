# RustDesk Host

An unattended, minimal-UI and strictly incoming-only build of the official RustDesk client.
This is the endpoint installed on a machine that should be controlled remotely. It is not
the separate `hbbs`/`hbbr` rendezvous and relay server.

The `host-only` feature changes the security boundary at compile time:

- outgoing remote-control, file-transfer, camera, port-forwarding, terminal and RDP commands
  are rejected by the dedicated `rustdesk-host` entry point;
- the RustDesk client connection path is blocked even if another internal caller reaches it;
- approval is permanent-password-only; temporary passwords and click approval are disabled;
- the local main window is reduced to the host ID, password, status and host settings;
- the outgoing connection panel is absent, while the incoming connection manager remains available.

The host still makes outbound network connections to a RustDesk rendezvous/relay server. Those
connections are required so other clients can find and reach it. "Incoming-only" means this
binary cannot initiate a remote-control session to another device.

## Incoming connection security

The host requires an encrypted RustDesk session before sending a login challenge.
It disables direct IP access and insecure TLS fallback. TCP tunneling requires
a client with multiplexing support because the legacy tunnel drops encryption
after login.

To restrict new sessions to your own relay, open **Settings → Network → ID/Relay
Server**, enter your relay hostname or IP (default port 21117) and enable
**Only allow my configured relay**. The switch is off by default. When enabled,
LAN connections, hole punching and WebRTC cannot bypass the relay. Clearing the
relay or losing connectivity to it blocks new sessions. Existing sessions stay
connected. The IP whitelist still checks the controller's address.

For managed installations set `relay-server` and `allow-only-configured-relay=Y`.
The relay restriction checks the configured endpoint. Configure the ID server
and its public key separately on the host and the controller.

## Build

Initialize the submodule and use the dedicated Fedora 43 x86_64 container build. Locally it uses
rootless Podman; its image store, Cargo cache and build output all live below `target/` in this
checkout:

```sh
git submodule update --init --recursive
./build-host.sh
```

The resulting Fedora binary is `target/host-release/rustdesk-host`.

The **host-only build** workflow runs on pushed tags, pull requests and manual
dispatch. Pushing to `master` alone skips the package build.
For a manual Windows build, select **Build Windows only** to skip Linux.
Download the artifacts from the Actions run.
This workflow builds packages without publishing a release. Their version comes
from the host source. For releases, match the tag shown in **About**.

- `rustdesk-host-windows-x86-msi` (Windows installer)
- `rustdesk-host-linux-x86_64-packages` (DEB and RPM)
- `rustdesk-host-fedora43-x86_64` (executable plus `libsciter-gtk.so`)
- `rustdesk-host-windows-x86` (32-bit Windows executable plus its 32-bit `sciter.dll`)

Set `CONTAINER_ENGINE=docker` only when Docker is preferred. For a native build with RustDesk's
dependencies already installed:

```sh
cargo build --locked --release --bin rustdesk-host --no-default-features \
  --features host-only,inline,use_dasp,linux-pkg-config
```

## Custom host logo

Place `logo.png` next to the `rustdesk-host` executable on Linux or the host
`.exe` on Windows. Restart the host UI after replacing the file. The logo is
centered above the ID section and keeps its aspect ratio. A transparent PNG
up to 2048 × 2048 pixels and 2 MiB works well. If the file is absent or invalid,
the window shows the built-in RustDesk logo. The tray and executable icons
are unchanged.

## Host updates

**Settings → About** shows the host release and the upstream RustDesk version.
Use **Check for updates** to check [GitHub Releases](https://github.com/KevinKickass/rustdesk-host/releases)
manually. **Auto update** uses the existing `allow-auto-update` option. Set it
to `Y` for unattended hosts. The default is off.

When enabled, the host checks on startup and daily while running. The installed
Linux service or Windows server can update the installation even when the
settings window is closed. A portable copy needs write access to its directory.
Updates replace the host executable and bundled Sciter runtime after verifying
the archive size and GitHub's SHA-256 digest. The updater leaves `logo.png`,
configuration and service definitions in place. Running sessions continue.
Restart the application and any installed service to activate the new files.

### Publishing a compatible release

Use the tag shown in **About**, in the form `vX.Y.Z-host.N`. The base version
comes from `Cargo.toml`. Increment the host revision in `src/host/update.rs`
before building each release on the same base. Publish both bundles as assets
of the latest stable release in `KevinKickass/rustdesk-host`. Keep these names
and place the files at the archive root.

| Asset | Files |
| --- | --- |
| `rustdesk-host-fedora43-x86_64.tar.gz` | `rustdesk-host`, `libsciter-gtk.so`, optional `rustdesk-host.service` |
| `rustdesk-host-windows-x86.zip` | `rustdesk-host-x86.exe`, `sciter.dll` |

The updater ignores drafts, prereleases and older or equal versions. To verify
the published bundles without launching them, run the following command on a
Linux build machine.

```sh
cargo test --locked --lib --no-default-features \
  --features host-only,inline,use_dasp,linux-pkg-config \
  host::update::tests::verify_published_host_bundles -- --ignored --nocapture
```

## Install on Linux

Download and extract the Linux packages artifact. Use the command for your
distribution from the directory containing the extracted files.

```sh
# Debian 13 (amd64)
sudo apt install ./rustdesk-host_*_amd64.deb

# Fedora 43 (x86_64)
sudo dnf install ./rustdesk-host-*.x86_64.rpm
```

Both packages install under `/usr/lib/rustdesk-host`, add a desktop launcher
and enable and start `rustdesk-host.service` on first installation.
Open **RustDesk Host** to set a permanent password. Package upgrades leave
active sessions running. Restart the service when ready to use the new version.

To build both packages locally after `./build-host.sh`, run
`python3 packaging/build-packages.py linux` with Python 3.11+, rpmbuild and
dpkg-deb. Find the results in `target/host-packages/`.

When migrating a manual installation from `/opt/rustdesk-host`, first stop the
old service and remove the old unit at `/etc/systemd/system/rustdesk-host.service`
so it cannot override the packaged unit. Copy any custom logo to the new directory.

### Manual Linux installation

```sh
sudo install -Dm755 target/host-release/rustdesk-host /usr/lib/rustdesk-host/rustdesk-host
sudo install -Dm755 target/host-release/libsciter-gtk.so /usr/lib/rustdesk-host/libsciter-gtk.so
sudo install -Dm644 packaging/rustdesk-host.service \
  /etc/systemd/system/rustdesk-host.service
sudo systemctl daemon-reload
sudo systemctl enable --now rustdesk-host
sudo /usr/lib/rustdesk-host/rustdesk-host --password 'choose-a-long-password'
sudo /usr/lib/rustdesk-host/rustdesk-host --get-id
```

For a self-hosted RustDesk server, configure its address and public key after starting the
service:

```sh
sudo /usr/lib/rustdesk-host/rustdesk-host --option custom-rendezvous-server rustdesk.example.com
sudo /usr/lib/rustdesk-host/rustdesk-host --option key 'SERVER_PUBLIC_KEY'
sudo systemctl restart rustdesk-host
```

Running `/usr/lib/rustdesk-host/rustdesk-host` without arguments opens the compact host window.
RustDesk still needs a capturable graphical session; the host UI does not create a virtual
desktop on a machine without X11, Wayland or a supported DRM setup.

Run `rustdesk-host --help` for the restricted command list.

## Install on Windows (32-bit build)

Run the MSI from the Windows installer artifact. It installs `RustDesk.exe`
and `sciter.dll` in the 32-bit Program Files directory under **RustDesk Host**,
starts the `RustDesk` service and adds a Start menu shortcut. Open that shortcut
to set a permanent password. Uninstall through Windows Settings → Apps.
Remove any existing RustDesk installation first. Both use the same service name.

### Manual Windows installation

Extract both files from the `rustdesk-host-windows-x86` artifact. Then run an elevated
PowerShell. This installs the executable in RustDesk's expected path and creates the Windows
service. Starting `RustDesk.exe` normally opens the compact host window:

```powershell
$programFiles = ${env:ProgramFiles(x86)}
if (-not $programFiles) { $programFiles = $env:ProgramFiles }
$hostDir = Join-Path $programFiles 'RustDesk'
New-Item -ItemType Directory -Force $hostDir | Out-Null
Copy-Item .\rustdesk-host-x86.exe (Join-Path $hostDir 'RustDesk.exe')
Copy-Item .\sciter.dll (Join-Path $hostDir 'sciter.dll')

$exe = Join-Path $hostDir 'RustDesk.exe'
New-Service -Name RustDesk -DisplayName 'RustDesk Host' -BinaryPathName ('"' + $exe + '" --service') -StartupType Automatic
New-NetFirewallRule -DisplayName 'RustDesk Host (inbound)' -Direction Inbound -Action Allow -Program $exe
Start-Service RustDesk

& $exe --password 'choose-a-long-password'
& $exe --get-id
```

## Upstream RustDesk README

This fork tracks [rustdesk/rustdesk](https://github.com/rustdesk/rustdesk). The original project
documentation follows.

<p align="center">
  <img src="res/logo-header.svg" alt="RustDesk - Your remote desktop"><br>
  <a href="#raw-steps-to-build">Build</a> •
  <a href="#how-to-build-with-docker">Docker</a> •
  <a href="#file-structure">Structure</a> •
  <a href="#screenshots">Screenshots</a><br>
  [<a href="docs/README-UA.md">Українська</a>] | [<a href="docs/README-CS.md">česky</a>] | [<a href="docs/README-ZH.md">中文</a>] | [<a href="docs/README-HU.md">Magyar</a>] | [<a href="docs/README-ES.md">Español</a>] | [<a href="docs/README-FA.md">فارسی</a>] | [<a href="docs/README-FR.md">Français</a>] | [<a href="docs/README-DE.md">Deutsch</a>] | [<a href="docs/README-PL.md">Polski</a>] | [<a href="docs/README-ID.md">Indonesian</a>] | [<a href="docs/README-FI.md">Suomi</a>] | [<a href="docs/README-ML.md">മലയാളം</a>] | [<a href="docs/README-BN.md">বাংলা</a>] | [<a href="docs/README-JP.md">日本語</a>] | [<a href="docs/README-NL.md">Nederlands</a>] | [<a href="docs/README-IT.md">Italiano</a>] | [<a href="docs/README-RU.md">Русский</a>] | [<a href="docs/README-PTPT.md">Português (Portugal)</a>] | [<a href="docs/README-PTBR.md">Português (Brasil)</a>] | [<a href="docs/README-EO.md">Esperanto</a>] | [<a href="docs/README-KR.md">한국어</a>] | [<a href="docs/README-AR.md">العربي</a>] | [<a href="docs/README-VN.md">Tiếng Việt</a>] | [<a href="docs/README-DA.md">Dansk</a>] | [<a href="docs/README-GR.md">Ελληνικά</a>] | [<a href="docs/README-TR.md">Türkçe</a>] | [<a href="docs/README-NO.md">Norsk</a>] | [<a href="docs/README-RO.md">Română</a>] | [<a href="docs/README-KA.md">ქართული</a>]<br>
  <b>We need your help to translate this README, <a href="https://github.com/rustdesk/rustdesk/tree/master/src/lang">RustDesk UI</a> and <a href="https://github.com/rustdesk/doc.rustdesk.com">RustDesk Doc</a> to your native language</b>
</p>

> [!Caution]
> **Misuse Disclaimer:** <br>
> The developers of RustDesk do not condone or support any unethical or illegal use of this software. Misuse, such as unauthorized access, control or invasion of privacy, is strictly against our guidelines. The authors are not responsible for any misuse of the application.


Chat with us: [Discord](https://discord.gg/nDceKgxnkV) | [Twitter](https://twitter.com/rustdesk) | [Reddit](https://www.reddit.com/r/rustdesk) | [YouTube](https://www.youtube.com/@rustdesk)

[![RustDesk Server Pro](https://img.shields.io/badge/RustDesk%20Server%20Pro-Advanced%20Features-blue)](https://rustdesk.com/pricing.html)

Yet another remote desktop solution, written in Rust. Works out of the box with no configuration required. You have full control of your data, with no concerns about security. You can use our rendezvous/relay server, [set up your own](https://rustdesk.com/server), or [write your own rendezvous/relay server](https://github.com/rustdesk/rustdesk-server-demo).

![image](https://user-images.githubusercontent.com/71636191/171661982-430285f0-2e12-4b1d-9957-4a58e375304d.png)

RustDesk welcomes contribution from everyone. See [CONTRIBUTING.md](docs/CONTRIBUTING.md) for help getting started.

[**FAQ**](https://github.com/rustdesk/rustdesk/wiki/FAQ)

[**BINARY DOWNLOAD**](https://github.com/rustdesk/rustdesk/releases)

[**NIGHTLY BUILD**](https://github.com/rustdesk/rustdesk/releases/tag/nightly)

[<img src="https://f-droid.org/badge/get-it-on.png"
    alt="Get it on F-Droid"
    height="80">](https://f-droid.org/en/packages/com.carriez.flutter_hbb)
[<img src="https://flathub.org/api/badge?svg&locale=en"
    alt="Get it on Flathub"
    height="80">](https://flathub.org/apps/com.rustdesk.RustDesk)

## Dependencies

Desktop versions use Flutter or Sciter (deprecated) for GUI. This tutorial is for Sciter only, since it is easier and more friendly to start. Check out our [CI](https://github.com/rustdesk/rustdesk/blob/master/.github/workflows/flutter-build.yml) for building the Flutter version.

Please download Sciter dynamic library yourself.

[Windows](https://raw.githubusercontent.com/c-smile/sciter-sdk/master/bin.win/x64/sciter.dll) |
[Linux](https://raw.githubusercontent.com/c-smile/sciter-sdk/master/bin.lnx/x64/libsciter-gtk.so) |
[macOS](https://raw.githubusercontent.com/c-smile/sciter-sdk/master/bin.osx/libsciter.dylib)

## Raw Steps to build

- Prepare your Rust development env and C++ build env

- Install [vcpkg](https://github.com/microsoft/vcpkg), and set `VCPKG_ROOT` env variable correctly

  - Windows: vcpkg install libvpx:x64-windows-static libyuv:x64-windows-static opus:x64-windows-static aom:x64-windows-static
  - Linux/macOS: vcpkg install libvpx libyuv opus aom

- run `cargo run`

## [Build](https://rustdesk.com/docs/en/dev/build/)

## How to Build on Linux

### Ubuntu 18 (Debian 10)

```sh
sudo apt install -y zip g++ gcc git curl wget nasm yasm libgtk-3-dev clang libxcb-randr0-dev libxdo-dev \
        libxfixes-dev libxcb-shape0-dev libxcb-xfixes0-dev libasound2-dev libpulse-dev cmake make \
        libclang-dev ninja-build libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev
```

### openSUSE Tumbleweed

```sh
sudo zypper install gcc-c++ git curl wget nasm yasm gcc gtk3-devel clang libxcb-devel libXfixes-devel cmake alsa-lib-devel gstreamer-devel gstreamer-plugins-base-devel xdotool-devel
```

### Fedora 28 (CentOS 8)

```sh
sudo yum -y install gcc-c++ git curl wget nasm yasm gcc gtk3-devel clang libxcb-devel libxdo-devel libXfixes-devel pulseaudio-libs-devel cmake alsa-lib-devel gstreamer1-devel gstreamer1-plugins-base-devel
```

### Arch (Manjaro)

```sh
sudo pacman -Syu --needed unzip git cmake gcc curl wget yasm nasm zip make pkg-config clang gtk3 xdotool libxcb libxfixes alsa-lib pipewire
```

### Install vcpkg

```sh
git clone https://github.com/microsoft/vcpkg
cd vcpkg
git checkout 2023.04.15
cd ..
vcpkg/bootstrap-vcpkg.sh
export VCPKG_ROOT=$HOME/vcpkg
vcpkg/vcpkg install libvpx libyuv opus aom
```

### Fix libvpx (For Fedora)

```sh
cd vcpkg/buildtrees/libvpx/src
cd *
./configure
sed -i 's/CFLAGS+=-I/CFLAGS+=-fPIC -I/g' Makefile
sed -i 's/CXXFLAGS+=-I/CXXFLAGS+=-fPIC -I/g' Makefile
make
cp libvpx.a $HOME/vcpkg/installed/x64-linux/lib/
cd
```

### Build

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
git clone --recurse-submodules https://github.com/rustdesk/rustdesk
cd rustdesk
mkdir -p target/debug
wget https://raw.githubusercontent.com/c-smile/sciter-sdk/master/bin.lnx/x64/libsciter-gtk.so
mv libsciter-gtk.so target/debug
VCPKG_ROOT=$HOME/vcpkg cargo run
```

## How to build with Docker

Begin by cloning the repository and building the Docker container:

```sh
git clone https://github.com/rustdesk/rustdesk
cd rustdesk
git submodule update --init --recursive
docker build -t "rustdesk-builder" .
```

Then, each time you need to build the application, run the following command:

```sh
docker run --rm -it -v $PWD:/home/user/rustdesk -v rustdesk-git-cache:/home/user/.cargo/git -v rustdesk-registry-cache:/home/user/.cargo/registry -e PUID="$(id -u)" -e PGID="$(id -g)" rustdesk-builder
```

Note that the first build may take longer before dependencies are cached, subsequent builds will be faster. Additionally, if you need to specify different arguments to the build command, you may do so at the end of the command in the `<OPTIONAL-ARGS>` position. For instance, if you wanted to build an optimized release version, you would run the command above followed by `--release`. The resulting executable will be available in the target folder on your system, and can be run with:

```sh
target/debug/rustdesk
```

Or, if you're running a release executable:

```sh
target/release/rustdesk
```

Please ensure that you run these commands from the root of the RustDesk repository, or the application may not find the required resources. Also note that other cargo subcommands such as `install` or `run` are not currently supported via this method as they would install or run the program inside the container instead of the host.

## File Structure

- **[libs/hbb_common](https://github.com/rustdesk/hbb_common)**: config, tcp/udp wrapper, and some other utility functions shared with the server
- **[libs/base](https://github.com/rustdesk/rustdesk/tree/master/libs/base)**: protobuf, fs functions for file transfer, keyboard and platform code used only by this app
- **[libs/scrap](https://github.com/rustdesk/rustdesk/tree/master/libs/scrap)**: screen capture and video codecs
- **[libs/enigo](https://github.com/rustdesk/rustdesk/tree/master/libs/enigo)**: platform specific keyboard/mouse control
- **[libs/clipboard](https://github.com/rustdesk/rustdesk/tree/master/libs/clipboard)**: file copy and paste implementation for Windows, Linux, macOS.
- **[src/ui](https://github.com/rustdesk/rustdesk/tree/master/src/ui)**: obsolete Sciter UI (deprecated)
- **[src/server](https://github.com/rustdesk/rustdesk/tree/master/src/server)**: audio/clipboard/input/video services, and network connections
- **[src/client.rs](https://github.com/rustdesk/rustdesk/tree/master/src/client.rs)**: start a peer connection
- **[src/rendezvous_mediator.rs](https://github.com/rustdesk/rustdesk/tree/master/src/rendezvous_mediator.rs)**: Communicate with [rustdesk-server](https://github.com/rustdesk/rustdesk-server), wait for remote direct (TCP hole punching) or relayed connection
- **[src/platform](https://github.com/rustdesk/rustdesk/tree/master/src/platform)**: platform specific code
- **[flutter](https://github.com/rustdesk/rustdesk/tree/master/flutter)**: Flutter code for desktop and mobile

## Screenshots

![Connection Manager](https://github.com/rustdesk/rustdesk/assets/28412477/db82d4e7-c4bc-4823-8e6f-6af7eadf7651)

![Connected to a Windows PC](https://github.com/rustdesk/rustdesk/assets/28412477/9baa91e9-3362-4d06-aa1a-7518edcbd7ea)

![File Transfer](https://github.com/rustdesk/rustdesk/assets/28412477/39511ad3-aa9a-4f8c-8947-1cce286a46ad)

![TCP Tunneling](https://github.com/rustdesk/rustdesk/assets/28412477/78e8708f-e87e-4570-8373-1360033ea6c5)
