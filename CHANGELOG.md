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
