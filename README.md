# Tandem

Tandem is a native Windows workspace for conversations, collaborative planning, artifacts and code review.

## Model connections

In **Settings → Accounts → Direct provider API**, select OpenAI, Anthropic, Google Gemini, xAI, DeepSeek, Mistral, Groq, OpenRouter, Together AI or Fireworks AI. Tandem fills in the endpoint and authentication format. Save a key in Windows Credential Manager or set the environment variable shown in the form. A saved key takes precedence. **Forget saved key** clears that provider’s vault entry. **Refresh models** loads the provider’s catalog. Choose a chat-capable model for your account or enter its exact ID.

In a chat, **API provider** selects the provider and its adjacent model control. Each provider retains its model selection. Use the team picker to target multiple providers. Requests go directly to the selected provider. Direct connections support conversation history, images for supported models, planning questions, artifacts, and Tandem tools. Turn off **Send Tandem tools with requests** for models that only accept text or images. Replies appear after each provider response. Direct API connections can propose patches as artifacts. Local edits and build commands run through coding CLIs.

**CLI connections** use the installed provider program. The built-in subscription routes are Claude Code, Codex, Grok and Cursor. Additional presets launch GitHub Copilot, Google Antigravity, Kiro, Mistral Vibe and Kimi Code with the CLI’s configured account. Account eligibility and model access are managed by the provider. Sign in with the CLI first. OpenCode and OpenCode 2 are independently selectable connections for its provider catalog. **Custom ACP** accepts an executable and one argument per line for other stdio ACP providers. Additional connections are opt-in.

## First-run style tour

On the first launch of this version, Tandem opens a two-step tour. Select any of the six styles to preview its layout, then choose an accent and motion preference. **Enter workspace** saves the selection. **Skip tour** keeps your current setup. You can switch styles at any time from the workspace’s layout-name button, or replay the tour from the gallery or **Settings → Appearance → Take the style tour**. The design demo remembers its tour separately.

## Interactive UI preview

Open **Design Preview.cmd** beside Tandem.exe for a six-template gallery using the native app and an isolated sample workspace. Select a card to enter it. The template-name button reopens the gallery. The arrow buttons and **Alt+Left / Alt+Right** cycle templates in the demo. In your regular workspace, the same gallery is available from the template-name button.

| Template | Workspace |
| --- | --- |
| Index | Left chat index and time-stamped reply rows |
| Relay | Timeline with jumps to the latest reply by each participant |
| Mosaic | Tabbed conversations and collapsible reply cards in columns |
| Workbench | Project evidence on the left, with shortcuts to artifacts and changes |
| Console | Top command entry, compact timestamped log and right-side history |
| Folio | Document typography, margin bylines, large-type control and bottom navigation |

All six use the same monochrome surfaces. Change the accent independently from the gallery, the palette button or **Settings → Appearance**. The gallery's **Motion** switch controls animated transitions. Each template has its own notes. Composer messages in the demo are added to the active template’s feedback, and **Copy feedback** exports the notes for comparison.

## Build

    .\build.ps1            # release build
    .\build.ps1 test       # tests
    .\build.ps1 install    # build, then replace Tandem.exe (a running Tandem keeps going)

Builds go to the `target` folder here, next to the source, so they never wait on other projects'
builds (a global `CARGO_TARGET_DIR` would otherwise send them to a shared one). The program is
`target\release\tandem.exe`. Use an API key or a configured CLI to chat. The browser panel uses Chrome, Edge or Brave.

## Working with agents

- **Build & review** gives reviewers a pinned patch, the file contents at the captured revision, and the builder's recorded command results. Verdicts apply to one snapshot. With Separate Copies, an unapplied conflict stays in Changes so it can be retried.
- **Queue and recovery** saves unsent prompts and offers Resume or Dismiss for interrupted work. Prompts for independent idle agents can run while an earlier prompt waits. Delegated tasks have their own IDs and status.
- **MCP tools** include `workspace_status` and `conversation_read` for agent state, worktrees, decisions, and incremental chat history. `delegate_task`, `task_status`, and `wait_task` support nonblocking handoffs. The browser supports tab-scoped element references and `browser_wait` for dynamic pages.
- **Working folder** should be the source project for Build & Review. Tandem skips undo checkpoints in detected build caches and continues ordinary turns when a checkpoint exceeds its time budget.
- **Plan together** invites the selected agents to contribute before implementation. Reply to questions in the shared plan, including follow-ups linked to earlier answers. Approve the resulting draft to save it or start implementation.
- **Project** stores a shared brief, build and launch instructions, and agent defaults per source folder. It shows published artifacts, imported evidence, and results of user-configured checks against pinned review revisions. Enable checks before review in the preset to run them automatically.
- **Steer** appears when one busy agent is targeted and the composer has a text draft. Tandem confirms delivery or preserves the correction for a later turn.
- **Skills and reload** suggest matching enabled skills in context and expose them through `skills_find`. Type `/reload` to refresh provider plugins and MCP servers after active turns, or `/reload skills` to refresh the skill catalogue.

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

Chats and settings live in `%APPDATA%\Tandem`.

`.\build.ps1 test` runs the tests. `--features harness` adds the screenshot and scripted-message hooks used for
checking the interface.
