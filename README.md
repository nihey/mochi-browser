# Mochi Browser

Mochi Browser is a public [Donut Browser](https://github.com/donutbrowser/donutbrowser) fork under [AGPL-3.0](LICENSE). The January 1, 2027 changes add local Chromium and Brave profiles, optional persistent protection and background automation.

## Choose a browser per profile

In **New → Profile → Browser**, choose an engine, enter a name and set the number of profiles. Select the profiles and click **Run**. The bulk launch setting controls how many start at once. You can keep more than five local profiles running, subject to your computer's resources.

| Browser | What a profile uses |
| --- | --- |
| Wayfern (default) | Your existing Wayfern engine, device identity and plan limits. |
| Mochi · Persistent | Installed Chromium with a repeatable, site-specific pattern for canvas and offline audio readings. |
| Brave | Installed Brave with its own Shields settings. Its fingerprint protection can change across sessions. |
| Chromium | Installed Chromium with separate cookies and storage and the usual device information. |

The browser choice stays with the profile. Existing Donut profiles keep their Wayfern identities. The local choices have separate browser directories, require no Wayfern fingerprint allowance and do not provide Wayfern cross-OS identities. If a browser cannot launch, Mochi reports the error and keeps your selection.

### What persists

**Mochi · Persistent** derives a local seed from the profile UUID. Renaming the profile, restarting Chromium or clearing Mochi's extension cache preserves the seed. A different profile ID gets a fresh seed. The same top-level origin (scheme, host and port) gets the same pattern in that profile. This consistency can also make repeat visits easier for that site to link.

The bundled extension runs in HTTP and HTTPS documents and frames. It changes one low bit of the red channel in supported 2D canvas reads, processes canvas exports up to 4,194,304 pixels and slightly adjusts nonzero samples from offline Web Audio rendering. Edited pictures and audio exports can differ slightly. Choose plain Chromium for exact exports.

This is partial fingerprint protection. Workers, browser and OS versions, fonts, screen, GPU and other device details can remain visible. Updates or changes to the underlying device can change the resulting fingerprint. For this mode, install a Chromium build that allows unpacked extensions. At launch Mochi checks synthetic canvas and audio output in a temporary loopback frame before opening your pages. If the check fails, it stops that launch.

## Keep working while automation runs

**Settings → System → Run automation in the background** is on by default. It keeps new API, MCP and agent launches off your desktop, including pop-ups. **Run** and ordinary bulk launches still open regular windows.

### Show a running browser when you need it

On Linux with an X11 desktop and `/usr/bin/Xephyr` (Debian package `xserver-xephyr`), each background profile gets a private display.

1. Right-click a stopped profile and choose **Run in background**, or let an automation tool launch it.
2. Choose **Show window** to see the full browser. The colored label above the tabs uses the profile name, including any number you put there, and the profile's window color.
3. Click **Take control** to pause automation in this profile. You can type, switch tabs or finish a sign-in. Other profiles keep working. An action already sent to the browser can finish.
4. Click **Resume** when you're ready for automation to continue. A task you paused separately stays paused. If all agents are paused, resume them from the agent console first. For an agent's help request, **Hand back** tells it you're done.
5. Click **Hide** or close the outer window to return to work. Your tabs stay open and a pause stays in effect. You can also hand the profile back from the agent console. Closing the last tab inside Chrome can end the session. Use **Stop** in Mochi to end it deliberately.

**Show window** alone lets you watch automation run. The private display uses a fixed size so showing and hiding it keeps the page layout stable. It has its own clipboard. A browser started in a regular window cannot move to a private display mid-session.

On other platforms, or if the private display cannot start, background runs use Chromium's built-in headless mode. Explicit API and MCP `headless: true` launches always use that mode. Those sessions have no **Show window** action. Stop the profile and run it again to change modes. The API response's `headless` field indicates a background run, including one with a private display.

A background browser starts with the saved profile data and skips automatic tab restoration and start pages. Mochi skips these sessions when reopening profiles at startup. With background automation enabled, `run` and `open-url` return `409 PROFILE_RUNNING` on ordinary visible profiles. MCP launch requests and new agent tasks also leave those windows alone. Tools that attach directly to regular Chrome or launch it independently still control their own windows.

### Connecting automation

For a private display, connect to the DevTools port Mochi returns from the local API or the profile's debug endpoint. The connection waits during a takeover and pending commands can run as soon as you click **Resume**. External tools may have their own timeouts. If you changed the page, check that the next step is still appropriate before resuming. Use **Stop** in Mochi to end the browser instead.

Mochi pauses its own tasks and chat turns. New API and MCP actions on a held profile return `PROFILE_HELD_BY_HUMAN` or `AGENT_PAUSED`. Clients should check for release before retrying. Scripts already running inside a page, tools using the browser's internal port directly and separate automation programs stay outside this control.

## Install

Use Node 26, the pnpm version in `package.json`, stable Rust, and the [desktop build dependencies](CONTRIBUTING.md#manual-setup).

```sh
git clone https://github.com/nihey/mochi-browser.git
cd mochi-browser
pnpm install --frozen-lockfile
STABLE_RELEASE=1 pnpm tauri build --no-bundle
```

Run `src-tauri/target/release/donutbrowser` (on Windows, `donutbrowser.exe`). Keep the matching `donut-proxy` and `xray` executables alongside it. The app checks this fork for app releases. The Donut website's installers install upstream Donut.

Mochi looks for Chromium and Brave in the standard application locations on Linux, macOS, and Windows. Set `DONUT_CHROMIUM_PATH` or `DONUT_BRAVE_PATH` in the environment that starts Mochi to select another installation. Use an absolute path to the browser executable.

### Switching from Donut

Quit Donut and back up the profile directory before starting Mochi. Release builds use the same application ID and data directory as Donut. On Linux the default is `~/.local/share/DonutBrowser`. Only run one manager at a time. Keep the original installer or binary for rollback. Upstream Donut cannot launch Mochi's local profile types.

### Test local profiles

With Chromium and Brave installed, run `node e2e/run.mjs --suite=chromium`. This uses a temporary home, launches six Chromium profiles, checks independent shutdown, verifies the Brave browser and compares protected readings between profiles and after a restart. It also tests background launches through the profile menu and local API, a visible manual launch and the refusal to take over a visible window. Linux requires Xvfb. Install Xephyr and xwininfo to test private displays, and xdotool to click the native control buttons during the test. No Wayfern test account is needed.

## Updating from Donut

Keep `origin` pointed at `nihey/mochi-browser`. Run the following from Mochi's `main` branch with Git 2.38 or newer.

```sh
git pull --ff-only origin main
./scripts/check-donut-updates.sh
```

The script fetches Donut's `main`, lists incoming commits, and checks for conflicts against committed code. It works on a fresh clone and uses the `upstream` remote when configured. To keep that remote for other Git commands, run `git remote add upstream https://github.com/donutbrowser/donutbrowser.git` once if it is missing.

When your working tree is clean, use the printed merge command to stage the reviewed commit. If the preview reports conflicts, inspect them first. To resolve them manually, run `git merge --no-ff --no-commit FETCH_HEAD` immediately after the check, resolve the files and stage them. Use `git merge --abort` to cancel a merge in progress. Preserve Mochi's browser choices, existing data paths and update source.

```sh
pnpm install --frozen-lockfile
pnpm format && pnpm lint && pnpm test
node e2e/run.mjs --suite=chromium
git diff --cached --stat
```

Review the staged changes and run any other affected suites in [AGENTS.md](AGENTS.md). Once the checks pass, publish to the fork.

```sh
git commit -m "Merge Donut main into Mochi Browser"
git push origin main
```

Rebuild following [Install](#install) to use the new version. A source merge leaves installed binaries and browser profiles unchanged.

For an existing Linux launcher that uses `~/.local/share/mochi-browser`, quit Mochi and close its profiles before replacing the binaries. From the repository root after a successful build, run the following.

```sh
release=src-tauri/target/release
app="$HOME/.local/share/mochi-browser"
install -m 755 "$release/donutbrowser" "$release/donut-proxy" "$release/xray" "$app/"
install -m 644 LICENSE "$release/licenses/Xray-core-LICENSE.txt" "$app/licenses/"
```

<details>
<summary>Original Donut Browser documentation and credits</summary>

**The installers in this section install upstream Donut.** For Mochi, use the [build instructions above](#install).

<div align="center">
  <img src="assets/logo.png" alt="Donut Browser logo" width="120">
  <h1>Donut Browser</h1>
  <p>
    The most private anti-detect browser, for macOS, Windows and Linux.<br>
    Open source, with no telemetry and no account. Unlimited profiles, each with its own fingerprint, cookies and proxy.
  </p>
  <p>
    <a href="https://github.com/donutbrowser/donutbrowser/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/donutbrowser/donutbrowser?label=release"></a>
    <a href="https://github.com/donutbrowser/donutbrowser/releases"><img alt="Total downloads" src="https://img.shields.io/github/downloads/donutbrowser/donutbrowser/total?label=downloads"></a>
    <a href="https://github.com/donutbrowser/donutbrowser/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/donutbrowser/donutbrowser?label=stars"></a>
    <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-blue"></a>
  </p>
  <p>
    <a href="#install">Install</a> ·
    <a href="#features">Features</a> ·
    <a href="#automation-and-ai-agents">Automation</a> ·
    <a href="#privacy">Privacy</a> ·
    <a href="https://donutbrowser.com/docs/quickstart">Docs</a> ·
    <a href="https://donutbrowser.com">Website</a>
  </p>
</div>

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/play-dark.webp">
  <img alt="Three profiles in Donut Browser get one task. Three browser windows open, for New York, Berlin and Osaka, and in each one the agent answers the messages of a shop. Then the app says: 7 messages answered in 3 profiles." src="assets/readme/play-light.webp" width="100%">
</picture>
</p>

Websites link accounts that come from the same device, and then one ban can take all of them. In Donut Browser, each account runs in its own profile, and each profile looks like a different device to websites. The fingerprints come from [Wayfern](https://wayfern.com), a Chromium fork that sets them in the engine, with no scripts on the page.

## Install

macOS (Apple Silicon) and Linux:

```bash
curl -fsSL https://donutbrowser.com/install.sh | sh
```

Windows, in PowerShell:

```powershell
irm https://donutbrowser.com/install.ps1 | iex
```

Each command finds the file for your processor, checks its SHA256 and installs the newest release. On Windows it needs no administrator rights. Intel Macs are not supported.

The [install guide](https://donutbrowser.com/docs/install) has the portable copy for Windows, Homebrew, Flatpak, Snap, Nix, silent installs, updates, uninstalling and error messages. Nightly builds of `main` are in the [releases](https://github.com/donutbrowser/donutbrowser/releases).

<details>
<summary>All files</summary>

<!-- downloads-version-start -->
Version 0.39.0. Check a download against [SHA256SUMS.txt](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/SHA256SUMS.txt).
<!-- downloads-version-end -->

macOS:

<!-- downloads-macos-start -->
| Package | Apple Silicon |
|---|---|
| DMG | [Donut_0.39.0_aarch64.dmg](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_aarch64.dmg) |
<!-- downloads-macos-end -->

Windows:

<!-- downloads-windows-start -->
| Package | x64 | ARM64 |
|---|---|---|
| Installer | [Donut_0.39.0_x64-setup.exe](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_x64-setup.exe) | [Donut_0.39.0_arm64-setup.exe](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_arm64-setup.exe) |
| Portable | [Donut_0.39.0_x64-portable.zip](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_x64-portable.zip) | [Donut_0.39.0_arm64-portable.zip](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_arm64-portable.zip) |
<!-- downloads-windows-end -->

Linux:

<!-- downloads-linux-start -->
| Package | x64 | ARM64 |
|---|---|---|
| deb | [Donut_0.39.0_amd64.deb](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_amd64.deb) | [Donut_0.39.0_arm64.deb](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_arm64.deb) |
| rpm | [Donut-0.39.0-1.x86_64.rpm](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut-0.39.0-1.x86_64.rpm) | [Donut-0.39.0-1.aarch64.rpm](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut-0.39.0-1.aarch64.rpm) |
| AppImage | [Donut_0.39.0_amd64.AppImage](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_amd64.AppImage) | [Donut_0.39.0_aarch64.AppImage](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_aarch64.AppImage) |
| Flatpak | [Donut_0.39.0_x86_64.flatpak](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_x86_64.flatpak) | [Donut_0.39.0_aarch64.flatpak](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_aarch64.flatpak) |
| Snap | [Donut_0.39.0_amd64.snap](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_amd64.snap) | [Donut_0.39.0_arm64.snap](https://github.com/donutbrowser/donutbrowser/releases/download/v0.39.0/Donut_0.39.0_arm64.snap) |
<!-- downloads-linux-end -->

</details>

<details>
<summary>Update a portable copy of v0.35.5 or older</summary>

These copies cannot update themselves. Quit Donut and run this in PowerShell with the path of your portable folder:

```powershell
& ([scriptblock]::Create((irm https://donutbrowser.com/install.ps1))) -Portable -Path "D:\Donut-Portable"
```

Or download [update-portable.ps1](scripts/update-portable.ps1), right-click it and select <kbd>Run with PowerShell</kbd>. It asks for the folder.

</details>

## Features

<table>
<tr>
<td width="50%" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/clips/crossOs-dark.webp">
  <img alt="The Create new profile dialog in Donut Browser. The operating system of the fingerprint changes from macOS to Windows." src="public/clips/crossOs-light.webp" width="100%">
</picture>
<br>
<b>A fingerprint for each profile</b>
<br>
Each profile looks like a different device to websites: Windows, macOS, Linux, Android or iOS.
</td>
<td width="50%" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/clips/vpn-dark.webp">
  <img alt="A profile row in Donut Browser. The network picker opens, a search finds a WireGuard VPN named Zurich, and the profile gets it." src="public/clips/vpn-light.webp" width="100%">
</picture>
<br>
<b>A proxy or VPN for each profile</b>
<br>
HTTP, HTTPS, HTTP over TLS, SOCKS4, SOCKS5 and Shadowsocks proxies. WireGuard files and VLESS, VMess, Trojan and Hysteria2 links. Only that profile uses the route. <a href="https://donutbrowser.com/docs/proxies">All types and options</a>.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/clips/fingerprintGate-dark.webp">
  <img alt="A launch stops in Donut Browser because the proxy exit is in Tokyo and the fingerprint reports the New York timezone. A button matches the fingerprint to the proxy." src="public/clips/fingerprintGate-light.webp" width="100%">
</picture>
<br>
<b>A check before each launch</b>
<br>
Donut compares the timezone and language of the proxy exit with the fingerprint and stops a mismatch.
</td>
<td width="50%" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/clips/synchronizer-dark.webp">
  <img alt="The Synchronizer dialog in Donut Browser. A click in the leader profile goes to two follower profiles." src="public/clips/synchronizer-light.webp" width="100%">
</picture>
<br>
<b>Many profiles at the same time</b>
<br>
The Synchronizer repeats each click and keystroke of one profile in the profiles that follow it.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/clips/automation-dark.webp">
  <img alt="A running profile in Donut Browser shows its debugging port, its WebSocket URL and a Playwright example to copy." src="public/clips/automation-light.webp" width="100%">
</picture>
<br>
<b>Playwright, Puppeteer and Selenium</b>
<br>
Start a profile from the local REST API, then connect to it over the Chrome DevTools Protocol (CDP).
</td>
<td width="50%" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/clips/agent-chat-dark.webp">
  <img alt="The Agent page in Donut Browser. A person writes a task, and the agent does it in a profile while a live view shows the page." src="public/clips/agent-chat-light.webp" width="100%">
</picture>
<br>
<b>AI agents</b>
<br>
Give a task to the built-in agent, or connect Claude, Cursor, Codex or another MCP client. You see each step and can take over.
</td>
</tr>
</table>

| Area | What you get |
|---|---|
| Profiles | Unlimited, with groups, tags, statuses and templates. A grid shows the page of each open profile. The trash keeps a deleted profile for 30 days |
| Network | Connect one proxy through another. Check the exit IP, country, latency and UDP. Block a launch that has no proxy or VPN |
| Ad blocking | A DNS blocklist for each profile stops ads, trackers and malware domains |
| Accounts | Cookie import and export, 2FA codes kept with the profile, and extension groups for many profiles |
| Import | Cookies, logins and extensions from Chrome, Edge, Brave or another Chromium browser |
| Default browser | Each link from another app asks which profile opens it |
| Sync and teams | Optional sync between devices, through Donut cloud or your own server. A team profile locks while a member uses it |
| Keyboard | A command palette on <kbd>Ctrl</kbd>/<kbd>⌘</kbd> <kbd>K</kbd>, a shortcut for each page, and search by field such as `tag:work` |
| Languages | English, German, Spanish, French, Japanese, Korean, Portuguese, Russian, Turkish, Vietnamese and Chinese |

## Automation and AI agents

The local REST API on `127.0.0.1:10108` lists, creates and configures profiles. With a paid plan it also starts and stops them, and each started profile gives a CDP endpoint:

```ts
import { chromium } from "playwright";

const browser = await chromium.connectOverCDP("http://127.0.0.1:9222"); // the port of the profile
const page = browser.contexts()[0].pages()[0];
await page.goto("https://example.com");
```

Donut has [its own agent](https://donutbrowser.com/docs/agent). Write a task and select one profile or many. The agent works now or on a schedule, and it asks before important steps.

Other agents connect over the [Model Context Protocol](https://modelcontextprotocol.io) (MCP). Donut shows what each agent does. An agent can ask you a question, and you can take over a profile and give it back.

> [!NOTE]
> Profile management through the API and over remote MCP is free. Browser automation and fingerprints for another system need Pro or Team. The built-in agent and cloud browsers use [credits](https://donutbrowser.com/docs/credits).

Guides: [quickstart](https://donutbrowser.com/docs/quickstart), [Playwright with Wayfern](https://donutbrowser.com/docs/wayfern), [MCP](https://donutbrowser.com/docs/mcp). Clients for the REST API: [Node.js](sdk/node) (`npm install donutbrowser`, with the `donut` command for the terminal) and [Python](sdk/python) (`pip install donutbrowser`).

## Privacy

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/clips/selfHostedSync-dark.webp">
  <img alt="The sync settings of Donut Browser. A self-hosted donut-sync server URL and token are saved, and the connection test passes." src="public/clips/selfHostedSync-light.webp" width="100%">
</picture>

- No account is necessary. Profiles, cookies, logins and history stay on your computer.
- The app sends no telemetry and no analytics.
- A profile can have a password, which encrypts it on disk, or be ephemeral, which leaves no data when it closes.
- The built-in agent sends your task and the pages it works on to a model provider that keeps no request data and does not train on it. [Its notes and your history stay on your computer](https://donutbrowser.com/docs/agent-memory). Without the agent, nothing is sent.
- Page translation runs on your computer. Donut downloads the language from Mozilla. The text of the page stays with you.
- Sync is optional. With an end-to-end password, the server stores only ciphertext.
- You can [host the sync server yourself](https://donutbrowser.com/docs/self-hosting) with Docker, free of charge.
- The source is open under AGPL-3.0.

## Contributing

Most ways to help need no code:

- Tell other people about Donut. Word of mouth is how most users find the project.
- Report bugs and request features in [GitHub Issues](https://github.com/donutbrowser/donutbrowser/issues).
- Answer questions in [GitHub Discussions](https://github.com/donutbrowser/donutbrowser/discussions).
- Fix and improve translations in `src/i18n/locales`.
- Write code. Start with [CONTRIBUTING.md](CONTRIBUTING.md).
- Star the repo so more people see it.

## Star History

<a href="https://gitdebt.com/donutbrowser/donutbrowser?ref=readme">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.gitdebt.com/api/repos/donutbrowser/donutbrowser/chart.svg?theme=dark&animate=1" />
    <img alt="Cumulative GitHub stars for donutbrowser/donutbrowser over time" src="https://api.gitdebt.com/api/repos/donutbrowser/donutbrowser/chart.svg?theme=light&animate=1" />
  </picture>
</a>

## Contributors

<a href="https://gitdebt.com/donutbrowser/donutbrowser?ref=readme">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.gitdebt.com/api/repos/donutbrowser/donutbrowser/stats/contributors.svg?theme=dark&animate=1" />
    <img alt="Everyone who has landed commits in donutbrowser/donutbrowser, ranked by commit count" src="https://api.gitdebt.com/api/repos/donutbrowser/donutbrowser/stats/contributors.svg?theme=light&animate=1" />
  </picture>
</a>

## Contact

For urgent questions or security vulnerability reports, email [contact@donutbrowser.com](mailto:contact@donutbrowser.com).

## License

This project is licensed under the AGPL-3.0 License. See the [LICENSE](LICENSE) file for details.

</details>
