<p align="center">
  <img src="media/icon.png" width="112" alt="PC Aquarium icon">
</p>

<h1 align="center">PC Aquarium</h1>

<p align="center">
  <b>Every program running on your PC is a fish.</b><br>
  Memory is its size, CPU is its speed, and every network connection bubbles to the surface<br>
  carrying the flag of the country it goes to.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/made%20with-Rust-CE422B?logo=rust&logoColor=white" alt="Made with Rust">
  <img src="https://img.shields.io/badge/renderer-wgpu%20(Vulkan%20%2F%20DX12%20%2F%20Metal)-1F6FEB" alt="Rendered with wgpu">
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20%7C%20macOS%20%7C%20Linux-0078D4" alt="Windows 10 and 11, macOS and Linux">
  <img src="https://img.shields.io/badge/single%20exe-13%20MB-2EA043" alt="A single 13 MB exe">
  <img src="https://img.shields.io/badge/network-nothing%20leaves%20your%20PC-2EA043" alt="Nothing leaves your PC">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2EA043" alt="MIT license"></a>
</p>

<p align="center">
  <img src="media/hero.webp" width="100%" alt="The aquarium: whales, sharks, tangs and clownfish labelled with program names">
</p>

<p align="center">
  <a href="media/showreel.mp4"><b>▶ Watch the one-minute showreel</b></a>
  &nbsp;·&nbsp; <a href="#download">Download</a>
  &nbsp;·&nbsp; <a href="#features">Features</a>
  &nbsp;·&nbsp; <a href="#built-with-rust">Built with Rust</a>
  &nbsp;·&nbsp; <a href="README.tr.md">Turkish</a>
</p>

PC Aquarium is a live picture of your computer. It runs as a **live wallpaper behind your desktop
icons**, as a window, fullscreen, or as a screensaver. It is written in Rust: no
installer, no runtime, no account, no telemetry.

## What am I looking at?

- 🐋 **Size is memory.** A browser holding 3 GB is a humpback whale. A 3 MB helper is a sardine.
- 💨 **Speed is CPU.** An idle program drifts. A busy one races around and pants bubbles from its gills.
- 🫧 **Bubbles are network connections.** Each one carries the flag of the country the connection
  goes to. Local network traffic gets a `LAN` bubble.
- 🪼 **The jellyfish is your GPU** (on Windows, and on Linux with an NVIDIA or AMD card). Its bell
  pulses faster under load and fills with pink light as graphics memory fills up.
- 🚪 **Open a program and its fish swims in** from the edge. Close it and the fish swims away.
- 🐳 **Outgrow 2 GB and it becomes a whale.** A program that swells while you watch turns into a
  humpback on the spot, and turns back once it slims down.

<p align="center">
  <img src="media/species.jpg" width="100%" alt="The twelve species and the kinds of programs they stand for">
</p>

<details>
<summary><b>Who is which fish?</b></summary>

<br>

| Programs | Fish |
|---|---|
| Browsers (Chrome, Edge, Firefox, Brave…) and anything using more than 2 GB | Humpback whale |
| Windows Defender and other security software | Shark |
| `svchost` instances and small helper processes | A school of sardines |
| Developer tools (VS Code, Python, Node, terminals, Docker…) | Bonito |
| Chat and mail (Discord, Teams, WhatsApp, Outlook…) | Clownfish, living around the anemone |
| Music, video, games (Spotify, VLC, Steam…) | Blue tang, yellow tang, Moorish idol |
| Office and file tools (Word, Excel, OneDrive, Notepad…) | Sea bream |
| Windows core processes (Explorer, Registry, System…) | Grouper |
| Graphics and GPU software (Blender, Photoshop, the desktop compositor…) | Manta ray |
| The KDE Plasma desktop | Sea turtle |

All processes of one program become a single fish: Chrome's dozens of processes are one whale
(on macOS, `.app` helpers are grouped under their app bundle).
Its memory is the sum of their private working sets / physical footprints, matching Task Manager or
Activity Monitor. The biggest programs, and anything you have just opened, get a fish of their own; the
small fry join the sardine school. The 2 GB rule follows a program while it runs: above 2 GB it
turns into a whale, and below 1.6 GB it turns back into what it was.

On Linux a program is the file its processes run, so a browser and all its helpers are one fish
there too. Its memory is the number GNOME System Monitor shows (resident minus shared). Background
services (systemd units) are the sardines that `svchost` instances are on Windows, and the desktop
shell, the session and the file manager are the groupers.

</details>

## Features

### Play with it

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="media/feed.webp" width="100%" alt="Clicking drops food and the fish gather to eat"><br>
      <b>Left click: feed them.</b> Food sinks from where you clicked and everyone nearby comes to eat.
      In wallpaper mode, click the desktop.
    </td>
    <td width="50%" valign="top">
      <img src="media/startle.webp" width="100%" alt="A right click makes the school scatter"><br>
      <b>Right click: startle them.</b> Fish near the cursor bolt away and regroup.
      Small fish also keep their distance from the shark on their own.
    </td>
  </tr>
</table>

### Ask any fish who it is

Hover a fish to see the program behind it: memory, CPU, open connections, the countries it talks
to and, on Windows and Linux, its GPU load. Hover a flag in the panel to see **which programs are
connected to that country**; only their fish stay labelled in the tank.

<p align="center">
  <img src="media/hover.webp" width="100%" alt="Hovering a whale shows its info card; hovering a flag lists the programs connected to that country">
</p>

<details>
<summary><b>The info card up close</b></summary>

<br>

<p align="center">
  <img src="media/card.jpg" width="100%" alt="Google Chrome as a humpback whale: 1.34 GB of memory, 5.2% of the GPU, 21 connections to six countries">
</p>

</details>

### It follows your clock

The light follows your PC's clock from dawn to night. Press <kbd>T</kbd> to pick a time yourself.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="media/day-night.webp" width="100%" alt="A full day in twelve seconds">
    </td>
    <td width="50%" valign="top">
      <img src="media/morning.jpg" width="49%" alt="Morning"> <img src="media/day.jpg" width="49%" alt="Noon"><br>
      <img src="media/sunset.jpg" width="49%" alt="Sunset"> <img src="media/night.jpg" width="49%" alt="Night">
    </td>
  </tr>
</table>

### Five sceneries

Besides the coral reef there are a kelp forest, a shipwreck, a sunken temple and the deep sea. Pick
one under **Scenery** in the tray / menu bar menu, and it remembers your choice. They follow your
clock like the reef does, except for the deep sea: it is always dark there.

<p align="center">
  <img src="media/backgrounds.jpg" width="100%" alt="Kelp forest, shipwreck, sunken temple and deep sea">
</p>

### The tank mirrors your system

- **CPU load is the current.** The harder your processor works, the stronger the water moves.
- **Memory pressure clouds the water.** As RAM fills up, the tank gets murkier.
- **The system panel** shows CPU and memory, GPU load and graphics memory (on Windows and Linux),
  network speeds (↓ received, ↑ sent), process and connection counts, and the busiest countries.
  Windows and Linux count physical adapters to avoid counting the same traffic twice.
  On macOS, the panel counts numbered `en` interfaces such as `en0` for Wi-Fi and Ethernet.
  Drag it with the mouse to wherever you like; it stays there.
- **Little notices** tell you which program just joined the tank and which one swam away.

### The jellyfish is your GPU

One jellyfish stands for the graphics card. Its bell pulses faster under load and fills with pink
light as graphics memory fills up. Hover it to see the five programs that keep the card busiest;
their fish light up and get their names.

<p align="center">
  <img src="media/jellyfish.webp" width="100%" alt="Hovering the jellyfish shows the GPU load, the graphics memory and the programs using the card; their fish are labelled">
</p>

<details>
<summary><b>Where the GPU figures come from</b></summary>

<br>

- On Windows they come from the performance counters, on Linux from the driver of an NVIDIA or AMD
  card (see [Linux](#linux)). Where neither is available there is no jellyfish. Macs, and Intel
  graphics on Linux, are not read yet; there `--demo` shows the jellyfish with sample data.
- Integrated GPUs include dedicated and shared memory. Discrete GPUs show dedicated VRAM.
- Each program and the whole card report their busiest engine, so the percentages need not add up.
- With multiple GPUs, the aquarium follows the hardware adapter with the most dedicated memory.

</details>

### Lives on your desktop

- **Live wallpaper** behind your desktop icons. Clicking the desktop feeds the fish, a middle
  click startles them and hovering still works. When your windows cover every screen it drops
  to 2 frames per second, so it costs next to nothing while you work.
- **Window, fullscreen or screensaver.** Copy the file as `pc-aquarium.scr`, right click it and
  choose Install.
- **A tray / menu bar icon** holds every setting, including starting as wallpaper at login.
- **On Linux** it lives in the desktop layer of your window manager; what that means on each
  desktop is in the [Linux](#linux) section.
- **Smooth by design.** Frames keep step with your display's refresh, so slow swimmers glide
  instead of stuttering: 30 FPS as a wallpaper, about 60 in a window or fullscreen (72 on a 144 Hz
  display).

### One aquarium across all your screens

With more than one monitor you choose where it lives: the main screen, another screen, or
**all screens as one wide tank** where fish swim from one monitor to the next. The panel and
notices stay on your main screen.

<p align="center">
  <img src="media/two-screens.webp" width="100%" alt="Two monitors showing one continuous aquarium">
</p>

<p align="center">
  <img src="media/two-screens.jpg" width="100%" alt="The full 3840×1084 frame spanning two screens">
</p>

### It speaks your language

Eight languages: English, Turkish, German, French, Spanish, Italian, Portuguese and Russian.
It starts in your system display language when that is one of them, and in English otherwise.
You can switch at any time from the tray / menu bar menu or with <kbd>G</kbd>, and it remembers your choice.
Numbers, country names and the names of system programs follow the language too.

<p align="center">
  <img src="media/languages.jpg" width="100%" alt="The system panel in eight languages">
</p>

### And the small things

- Name labels for the big fish, for every fish, or for none.
- **Demo mode** swaps your real program list for sample data, handy for screenshots. Every image
  on this page was made that way.
- Press <kbd>S</kbd> to save a clean screenshot to `Pictures\PC Aquarium`: the tank and its name
  labels, without the panel, cards and notices. Switch the labels off with <kbd>L</kbd> if you do
  not want them in the picture.
- Your choices are remembered between runs.
- If the GPU struggles for several seconds, the aquarium lowers the scene resolution in steps.
  After 10 seconds near the target frame rate, it tries one step up. If the frame rate drops
  again, it doubles the wait between attempts, up to two minutes. The interface stays sharp.
- Start it with `--eco` to save power: a window or fullscreen aquarium then drops to 30 FPS while
  you leave it alone.
- The aquarium restarts itself after a driver reset. On Windows the wallpaper also comes back by
  itself when Explorer restarts.

## Download

Download it from the [latest release](../../releases/latest). There is nothing to install.

| | |
|---|---|
| **Windows** | Get the zip, unzip it and double click `pc-aquarium.exe`. |
| **Linux** | Get the `tar.gz`, unpack it and run `./pc-aquarium` in the unpacked folder. See [Linux](#linux) for how it behaves on each desktop, and [Build from source](#build-from-source) for adding it to the application menu. |
| **macOS** | Get the macOS zip, unzip it and open **PC Aquarium**. It is one app for Apple Silicon and Intel Macs. |

- **Requires** Windows 10 or 11 (64-bit, Vulkan or DirectX 12), macOS 12+ (Metal), or Linux
  (x86-64, glibc 2.35 or newer: Ubuntu 22.04 and later) with a Vulkan graphics driver (X11 or
  Wayland).
- **Unzip it first.** It also runs straight from inside the zip, but "start with Windows" would
  then remember a temporary folder.
- The exe is not code-signed, so Windows SmartScreen may ask once. Choose **More info**, then
  **Run anyway**. You can also [build it yourself](#build-from-source).
- The Mac app is not notarized by Apple, so macOS blocks its first start. Open **System Settings**,
  go to **Privacy & Security** and choose **Open Anyway**.

## Linux

Linux support is new. It was written and tested on Ubuntu 26.04 without a Linux desktop at hand:
in headless X11 sessions (Openbox, i3 and no window manager, with the Xfce panel as the tray), in
a headless Weston session, and under Mutter, the window manager of GNOME; the KDE Plasma part in a
headless Plasma 5.27 session on Debian 12, and by a user on a real Plasma 5.27 desktop with an
NVIDIA card ([#6](../../issues/6)). What the table says about other desktops is how they are
expected to behave; reports from real desktops are welcome.

| | |
|---|---|
| **Window and fullscreen** | Native on Wayland and on X11. |
| **Live wallpaper** | A window of the "desktop" type, which window managers keep under every other window. It is an X11 window; in a Wayland session it goes through XWayland, and the app restarts itself when you switch between wallpaper and window, so that each one uses the right system. |
| **Desktop icons** | On GNOME (with a desktop icons extension, as Ubuntu has), Cinnamon and Budgie the icons are a layer of their own and stay visible above the aquarium. On KDE Plasma 5 they stay visible too, in another way: see the next row. Xfce, MATE and LXQt draw their icons and their wallpaper in one window, so there the aquarium goes on top of it and covers the icons (not tried on those yet). |
| **KDE Plasma** | Plasma also draws its icons and its wallpaper in one window, but it lets a wallpaper be a small program. On Plasma 5 in an X11 session the app uses that: it puts a wallpaper type named "PC Aquarium" into your home folder (`~/.local/share/plasma/wallpapers/com.pcaquarium.wallpaper`) and switches the screens it is shown on to that type. It draws nothing, so the aquarium, in its own window under Plasma's desktop, shows through behind the icons. Your own wallpaper setting comes back when you leave wallpaper mode or quit, and within a few seconds if the app is killed; if the session ends first, the wallpaper type puts it back by itself at the next login, after 20 seconds without the aquarium. This needs the window manager's compositing, which is on by default. Without it, on Plasma 6 and in Wayland sessions, the aquarium covers the icons. `--wallpaper-strategy above` asks for that everywhere and leaves Plasma's settings alone. |
| **Tiling window managers** | Where the window manager has no desktop layer (i3, dwm) the aquarium is put at the very bottom, outside its management. Wayland compositors without such a layer for X11 windows (Sway, Hyprland) cannot show it as a wallpaper; there it runs as a window or fullscreen. |
| **Tray icon** | A StatusNotifierItem, shown by KDE Plasma, Xfce, Cinnamon, MATE, LXQt, Budgie, Waybar, and by GNOME with the AppIndicator extension (Ubuntu has it out of the box). Where there is no tray, the wallpaper takes the keyboard instead: click the desktop, then press <kbd>W</kbd> for a window or <kbd>Q</kbd> to quit. |
| **Mouse as a wallpaper** | Clicks and hovering work wherever the pointer reaches the aquarium. Under GNOME's desktop icons on Wayland it does not: the icon layer takes the pointer. |
| **Programs and connections** | Read from `/proc`. Connections are shown for your own programs; attributing those of other users' services needs root, as it does for `ss -p`. |
| **GPU jellyfish** | NVIDIA cards are read through NVML, the library that comes with NVIDIA's driver (`nvidia-smi` uses it too), AMD cards through the files of the `amdgpu` driver. On an NVIDIA card a program's share is the average of the last six seconds, because the driver names only the programs it catches at that moment. On an AMD card only your own programs can be read. A card that has switched itself off is not woken up to be read. Intel graphics are not read yet. A user has confirmed it on a GeForce GTX 1070 Ti (Debian 12, KDE Plasma 5.27). It has not been tried on a real AMD card yet; reports are welcome. |
| **Frame pacing** | The 30 FPS wallpaper is paced by a timer, not locked to the display refresh. The drop to 2 FPS when windows cover the screen only sees X11 windows. |
| **Graphics** | Vulkan. Without a graphics driver for it (virtual machines, WSL) it falls back to software rendering, at about two frames per second. WSL reaches the graphics card through Mesa's Direct3D 12 driver (`dzn`), which Ubuntu's Mesa is built without. With that driver built from source, set `WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1`: drivers that have not passed the Vulkan conformance tests stay hidden otherwise. |

## Controls

| Key | What it does |
|---|---|
| <kbd>W</kbd> | Wallpaper mode, behind the desktop icons |
| <kbd>F11</kbd> or <kbd>F</kbd> | Fullscreen |
| <kbd>L</kbd> | Name labels: big fish / all / off |
| <kbd>H</kbd> | System panel |
| <kbd>M</kbd> | Screen: main / second / … / all screens |
| <kbd>T</kbd> | Time of day: your clock / morning / noon / sunset / night |
| <kbd>D</kbd> | Demo data |
| <kbd>S</kbd> or <kbd>F12</kbd> | Save a screenshot, without the panel and notices |
| <kbd>G</kbd> | Next language |
| <kbd>Esc</kbd> | Quit |

**Mouse:** left click feeds, right click startles, hovering shows details, dragging the system
panel moves it. As a wallpaper the right click opens the desktop's own menu, so there middle click
(or <kbd>Option</kbd>+click on macOS) startles. The desktop also draws its own selection rectangle
while you drag the panel there.

In wallpaper mode the window gets no keyboard, so everything is in the menu of **the fish icon
in the notification area / menu bar / system tray**: wallpaper mode, fullscreen, screen, panel, labels, time of day,
scenery, demo data, screenshot, language, autostart at login, quit.

<details>
<summary><b>Command line options</b></summary>

<br>

| Option | What it does |
|---|---|
| `--wallpaper` | Start as a live wallpaper |
| `--fullscreen` | Start fullscreen |
| `--monitor N` | Screen to use (1 is the main one); the menu choice by default |
| `--span` | Stretch across all screens: one wide aquarium |
| `--demo` | Use sample data instead of your real programs |
| `--labels big\|all\|off`, `--no-panel` | Labels and panel |
| `--hour 0-24` | Fix the time of day |
| `--scene name` | Scenery: `reef`, `kelp`, `wreck`, `temple` or `deep`; the menu choice by default |
| `--fps N` | Cap the frame rate at N. Without it the wallpaper runs at up to 30 FPS. Windowed, fullscreen and screensaver modes run at about 60 FPS, in step with the display: 60 on 60, 120 and 240 Hz, 72 on 144 Hz, 75 on 75 Hz. |
| `--eco` | In windowed and fullscreen modes, drop to 30 FPS after 3 seconds without input. Mouse, keyboard or touch input brings the full frame rate back. An explicit `--fps N` takes precedence. |
| `--scale 0.3-1` | Set a fixed scene scale and disable automatic adjustments. By default the scale starts from the output size and adapts to the frame rate. Use `--scale 1` for full resolution. |
| `--lang code` | Interface language: `en`, `tr`, `de`, `fr`, `es`, `it`, `pt` or `ru`; your system's display language by default |
| `--shot file.png` | Render one frame without opening a window (`--size 1920x1080`, `--warm seconds`) |
| `/s` | Run as a screensaver |

</details>

## Privacy

**Nothing leaves your computer.** PC Aquarium makes no network requests at all.

- It reads the names, memory, CPU and GPU use of running processes, the list of open TCP
  connections, and how many bytes the network adapters have carried. That is the same information
  Task Manager and Resource Monitor show.
- The country of a connection is looked up in a table **built into the exe**, so no address is
  ever sent anywhere to be resolved. Behind content delivery networks the table gives the country
  the address is registered in, not where the server really sits.
- It writes only what you ask for: your settings in `%APPDATA%\PC Aquarium\settings.txt`
  (Windows), `~/Library/Application Support/PC Aquarium/settings.txt` (macOS) or
  `~/.config/pc-aquarium/settings.txt` (Linux), screenshots when you press <kbd>S</kbd>, and one
  Registry value (Windows), LaunchAgent plist (macOS) or autostart entry
  (`~/.config/autostart/pc-aquarium.desktop`, Linux) if you turn on autostart at login.

## Built with Rust

The whole thing is one Rust binary. There is no engine, and the program ships no image, model or
font file: **every fish, every texture, every rock and every flag is generated by code** when it
starts. The only data it carries is the IP-to-country table.

| | |
|---|---|
| **Language** | Rust, about 23,400 lines (4,500 of them the Linux layer), plus ~940 lines of Objective-C (`src/sys/macos.m`) and ~1,080 lines of WGSL shaders |
| **Rendering** | [`wgpu`](https://wgpu.rs) on Vulkan, DirectX 12, or Metal: caustics, shadow map, 4× MSAA HDR scene, bloom, light shafts, tone mapping |
| **Fish** | Meshes and scale textures built procedurally per species, animated in the vertex shader |
| **Behaviour** | Schooling (boids), territory lanes, steering with turning inertia, feeding, fleeing the shark |
| **System data** | [`sysinfo`](https://crates.io/crates/sysinfo) (processes on Windows; host CPU and RAM totals), native private working set (Windows) / `proc_pid_rusage` process metrics (macOS), OS TCP table (`GetExtendedTcpTable` / `libproc`), `/proc` on Linux (processes, memory from `statm`, the kernel's TCP table), the GPU performance counters (Windows), NVML and the `amdgpu` driver's files (Linux), the byte counters of the network adapters (`GetIfTable2` on Windows, `sysinfo` elsewhere), an embedded binary-search table for countries |
| **OS integration** | [`windows-sys`](https://crates.io/crates/windows-sys) and [`windows`](https://crates.io/crates/windows) on Windows; Cocoa, CoreGraphics, CoreVideo (`CVDisplayLink`), and `libproc` on macOS; [`x11rb`](https://crates.io/crates/x11rb) for the desktop layer and a small hand-written D-Bus client for the tray icon on Linux |
| **Text and UI** | [`fontdue`](https://crates.io/crates/fontdue) glyphs in a small custom immediate-mode painter |
| **Flags** | 74 flags drawn with a few lines of code each; other countries get a two-letter badge |
| **Languages** | One translation table for eight languages; a test fails if any text is missing in any of them |
| **Tests** | 83 unit tests on Windows and 125 on Linux, from fish behaviour to the tray menu |

Deciding who becomes which fish is a `match` (from `src/sim/mod.rs`, comments translated):

```rust
pub fn species_for(cat: Category, key: &str, mem_mb: f32) -> SpeciesId {
    let h = hash_str(key);
    let ordinary = matches!(cat, Category::Dev | Category::Chat | Category::Media | Category::Office | Category::Other);
    if mem_mb >= WHALE_MB && ordinary {
        return SpeciesId::Whale; // anything that hoards 2 GB is a whale
    }
    match cat {
        Category::Browser => SpeciesId::Whale,
        Category::Security => SpeciesId::Shark,
        Category::SystemHost => SpeciesId::Sardine,
        Category::Dev => SpeciesId::Bonito,
        Category::Chat => SpeciesId::Clown,
        Category::Media => [SpeciesId::BlueTang, SpeciesId::YellowTang, SpeciesId::Idol][(h % 3) as usize],
        Category::Office => SpeciesId::Bream,
        Category::Core => SpeciesId::Grouper,
        Category::Graphics => SpeciesId::Manta,
        Category::Other => OTHERS[(h % 7) as usize], // unknown programs get a stable pick
    }
}
```

<details>
<summary><b>Where things live</b></summary>

<br>

```
src/
├── main.rs          window, wallpaper and screensaver modes, frame pacing, command line
├── app.rs           ties data, simulation, renderer and interface together
├── sim/             the aquarium: fish behaviour, schooling, food, bubbles
├── fish/            species, procedural meshes and textures
├── scene/           the five sceneries, their water and light for each hour of the day, the camera
├── gfx/             wgpu renderer, WGSL shaders, text and interface painter
├── hud.rs           panel, info cards, labels, notices
├── flags.rs         the flags, drawn in code
├── lang.rs          the eight interface languages and their translation table
└── sys/             processes, connections, countries, GPU load, network speeds,
    │                settings, tray icon, wallpaper layer, screens, refresh-locked timing
    └── linux/       the Linux layer: /proc, GPU load, the X11 desktop layer, the D-Bus tray icon
tools/make_media.py  renders the pictures and clips on this page
tools/release.ps1    builds the Windows exe for publishing, without local paths in it
tools/bundle_macos.sh builds and signs PC Aquarium.app for macOS without local paths in it
tools/package_linux.sh builds the Linux program without local paths in it and packs it
```

Comments in the core Rust modules and the Linux layer are in Turkish; macOS additions are in English. Error messages and command line output are in English
(and Turkish); everything you see in the aquarium itself comes in all eight languages.

</details>

## Build from source

You need [Rust](https://rustup.rs) (with the MSVC toolchain on Windows, Xcode Command Line Tools on
macOS, or a C compiler and linker on Linux: `sudo apt install build-essential` on Debian and
Ubuntu, `sudo dnf install gcc` on Fedora).

```
cargo build --release
cargo test
```

The exe appears in `target\release\pc-aquarium.exe` (`target/release/pc-aquarium` on macOS and Linux).

A plain release build carries the paths of your home and project folders inside the exe (they are
part of the libraries' error messages). To build the file you publish without them:

```
powershell -File tools\release.ps1
```

On macOS, build and ad-hoc sign `PC Aquarium.app` (with `AppIcon.icns` generated and local paths
remapped out) using:

```
./tools/bundle_macos.sh
```

which outputs `target/release/PC Aquarium.app` and, next to it, a zip of the app to publish. With
`UNIVERSAL=1` in front of the command it builds one app for Apple Silicon and Intel Macs; the CI
workflow has a job (started by hand) that does this.

On Linux the build needs no development packages: the X11, Wayland and Vulkan libraries are
loaded when the program runs. What has to be installed to run it is a Vulkan driver for your
graphics card (`mesa-vulkan-drivers` on Debian and Ubuntu, or the NVIDIA driver) and, on X11,
`libxkbcommon-x11`. To build the program without local paths in it and pack it with a desktop
entry and its icon:

```
./tools/package_linux.sh
```

which outputs `target/release/pc-aquarium-<version>-linux-x86_64.tar.gz`. A Linux build only runs
on distributions whose C library is at least as new as the one it was built with; for that reason
the CI workflow has a job (started by hand) that builds the package on Ubuntu 22.04. To add the
unpacked program to the application menu:

```
install -Dm755 pc-aquarium ~/.local/bin/pc-aquarium
install -Dm644 pc-aquarium.desktop ~/.local/share/applications/pc-aquarium.desktop
install -Dm644 pc-aquarium.png ~/.local/share/icons/hicolor/256x256/apps/pc-aquarium.png
```

Every picture and clip on this page is rendered by the program itself, with demo data. To make
them again (needs Python with Pillow and NumPy, and ffmpeg):

```
python tools/make_media.py target/release/pc-aquarium.exe media
```

To refresh the country table, download DB-IP's free "IP to Country Lite" CSV and run:

```
cargo run --release --bin geoprep -- dbip-country-lite-YYYY-MM.csv assets/ipcountry.bin
```

## Performance and limits

Measured on an AMD Radeon 780M (integrated graphics) at 1920×1080:

| | |
|---|---|
| Window or fullscreen | 60 frames per second on a 60 Hz display |
| Live wallpaper | 30 frames per second, 6 to 9% of one CPU core, about 460 MB of memory, most of it graphics memory |
| Wallpaper across two screens (3840×1084) | 30 frames per second |
| Desktop fully covered by windows | 2 frames per second |

Measured on Apple M2 (Metal) at 1920×1080:

| | |
|---|---|
| Live wallpaper (visible, `CVDisplayLink` @ 144 Hz / 5) | ~29 frames per second, ~17% of one CPU core (~2.2% total CPU), ~155 MB RSS / ~355 MB physical footprint |
| Desktop covered by windows | 2 frames per second, ~2.4% of one CPU core (~0.3% total CPU), ~155–159 MB RSS / ~355 MB physical footprint |

- Most of that memory is the fish textures and the frames being drawn; with integrated graphics
  it comes out of ordinary RAM. Task Manager's Memory column shows it right after start, then drops
  to about 15 MB once Windows trims the program's working set; the Shared GPU memory column on the
  Details tab still shows it.
- Tested on Windows 11 and macOS (Apple Silicon, Metal); Windows 10 uses an older desktop
  layout that the code also handles but that has not been tested.
- The fish and the scenery are generated by code. They look good from the couch, not under a
  microscope.
- When your monitors have different refresh rates, the wallpaper keeps step with the main one. A
  window or fullscreen aquarium keeps step with the monitor it is on.
- On Linux it was tested in headless sessions and, by a user, on one KDE Plasma desktop (see
  [Linux](#linux)). With a graphics card it was measured in WSL alone, on the Radeon 780M through
  Mesa's Direct3D 12 driver, at 1920×1080: 30 frames per second as a wallpaper and 60 in a window or
  fullscreen with a hundred fish. There are no measurements from a Linux desktop yet.

## Credits

Country lookup uses the free IP to Country Lite database by [DB-IP](https://db-ip.com),
licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

The Rust crates this program is built with are listed in [THIRD-PARTY.md](THIRD-PARTY.md).

## License

PC Aquarium is released under the [MIT License](LICENSE): use it, change it and share it freely,
as long as the license text stays with it. The country table keeps its own license (CC BY 4.0),
and so do the crates it is built with.
