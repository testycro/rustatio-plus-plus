<div align="center">
  <img src="crates/rustatio-desktop/icons/icon.png" alt="Rustatio++ Logo" width="128" height="128">
</div>

# 🚀 Rustatio++

A modern, cross-platform BitTorrent ratio management tool that emulates popular torrent clients. Built with Rust and Tauri for a fast, native desktop experience.

Accurately simulate seeding behavior by emulating **uTorrent**, **qBittorrent**, **Transmission**, **Deluge**, **BitTorrent**, or **rTorrent** with customizable upload/download rates and tracker interactions.

> [!IMPORTANT]
> This tool is for **educational purposes only**. Manipulating upload/download statistics on BitTorrent trackers may violate the terms of service of private trackers and could result in account suspension or ban. Use at your own risk.

Rustatio++ started from [rustatio](https://github.com/takitsu21/rustatio) by takitsu21 and is now developed on its own. Compared with the original, it adds:

- an admin daemon built into the app, with rules editable as a list, a workflow of blocks or text
- configurable BitTorrent client definitions
- a Statistics page that checks every torrent against detection tips, with one-click fixes
- an interface in English, French, Spanish, German and Russian
- the Plus Plus themes, light and dark, used by default
- support for more than a thousand torrents, with tracker errors retried instead of stopping them

It has not been tested on macOS yet.

## 📸 Screenshots

The images follow the light or dark theme of your browser.

### Instances and watch folder

<table>
  <tr>
    <td width="50%">
      <a href="screenshots/instances-light.webp">
        <picture>
        <source media="(prefers-color-scheme: dark)" srcset="screenshots/instances-dark.webp">
        <img src="screenshots/instances-light.webp" alt="Instances grid with filters">
        </picture>
      </a>
      <p align="center"><em>Instances grid with filters</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/watch-light.webp">
        <picture>
        <source media="(prefers-color-scheme: dark)" srcset="screenshots/watch-dark.webp">
        <img src="screenshots/watch-light.webp" alt="Watch folder explorer">
        </picture>
      </a>
      <p align="center"><em>Watch folder explorer</em></p>
    </td>
  </tr>
</table>

### Admin daemon

<p align="center">
<a href="screenshots/daemon-rules-light.webp">
  <picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/daemon-rules-dark.webp">
  <img src="screenshots/daemon-rules-light.webp" alt="Daemon rules editor, workflow view" width="100%">
  </picture>
</a>
<br><em>Daemon rules editor, workflow view</em>
</p>

### Statistics

<p align="center">
<a href="screenshots/statistics-light.webp">
  <picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/statistics-dark.webp">
  <img src="screenshots/statistics-light.webp" alt="Statistics: detection tips, consistency and bandwidth checks" width="100%">
  </picture>
</a>
<br><em>Statistics: detection tips, consistency and bandwidth checks</em>
</p>

### Settings and access

<table>
  <tr>
    <td width="50%">
      <a href="screenshots/clients-light.webp">
        <picture>
        <source media="(prefers-color-scheme: dark)" srcset="screenshots/clients-dark.webp">
        <img src="screenshots/clients-light.webp" alt="Client management">
        </picture>
      </a>
      <p align="center"><em>Client management</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/client-editor-light.webp">
        <picture>
        <source media="(prefers-color-scheme: dark)" srcset="screenshots/client-editor-dark.webp">
        <img src="screenshots/client-editor-light.webp" alt="Client editor">
        </picture>
      </a>
      <p align="center"><em>Client editor</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/detection-tips-light.webp">
        <picture>
        <source media="(prefers-color-scheme: dark)" srcset="screenshots/detection-tips-dark.webp">
        <img src="screenshots/detection-tips-light.webp" alt="Detection tips">
        </picture>
      </a>
      <p align="center"><em>Detection tips</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/authentication-light.webp">
        <picture>
        <source media="(prefers-color-scheme: dark)" srcset="screenshots/authentication-dark.webp">
        <img src="screenshots/authentication-light.webp" alt="Authentication for the self-hosted version">
        </picture>
      </a>
      <p align="center"><em>Authentication for the self-hosted version</em></p>
    </td>
  </tr>
</table>

### Crazy themes

Ten animated themes for those who find the others too quiet. Each one has its own settings, behind the button next to the theme menu. Their windows are framed by a decoration of the theme (vines, cherry branches, icicles, flames…), which can be toned down or turned off there.

<details>
<summary><b>Show the collection</b> (20 screenshots)</summary>

<table>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/plus-grid.webp"><img src="screenshots/themes/plus-grid.webp" alt="Crazy Plus, instances grid"></a>
      <p align="center"><em>Crazy Plus, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/plus-instance.webp"><img src="screenshots/themes/plus-instance.webp" alt="Crazy Plus, instance view"></a>
      <p align="center"><em>Crazy Plus, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/galaxy-grid.webp"><img src="screenshots/themes/galaxy-grid.webp" alt="Crazy Galaxy, instances grid"></a>
      <p align="center"><em>Crazy Galaxy, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/galaxy-instance.webp"><img src="screenshots/themes/galaxy-instance.webp" alt="Crazy Galaxy, instance view"></a>
      <p align="center"><em>Crazy Galaxy, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/earth-grid.webp"><img src="screenshots/themes/earth-grid.webp" alt="Crazy Earth, instances grid"></a>
      <p align="center"><em>Crazy Earth, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/earth-instance.webp"><img src="screenshots/themes/earth-instance.webp" alt="Crazy Earth, instance view"></a>
      <p align="center"><em>Crazy Earth, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/water-grid.webp"><img src="screenshots/themes/water-grid.webp" alt="Crazy Water, instances grid"></a>
      <p align="center"><em>Crazy Water, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/water-instance.webp"><img src="screenshots/themes/water-instance.webp" alt="Crazy Water, instance view"></a>
      <p align="center"><em>Crazy Water, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/fire-grid.webp"><img src="screenshots/themes/fire-grid.webp" alt="Crazy Fire, instances grid"></a>
      <p align="center"><em>Crazy Fire, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/fire-instance.webp"><img src="screenshots/themes/fire-instance.webp" alt="Crazy Fire, instance view"></a>
      <p align="center"><em>Crazy Fire, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/wind-grid.webp"><img src="screenshots/themes/wind-grid.webp" alt="Crazy Wind, instances grid"></a>
      <p align="center"><em>Crazy Wind, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/wind-instance.webp"><img src="screenshots/themes/wind-instance.webp" alt="Crazy Wind, instance view"></a>
      <p align="center"><em>Crazy Wind, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/ice-grid.webp"><img src="screenshots/themes/ice-grid.webp" alt="Crazy Ice, instances grid"></a>
      <p align="center"><em>Crazy Ice, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/ice-instance.webp"><img src="screenshots/themes/ice-instance.webp" alt="Crazy Ice, instance view"></a>
      <p align="center"><em>Crazy Ice, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/electric-grid.webp"><img src="screenshots/themes/electric-grid.webp" alt="Crazy Electric, instances grid"></a>
      <p align="center"><em>Crazy Electric, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/electric-instance.webp"><img src="screenshots/themes/electric-instance.webp" alt="Crazy Electric, instance view"></a>
      <p align="center"><em>Crazy Electric, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/nature-grid.webp"><img src="screenshots/themes/nature-grid.webp" alt="Crazy Nature, instances grid"></a>
      <p align="center"><em>Crazy Nature, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/nature-instance.webp"><img src="screenshots/themes/nature-instance.webp" alt="Crazy Nature, instance view"></a>
      <p align="center"><em>Crazy Nature, instance view</em></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <a href="screenshots/themes/sakura-grid.webp"><img src="screenshots/themes/sakura-grid.webp" alt="Crazy Sakura, instances grid"></a>
      <p align="center"><em>Crazy Sakura, instances grid</em></p>
    </td>
    <td width="50%">
      <a href="screenshots/themes/sakura-instance.webp"><img src="screenshots/themes/sakura-instance.webp" alt="Crazy Sakura, instance view"></a>
      <p align="center"><em>Crazy Sakura, instance view</em></p>
    </td>
  </tr>
</table>

</details>

## Features

- **Modern GUI**: Built with Tauri and Svelte 5
- **Themes**: Plus Plus (default, follows the light or dark mode of your system), plus the original, Old, Catppuccin, Tokyo Night, Dracula and Gruvbox families
- **Multilingual**: English, French, Spanish, German and Russian, picked from the browser or system language and changeable in Settings > General (see [Languages](#languages))
- **Cross-platform**: Linux, Windows, and macOS
- **Client emulation**: uTorrent, qBittorrent, Transmission, Deluge, BitTorrent, and rTorrent, plus your own client definitions (add, edit, duplicate, import/export)
- **Multi-instance support**: Run and manage more than a thousand torrents at the same time
- **Realistic statistics**: Randomize rates and ratio, or ramp them up progressively
- **Presets**: Built-in and custom presets, with every setting shown, editable, duplicable and importable/exportable (the client is checked on import)
- **Stop conditions**: Stop automatically at a target ratio, upload/download amount, or seed time
- **Idle handling**: Pause announces when there are no leechers or seeders
- **Performance analytics**: Live upload/download stats and interactive charts
- **Statistics and detection check**: Global figures, per-tracker consistency and bandwidth, and a check of every torrent against the detection tips, with fixes (see [Statistics page](#statistics-page))
- **Watch folder**: Automatically load new `.torrent` files from a directory
- **Torrent archive**: Optionally keep the `.torrent` file in an archive folder when deleting a torrent
- **Remote servers**: The desktop app can also control your Rustatio++ servers, one at a time, and switch between them (see [Manage remote servers](#manage-remote-servers))
- **Admin daemon**: Rule-based automation built into the app (no extra process or configuration), with the rules editable as a list, as a workflow of blocks or as text
- **Resilient announces**: A tracker error switches the torrent to a degraded mode and retries instead of stopping it
- **VPN port sync** (Docker): Follow Gluetun's forwarded port automatically
- **TOML configuration** and detailed console logging

## Getting Started

Rustatio++ runs as a native desktop app or as a self-hosted Docker server with a web UI.

### Desktop

Download the latest release for your platform from [Releases](https://github.com/testycro/rustatio-plus-plus/releases).

**Windows**

Choose `x64` for Intel or AMD PCs, or `arm64` for Windows on Arm.

- **Installer:** run `Rustatio_<version>_<arch>-setup.exe`, then launch Rustatio++ from the Start Menu.
- **Portable:** extract `Rustatio_<version>_<arch>-portable.zip` into a folder where you can write (a USB key works) and run `Rustatio.exe`. Keep `portable.flag` beside it: settings, instances, presets, the admin daemon files and the WebView2 profile then stay in `data/` beside the executable, and the default watch folder is `torrents/` beside it. Nothing is written to your Windows profile. It uses the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) of Windows 10 and 11.

The portable edition does not update itself: quit Rustatio++ from the tray, then extract the new ZIP over the old files, keeping `data/`. To move it, copy the whole folder. It never takes the files of an installed Rustatio++. Protect the folder like your user profile: saved settings may hold passwords (proxy) and tokens (servers).

**macOS**

1. Open the `.dmg` file and drag Rustatio++ to your Applications folder
2. Launch it from Applications (you may need to allow it in System Settings → Privacy & Security)

**Linux**

Debian/Ubuntu:

```bash
sudo apt install ./Rustatio_*.deb
```

Fedora/RHEL/CentOS:

```bash
sudo dnf install Rustatio-*.rpm
```

AppImage (universal):

```bash
chmod +x Rustatio_*.AppImage && ./Rustatio_*.AppImage
```

#### Manage remote servers

The desktop app can control Rustatio++ servers as well as its own instances. Click **This computer** in the top bar, choose **Add server**, then enter the server's address (for example `http://192.168.1.10:8080`) and its `AUTH_TOKEN` if it has one. Use the same menu to switch between servers or go back to this computer; each server shows its version.

The app controls one server at a time. Instances on the others, and on this computer while the app shows a server, keep running. Changes made in the app, in the web UI or by the admin daemon show up in both. Tokens are saved unencrypted on your computer: use HTTPS or a VPN to reach a server over the internet.

### Standalone Binary (Self-Hosted)

Each release includes the server as a single static binary for Linux, AMD64 (`x86_64`) and ARM64 (`aarch64`, such as a Raspberry Pi or an ARM NAS). It embeds the web UI and the admin daemon, and runs on any distribution without Docker or a glibc version requirement.

```bash
archive="rustatio-server-$(uname -m)-unknown-linux-musl.tar.gz"
curl -fL -O "https://github.com/testycro/rustatio-plus-plus/releases/latest/download/$archive"
curl -fL -O https://github.com/testycro/rustatio-plus-plus/releases/latest/download/SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
tar -xzf "$archive"
mkdir -p data
PORT=8080 DATA_DIR=./data ./rustatio-server
# http://localhost:8080 (or http://<server-ip>:8080)
```

The server needs a writable data directory (`DATA_DIR`, `/data` by default). It reads the same variables as the Docker image (see the table below), for example `WATCH_DIR` for a watch folder (`/torrents` by default, used if it exists), `AUTH_TOKEN` or `DAEMON_ENABLED`. `./rustatio-server --version` shows the installed version and `--help` the main variables. It can update itself (see [Updates](#updates)). For VPN routing, use the Docker setup below.

Each archive is also signed (`.sig`, the minisign signature written by the Tauri signer, with the key of the desktop updates). To check it by hand with [minisign](https://jedisct1.github.io/minisign/):

```bash
curl -fL -O "https://github.com/testycro/rustatio-plus-plus/releases/latest/download/$archive.sig"
base64 -d "$archive.sig" > "$archive.minisig"
minisign -V -P RWQWkdBpNx7EEck+5OURzkzAJ6fuUlA5LCmR966im+MOFrjc47g2s02a -m "$archive" -x "$archive.minisig"
```

### Docker (Self-Hosted)

Run Rustatio++ on a server, NAS, or any Docker-enabled system and access the web UI from any device on your network.

The recommended setup routes all tracker requests through a VPN using [gluetun](https://github.com/qdm12/gluetun). The VPN is optional, but running Rustatio++ without one is at your own risk.

Create a `docker-compose.yml`:

```yaml
services:
  gluetun:
    image: qmcgaw/gluetun
    cap_add:
      - NET_ADMIN
    devices:
      - /dev/net/tun:/dev/net/tun
    environment:
      # Configure your VPN provider - see https://github.com/qdm12/gluetun-wiki
      - VPN_SERVICE_PROVIDER=protonvpn # or: mullvad, nordvpn, expressvpn, etc.
      - VPN_TYPE=wireguard # or: openvpn
      - VPN_PORT_FORWARDING=on # if you want to enable port forwarding
      # Provider-specific settings (example for ProtonVPN WireGuard)
      - WIREGUARD_PRIVATE_KEY=${WIREGUARD_PRIVATE_KEY}
      - SERVER_COUNTRIES=${SERVER_COUNTRIES:-Switzerland}
      # Gluetun control server auth (v3.39.1+ defaults to private routes)
      # Generate a key with: docker run --rm qmcgaw/gluetun genkey
      - HTTP_CONTROL_SERVER_AUTH_DEFAULT_ROLE={"auth":"apikey","apikey":"${GLUETUN_API_KEY:-CHANGE_ME}"}
    ports:
      - "${WEBUI_PORT:-8080}:8080" # Rustatio++ Web UI
    restart: unless-stopped

  rustatio:
    image: ghcr.io/testycro/rustatio-plus-plus:latest
    container_name: rustatio
    environment:
      - PORT=8080
      - RUST_LOG=${RUST_LOG:-trace}
      - VPN_PORT_SYNC=${VPN_PORT_SYNC:-on} # follow gluetun's forwarded port
      - GLUETUN_CONTROL_SERVER_API_KEY=${GLUETUN_API_KEY:-CHANGE_ME}
      - PUID=${PUID:-1000}
      - PGID=${PGID:-1000}
      - TZ=Europe/Paris
      # - DAEMON_ENABLED=true  # Admin Daemon (its rules can stop, start and delete instances)
      - WATCH_AUTO_START=true  # Set to true to auto-start faking new torrents
      # Optional: protect the web UI with a secret token
      # - AUTH_TOKEN=${AUTH_TOKEN:-CHANGE_ME}
    volumes:
      - rustatio_data:/data
      # Optional: mount a folder to auto-load torrents from
      - ${TORRENTS_DIR:-/path/to/your/torrents}:/torrents
    restart: unless-stopped
    network_mode: service:gluetun
    depends_on:
      gluetun:
        condition: service_healthy

volumes:
  rustatio_data:
```

Set your VPN provider credentials, then start it and open the web UI:

```bash
docker compose up -d
# http://localhost:8080 (or your server's IP)
```

| Variable | Description | Default |
|----------|-------------|---------|
| `PUID` / `PGID` | User and group ID used for file permissions on mounted volumes | `1000` |
| `AUTH_TOKEN` | Secret token required to access the web UI and API (generate with `openssl rand -hex 32`) | disabled |
| `PORT` | Internal server port | `8080` |
| `RUST_LOG` | Log level (`error`, `warn`, `info`, `debug`, `trace`) | `info` (`trace` in the example above) |
| `VPN_PORT_SYNC` | Follow Gluetun's forwarded port automatically (requires `VPN_PORT_FORWARDING=on`) | `on` in the example above |
| `DAEMON_ENABLED` | Set to `true` to turn the built-in admin daemon on (rules and log watcher, Daemon menu). Its default rules can stop, start and delete instances | `false` |
| `CORS_ALLOWED_ORIGINS` | Comma-separated origins allowed to call the API from another site (`*` for any). The web UI does not need it | none |
| `ALLOWED_PATHS` | Comma-separated server folders the API may browse, import from (Grid → import folder) or archive torrents into. `/` allows the whole filesystem | `DATA_DIR` and `WATCH_DIR` |
| `TRUST_PROXY_HEADERS` | Set to `true` behind a reverse proxy so the failed-login limit uses the client address from `X-Forwarded-For` / `X-Real-IP` instead of the proxy's. Leave it off if the server is also reachable without the proxy | `false` |
| `ALLOW_QUERY_TOKEN` | Set to `true` to still accept `?token=<AUTH_TOKEN>` on the SSE endpoints (old scripts). Prefer the `Authorization` header or a stream ticket | `false` |

**Security**: `AUTH_TOKEN` is only sent in the `Authorization` header. Server-Sent Events (`/api/stream`, `/api/events`, `/api/logs`) cannot carry that header in a browser: the web UI first calls `POST /api/auth/stream-ticket` and opens the stream with `?ticket=...`, a single-use value valid 30 seconds, so the token itself never appears in a URL. Scripts can keep using the header on those endpoints. After 3 wrong tokens within a minute, an address gets `429 Too Many Requests` (with `Retry-After`) until the oldest failure is a minute old, even with the right token. Over plain HTTP the header still travels unencrypted: expose Rustatio++ outside your LAN only behind an HTTPS reverse proxy (Caddy, Traefik, nginx...).

**Watch folder**: create the host directory before starting the container (otherwise Docker creates it as root and the container can't read it), then uncomment the volume mount. New `.torrent` files are picked up automatically.

**Changing ports**: ports are published on the `gluetun` service. Change the host port there (for example `"3000:8080"`), and update the target port too if you change `PORT`.

**No VPN?** Remove the `gluetun` service and the `network_mode` line, then publish the port on `rustatio` directly. This is optional and done at your own risk.

**Sub-path behind a reverse proxy**: the web UI uses relative URLs, so it can be served under a path such as `https://example.com/rustatio-plus-plus/`. The proxy must strip the prefix and redirect `/rustatio-plus-plus` to `/rustatio-plus-plus/`. With Caddy:

```caddy
redir /rustatio-plus-plus /rustatio-plus-plus/
handle_path /rustatio-plus-plus/* {
    reverse_proxy rustatio:8080
}
```

## Versions

Rustatio++ comes in four versions that share the same engine: the announces, the emulated clients, the ratio and the stop conditions are the same everywhere.

| | Desktop | Server | Browser only | Command line |
| --- | --- | --- | --- | --- |
| Rates, stop conditions, idling, progressive rates, tracker errors | Yes | Yes | Yes | Yes |
| Trackers of a torrent replaced | Yes | Yes | Yes | `--tracker` |
| Progress and settings kept after a restart | Yes | Yes | In the browser | Session of each torrent |
| Many torrents, grid, presets, Statistics page | Yes | Yes | Yes | One torrent per command |
| SOCKS proxy for the trackers | Yes | Yes | No | `--proxy` or `RUSTATIO_PROXY` |
| Watch folder, torrent archive | Yes | Yes | No | No |
| Admin daemon | Yes | Yes | Demo | No |
| VPN port sync | No | Yes | No | No |

The browser-only version is limited by the browser: it has no access to your folders, cannot open the connections a SOCKS proxy or UDP trackers need, and only runs while its page is open. The settings of the admin daemon changed in the web UI are kept in `daemon_settings.json` in the data folder; an environment variable you change afterwards takes over again for its setting.

## Statistics page

The **Statistics** entry of the left menu gives a global view of all your torrents (key figures, trackers, clients, states, top uploads, with the same colors as the grid) and checks them for anything a tracker could find suspicious. Nothing is changed until you press a **Fix** button, and a confirmation lists every torrent with its ratio, its seed time and what changes (old and new values).

**Detection tips.** Every torrent is checked against the guidelines of *Settings > Detection tips*. Each tip keeps its level (**Critical**, **Important**, **Recommended**) and its color everywhere. A tip that fails lists the torrents concerned, the problem and what the fix would change.

| Tip | Level | What is checked | Fix |
| --- | --- | --- | --- |
| Use a VPN | Critical | Cannot be verified from the app (it only shows how many torrents follow the VPN port) | None |
| Match Your History | Important | Torrents of the same announce URL use the same client, version and port (torrents with VPN port sync are left out of the port vote) | Align the minority on the majority |
| Realistic Rates | Important | Sum of the rates of the active torrents of an announce URL against your line limits (default 1 Gbps, adjustable) | Reduce every active torrent of the URL by the same percentage |
| Enable Randomization | Important | Torrents with static rates, or a random range under 5 % | Enable randomization (20 % range if none was set) |
| Use Progressive Rates | Recommended | Torrents without progressive rates, including those at 0 KB/s, or that climb although their rate is 0 | Enable progressive rates, from half of the configured rate up to it (configured rate unchanged) |
| Avoid Round Numbers | Recommended | Rates that are multiples of 5 (such as 50 or 100 KB/s) on torrents whose randomization is off or under 5 % | Lower the rate by 1 to 4 KB/s (always the same value for a torrent) |
| Match Completion State | Recommended | Torrents under 100 % that upload but never download (stuck at the same percentage) | Mark them as complete |
| Don't Overdo It | Recommended | Torrents with no stop condition, or stopping only at a ratio above the proposed one | Stop at the ratio set in *Stop ratio proposed by the fixes* (2 by default); torrents already past it would stop at once: the confirmation lists them apart and leaves them alone unless you tick the box |

**Daemon rules (prototype).** The page also checks the rules of the admin daemon, without running them: rules that contradict each other or repeat themselves at every cycle, rules that can never apply, unknown fields and settings, rules that undo the log watcher. Tags added or removed by hand are taken into account. It shows how a torrent gets into each conflict and which change of a rule solves it (each one is checked), how a torrent ends up deleted, and what the rules would do to your torrents at the next cycle. Nothing is changed.

It also tries your rules on your torrents with their own **stop conditions**, in every situation the rules look at (peers, rates, times, tags) and not only the current one, and links to each torrent concerned (when there are too many situations, a button runs a full check in the background, 30 minutes at most): rules that change one of these settings, that stop, pause or delete a torrent before its limit, that do something else than the action chosen for when the limit is reached, or that start it again afterwards. While the daemon runs, a notice above the stop conditions (import, edit, presets, torrent details) recalls that its rules can replace them.

**Undo.** Every fix can be undone for 24 hours from *Recent fixes* (kept in the browser that applied it). Settings changed again since the fix keep their newer value, and a deleted torrent cannot be brought back.

**Fix all** applies every fix in one pass, each one on top of the previous ones (so the rates are reduced last, once they are progressive and non-round). Torrents with a problem are also marked in the *Top uploaded torrents* table. The consistency check and the bandwidth table below keep their detailed view, with the same level badge.

## Languages

The whole interface (menus, settings, instances grid, statistics, watch folder, admin daemon) is translated into English, French, Spanish, German and Russian. At the first launch the language follows the browser or system language (English when it is not supported); **Settings > General > Language** lets you choose one explicitly, or go back to *Automatic*. The page reloads when the language changes. Messages written by the backend (logs, tracker errors) stay in English.

To add a language or fix a translation, edit `ui/src/lib/i18n/locales/<code>.js` (the English text is the key; plurals are written `singular|plural`, with three forms for Russian). the UI tests (`node --test "src/lib/**/*.test.js"` in `ui/`, part of the CI) check that every text of the interface is translated and that the `{placeholders}` match.

## Usage

1. **Select Torrent**: choose your `.torrent` file
2. **Configure**: pick the client to emulate, set upload/download rates, port, and other options
3. **Start**: click Start to begin announcing
4. **Monitor**: watch live statistics and performance charts
5. **Stop**: click Stop when done

## Supported Clients

| Client | Latest supported version |
|--------|--------------------------|
| uTorrent | 3.6.0 |
| qBittorrent | 5.3.2 |
| Transmission | 4.1.5 |
| Deluge | 2.2.0 |
| BitTorrent | 7.11.0 |
| rTorrent | 0.16.33 |

Each client is emulated with its proper peer ID format, User-Agent header, HTTP protocol version, and query parameter ordering; older versions remain selectable in the UI.

## Updates

At launch, then every 12 hours while it stays open, Rustatio++ looks for updates and shows each kind in its own alert, with a link to the release notes. **Later** asks again at the next launch or after 12 hours.

**App updates** (desktop app and standalone server) follow a mode, asked at first launch (**Later** asks again at the next launch) and changed in **Settings → General → App updates**:

| Mode | What happens with a new version |
|------|---------------------------------|
| Automatic | Installed as soon as it is found, then the app or the server restarts (running instances start again) |
| Ask | An alert offers to install it; nothing is installed without your consent |
| Notify only | An alert tells it is out, with its release notes; you update yourself |
| Off | No check at all |

- **Desktop app**: installed editions update with the built-in updater (signed packages). The portable edition only offers Notify only and Off: extract the new ZIP over its folder.
- **Desktop app from a `.deb` or `.rpm` package**: the app installs the new package of its kind (`dpkg -i` or `rpm -U`), after checking its signature, with the password of an administrator. It is asked by the polkit window (`pkexec`), or else by `zenity` or `kdialog` (then given to `sudo`); it is never asked in a terminal. With Ask, **Install now** downloads the package and asks for the password at once. With Automatic, the package is downloaded as soon as the version is out, and the password is only asked when you click **Install and restart**: no password window opens by itself. The app then restarts in the new version. If you cancel, if the password is refused or if none of these windows is installed, nothing changes and the alert offers the package for your package manager. A build made without the Tauri bundler (from source) still gets the package to install by hand.
- **Standalone server**: it checks the latest release itself (at startup, then every 12 hours), downloads the archive for its processor, checks its SHA-256 against the release and its signature against the key built into the server (the key of the desktop updates), then runs the new binary with `--version`. An archive without a valid signature is never installed, and a release without signature is only notified. It then saves the state, stops the instances, moves the new binary over the old one and starts it with the same process ID, arguments and environment (systemd and other supervisors see no exit). The folder of the binary must be writable by the user running the server; otherwise only Notify only and Off are offered. The mode applies to everyone using the server and is kept in `DATA_DIR/app-updates.json`. `UPDATE_RELEASES_URL` points the check to another copy of the latest release (GitHub API format), such as a mirror: its archives must carry the signatures of the releases.
- **Docker**: the server only tells that a release is out (Notify only or Off): update with `docker compose pull`, then `docker compose up -d`. The image sets `RUSTATIO_CONTAINER=1` so the server never replaces its own binary.
- **Clients**: the new versions found in the latest `clients.default.json` of the repository (the file `auto-update-clients.yml` updates) and in the app itself. **Update clients** adds them to the saved clients; instances keep their version, and a client whose default was its newest version moves to the new one. In server mode the server downloads the file, so the clients of everyone using that server change. The web version (GitHub Pages) always ships the clients of its build.

The desktop app shows the alerts of the remote server it controls besides its own.

## Automation

Four GitHub Actions workflows keep the project up to date (`.github/workflows/`):

| Workflow | When | What it does |
|----------|------|--------------|
| `auto-update-deps.yml` | Fridays, morning | `cargo update` and `npm update` (within the allowed ranges), runs lint and tests, then opens a pull request that merges itself once the CI is green (without auto-merge if a check fails) |
| `auto-update-mise.yml` | Fridays, morning | `mise upgrade --bump` and `mise lock` (hk, actionlint, zizmor, typos, Node, Rust...), runs lint and tests, then opens a pull request that merges itself once the CI is green |
| `auto-update-clients.yml` | Fridays, morning | `scripts/update-clients.py` adds the new stable versions of qBittorrent, Transmission, Deluge and rTorrent to `clients.default.json`, aligns the table above, runs the tests, then opens a pull request that merges itself once the CI is green |
| `weekly-release.yml` | Fridays, 18:00 (Paris) | Starts a `patch` release if `main` has new commits since the last tag and its CI is green |

They need the `G_TOKEN` secret (a token allowed to push branches and create pull requests) and "Allow auto-merge" in the repository settings. Each one can also be started by hand from the Actions tab. uTorrent and BitTorrent are closed source: their versions are updated by hand.

## How It Works

1. **Torrent parsing**: reads the `.torrent` file and extracts the info hash and tracker URL
2. **Client spoofing**: generates authentic-looking peer IDs, keys, and headers for the selected client
3. **Stats simulation**: announces to the tracker with fake upload/download stats and re-announces at the tracker's interval

## Contributing

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for project setup and workflow.

## License

MIT License - see [LICENSE](LICENSE) for details.

## Credits

- Based on [rustatio](https://github.com/takitsu21/rustatio) by takitsu21
- Inspired by [RatioMaster.NET](https://github.com/NikolayIT/RatioMaster.NET), reimagined in Rust with a simpler cross-platform UI
- Built with [Tauri](https://tauri.app/), [Svelte 5](https://svelte.dev/), [Tailwind CSS](https://tailwindcss.com/), and [shadcn-svelte](https://www.shadcn-svelte.com/)
