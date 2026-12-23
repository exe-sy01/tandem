## 23 December 2026

- Added Linux support (Wayland, Hyprland/wlroots, and X11): enabled `eframe` Wayland/X11 backends and `app_id`, followed XDG Base Directories for config/data/cache/state (with legacy `settings.json` fallback), added Unix process-group cleanup, executable-aware `PATH` lookup, case-sensitive path normalization, Secret Service (`secret-tool`) API key storage with env-var fallback, Linux browser discovery (`--disable-dev-shm-usage`), portable Git `core.hooksPath=/dev/null`, open-font fallbacks, optional `--features voice` local Whisper dictation, one-command `install.sh`, `build.sh` (including portable `bundle` tarball + prebuilt installer), `.gitattributes`, Linux CI workflow, desktop entry (absolute `Exec`/`TryExec` on local installs), scalable icon, Arch `PKGBUILD`, and distro dependency docs (fixed Fedora `libwayland-client` package name). Verified across Ubuntu 26.04.1 LTS, Arch Linux, Fedora 45, openSUSE Tumbleweed (WSL 2), and CachyOS (KDE Wayland VM).
- Choose Standard or Compact in Settings → Appearance. Compact gives chats more room and starts with the toolbar collapsed. Use the chevron to show or hide tools in either layout.
- The Windows title bar now matches the chat header.
- Notifications now wrap, pause on hover and have individual dismiss buttons. Repeated messages share a card.
- Review agent updates and add-on setup commands before running them in Tandem’s terminal.
- Review release notes before installing a Windows update. Update errors now appear in notifications.
- Settings → General now includes this changelog. The contributor guide requires an entry with every change.

## 21 December 2026

- Preview audio and video in Game development mode under Files → Media. Agents can share playable project clips in chat, including on paired phones.

## Earlier in December 2026

- Send screenshots from your phone and open agent previews directly in chat.
- Split work into linked sessions in the same project. Agent proposals wait for your approval.
- Projects index on first open and refresh when files change. Game development mode helps agents find relevant skills and resources.
