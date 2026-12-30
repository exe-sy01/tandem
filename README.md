# Tandem

Tandem is a native desktop workspace (Windows and Linux) for conversations, collaborative planning, artifacts and code review.

![Claude and ChatGPT replying in the same Tandem conversation, with recent chats in the sidebar](docs/screenshots/workspace.png)

<details>
<summary>View the project inspector and usage dashboard</summary>

**Project inspector** — Review the project brief and open artifacts alongside the conversation.

![The Project tab showing a shared brief and an acceptance checklist beside the chat](docs/screenshots/inspector.png)

**Usage and limits** — Compare daily token usage and check session and weekly limits for each provider.

![Sample usage dashboard with a 14-day token chart and account limits for Claude and ChatGPT](docs/screenshots/usage.png)

</details>

## Studio

Open **Studio** from the toolbar in a conversation. The composer, approvals and queue remain available. **Back to chat** returns to the transcript without stopping work. On small windows the toolbar uses a robot icon.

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

In **Settings → Accounts → Direct provider API**, open OpenAI, Anthropic, Google Gemini, xAI, DeepSeek, Mistral, Groq, OpenRouter, Together AI, Fireworks AI or JailbrokenAI. Tandem fills in the endpoint and authentication format. Save a key in Windows Credential Manager or set the environment variable shown in the form (Secret Service via `secret-tool` on Linux). A saved key takes precedence. **Forget saved key** clears that provider’s vault entry. **Refresh models** loads the provider’s catalog. Choose a chat-capable model for your account or enter its exact ID.

**JailbrokenAI** uses `https://jailbrokenai.net/v1` and its own key (`JAILBROKENAI_API_KEY`). For other OpenAI-compatible servers, select **Custom API** or **Custom API 2**, enter the HTTPS base URL including its API prefix and click **Save URL**. HTTP is accepted on loopback. Tandem appends `/models` and `/chat/completions`. Save the key for that URL, choose the model and enable **Available in chat**. Custom credentials are stored separately by slot and URL. Changing a slot changes where future requests from existing chats go. Only use a server you trust with the conversation and any shared files.

In a chat, use the sliders button in the composer to open model controls. **API provider** selects the provider and its adjacent model control. Each provider retains its model selection. Use the team picker to target multiple providers. Requests go directly to the selected provider. Direct connections support conversation history, images for supported models, planning questions, artifacts, and Tandem tools. Turn off **Send Tandem tools with requests** for models that only accept text or images. Replies appear after each provider response. In **Code** mode, tool-enabled direct API models can list project folders and read, create and edit UTF-8 text files up to 512 KiB. File contents read by the model are sent to its provider. The file tools cannot delete files.

**Read & write** is on by default. Click the permission button beside the composer sliders to switch a single API model to **Read only** for this chat. With multiple agents, use the sliders and select the model's permission. Turning writes off blocks subsequent edits immediately. Turning them on makes the write tool available on the next request. Set each provider's starting permission under **Settings → Accounts → Direct provider API → Project write access** or **Chat defaults**. Talk and text-only modes have no project file tools. Planning and review assignments cannot edit files.

**Terminal access** is enabled by default under **Settings → Accounts → Direct provider API** for each provider. In writable Code chats, the model can request a build, test or other command. Review the command and working directory, then choose **Allow once**, **Allow for this chat** or **Deny**. Chat approval covers subsequent commands from that provider and model in the same project folder until revoked or Tandem exits.

Commands start in the agent's project folder or Git copy, in a fresh noninteractive Windows PowerShell session on Windows or `sh` elsewhere. They run with your OS permissions and can reach outside the project. Tandem returns the exit code and up to 16 KB each of stdout and stderr to the model provider. Avoid commands that print secrets. Commands time out after 10 minutes by default, with a maximum of 30 minutes.

Use **Stop**, switch the chat to **Read only** or disable terminal access for that provider to cancel a command and clear its approval. Re-enable access before the next request to make the tool available again. Talk, planning, reviewer and text-only turns have no terminal access.

**CLI connections** use the installed provider program. The built-in subscription routes are Claude Code, Codex, Grok and Cursor. Additional presets launch GitHub Copilot, Google Antigravity, Kiro, Mistral Vibe and Kimi Code with the CLI’s configured account. Account eligibility and model access are managed by the provider. Sign in with the CLI first. OpenCode and OpenCode 2 are independently selectable connections for its provider catalog. **Custom ACP** accepts an executable and one argument per line for other stdio ACP providers. Tandem looks for these programs and for direct API keys when it starts, switches on each one the first time it is found and lists it under **Enabled** in **Settings → Accounts**. A connection you turn off stays off. OpenCode 2 and Custom ACP are opt-in. A direct API joins new Talk chats and agent teamwork once you choose its model.

## Local models

Open **Settings → Local models**. Choose **Install llama.cpp** for the default Vulkan runtime, or select **CPU only** before installing. Tandem verifies the pinned [llama.cpp](https://github.com/ggml-org/llama.cpp/releases/tag/b13815) archive before extracting it with the system tar utility. Automatic installs target Windows and Linux x86-64. Linux needs a compatible glibc and Vulkan driver for GPU use. You can also choose an existing llama-server under **Advanced**.

Select a suggested model or enter a public Hugging Face repository and click **Browse files**. Review the licence and download a single GGUF, or use **Import GGUF**. The first model enables **Local** in chat. Choose it in the composer and send a message to load the model. Use **Load** to warm it up and **Unload** to release memory. **Remove** forgets a model and leaves its files on disk. Advanced settings control context length and the folder for new downloads.

**AirLLM · Low VRAM** uses a separate Hugging Face safetensors checkpoint with a chat template. The installer creates a private environment with [AirLLM](https://github.com/lyogavin/airllm) and PyTorch using Python 3 with pip and venv. Python 3.12 is recommended. An existing AirLLM Python environment can be selected for a specific GPU backend. PyTorch may fall back to CPU. Allow space for the original weights and split layers. The first load prepares the layers and each token can take seconds or longer. Models requiring custom Python code are unsupported.

Local inference uses an authenticated loopback server and processes one turn at a time. Both engines accept text. Enable **Tandem tools for llama.cpp** for models with a compatible function-calling template. Project access starts read-only, with write access configurable per chat. Team sharing, cloud teammates and network tools can still send content off the computer. For private work, target only Local and keep sharing and network tools off.

### Local performance

In **Settings → Local models**, **Auto-tune** estimates llama.cpp context and CPU threads from the selected model size and available memory, restoring automatic GPU offload. It changes the global settings for the next load. **Advanced** includes manual controls and idle unloading in minutes. Zero keeps the model loaded. Hardware readings are system-wide and depend on driver support. **Benchmark** runs a local counting task without tools or chat history. Compare first text latency, throughput, exact sequence and memory across runs. This small check cannot predict overall model quality.

## Project Intelligence

Open **More → Project Intelligence** in a project chat. The same controls are in **Model tools → Graph**.

1. Select **Install Graphify**. Tandem uses uv or a Python 3 installation to set up [Graphify](https://github.com/Graphify-Labs/graphify) 0.9.138 privately. Setup needs internet access and can download uv and a compatible Python. The runtime is shared across projects and separate from AirLLM. It does not install assistant hooks or change repository instructions.
2. Enable **Map this project**. The local parser uses Tandem’s Git-backed path index. It reads eligible code files, omits ignored paths, dependencies and generated output, and does not request model inference. Editing code refreshes changed files and direct neighbours. A changed set of paths triggers a full parse. **Refresh** checks the file list, and **Rebuild** parses all indexed code again.
3. Search by symbol, filename or topic. Follow outgoing **Dependencies** or incoming **Impact** links. Click a file path to open it in Tandem. An ≈ marks an inferred connection. Dynamic dispatch and framework wiring may be incomplete. Check the live source before editing.
4. Optionally enable **Share relevant relationships** in each chat. This can send symbol names, paths and line numbers to the selected models, including cloud providers. Automatic context uses up to an estimated 480 tokens of graph results and scales down for small windows. Agents with tools can ask `project_index` for `graph` or `impact` with a query. Sharing pauses in Talk, separate copies and text-only API connections. Source excerpts have their own switch.

Tandem keeps a single compressed map of hashes, symbols and relationships per project. Select a 1–128 MiB limit (default 128 MiB). The runtime and temporary parsing space are separate. Maps unused for 30 days expire on startup. **Clear map** disables mapping and deletes the saved map without touching the source or project notes. Individual files above 2 MiB are skipped. Projects exceeding 20,000 eligible files or 128 MiB of eligible source need a narrower folder.

## Model tools

Open **More → Model tools** in a desktop chat.

- **Context** shows usage for supported agents. Local and direct API requests estimate space for instructions, tools, history, attachments and output. Local uses its configured context. Direct API budgets default to 16,384 tokens and can be adjusted per connection in this chat. Under pressure, Tandem prioritises recent messages and related earlier exchanges. The transcript stays intact.
- **Memory** lets you add, edit, search and delete shared project notes. Enable matching notes or source excerpts in Context to include them automatically in prompts. Up to four additional indexed folders can supply read-only source excerpts. Enabled content can reach cloud providers. Keep private information out of shared projects.
- **Team** sets specialist instructions and optional adaptive effort for agents reporting supported levels. Auto-routing chooses among selected teammates in Chat and assigns unowned tasks in approved plans. Recovery can retry one failed text request before any reply or tool use. Choosing a quota fallback authorises sending that request to the selected provider with its own permissions. These options start off.
- **Compare** shows the latest answers side by side. **Schedule** queues one-time or repeating text prompts while Tandem runs. Missed intervals run once when the chat is free. **Handoff** forwards an editable brief to another chat in the same project. You can also open a proposed task there from its approval card.

## Workspace

Tandem opens straight into a single dark workspace. Use **Ctrl+N** to start a chat, **Ctrl+K** to search across projects, and **Ctrl+B** to collapse or expand the sidebar. The conversation toolbar opens the plan, inspector (**Ctrl+E**), terminal (**Ctrl+J**) and in-chat search (**Ctrl+F**). **Settings** (**Ctrl+,**) includes text size, spacing, reading width and a motion switch.

Open **Design Preview.cmd** beside Tandem.exe to try the interface with sample conversations in a separate workspace. Messages you type there stay in the preview.

### Separate tasks in the same project

Write a task on desktop or phone, open **Sessions** (the branch icon in the chat header), then choose **Send in new session**. Return through the same menu to switch between the original chat and its linked sessions. The original keeps running.

Agents with Tandem tools can suggest a separate task using `propose_session`. You can also ask for a proposal in chat. Read the task and choose **Approve and start** or **Dismiss**. Pending suggestions survive restarts. Only approval creates a session and sends the proposed task to the suggesting agent.

New sessions start in Chat mode with fresh conversation history. They retain the project folder, model settings, permissions and Game development setting. They share the project files unless separate working copies are enabled. Give parallel tasks distinct files to avoid conflicting edits.

### Phone chat and screenshots

The phone page also controls Tandem. In a chat, tap the model beside the recipients to change it, or open **⋯** for the agents, team mode, file changes, save states, notes, schedules and chat management. The sliders icon on the chat list opens settings for connections, chat defaults, personality, teamwork, skills, MCP servers, notifications and usage. API keys, sign-in, program paths, themes and phone pairing stay on your PC, and MCP server addresses are never sent to the phone. Choices that remove approval checks ask you to confirm.

Open **Settings → Phone**, enable phone control and pair on a trusted network. Use the image button in the phone composer to preview, remove or send photos. Captions are optional. Tandem prepares PNG or JPEG copies on the phone before uploading. There is no fixed photo count. The prepared images must fit within 12 MiB per message. Choose an image-capable model to discuss them. The recipient button opens the team list with model, permissions, activity and skills.

Ask a tool-enabled agent to show you a screenshot. It can use `send_screenshot` with a project-relative PNG or JPEG, or `browser_send_screenshot` for a verified tab in Tandem’s browser when browser tools are enabled. The project tool accepts images up to 24 MiB, 16 megapixels and 8192 pixels per side. Capturing a game or a desktop app requires the agent to have a way to save a screenshot in the project.

Tap an agent screenshot, pasted desktop screenshot or phone upload to view it full size. Paired devices retrieve these images from their chat. Other local file references stay on the PC.

### Dictate on Windows

Click the **microphone** in any chat to start dictating. Click it again to add the transcript to your draft. Review the text and send it to your selected agents as usual. **×** discards the recording, as does leaving the chat. Recording stops automatically after two minutes.

If Whisper is missing, the first click downloads the [multilingual Base model](https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-base.bin) (148 MB). Click again when it’s ready to start recording. You can also install or repair the model in **Settings → Add-ons → VoiceMode**. If recording fails, check the default input device and allow desktop apps to access the microphone in Windows privacy settings.

Inspired by [VoiceMode](https://github.com/mbailey/voicemode), Tandem runs [whisper.cpp](https://github.com/ggml-org/whisper.cpp) directly. Audio stays in memory on your PC. Dictation works offline after setup and requires no MCP server or API key.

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
  - A native Chromium-based browser (`google-chrome`, `google-chrome-stable`, `chromium`, `chromium-browser`, `brave-browser`, `brave`, `microsoft-edge`, or `microsoft-edge-stable`) — built-in browser panel and audio/video previews (native packages recommended; Flatpak/Snap sandboxes may block `--user-data-dir`/`DevToolsActivePort`)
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
- **Automatic indexing** saves relative file names locally and watches the project for changes. **Project → Index project** refreshes the list manually. The index contains no file contents. Agents can use `project_index` to search paths.
- **Undo** uses a private temporary staging area for eligible files up to 8 MiB each and 512 MiB total. A turn waits up to 12 seconds, then continues without undo. Only changed files survive processing, up to 64 MiB packed per turn. The oldest records expire after 14 days, 500 records or 512 MiB of packs, whichever comes first.
- **Build & review** and **Fix until green** may temporarily require space for the source, assets, patches and verification checkouts. Tandem removes completed review bundles when idle after checks finish. Interrupted work keeps its revisions for Resume. Verdicts and check results remain in chat history. Completed revisions cannot be rerun after cleanup. Use **Settings → General → Clean up older versions** to clear legacy full snapshots and review bundles. This also expires the old undo and rerun actions.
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
