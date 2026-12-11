<p align="center">
  <img src="icon.svg" alt="Pulpo logo" width="96" />
</p>

<h1 align="center">Pulpo</h1>

<p align="center">
  All your web apps in one window, without ads.<br />
  Built with Rust and Tauri for Linux, Windows and macOS, with Brave's ad-blocking engine.
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="Pulpo's home page with apps grouped into Messaging, Work and Music, with unread counters" width="900" />
</p>

---

Pulpo puts WhatsApp, Telegram, Slack, YouTube Music or any other web app in a
single window with a sidebar, like Rambox, but without Electron or Node.js.
The app itself is Rust ([Tauri 3](https://v3.tauri.app)) and the web apps run
in Chromium, so they feel as fast as in a browser. Each app gets its own
session, and ads are blocked with the same engine and filter lists as Brave.

## Highlights

- **Any web app.** Pick one from the built-in catalog (WhatsApp, Telegram,
  Discord, Slack, Messenger, Instagram, Teams, Gmail, Outlook, Google
  Calendar, YouTube Music, YouTube, X, LinkedIn, ChatGPT, Claude, Notion,
  Trello, GitHub) or add any address you like.
- **Ad blocking per app.** Brave's engine
  ([adblock-rust](https://github.com/brave/adblock-rust)) with the uBlock
  Origin, EasyList, EasyPrivacy and Brave lists, including the uBO scriptlets
  that remove YouTube ads. Turn it off for apps that don't need it (like
  messaging apps) and they load a bit faster.
- **Home page.** Every app at a glance, grouped, with unread counters. Press
  <kbd>Esc</kbd> three times inside any app to get back to it.
- **One app on the home page.** Optionally pick one app to show in the bottom
  half of the home page (⚙ → *App on the home page*, or right-click → *Show on
  home page*). It's the app itself, not a copy: open it from its button and
  you're on the same page, full size. Drag the bar between them to resize it
  (double-click: back to half); Pulpo remembers the size.
- **Groups and your own order.** Put apps in groups (Work, Personal…),
  collapse them, and drag icons to reorder them.
- **Your icons.** The site's own icon is downloaded automatically; you can also
  pick any image or just use a colored letter.
- **Disable without removing.** A disabled app is fully closed: it doesn't
  load, use memory or get notifications until you enable it again.
- **Separate sessions.** Each app has its own profile (cookies, logins,
  cache). Google, Apple, Microsoft or GitHub sign-in pop-ups open inside Pulpo
  so logins complete in the right app.
- **Rambox-style shortcuts** that also work while you're typing inside an app.
- **Notifications take you there.** Clicking an app's notification brings
  Pulpo to the front with that app open.
- **Right size on every screen.** On Linux with Hyprland's
  `xwayland:force_zero_scaling` (Omarchy), Pulpo applies each screen's scale
  itself and switches it when you move the window between screens.
- **English, Português, Español.**
- **YouTube Music mini player.** Enable it in Manage apps to show the current
  track, artwork, playback controls and volume at the bottom left of Home.
  Drag the progress bar to seek, or click the artwork or track to open the app.
  It uses the YouTube Music session already open in Pulpo and updates on
  playback changes without polling. It is disabled by default.
- **Claude can read your chats (MCP).** Turn on *Let Claude read your apps*
  in Manage apps and, while Pulpo is open, any MCP client (Claude Desktop,
  Claude Code, a claude.ai connector…) can read your WhatsApp and WhatsApp
  Business chats and the text of your other apps. Read-only, local, protected
  by a secret key, and you choose which apps it sees. See
  [Claude and MCP](#claude-and-mcp).

<p align="center">
  <img src="docs/screenshots/app.png" alt="YouTube Music open in Pulpo, without ads" width="900" />
</p>

<table>
  <tr>
    <td><img src="docs/screenshots/catalog.png" alt="Add app dialog with the catalog of known apps and a Custom option" /></td>
    <td><img src="docs/screenshots/form.png" alt="Edit app dialog: name, address, group, icon and ad blocking" /></td>
  </tr>
  <tr>
    <td align="center">Add an app from the catalog or any address</td>
    <td align="center">Name, address, group, icon and ad blocking per app</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/menu.png" alt="Right-click menu on an app: reload, block ads, edit, disable, remove" /></td>
    <td></td>
  </tr>
  <tr>
    <td align="center">Right-click an app for quick actions</td>
    <td></td>
  </tr>
</table>

## Keyboard shortcuts

They work from the sidebar and also with the focus inside an app.

| Shortcut | Action |
| --- | --- |
| <kbd>Ctrl</kbd> <kbd>Ctrl</kbd> (tap twice) | Switch between the last two apps |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>Ctrl</kbd>+<kbd>9</kbd> | Go to the app at that position in the sidebar |
| <kbd>Ctrl</kbd>+<kbd>Space</kbd> | Quick switcher: type to filter your apps, <kbd>Enter</kbd> to open one |
| <kbd>Esc</kbd> <kbd>Esc</kbd> <kbd>Esc</kbd> | Home page |
| <kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd> / <kbd>Ctrl</kbd>+<kbd>0</kbd> | Bigger / smaller / automatic size on this screen (sidebar focused) |
| Middle click on an icon | Reload the app |

## Managing apps

- **+** adds an app; **⚙** opens *Manage apps* (edit, enable/disable, remove,
  move up/down, screen size, language). Right-clicking an icon gives the same
  options.
- **Order and groups**: drag icons in the sidebar (dropping one on a group
  title moves it into that group), use ↑/↓ in *Manage apps*, or edit
  `~/.local/share/com.pulpo.app/services.json` while Pulpo is closed: the file
  order is the sidebar order and `"group"` groups apps (apps without a group
  go first).
- **Removing** an app also deletes its session and data.
- **Links** that open a new window go to your default browser, except sign-in
  pop-ups, which stay in Pulpo.

## Claude and MCP

Pulpo includes an [MCP](https://modelcontextprotocol.io) server so Claude can
read what your apps show. It is off by default: enable it in ⚙ → *Let Claude
read your apps (MCP server)*, and untick there any app Claude shouldn't see.

Tools (all read-only, except that `read_chat` with a chat name clicks that chat
open in Pulpo, which makes WhatsApp mark it as read):

| Tool | What it does |
| --- | --- |
| `list_apps` | Apps in Pulpo: id, name, URL, loaded or not, which one is in front. |
| `list_chats` | WhatsApp / WhatsApp Business: chats on screen with time, last message and unread count. |
| `read_chat` | WhatsApp: latest messages of the open chat, or of the chat you name. |
| `read_app` | Any app: visible text of the current page (optionally of a CSS selector). |

Only what the page has rendered can be read (WhatsApp keeps the recent chats
and the latest few dozen messages of the open chat), and only while Pulpo is
open and the app is loaded.

**Claude Desktop / Claude Code (stdio).** *Copy config* in Manage apps copies
something like this, ready for `claude_desktop_config.json`:

```json
{ "mcpServers": { "pulpo": { "command": "/path/to/Pulpo.AppImage", "args": ["mcp"] } } }
```

With Claude Code: `claude mcp add pulpo -- /path/to/Pulpo.AppImage mcp`.
`pulpo mcp` doesn't open a window: it talks to the running Pulpo (port and key
from `~/.local/share/com.pulpo.app/mcp.json`) and, if Pulpo is closed, its
tools say so. If an update renames the AppImage, update the path.

**HTTP.** The server listens on `http://127.0.0.1:17345/mcp` (another free port
if that one is taken) and needs the key, either as `Authorization: Bearer
<key>` or in the URL, `…/mcp/<key>` (*Copy URL*). It only accepts connections
from this computer: a claude.ai custom connector can only reach it through a
tunnel (Cloudflare Tunnel, Tailscale Funnel…). Whoever has that URL can read
your chats, so keep it private and use *New key* to revoke it.

## Install

Download the latest release from
[Releases](https://github.com/eitalouarruda/pulpo/releases/latest):

- **Linux**: `Pulpo_<version>_amd64.AppImage`. Make it executable and run it,
  or open it with AppImageLauncher / Gear Lever to integrate it into your
  menu. It bundles its own Chromium, so it works on any recent distro.
- **Windows**: `Pulpo_<version>_x64-setup.exe` (or the `.msi`). It uses
  WebView2, which already comes with Windows.
- **macOS 13+**: `Pulpo_<version>_aarch64.dmg` for Apple Silicon or
  `Pulpo_<version>_x64.dmg` for Intel. Open the disk image and drag Pulpo to
  Applications. It bundles Chromium (CEF). The app currently uses an ad-hoc
  signature; Developer ID notarization is still pending.

**Updates.** On Linux and Windows, Pulpo checks the latest GitHub release and, if
there's a newer one, asks before doing anything. If you say yes it downloads
it and restarts on the new version: the AppImage replaces itself (only one
file is left, and AppImageLauncher's menu entry follows it); on Windows the
installer runs in passive mode and keeps your data.

## How ad blocking works

Lists are downloaded at startup and refreshed once a day
(`~/.cache/com.pulpo.app/filter-lists`).

| Layer | Linux (CEF) | Windows (WebView2) |
| --- | --- | --- |
| Network (requests to ad and tracker domains) | DevTools Protocol `Fetch` domain + Brave's engine for every request | `WebResourceRequested` + Brave's engine for every request |
| Cosmetic (hide ad elements) | CSS injected at the start of every document | same |
| uBO scriptlets (`+js(...)`) | Injected at the start of every document | same |

YouTube ads can't be blocked by URL because they come inside the player
responses; the uBlock Origin scriptlets (`json-prune`, `set-constant`, …)
remove them, just like in Brave. They are generated from uBO's source with:

```sh
pnpm update-ubo        # or: node scripts/update-ubo-resources.mjs <tag>
```

## Why Chromium on Linux

Tauri normally uses the system web view, which on Linux is WebKitGTK. In
benchmarks navigating YouTube Music it was about 3× slower than Chromium, so
Pulpo uses Tauri 3's CEF runtime on Linux. On Windows WebView2 is already
Chromium.

The official CEF builds don't play H.264/AAC (MP4 videos, Discord's GIFs), so
the AppImage ships the same CEF version with proprietary codecs, taken from
Arch's [`cef-vaapi`](https://github.com/bnema/cef-vaapi) package by
`scripts/cef-codecs.sh`. Local development builds use the official CEF.

On Linux Pulpo runs through XWayland. With Hyprland and
`xwayland:force_zero_scaling = true`, X11 apps aren't scaled, so Pulpo asks
Hyprland for the scale of the screen the window is on and applies it as zoom
(e.g. 160 % on a laptop at 1.6). You can override it per screen; it's stored
in `settings.json`.

## Development

Requirements: Rust, Node.js with pnpm, and on Linux GTK 4.12+, CMake and
Ninja (the Chromium/CEF distribution is downloaded on the first build, about
1 GB).

```sh
./dev.sh               # pnpm install if needed, then tauri dev
./dev.sh --update-ubo  # regenerate the uBlock Origin scriptlets first
./dev.sh --bench       # YouTube Music navigation benchmark
```

See what the blocker would do on a page, with the real lists:

```sh
cd src-tauri
cargo run --release -p blocker --example inspect --features content-blocking -- https://music.youtube.com/
```

The **Build Linux**, **Build Windows**, and **Build macOS** workflows run
independently. Each OS validates and uploads its own installers without waiting
for the others. Linux builds its AppImage on Arch and smoke-tests it on Ubuntu;
Windows produces NSIS/MSI installers; macOS produces Intel and Apple Silicon
DMGs. Download artifacts from the corresponding Actions run or the release page.

All workflows use `MAJOR.MINOR.<commit count>` (full Git history), so the same
commit has the same version on every OS. A release becomes public as soon as
one OS passes, and other systems add their files when ready. A failed OS keeps
its previous downloadable version; rerun only that OS after fixing it. All three
workflows also support **Run workflow** in Actions.

### macOS builds and validation

The **Build macOS** workflow also runs on pull requests and manual runs. It
builds versioned `.app` bundles and `.dmg` installers
using CEF/Chromium and the same Brave blocker as Linux. Installers are available
as `macos-installers-*` workflow artifacts and, for releases, on the release
page alongside Linux and Windows. The minimum configured macOS version is 13;
CI currently runs macOS 15.

The workflow checks Rust, the blocker, the bundle signature and CEF helpers,
then starts the real app and verifies navigation, isolated cookies/storage,
and multiple file drops through Chromium with intact contents. The Linux CI
also performs a real external file drag from a GTK window under Xvfb. File
drops go to the visible service under the pointer; the sidebar does not
automatically switch apps during a drag. On Windows, WebView2 receives files
natively; macOS uses CEF's native drop handling with a parent-window fallback.
The CDP macOS smoke test does not automate dragging from Finder.

macOS auto-update and a CEF build with H.264/AAC codecs are still pending.
Real account logins, calls, OS notification permissions and proprietary/DRM
media still need platform validation; the local fixture does not prove those.

## Licenses

`src-tauri/crates/blocker/resources/ubo-resources.json` contains uBlock
Origin's scriptlets (GPL-3.0). adblock-rust is MPL-2.0.
