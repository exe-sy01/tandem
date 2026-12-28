# Tandem

Tandem is a native desktop workspace (Windows and Linux) for conversations, collaborative planning, artifacts and code review.

![Claude and ChatGPT replying in the same Tandem conversation, with recent chats in the sidebar](docs/screenshots/workspace.png)

<details>
<summary>View the team office, project inspector and usage dashboard</summary>

**Team office** — In this sample chat, Claude is checking the provider picker while ChatGPT waits for Claude.

![Tandem agents in a shared Habblaud office with the chat composer below](docs/screenshots/team-office.png)

**Project inspector** — Review the project brief and open artifacts alongside the conversation.

![The Project tab showing a shared brief and an acceptance checklist beside the chat](docs/screenshots/inspector.png)

**Usage and limits** — Compare daily token usage and check session and weekly limits for each provider.

![Sample usage dashboard with a 14-day token chart and account limits for Claude and ChatGPT](docs/screenshots/usage.png)

</details>

## Studio

Open **Studio** beside the Office eye in a conversation. The composer, approvals and queue remain available. **Back to chat** returns to the transcript without stopping work. On small windows the toolbar uses a robot icon.

- **Live** follows agent status, active helpers and recent events. Select a row for details. Helper IDs and labels depend on the provider. Completed helpers may disappear when their provider stops reporting them.
- **Workflow** shows the current team or latest task board, prerequisites, handoffs, instructions and results. **Plan** shows questions, the draft and step details when supplied. Approving a plan alone saves it. Approve and build or Run as tasks starts work.
- **Design** compares published artifacts. Ask the team for two PNG, SVG or Markdown options. Choose versions, reference them in feedback and add it to the composer. Review the draft before sending. Move unsent feedback to the composer before changing chats.
- **Terminal** shows up to 100 reported commands from the chat. Some providers only report output on completion. **Ctrl+J** toggles your own interactive shell. **Review** links to project checks and changes and shows recorded results and recent tool diffs.

- **Sessions** lists local Claude Code registrations on Windows, including Claude Desktop sessions with a registered inbox. Select a row to compare launch permissions and prepare a message for Claude in the composer. Review the recipient before sending. A mismatch is advisory and the displayed tool result does not confirm that someone read the message.

### Blender scene preview

Open **Studio → Blender** to replay mesh changes. New Blender processes launched with Tandem’s agent environment record in the background, including headless jobs. The chat does not have to stay open. For existing MCP windows or shells that discard the environment, Tandem instructs the model to use a scoped Python helper. Those recordings depend on the agent following the instruction. Unrelated desktop sessions and jobs already running before the update cannot be recorded retroactively.

Use **Replay**, drag the timeline, change speed from 0.25× to 16× or pin a stage to compare it with another. Drag to orbit. **Live** follows the latest job. The playback shows sampled mesh updates and approximate active material colors. Direct Python edits may appear together when Blender updates the scene. Dense meshes use bounds. For lighting and textures, switch to **Watch source**.

Use **Pause recording** for this chat or **Recordings folder** to manage local snapshots. Recording stops at 2,000 stages per job or a 512 MiB storage budget per chat, checked when a job starts and as it writes. Simultaneous jobs can exceed the shared budget. Move old takes out of the folder before starting a new job if the budget is full. The manual sources below poll while visible and reset when changing chats.

- **Watch MCP viewport** requests screenshots from the local Blender MCP add-on (default port 9876). Start its server in a Blender window with a 3D viewport and ask the agent to work in that instance. A separate background job has no visible viewport.
- **Watch .blend file** inspects a trusted file on each save using a separate background Blender installation (under Program Files on Windows, or `blender` on your `PATH` on Linux) with auto-execution disabled. **Watch render folder** follows the newest PNG, JPEG or WebP directly inside the selected folder, including updates to the same file.
- **Headless checkpoints** creates a temporary mesh exporter. Copy the instructions into the local agent’s chat before it runs its modeling script. Each call publishes the latest mesh state. Stop watching to remove the helper. For jobs already running, follow their saved files or renders.

For a manual connection without MCP, use the console bridge below.

Choose **Studio → Blender → Copy Blender connection**. In the intended scene, press **Shift+F4** over a Blender editor and paste the command into the Python Console. Press Enter, then **Shift+F5** to return to the 3D viewport. The command runs the bundled [bridge](src/ui/studio/bridge.py) with a private local folder for the preview. It reads visible mesh geometry, names and transforms and writes snapshots locally. It does not save the scene or send geometry to a model.

Keep Blender and Studio's Blender tab visible. Drag to orbit, use +/− to zoom, select a mesh in the wide layout or compare up to six recent changes. The solid preview samples about every 1.5 seconds and approximates depth. It shows up to 64 visible meshes, substitutes bounding boxes for dense geometry and omits faces above 64 vertices. It does not reproduce materials or lighting.

**Disconnect** stops the bridge and retains the last preview in memory. Changing chats clears it. Leaving the tab for over 12 seconds, loading a file or switching scenes can stop updates. To resume, copy the connection again and paste it into the intended Blender console.

## Game development

Choose **Game development** beside Talk and Code in the composer. On narrow layouts open the mode menu. The choice is saved with the chat and works with the existing team workflows. Switch to **Code** to return to regular project work. The Project panel shows browser availability, active helpers and project skills.

- **Teamwork** asks native leads to use two to four helpers early when work can run in parallel. For qualifying requests such as feature implementation and improvements, a tool-enabled direct API lead automatically runs a gameplay review and an engineering review. These two extra provider requests count toward the ten-helper budget. The helpers see the request, without file tools or browsing. Use Code mode to avoid automatic calls.
- **Research** instructs agents to look up references and read version-matched official documentation for improvements and unfamiliar behavior. With Browser access enabled, `browser_game_search` opens a Google search in the visible browser. Queries leave your machine. Agents are instructed to use generic public terms, inspect primary sources and cite what they used. Search and delegation by native clients depend on their tools and decisions.
- **Assets** starts with existing project content. Agents can search for free resources and check the original license, attribution, redistribution and engine compatibility. The mode grants no new file, terminal or purchasing permissions.
- **Skills** includes game disciplines even before the project has an engine manifest. Existing skill modes, sharing and project exclusions still apply.

### Local media gallery

In any desktop chat, choose the picture icon in the toolbar or **Files → Media**. Click an attached image, a Studio image preview or a local clip to view it inside Tandem. Use **Open file** for other local media. Scroll to zoom images, drag to pan and double-click to fit. Use the arrow keys to browse and Esc to close. Video and audio playback uses an isolated instance of Chrome or Edge. Press **Play** to start, scrub, loop or adjust the volume. Leaving the viewer stops playback.

Choose **This chat** or **All chats**, click **Organise images** and select a destination. Tandem copies image attachments and published image artifacts into a **Tandem Images** folder. Originals stay in place. A repeat export skips matching files and numbers conflicting names. The organiser skips missing files and does not download remote links.

Ask an agent to share a sound effect, music track or gameplay recording with `send_media`. Tandem keeps a copy of a project clip up to 128 MiB and shows a preview button in the conversation. Paired phones can load those previews while Game development is enabled. A phone downloads the clip when you open the preview. Playback depends on device codecs. Try WAV or MP3 for audio and MP4 or WebM for video. Export engine-specific assets first.

## Parallel project work

In project chats, Tandem asks each lead agent to split substantial independent work among
up to 10 subagents, keep file ownership separate and verify the combined result.
Claude Code, Codex and Grok receive a concurrency limit of 10 and a nesting depth of one.
Other coding clients control their own native support and limits. The chat status shows
reported active helpers. Hover for the count per lead.

Tool-enabled direct API models can use `parallel_analysis` for up to 10 additional requests
per lead turn. Each helper uses the selected model and receives only its own brief, without
tools or chat history. These requests count toward provider usage and rate limits.
Stopping the parent cancels pending local requests. Providers may still charge for work
already submitted. Plain conversations and text-only API connections skip this tool.

## APIs and developer services

Search **Settings → Add-ons → APIs & services** with a short keyword such as `weather` or `PostgreSQL`.
Tool-enabled agents can use `services_find` in chats and projects when they need an external provider.
Use `source` values `apis`, `services` or `all` to narrow the search.

Tandem downloads the [Public APIs](https://github.com/public-apis/public-apis) and
[Free for Dev](https://github.com/ripienaar/free-for-dev) directories on demand and searches them locally.
Each directory is cached for 24 hours. Offline mode uses the cache, and older results carry a warning.
Search does not contact listed services or create accounts. Check the provider's current terms, pricing and
quota before integrating it.

## Model connections

In **Settings → Accounts → Direct provider API**, select OpenAI, Anthropic, Google Gemini, xAI, DeepSeek, Mistral, Groq, OpenRouter, Together AI, Fireworks AI or JailbrokenAI. Tandem fills in the endpoint and authentication format. Save a key in Windows Credential Manager or set the environment variable shown in the form (Secret Service via `secret-tool` on Linux). A saved key takes precedence. **Forget saved key** clears that provider’s vault entry. **Refresh models** loads the provider’s catalog. Choose a chat-capable model for your account or enter its exact ID.

**JailbrokenAI** uses `https://jailbrokenai.net/v1` and its own key (`JAILBROKENAI_API_KEY`). For other OpenAI-compatible servers, select **Custom API** or **Custom API 2**, enter the HTTPS base URL including its API prefix and click **Save URL**. HTTP is accepted on loopback. Tandem appends `/models` and `/chat/completions`. Save the key for that URL, choose the model and enable **Available in chat**. Custom credentials are stored separately by slot and URL. Changing a slot changes where future requests from existing chats go. Only use a server you trust with the conversation and any shared files.

In a chat, use the sliders button in the composer to open model controls. **API provider** selects the provider and its adjacent model control. Each provider retains its model selection. Use the team picker to target multiple providers. Requests go directly to the selected provider. Direct connections support conversation history, images for supported models, planning questions, artifacts, and Tandem tools. Turn off **Send Tandem tools with requests** for models that only accept text or images. Replies appear after each provider response. In **Code** mode, tool-enabled direct API models can list project folders and read, create and edit UTF-8 text files up to 512 KiB. File contents read by the model are sent to its provider. The file tools cannot delete files.

**Read & write** is on by default. Click the permission button beside the composer sliders to switch a single API model to **Read only** for this chat. With multiple agents, use the sliders and select the model's permission. Turning writes off blocks subsequent edits immediately. Turning them on makes the write tool available on the next request. Set each provider's starting permission under **Settings → Accounts → Direct provider API → Project write access** or **Chat defaults**. Talk and text-only modes have no project file tools. Planning and review assignments cannot edit files.

**Terminal access** is enabled by default under **Settings → Accounts → Direct provider API** for each provider. In writable Code chats, the model can request a build, test or other command. Review the command and working directory, then choose **Allow once**, **Allow for this chat** or **Deny**. Chat approval covers subsequent commands from that provider and model in the same project folder until revoked or Tandem exits.

Commands start in the agent's project folder or Git copy, in a fresh noninteractive Windows PowerShell session on Windows or `sh` elsewhere. They run with your OS permissions and can reach outside the project. Tandem returns the exit code and up to 16 KB each of stdout and stderr to the model provider. Avoid commands that print secrets. Commands time out after 10 minutes by default, with a maximum of 30 minutes.

Use **Stop**, switch the chat to **Read only** or disable terminal access for that provider to cancel a command and clear its approval. Re-enable access before the next request to make the tool available again. Talk, planning, reviewer and text-only turns have no terminal access.

**CLI connections** use the installed provider program. The built-in subscription routes are Claude Code, Codex, Grok and Cursor. Additional presets launch GitHub Copilot, Google Antigravity, Kiro, Mistral Vibe and Kimi Code with the CLI’s configured account. Account eligibility and model access are managed by the provider. Sign in with the CLI first. OpenCode and OpenCode 2 are independently selectable connections for its provider catalog. **Custom ACP** accepts an executable and one argument per line for other stdio ACP providers. Additional connections are opt-in.

## Workspace

Tandem opens straight into a single dark workspace. Use **Ctrl+N** to start a chat, **Ctrl+K** to search across projects, and **Ctrl+B** to collapse or expand the sidebar. The conversation toolbar opens the plan, inspector (**Ctrl+E**), terminal (**Ctrl+J**) and in-chat search (**Ctrl+F**). **Settings** (**Ctrl+,**) includes text size, spacing, reading width and a motion switch.

Open **Design Preview.cmd** beside Tandem.exe to try the interface with sample conversations in a separate workspace. Messages you type there stay in the preview.

### Separate tasks in the same project

Write a task on desktop or phone, open **Sessions** (the branch icon in the chat header), then choose **Send in new session**. Return through the same menu to switch between the original chat and its linked sessions. The original keeps running.

Agents with Tandem tools can suggest a separate task using `propose_session`. You can also ask for a proposal in chat. Read the task and choose **Approve and start** or **Dismiss**. Pending suggestions survive restarts. Only approval creates a session and sends the proposed task to the suggesting agent.

New sessions start in Chat mode with fresh conversation history. They retain the project folder, model settings, permissions and Game development setting. They share the project files unless separate working copies are enabled. Give parallel tasks distinct files to avoid conflicting edits.

### Phone chat and screenshots

Open **Settings → Phone**, enable phone control and pair on a trusted network. Use the image button in the phone composer to preview, remove or send photos. Captions are optional. Tandem prepares PNG or JPEG copies on the phone before uploading. There is no fixed photo count. The prepared images must fit within 12 MiB per message. Choose an image-capable model to discuss them. The recipient button opens the team list with model, permissions, activity and skills.

Ask a tool-enabled agent to show you a screenshot. It can use `send_screenshot` with a project-relative PNG or JPEG, or `browser_send_screenshot` for a verified tab in Tandem’s browser when browser tools are enabled. The project tool accepts images up to 24 MiB, 16 megapixels and 8192 pixels per side. Capturing a game or a desktop app requires the agent to have a way to save a screenshot in the project.

Tap an agent screenshot, pasted desktop screenshot or phone upload to view it full size. Paired devices retrieve these images from their chat. Other local file references stay on the PC.

### Dictate on Windows

Click the **microphone** in any chat to start dictating. Click it again to add the transcript to your draft. Review the text and send it to your selected agents as usual. **×** discards the recording, as does leaving the chat. Recording stops automatically after two minutes.

If Whisper is missing, the first click downloads the [multilingual Base model](https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-base.bin) (148 MB). Click again when it’s ready to start recording. You can also install or repair the model in **Settings → Add-ons → VoiceMode**. If recording fails, check the default input device and allow desktop apps to access the microphone in Windows privacy settings.

Inspired by [VoiceMode](https://github.com/mbailey/voicemode), Tandem runs [whisper.cpp](https://github.com/ggml-org/whisper.cpp) directly. Audio stays in memory on your PC. Dictation works offline after setup and requires no MCP server or API key.

### Play in the team office

Choose **Watch live** when a chat starts working, or click the **eye** in the chat toolbar. The agents in that conversation share a [Habblaud](https://github.com/marmottajr/habblaud) office. When an agent sends a message or hands off a task, its character can walk over to a teammate. Idle characters explore the building and socialise. These activities are visual only and use no model calls.

Click a name to follow an agent and inspect its activity. **Team** keeps the group in view and **Overview** shows the building. The composer, approvals and stop button stay available. **Back to chat** closes the watcher without interrupting work. You can disable the invitation in **Settings → Appearance → Team office**.

| Control | What it does |
| --- | --- |
| **Walk** | Enter at reception. Click the floor or use WASD, hold Shift to run and press E near an agent to address the composer to them. Click the map to return keyboard focus after typing. Use **Find me** to follow your avatar again. |
| **Desk or agent** | Inspect recent replies and tool output below the map. Click a helper’s name to follow it. Messages go to its lead. |
| **Whiteboard** | Click a wall board or the toolbar button. Pin up to 32 local notes per chat. **Use** copies one into the task field. **Send task** submits it to the selected agent. |
| **Meeting** | In **Overview**, drag characters into Planning. You can also drag name chips onto Meeting, select attendees or call everyone in the chat. **Start plan** submits the topic to at least two agents using Shared Plan. **Dismiss** returns them to their desks while work continues. |
| **Design** | Restyle characters and place items on open room tiles. Close Design to use a lamp or walk to a stool and sit. Move an existing item for free, or sell it for 5 coins. |

Each conversation starts with 100 virtual coins and earns 5 per successful agent turn. A decoration costs 10 coins. Each 40-coin expansion adds a room and unlocks a new decoration. Layouts, appearances and pinned notes stay with the conversation. The 48-item limit keeps drawing work bounded.

When a provider reports subagents, they enter the office, work near their lead, take turns visiting the whiteboard and deliver a package when they finish. A label shows the task or latest tool when available. These movements are illustrative. The activity feed and approvals show actual agent actions. Opening the office, moving around and inviting agents incur no model calls.

The animation uses Chrome, Edge or Brave in a private window with a dedicated cache separate from the browser panel. Tandem supplies local activity summaries and teammate events. No Habblaud server, provider hooks or Node installation is needed to watch. With animations disabled, the office shows a text summary.

The office targets 60 fps when you move, adjust the camera or see an agent or subagent walking. Stationary work runs at 30 fps, idle scenes at 5 and background windows at 4. Offscreen characters keep moving without raising the frame rate. Each decoded frame wakes the interface directly. The simulation pauses when the canvas is out of view or the window stops painting for 2.5 seconds. Closing the office releases its renderer. Agent work continues at every setting.

The [bundled client](assets/habblaud/) uses Habblaud’s renderer, pathfinding and social simulation under the [MIT licence](assets/habblaud/LICENSE). To rebuild it after changing the adapter, run `node assets/habblaud/rebuild.mjs` from the repository root with Node 22.12+, npm and Git installed.

## Build

### Windows

For Windows builds, install the Rust MSVC toolchain, Visual Studio C++ build tools, CMake and LLVM with libclang for the Whisper bindings.

    .\build.ps1            # release build
    .\build.ps1 test       # tests
    .\build.ps1 install    # build, then replace Tandem.exe (a running Tandem keeps going)

Builds go to the `target` folder here, next to the source, so they never wait on other projects'
builds (a global `CARGO_TARGET_DIR` would otherwise send them to a shared one). The program is
`target\release\tandem.exe`. Use an API key or a configured CLI to chat. The browser panel uses Chrome, Edge or Brave.

### Linux (Wayland & X11)

Tandem targets broad Linux compatibility across Wayland (including Hyprland and other wlroots-based compositors) and X11, without requiring GNOME- or KDE-only APIs.

**Quick install (recommended):**

    git clone https://github.com/exe-sy01/tandem.git
    cd tandem
    ./install.sh

`./install.sh` auto-detects Debian/Ubuntu, Fedora, Arch/CachyOS/EndeavourOS, and openSUSE, offers to install required dependencies (and Rust via `rustup` if missing), builds Tandem, and adds it to your application menu with its icon.

Useful flags:

    ./install.sh --voice              # enable local Whisper microphone dictation
    ./install.sh --yes                # skip confirmation prompts
    ./install.sh --prefix /usr/local  # system-wide install
    ./install.sh --skip-deps          # if dependencies are already installed
    ./install.sh --uninstall          # remove binary, desktop entry, and icon

Once installed, open **Tandem** from your application menu (the installed `.desktop` entry points straight to the binary even if `~/.local/bin` isn't in your session `PATH`). If you receive a prebuilt `tandem-linux-<arch>.tar.gz` bundle created by `./build.sh bundle`, extract it and run `./install.sh` inside it with no compiler needed.

**Manual dependencies & build (for power users / packagers):**

**Build dependencies (required):**
- Rust toolchain (1.85+ for edition 2024; `rustup` recommended)
- C compiler, `pkg-config`, and OpenSSL development headers (`reqwest` uses `native-tls`)
- Wayland / X11 / OpenGL client libraries loaded by `eframe`/`winit`/`glutin` (most are loaded dynamically at runtime via `dlopen`, so runtime packages are needed when running)

**Runtime dependencies:**
- **Required for GUI:** Mesa/OpenGL drivers (`EGL` on Wayland or `GLX` on X11) and either a Wayland compositor (`libwayland-client`, `libxkbcommon`) or X11 (`libx11`, `libxkbcommon-x11`, `libxcursor`, `libxi`, `libxrandr`).
- **Optional:**
  - `git` — required for Undo checkpoints, Build & Review, Separate Copies, and installing skills from GitHub
  - `xdg-desktop-portal` plus a compositor backend (e.g. `xdg-desktop-portal-hyprland`, `xdg-desktop-portal-wlr`, `xdg-desktop-portal-gtk`, or `xdg-desktop-portal-kde`) — native file pickers via `rfd`
  - `xdg-utils` (`xdg-open`) — opening links, files, and folders in default applications
  - `libsecret` (`secret-tool`) plus a running Secret Service daemon (e.g. GNOME Keyring, KWallet, KeePassXC) — storing direct API keys outside environment variables, and Grok Bot webhook keys
  - `cloudflared` — automatic Grok Bot report callbacks
  - `blender` — **Studio → Blender → Watch .blend file**
  - A native Chromium-based browser (`google-chrome`, `google-chrome-stable`, `chromium`, `chromium-browser`, `brave-browser`, `brave`, `microsoft-edge`, or `microsoft-edge-stable`) — built-in browser panel, Team Office, and Audio/Video previews (native packages recommended; Flatpak/Snap sandboxes may block `--user-data-dir`/`DevToolsActivePort`)
  - Fonts such as Noto Sans, Noto Sans Mono, Noto Sans Symbols 2, Noto Sans CJK, or DejaVu Sans — fallback glyphs and symbols
  - **Optional local Whisper dictation (`--features voice`):** requires ALSA dev headers, CMake, and `libclang` (`libasound2-dev cmake clang libclang-dev` on Debian/Ubuntu, `alsa-lib-devel cmake clang clang-devel` on Fedora, `alsa-lib cmake clang` on Arch, `alsa-devel cmake clang` on openSUSE). Off by default on Linux; always enabled on Windows.

**Distro dependency commands:**

- **Debian / Ubuntu (and derivatives):**
  - Build: `sudo apt install build-essential pkg-config libssl-dev libwayland-dev`
  - Runtime (required + common): `sudo apt install libgl1 libegl1 libgl1-mesa-dri libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 libwayland-cursor0 libx11-6 libxcursor1 libxi6 libxrandr2`
  - Optional: `sudo apt install git xdg-utils xdg-desktop-portal libsecret-tools chromium` (or `google-chrome-stable` / `brave-browser`) `fonts-noto-core fonts-noto-cjk`

- **Fedora (and derivatives):**
  - Build: `sudo dnf install gcc pkgconf-pkg-config openssl-devel wayland-devel`
  - Runtime (required + common): `sudo dnf install mesa-libGL mesa-libEGL mesa-dri-drivers libxkbcommon libxkbcommon-x11 libwayland-client libwayland-egl libwayland-cursor libX11 libXcursor libXi libXrandr`
  - Optional: `sudo dnf install git xdg-utils xdg-desktop-portal libsecret chromium google-noto-sans-fonts google-noto-sans-cjk-fonts`

- **Arch Linux (and derivatives):**
  - Build: `sudo pacman -S --needed base-devel pkgconf openssl wayland`
  - Runtime (required + common): `sudo pacman -S --needed mesa libxkbcommon libxkbcommon-x11 wayland libx11 libxcursor libxi libxrandr`
  - Optional: `sudo pacman -S --needed git xdg-utils xdg-desktop-portal libsecret chromium noto-fonts noto-fonts-cjk` (plus `xdg-desktop-portal-hyprland` on Hyprland, or `xdg-desktop-portal-wlr` on other wlroots compositors)

- **openSUSE (Tumbleweed / Leap):**
  - Build: `sudo zypper install gcc pkg-config libopenssl-devel wayland-devel`
  - Runtime (required + common): `sudo zypper install Mesa-libGL1 Mesa-libEGL1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libX11-6 libXcursor1 libXi6 libXrandr2`
  - Optional: `sudo zypper install git xdg-utils xdg-desktop-portal libsecret-tools chromium noto-sans-fonts`

**Build, test, and install:**

    ./build.sh            # release build (target/release/tandem)
    ./build.sh voice      # release build with optional local Whisper dictation
    ./build.sh test       # run tests
    ./build.sh bundle     # create dist/tandem-linux-<arch>.tar.gz for easy sharing
    ./build.sh install    # build and install to ~/.local (bin, desktop entry, icon)
    ./build.sh uninstall  # remove installed files

On Arch Linux, a packaging recipe is also included at `packaging/arch/PKGBUILD` (`makepkg` from `packaging/arch`).

Override `PREFIX` (default `~/.local`), `DESTDIR`, and `CARGO_FEATURES` (for example `CARGO_FEATURES=voice`) for custom or staged packaging:

    PREFIX=/usr/local ./build.sh install

Run directly with `./target/release/tandem` (or `tandem` once `~/.local/bin` is in `PATH`). To try the sample workspace, run `tandem --design-preview`.

**Linux notes & current limitations:**
- **XDG directories:** Data lives in `$XDG_DATA_HOME/tandem` (`~/.local/share/tandem`), settings in `$XDG_CONFIG_HOME/tandem/settings.json` (`~/.config/tandem/settings.json`), disposable caches in `$XDG_CACHE_HOME/tandem` (`~/.cache/tandem`), and state in `$XDG_STATE_HOME/tandem` (`~/.local/state/tandem`). Legacy `settings.json` in the data dir is read automatically if no XDG config file exists yet. Setting `TANDEM_DATA` or running `--design-preview` keeps everything under that single folder.
- **Wayland / Hyprland:** Both Wayland and X11 backends are enabled in `eframe`, including `wayland-data-control` for clipboard support on wlroots compositors. The window sets `app_id`/`WM_CLASS` to `tandem` to match `packaging/tandem.desktop`. `winit` chooses Wayland whenever `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` is set (it ignores `WINIT_UNIX_BACKEND`); force X11/XWayland with `env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET tandem`. Native file dialogs require `xdg-desktop-portal` and a matching backend.
- **Verified environments:** Built, tested (`202 passed; 0 failed` on Fedora 45 and openSUSE Tumbleweed; `199 passed; 0 failed` prior to the 3 new tests on Ubuntu 26.04.1 LTS and Arch, plus the new tests and `--features voice` verified on Arch), and staged-installed cleanly (0 warnings) on **Ubuntu 26.04.1 LTS**, **Arch Linux**, **Fedora Linux 45**, and **openSUSE Tumbleweed** (WSL 2). Native Wayland (headless Weston), X11 (`xvfb-run`), and Secret Service (`gnome-keyring` + `secret-tool`) were verified on Ubuntu and Arch; headless Chromium 159 browser/office tests were verified on Arch. Live Hyprland desktop/VM sessions and Windows MSVC regression builds have not yet been verified interactively.
- **Dictation:** Local `whisper.cpp` dictation is always on for Windows and opt-in on Linux via `--features voice` (`./build.sh voice`). Without `--features voice`, Linux users can enable the **VoiceMode** MCP server under **Settings → Add-ons**.
- **Self-updater:** x86-64 builds installed in a folder you can write to, such as `~/.local/bin`, update themselves from the `linux-support` branch. See [Linux updates](#linux-updates). System packages (for example the Arch `PKGBUILD`) and other architectures update through their package manager or by rebuilding.

## Working with agents

- **Build & review** gives reviewers a pinned patch, the file contents at the captured revision, and the builder's recorded command results. Verdicts apply to one snapshot. With Separate Copies, an unapplied conflict stays in Changes so it can be retried.
- **Answer & combine** sends the message to every selected agent at once. They answer without seeing each other, and then the lead combines the answers into one, saying where they agree and settling where they differ.
- **Fix until green** gives the task to one agent and runs the project's checks (set in the Project panel) on a snapshot after each turn. Failures and their output go back to the agent until every check passes or the cycles run out (**Cycles at most**).
- **Run as tasks** appears on a finished shared plan when the lead has split it into tasks with `plan_tasks`. Each task goes to its agent once the tasks it depends on are done. Tasks without dependencies run at the same time. A failed task cancels the tasks that need it, and the chat reports when all of them are finished.
- **Review lenses** give each reviewer a different primary focus when a Build & review has two or more: correctness and tests, security and data safety, design and maintainability, performance and reliability. Each still approves the snapshot as a whole.
- **Project memory** lets any agent save short notes about a project folder with `memory_save`, find them with `memory_recall` and delete them with `memory_forget`. Notes are shared by every agent and every chat in that folder. Each turn sees only their titles. The chat shows a notice whenever an agent saves or deletes one.
- **Queue and recovery** saves unsent prompts and offers Resume or Dismiss for interrupted work. Prompts for independent idle agents can run while an earlier prompt waits. Delegated tasks have their own IDs and status.
- **MCP tools** include `workspace_status` and `conversation_read` for agent state, worktrees, decisions, and incremental chat history. `delegate_task`, `task_status`, and `wait_task` support nonblocking handoffs. The browser supports tab-scoped element references and `browser_wait` for dynamic pages.
- **Working folder** should be the source project for Build & Review. Tandem skips undo checkpoints in detected build caches and continues ordinary turns when a checkpoint exceeds its time budget.
- **Automatic indexing** starts when a project opens in Code mode. Chats in the same folder share one watcher. Tandem batches saves, additions, renames and deletions, and refreshes the affected paths. Reopening after a restart, ignore rule changes and large or missed event batches trigger a reconciliation using the cached Git index. There is no recurring full scan.
- **Project → Index project** manually refreshes the local path list and Git cache. Each run has a three-minute window. Agents in this folder can search the saved paths with `project_index` in pages of 40, then read relevant files with their existing permissions. Use **Stop indexing** to cancel. Run it again to refresh the list or continue from completed batches. File contents are not included in search results.
- **Large projects** can take several minutes and roughly the size of the source and assets in local disk space on first capture. Tandem reuses a private Git index for later captures. Each project has its own queue. Review checkpoints and verification checkouts allow up to 15 minutes each. Ordinary turns wait up to 12 seconds for undo, then continue without undo while the cache finishes. For projects with a root `.uproject`, generated Unreal folders are skipped. Review still includes tracked files and content assets.
- **Plan together** invites the selected agents to contribute before implementation. Reply to questions in the shared plan, including follow-ups linked to earlier answers. Approve the resulting draft to save it or start implementation.
- **Project** stores a shared brief, build and launch instructions, and agent defaults per source folder. It shows published artifacts, imported evidence, and results of user-configured checks against pinned review revisions. Enable checks before review in the preset to run them automatically.
- **Steer** appears when one busy agent is targeted and the composer has a text draft. Tandem confirms delivery or preserves the correction for a later turn.
- **Active skills** appear above the message box under the agent using them, newest first. Hover over a row to see whose library each skill came from. The row disappears when the agent releases its last skill.
- **Skills used** appears beneath each finished reply that loaded skills. The names stay with the reply after the agent disables a skill or you reopen the chat. Older chats show names where successful tool calls were recorded.
- **Project → Project skills** shows matches from installed, enabled libraries. Tandem uses project files, the shared brief, pinned messages and recent requests. Search to enable a skill or switch it off for this folder. Reset returns that skill to automatic selection. Active agents and their loaded skills appear here and in chat.
- **Automatic** is the default skill mode in Code. Each turn can load up to three matching guides, with additional skills available through `skills_find`, `skill_toggle` and `skill_read`. Loaded guides appear on the reply and automatic activations clear after the turn. Skill contents are included in the selected model’s prompt. Change the mode in the model menu. **Provider defaults** keeps native discovery and suggestions. **Off** blocks Tandem skill access. Global exclusions and teammate sharing settings still apply.
- Claude’s native slash commands require **Provider defaults**. Codex gets thread-local skill overrides. External ACP clients can still supply their own skills. Text-only API connections cannot call skill tools. Mode changes apply on the next turn and leave existing history intact.
- **Reload** refreshes provider plugins and MCP servers after active turns with `/reload`. Use `/reload skills` to refresh the skill catalogue.

## Layout

| File | Does |
|---|---|
| `src/engine.rs` | Sessions, turn-taking, discussion and review flows, agent-to-agent questions |
| `src/claude.rs` | Claude's streaming JSON protocol |
| `src/codex.rs` | Codex app-server protocol |
| `src/acp.rs` | Agent Client Protocol for subscription and custom CLIs |
| `src/hub.rs` | MCP bridge for workspace state, teammate actions, and the browser |
| `src/browser.rs` | Headless Chrome over DevTools, painted into the app |
| `src/term.rs` | Terminal |
| `src/store.rs` | Saved chats (SQLite) |
| `src/ui/` | Interface |

On Windows, chats and settings live in `%APPDATA%\Tandem`. On Linux, Tandem follows the XDG Base Directory specification (`~/.local/share/tandem`, `~/.config/tandem`, `~/.cache/tandem`, `~/.local/state/tandem`).

### Workspace and notifications

Choose **Standard** or **Compact** in **Settings → Appearance**. Use the three-dot menu in the chat header to show or hide the toolbar. Hidden tools stay in that menu, as they do in very narrow chats.

Notifications fade out automatically after five seconds. Agent updates and add-on setup show a command preview with **Run command**, **Copy** and dismiss controls. Running a command opens a terminal tab.

### Direct API spending and prompt caching

Replies and Usage show costs in USD for direct API calls, including tool rounds and subagents. Usage combines all recorded providers on this installation. A tilde marks estimates. Net cache savings compare the same token counts at standard uncached rates with the price after read discounts and write premiums. A negative difference appears as extra cache cost. The comparison count excludes older entries without enough data. Unknown prices remain unavailable and do not count as free requests.

Tandem uses [OpenRouter charges](https://openrouter.ai/docs/guides/guides/usage-accounting) and [xAI billed ticks](https://docs.grok.com/developers/cost-tracking) when returned. Otherwise supported models use paid standard token rates. Free tiers, provider discounts, nonstandard service tiers, DeepSeek holiday exceptions, routing, tool fees, disconnected calls and price changes can make invoices differ. Model coverage varies by provider. Rates reviewed 23 December 2026 from [Anthropic](https://platform.claude.com/docs/en/about-claude/pricing), [OpenAI](https://developers.openai.com/api/docs/pricing), [Google](https://ai.google.dev/gemini-api/docs/pricing), [xAI](https://docs.x.ai/developers/models/grok-4.7), [DeepSeek](https://api-docs.deepseek.com/quick_start/pricing), [Mistral](https://docs.mistral.ai/inference/pricing), [Groq](https://console.groq.com/docs/models), [Together](https://docs.together.ai/docs/serverless/models) and [Fireworks](https://fireworks.ai/pricing).

Settings → Accounts → Anthropic API has a prompt caching switch, enabled by default. Eligible repeated prompts use the [five-minute cache](https://platform.claude.com/docs/en/build-with-claude/prompt-caching). In Usage, enter the current balance from [Claude Billing](https://platform.claude.com/spending/billing). The estimate subtracts subsequent Anthropic costs only. Reset it after other activity or account changes.

### Linux updates

Every push to `linux-support` runs [linux-release.yml](.github/workflows/linux-release.yml). It tests the branch, builds it on Ubuntu 22.04 and replaces the downloads on the [linux-current release](https://github.com/exe-sy01/tandem/releases/tag/linux-current). If a test or build fails, nothing is published.

Tandem checks that release on startup and offers the update under **Settings → General → Updates**, with the same choices as on Windows. Builds with local dictation receive the `-voice` download, which needs a processor with AVX2. Before replacing itself, Tandem checks the size and SHA-256 and confirms that the new build starts on your system. The previous version stays beside it as `tandem.old`. An update replaces a program you compiled yourself when the published one is newer.

To install without compiling, download `tandem-linux-x86_64.tar.gz` from that release, extract it and run `./install.sh`.

### Windows updates

Release builds named `Tandem.exe` check the public [current release](https://github.com/exe-sy01/tandem/releases/tag/current)
on startup. Under **Settings → General → Updates**, you can check manually, switch off startup checks,
or enable automatic installation. By default Tandem asks you to install an available update.
Select **Install update** to review the GitHub release notes, then **Download and install** or **Later**. Automatic installation skips this review. **Settings → General → Changelog** also shows the [changes in your running build](CHANGELOG.md).
Reopen the app when you're ready. A backup named `Tandem.old.<id>.exe` stays beside the updated app.

To publish an update, build with `.\build.ps1` and replace the `Tandem.exe` asset on the `current` release.
Tandem looks for a different SHA-256 digest and an asset updated after the running build was compiled.
Keep the build machine's clock accurate and upload only newer builds to this tag.
Tandem verifies size and SHA-256 against GitHub metadata before installation. It trusts the repository's
release publishers. Debug builds, harness builds, Design Preview and `TANDEM_OFFLINE` skip updates.

`.\build.ps1 test` runs the tests. `--features harness` adds the screenshot and scripted-message hooks used for
checking the interface.
