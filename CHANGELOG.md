## 30 December 2026

- Tandem on your phone now covers most of the desktop app. Change each agent's model, effort, access and skills, choose who replies and how the team works, and switch between Talk, Code and Game development. The ⋯ menu in a chat also has file changes with undo, separate copies, save states, pins, project notes, scheduled prompts, handoffs, rename, archive, duplicate, export and delete.

- The phone page has Settings for connections, chat defaults, personality, teamwork, skills, MCP servers, notifications and general options, plus usage and limits. A message's ⋯ menu has copy, pin, edit and resend, ask again and fork. Queued messages can be edited or removed. Keys, sign-in, program paths, themes and phone pairing stay on the PC. Added phone control and privacy tests.

- Fixed undo exports when the system temporary folder and Tandem data are on different drives.

- Added opt-in Project Intelligence with local Graphify setup, a dependency explorer, caller analysis, chat sharing and automatic map updates. Per-project storage limits and expiry keep map storage bounded. Added graph and privacy tests.

- Local models adds hardware usage, memory-based llama.cpp tuning, idle unloading and a repeatable local benchmark. Model tools can include additional indexed folders and send a selected reply to a project chat.

- Background indexing saves paths only. Undo keeps changed files within a 512 MiB budget. Completed reviews release revisions and patches after checks finish. Clear older caches in Settings → General. Added storage, recovery and model tools tests.

- Open More → Model tools for opt-in team routing, one-time network retries, a quota fallback, comparison and scheduled prompts. Schedules use the normal queue while Tandem is open.

- Manage project notes and optionally bring relevant notes and short indexed source excerpts into a chat. Added specialist instructions and adaptive reasoning for supported models.

- Local and direct API chats budget history around the request, tools and reply space. Relevant older messages can stay in context while the full transcript remains on disk.

- Local models now shows a progress bar during AirLLM and PyTorch setup, with the current step and package count. Model and llama.cpp downloads show byte progress too.

- Manage local models in Settings on Windows and Linux. Download or import models, load them on demand and stream replies in chat. Use llama.cpp by default or opt into AirLLM for low-VRAM text generation.

- Five new themes in Settings → Appearance: Arcade (synthwave neon), Ember (fireside amber), Abyss (deep teal water), Nebula (violet starfield) and Phosphor (retro green terminal). Each has its own backdrop — neon grid, rising embers, slow currents, a falling band of stars and CRT scanlines — and its own motion, from Arcade's snappy transitions to Ember's slow glow. While agents work, the backdrop drifts gently; an idle window stays perfectly still.

- Kimi now has Ask, Auto and Never ask permissions, so you no longer have to allow every action. Auto can still ask about sensitive ones. Choose it beside the message box or in Settings → Chat defaults.

- Tandem finds installed CLIs and saved or environment API keys when it starts, switches them on the first time and lists them under Enabled in Settings → Accounts. Everything else is under Available. A connection you turn off stays off, and an API joins the team once you choose its model.

- Fixed Kimi Code and other CLIs not being found when they were installed after Tandem or the program that opened it started. A program path can now also be the folder it is in.

- Fixed OpenAI API models such as GPT-5.4 and GPT-6 failing with a 400 error about function tools and reasoning_effort. Tandem now uses the OpenAI Responses API, so these models can reason and use tools in the same turn.

## 28 December 2026

- Removed Team Office, its invitations, room customisation, coin rewards and bundled renderer. Pixel companions and Studio remain available.

- Tandem loads chat history and personal skills in the background, reuses skills across chats and lays out long conversations near the viewport. Large command inputs and outputs now have pages and a Copy all button.

- Flick a companion sideways to send it flying across the message box. It bounces, tumbles and sees stars while teammates duck, jump and clap. Pause before releasing for a normal drop.

- Pick up a companion and drag it over the chat to see its feet wiggle. Drop it back onto the message box for a bounce, or swap places with a neighbour.

- Idle companions stroll along the message box and pair up for catch, football, frisbee and volleyball. Games pause for work and agent handoffs.

- Companions have 16 idle activities. They send paper planes for messages, pass folders for delegated work and celebrate returned results. Click a sleeping companion to wake it.

- Pixel companions type on keyboards, turn book pages, sketch on a pad and use a desktop computer with live terminal, code and browser animations.

- Each enabled agent now has a distinct pixel companion above the message box. Hover to see its model and activity, or click to say hello. Hide them in Appearance or switch off Animations for still poses.

- Command notifications grow to fit, so Run command and Copy are visible without scrolling.

- Tandem on Linux can update itself. It follows the linux-support branch and offers new builds in Settings → General → Updates.

- Linux now has the Halo and Resend themes, bundled fonts, smooth scrolling and tidied chat view.

- Grok Bots work on Linux. Keys are saved in your Secret Service keyring and automatic reports use an installed `cloudflared`.

- Watch .blend file finds Blender on your PATH on Linux, and `file://` links in chat open the right file there.

## 27 December 2026

- New default theme, Halo. A graphite shell surrounds one lifted sheet, everything is neutral grey and light is the only accent. Edges catch light from the pointer, a light travels round the message box while agents work and the sheet brightens with them. People on Resend move to Halo once. Their look stays in Saved themes, and customised themes are left alone.

- Fixed icons showing as stray letters and symbols with Inter and other fonts that carry their own private symbols.

- Replies now appear word by word at an even pace, however unevenly the provider sends them. New messages, pages and usage charts ease into place, and the selection glides between chats and settings pages. The Animations switch turns all of it off.

- Smooth scrolling now gives a mouse wheel momentum. It gathers speed, coasts, settles and reverses at once. Touchpads keep their own movement.

- Tidied the chat view. The header keeps Studio, Find, Terminal, Inspector and Plan, and one menu names the rest: Team office, Sessions, Save states and Images and videos. Your messages show recipients and time underneath, and the sidebar shows a symbol only when a chat needs attention.

- New chats offer starting points that fill the message box without sending. Settings rows have dividers, sliders have a visible track and messages stay lined up with the message box when the scrollbar appears.

- Smoothed the typing caret and incoming reply text. Navigation, menus, icons and send controls now give clearer hover and press feedback. Interface animations can still be switched off.

- Resend is the new default, with a black canvas, graphite outlines, violet code highlights and bundled Inter and Commit Mono fonts. Existing Monochrome users can restore their previous look from Saved themes.

- Standardised dropdowns, popups, dialogs and right-click menus. Long labels wrap, tall menus scroll and controls show keyboard focus at larger text sizes.

- Monochrome now sets the layout and typography for all ten colour themes. Updated spacing, responsive margins, keyboard focus and text contrast across Tandem and refreshed the phone interface.

## 25 December 2026

- Autonomous Grok Bot tasks wait for a verified bridge and send once when ready. Studio shows queued work and lets you cancel it.
- Grok Bots default to autonomous delegation with balanced routing, shared assignments, follow-ups and adjustable limits in Settings → Teamwork. Manual and Approval modes remain available.
- Automatic Cloudflare return paths for existing and new Grok Bots, connection checks, chat progress history, returned artifacts and agent handoffs with completion and failure alerts.
- Studio → Grok Bots connects individual cloud routines, reviews agent proposals and tracks per-chat dispatches with optional authenticated progress reports.
- Choose ten new themes or randomise a coordinated palette, adjust background patterns and intensity and preview Chat, Studio, Usage and Settings before applying.
- Original notification sounds have a master mute and individual switches. Major errors keep red text across themes and distinguish API, connection and local problems.
- Agent avatars now use locally bundled provider marks tinted with your theme across chat, Studio, accounts and usage.
- Added searchable Settings, an editable theme with local profiles and JSON sharing, attention sounds, middle-click autoscroll and an independent smooth scrolling switch.
- Chat save states can branch from named snapshots. Tandem remembers reading positions, expanded details and collapsed projects, with extra room below the selection.
- Download and restart opens the verified Windows update automatically once agents are idle. Background installs stay quiet and offer Restart now in Settings.
- The desktop workspace now uses a monochrome theme, a two-level chat header, clearer sidebar and Studio navigation, and smoother transitions that respect the animation setting.
- Chat keeps replies below mid-task follow-ups, including in saved conversations. Correction confirmations share one compact line. User messages, agent replies, thinking, commands and teammate messages now have separate visual treatments.

## 24 December 2026

- Open local images and videos in Tandem from chat, Studio or Files. Use Media → Organise images to copy this chat’s images or images from all chats into one folder without replacing originals.
- Blender mesh previews now fit more tightly, zoom up to 128× around the pointer and support panning. Use Fit to model or frame a single object during timelapse playback.
- Studio → Blender automatically records mesh changes in agent-launched Blender jobs, including headless scripts. Replay, scrub, orbit and compare stages, or pause recording for a chat.
- Studio → Sessions shows local Claude Code sessions, inbox availability, permission warnings and reported messaging results. Prepare a message in the composer before sending it.
- Studio → Blender can follow the local Blender MCP viewport, saved .blend files, rendered images and mesh checkpoints from headless scripts.

## 23 December 2026

- Added Linux support (Wayland, Hyprland/wlroots, and X11): enabled `eframe` Wayland/X11 backends and `app_id`, followed XDG Base Directories for config/data/cache/state (with legacy `settings.json` fallback), added Unix process-group cleanup, executable-aware `PATH` lookup, case-sensitive path normalization, Secret Service (`secret-tool`) API key storage with env-var fallback, Linux browser discovery (`--disable-dev-shm-usage`), portable Git `core.hooksPath=/dev/null`, open-font fallbacks, optional `--features voice` local Whisper dictation, one-command `install.sh`, `build.sh` (including portable `bundle` tarball + prebuilt installer), `.gitattributes`, Linux CI workflow, desktop entry (absolute `Exec`/`TryExec` on local installs), scalable icon, Arch `PKGBUILD`, and distro dependency docs (fixed Fedora `libwayland-client` package name). Verified across Ubuntu 26.04.1 LTS, Arch Linux, Fedora 45, openSUSE Tumbleweed (WSL 2), and CachyOS (KDE Wayland VM).
- Removed the 100-artifact cap for all chat artifacts, including documents, plans and diagrams. Individual file size limits still apply.
- Added JailbrokenAI and two custom OpenAI-compatible endpoints under Settings → Accounts → Direct provider API. Each custom URL has its own saved key.
- Screenshots and PNG, JPEG and SVG images no longer count toward the 100-artifact limit in each chat.
- Paired phone chats now accept more than four images per message. The preview tray scrolls, and Tandem warns you if the prepared images exceed 12 MiB.
- Chat replies and Usage show net cache savings after write premiums, including extra cost when writes outweigh hits. API spending now covers supported models across all ten direct providers. Older spend stays intact.
- Anthropic API prompt caching is on by default. Review estimated reply costs, cached tokens and spending in Usage. Set your current credit balance there for a local estimate.
- Notifications, including errors and command previews, now fade out after five seconds. Disabling animations keeps the same timeout.
- Fixed Unreal checkpoints failing when Git already ignores generated folders. The Git warning keeps Run command above long paths. It runs in the original project directory and changes only Tandem’s checkpoint settings.
- Choose Standard or Compact in Settings → Appearance. Compact gives chats more room and starts with the toolbar collapsed. Use the chevron to show or hide tools in either layout.
- The Windows title bar now matches the chat header.
- Notifications now wrap and have individual dismiss buttons. Repeated messages share a card.
- Review agent updates and add-on setup commands before running them in Tandem’s terminal.
- Review release notes before installing a Windows update. Update errors now appear in notifications.
- Settings → General now includes this changelog. The contributor guide requires an entry with every change.

## 21 December 2026

- Preview audio and video in Game development mode under Files → Media. Agents can share playable project clips in chat, including on paired phones.

## Earlier in December 2026

- Send screenshots from your phone and open agent previews directly in chat.
- Split work into linked sessions in the same project. Agent proposals wait for your approval.
- Projects index on first open and refresh when files change. Game development mode helps agents find relevant skills and resources.
