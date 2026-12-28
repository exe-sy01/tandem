# Grok Bots in Tandem Studio

## Existing connections

Open **Settings → Connections → Grok Bot Bridge**. Automatic reporting is enabled by default for every bot without a custom callback, including bots saved before this update. Keep Tandem open. **Test connection** checks the HTTPS round trip without running a bot or consuming bot usage.

**Online** means the bridge received a fresh challenge through Cloudflare. It does not check a routine's key or prove a bot can make outbound requests. Send a new task to test a specific routine. Earlier tasks keep their original return addresses.

## Connect a specialist

1. Open a chat and select **Studio → Grok Bots → Copy setup request**.
2. Paste the request into the personal Grok Bot you want to use. Review the proposed routine, confirm that it uses an unfiltered webhook trigger and enable it.
3. In the [routine's Webhook section](https://docs.grok.com/grok-bot/routine-triggers), copy the POST URL and the key or full Authorization header into Tandem's masked fields. Keep these values out of chat. Use a trusted routine URL only.
4. Give the connection a unique name and short role. Leave **Custom callback** empty to use the shared bridge. Select **Save bot**. The URL and key go into Windows Credential Manager, or your Secret Service keyring on Linux.
5. After the bridge is online, send “Report working, then reply with your name and the word ready.” Check the intended bot's chat and the originating Tandem chat. Each dispatch uses plan allowance. Repeat with a distinct routine for each specialist.

If the bot requests permission to send an HTTPS report, verify the destination in the routine's task and approve only the intended reporting action. A bot that cannot use network tools or ignores the reporting instructions can still reply in Grok Bot.

## Work across bots

Select different specialists and send independent assignments without waiting for the others. Each request contains a job ID, task text and reporting instructions when enabled. It does not include your full chat, project, files or terminal.

Open **Settings → Teamwork** and leave **Agent messages** enabled to give tool-capable agents the bot roster, current workload, recent assignments for this chat and remaining limits. A new agent turn can choose to delegate part of the user's goal. Text-only providers cannot dispatch tasks.

| Mode | Who sends work |
|---|---|
| Autonomous (default) | Agents dispatch directly. Task text leaves this PC and consumes shared cloud usage. |
| Approval | Agents draft tasks. Select **Approve and send** in Studio to dispatch one. |
| Manual | Only you assign tasks. Agents can read the board. |

Turning off **Agent messages** disables both discovery and delegation tools. Changing modes affects new requests. Review existing drafts in Studio. No mode cancels already dispatched work.

### Routing and limits

Blank specialities make George and Rendervous generalists. When no bot is specified, Tandem prefers matching speciality words, lower active counts and then the least recently assigned bot. Edit a bot's speciality in Studio to change this. An explicitly named bot must have a slot available. Follow-ups use the original bot, reference its job and include bounded excerpts of the previous exchange.

Default automatic limits are four dispatches per user message, two concurrent tasks across chats, one per bot and twelve sends in a rolling hour. A follow-up consumes its own dispatch and can go two levels deep. All five limits are adjustable. Duplicate agent tasks in the same request are suppressed after normalizing whitespace and case. Tandem returns an existing job ID instead of sending it twice. If capacity is exhausted the agent can continue other work. There is no automatic retry loop. Close stale tracking when necessary. User-initiated sends remain available.

For example, ask an agent to compare two approaches, have the bots investigate independently and follow up on any discrepancies. To inspect assignments, agents use `grok_bots` with an optional job ID. They use `grok_bot_propose` with task text and an optional bot name or ID. For a follow-up they supply `reply_to` with a completed job ID. Each assignment runs as a new routine invocation.

A final report returns to the requesting agent as external data. It can resume work within the conversation's remaining message allowance. If stopped or out of allowance, the note waits for the next turn. Disabled agents aren't started. Reports from assignments you sent yourself stay in the chat.

**Received** means the webhook accepted the request. **Unknown** means delivery is uncertain. Check the Bot chat before repeating the request to avoid duplicate work. **Working**, **Done** and **Failed** come from the bot. Open **Progress** in its chat reply to see earlier updates. Task and failure sounds follow **Settings → Notifications**. If disconnected, **Paste result** records a reply manually in Studio.

Closing tracking or disconnecting doesn't stop work in Grok Bot. Send a stop message directly in [the bot's chat](https://docs.grok.com/grok-bot/chat-and-collaboration). Disconnecting removes the local credential and closes tracking across chats. Pause the routine or rotate its key in Grok Bot if retiring it.

## How the tunnel works

On Windows, Tandem starts a hidden, checksum-verified copy of [cloudflared](https://github.com/cloudflare/cloudflared/releases/tag/2026.12.2) when an automatic route is configured. It obtains a temporary [Quick Tunnel](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) URL and verifies a round trip before including it in a new job. If local DNS fails, the check can resolve this temporary host using Cloudflare DNS over HTTPS. No system DNS changes are made. On Linux, install `cloudflared` and make sure it is on your `PATH`; Tandem runs that copy instead of downloading one.

The dedicated listener accepts POST requests at `/tandem/grok-report` on 127.0.0.1:47863. It handles a challenge echo for health probes and job-specific authenticated reports. It has no command, file-reading or MCP endpoints. Cloudflare terminates HTTPS and can process report contents. Only send work appropriate for those services.

Quick Tunnels are temporary development tunnels. A new URL after restarting or reconnecting cannot retarget a job already sent. Keep Tandem online until reports arrive. There is no offline inbox. Autonomous tasks wait up to ten minutes for a verified return path, reserving their slots. Cancel a queued send in Studio or stop the originating agent. On expiry or loss of permission the task becomes a draft for review. Only unsent work is queued. Ambiguous deliveries are never automatically retried. If you need a stable URL, configure a dedicated HTTPS proxy you control and use the full URL under **Custom callback**. Forward only the report path, preserve Authorization and disable body and credential logging. Disabling the automatic tunnel leaves custom proxies independent.

## Report format

Tandem sends a job-specific callback_url and callback_token. POST JSON with `Authorization: Bearer <callback_token>`. Never follow redirects or disclose the token. A successful report returns HTTP 204. A token expires after 24 hours or when the job closes. Only a token holder can report against its job. Confirm important results independently.

```json
{"status":"working","message":"Checking sources"}
```

```json
{"status":"done","message":"Summary attached","files":[{"name":"summary.md","kind":"markdown","text":"# Findings"}]}
```

Use `failed` with a message for failures. Send up to 100 progress updates per job. Keep messages under 48,000 UTF-8 bytes and the whole JSON request within 6 MiB. The final done report can attach up to four files. Use text for text, markdown and json, or raw base64 for png and jpeg. Text artifacts have a 1 MiB limit each. Tandem checks image dimensions and decoding, assigns local file IDs and stores accepted files as chat artifacts. It never executes attachments or writes them into project paths.

[Routine limits](https://docs.grok.com/grok-bot/routine-triggers) and [shared account usage](https://docs.grok.com/grok-bot/faq) apply across parallel assignments.
