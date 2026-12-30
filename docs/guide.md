# Using Openfall

- [Mac](#mac)
- [Windows and Linux](#windows-and-linux)
- [Bring your own model](#bring-your-own-model)
- [Use from your agent (MCP)](#use-from-your-agent-mcp)
- [Installers](#installers)
- [Settings](#settings)

## Mac

Open `Openfall.app` (macOS 14+, Apple silicon or Intel, ad hoc signed). macOS blocks a downloaded copy that Apple has not checked: open it once, then choose **Open Anyway** in System Settings → Privacy & Security. Allow Accessibility when asked — Openfall cannot read or act on apps without it, and it never changes your settings for you. Click Openfall’s mark at the top of the screen (or press Option-Space), type what you want and press Return.

- **Settings and activity…** in the menu, on Windows and Linux in the panel under the bar, opens a window. **Activity** shows your tasks of the last 14 days: how many were finished, how long they usually took, what API keys cost, and every step of each one. The other pages hold all settings. You can also say “open Openfall settings”.
- **Agent** page: **Auto** (the default) picks the best agent you have: the OpenAI API, Claude API or another key you saved, then ChatGPT, Codex, Claude Code, or a model on this computer. You can also pick ChatGPT (your plan, after signing in), Codex (your ChatGPT plan through the Codex CLI), Claude Code (your own sign-in there), Claude API, OpenAI API, Gemini, OpenRouter, Ollama, LM Studio, a server you saved, Antigravity (through MCP), or Direct commands only. **Model → Default (…)** names the model that is used unless you pick another: a quick one that is good enough for most tasks. A larger one is slower and better at things like chess. Ollama and LM Studio show the models you have downloaded while they are running; if you start one later, choose **Look again** (**Refresh agents** on Windows and Linux).
- **Agent → Continue with ChatGPT…** uses your own ChatGPT plan. You sign in once in your browser and allow it there; what Openfall does then counts towards the limits of that plan. **Agent → Sign in to** also has OpenRouter (it gives Openfall a key of its own, which you can take back on their site), and opens the sign-in of Claude Code or Codex for you. Openfall never sees a password. Anthropic and Google do not offer such a sign-in to other apps: use Claude Code, or a key.
- To use your own key, choose **Agent → Add an API key…**. It is kept in a private file only your account can read, so there are no Keychain prompts.
- **Target → App you're using**: Openfall acts on the app that was in front before you clicked Openfall.
- Shortcuts follow your keyboard layout: on AZERTY, `cmd+a` selects all instead of pressing the key where US keyboards have "a" (which would be `cmd+q`).
- On the Mac, Openfall needs Accessibility (to act in apps) and Screen Recording (to see buttons an app does not describe, and for screenshots). It opens a page asking for them at launch while either is off. Only you can turn them on, in System Settings; without Screen Recording it works from the readable controls alone. Questions, reminders and opening apps and sites work without either.
- The first start shows a tour in four steps: what Openfall does, the permissions with a picture of the switch to turn on, which AI is to think for it and where your requests go then, and three requests to try. It is light or dark like your Mac. **Quick tour** under **Permissions and updates** shows it again.
- Hold **Shift-Option-Space** on Mac (requires Accessibility access) or **Ctrl-Alt-Space** on Windows and Linux to dictate into the focused field. Tap to keep listening until another tap or eight seconds of silence. While listening locally, say “type what I say” to start, including on Wayland when the global shortcut is unavailable. Say “new line”, “new paragraph”, “scratch that” or “stop typing”. The bar shortcut takes priority if it uses the same keys.
- **Tidy up long dictation** is off by default. Turning it on sends pieces over 40 words to the selected model for punctuation. The original wording is used if the reply takes over two seconds, is empty or changes the length by more than a quarter.
- **Option-Space** opens the island on the pointer’s screen. Speak when it says **Listening**, or start typing to end shortcut listening. Press again to hide the island while listening or working. The settings offer other combinations and **Shortcut opens the microphone**. Saying “stop listening” keeps the microphone off until you turn it back on.
- **Close Openfall** or × stops work and leaves the menu available. **Quit Openfall** ends the app. With **Works after quitting** enabled, a small login helper can reopen it. If macOS blocks the helper, use Close and check Login Items. **Open at login** starts the full app out of sight.
- To uninstall, turn off **Shortcut works after quitting** to unregister the helper, quit Openfall, then delete the app containing it.
- Openfall's own pointer stays on screen while the app runs. It moves only to what the agent works on, and a small icon shows its state: thinking, working, loading, asking, waiting for your yes, done or error.
- **Shortcut and look** in the settings sets the colour of the cursor and drawings, the size of words drawn on screen, and the shown cursor's speed (also by voice, such as “make the cursor blue” or “bigger notes”); speed never slows or delays work.
- **My instructions** under **Memory** keeps standing wishes in a private file beside memory (at most 1,500 characters) sent with every task after the fixed rules; it can never approve a risky step or turn off a confirmation question.
- When seeing explains more than reading, the answer comes with a picture by itself: a timeline for who and when, steps or a cycle for how something works, a table for what differs, a chart for amounts, a small sketch. Several come one after the other; click the picture for the next one, or say “next”. Charts show only numbers that were found on the web or that you gave. A plain question gets a plain answer.
- “Explain this page” or “how do I export here?” marks the parts on the screen one by one while they are told, and presses nothing.
- Ask it to draw ("draw an arrow to Save", "circle the total", "underline the first row"): arrows, lines, boxes, circles and labels appear on top of any window at once. Press Escape to clear them.
- **What the agent sees** on the **Agent** page displays the exact rows (and screenshot, if one would be taken) without sending anything anywhere.
- Direct commands run instantly without any model when they can mean only one thing in front of you, also in everyday words: `open Notes`, `go to the next tab`, `reopen the tab I just closed`, `scroll down a bit`, `minimize this window`, `make it full screen`, `undo that`, `pause the video`, `turn it up`, `close Notes`, `press cmd+shift+t`, `type "hello"`, `fill Search with rust`, `click Save and expect Saved`, `open swiggy.com`. Of 175 such wordings in our list, said in a browser, 155 need no agent. With two “Save” buttons on the screen, or no text field selected to type in, your agent takes over. `close Notes` asks the app to quit as its own menu does: if something is unsaved, it asks you itself.

## Windows and Linux

```sh
cargo build --workspace --release --locked
./target/release/openfall doctor
./target/release/openfall            # the command bar
```

Keep `openfall` and `openfall-runner` in the same folder. The bar’s ☰ has the agents, their models and **Auto mode: never ask**. Windows uses UI Automation; Linux uses AT-SPI and the libraries `libxkbcommon-x11` and `libxkbcommon`, which most desktops have (turn on desktop accessibility; on GNOME: `gsettings set org.gnome.desktop.interface toolkit-accessibility true`). Clicks, fills and focus are accessibility calls. Windows only delivers typed keys to the window in front, so Openfall brings the app forward before typing and refuses if Windows won't allow it. On Linux, key chords and scrolling use the AT-SPI device controller, which works on X11 and is ignored by many Wayland compositors. Screenshots capture only the target app's window (Windows `PrintWindow`; X11 by window id) and are refused rather than falling back to the whole screen. On Wayland, Openfall asks the desktop portal, which shows its own window picker; this needs GStreamer with the PipeWire plugin. On X11, touching the mouse or keyboard during a task pauses it and Escape twice stops it; on Wayland desktops with the portal's global shortcuts the stop shortcut works too. The bar's 🎤 button uses local speech (`whisper.cpp`) by default, or starts a live voice session with the default microphone when OpenAI Realtime or Gemini Live is selected (`openfall live --mic` does the same from a terminal). Controls with no readable label get one from on-screen text (Windows OCR, or `tesseract` on Linux), marked as untrusted. Both builds compile in CI; neither has been tried on a real desktop yet.

## Bring your own model

On the Mac the command is inside the app; this makes it available in the Terminal window you type it in:

```sh
alias openfall=/Applications/Openfall.app/Contents/MacOS/openfall
```

```sh
openfall agents                                   # what is installed and usable
openfall signin chatgpt                          # or openrouter, claude, codex; `openfall signout chatgpt` ends it
echo "$KEY" | openfall key anthropic              # or openai / gemini / openrouter; see below for where it is kept
openfall run --provider anthropic <<< "rename this note to Groceries"
openfall run --provider codex <<< "open Notes"    # your ChatGPT plan, through the Codex program you have
openfall run --provider claude <<< "open Notes"   # Claude Code with your own sign-in; --model sonnet picks another
openfall run --provider realtime <<< "rename this note to Groceries"   # OpenAI Realtime, typed
openfall live --events                            # OpenAI Realtime voice: stdin takes {"audio": base64 PCM16 24 kHz} lines
openfall run --provider gemini-live <<< "rename this note to Groceries" # Gemini Live, typed (needs GEMINI_API_KEY)
openfall live --provider gemini-live --events     # Gemini Live voice: same stdin/stdout protocol as OpenAI Realtime
echo "$KEY" | openfall key gemini                 # Gemini, with screenshots
openfall run --provider ollama <<< "open Notes"   # the newest model you have; --model picks another
openfall run --provider lmstudio <<< "open Notes" # the same for LM Studio
openfall models add lab --base-url http://localhost:8000/v1 --model qwen3   # any OpenAI-compatible server
openfall models test lab                          # check it answers and list its models
openfall run --provider lab <<< "open Notes"
openfall usage                                    # tokens and estimated cost per day
openfall dictate                                  # offline speech to text with whisper.cpp
```

Models on this computer cost nothing. Openfall gives an Ollama model 16k tokens to read, or less if the model supports less, so that it also fits on a computer with little memory; long tasks go on from short notes. Thinking is off, because it is slow there; `OPENFALL_EFFORT` turns it on. `OLLAMA_HOST` is read the way Ollama writes it (`127.0.0.1:11434`, `0.0.0.0`), and an address on another computer needs `https://`.

Custom servers must use HTTPS unless they are on this computer. A saved server is on the Agent page too. **Set up a local model** pulls a small vision model (`qwen3-vl:2b-instruct`) into Ollama when you click it, and selects it. On Windows and Linux the mic button uses local speech when Realtime is off. The bar uses an installed `whisper-cli` and a model from `OPENFALL_WHISPER_MODEL` or `ggml-base.bin` in the config folder. With your consent it can fetch missing parts (about 160 MB in all) and check their SHA-256 hashes. The ready-made whisper.cpp b5907 programs cover x86_64 and ARM64 on both systems. Linux needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36). If the program fails its startup check, install a compatible `whisper-cli` on PATH. The listener tries a local `whisper-server` beside the CLI, falls back to the CLI through a pipe and retries the server on speech after a minute.

To choose an app menu command, say its name, such as “Rotate left”. The app must expose the command to accessibility. For a quick system read try `run ver` on Windows or `run uname -a` on Linux. Simple reads can run at once. With bubblewrap, Linux runs shell lines without network access, with private temporary storage and selected files and folders mounted read-only. Use `run files` to keep changes. Without a sandbox, stick to one read-only program and its supported switches, without pipes or redirects. Windows uses cmd for built-ins. For other lines the agent can try another way first. If it needs approval, the bar shows the full line. An unconfined command can change files and use the network.

Keys are read from the environment first (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`). On the Mac they are then taken from a private file (0600) in the config folder, so there are no Keychain prompts; Windows and Linux use the system's credential store, or such a file when there is none. For Anthropic, a signed-in `ant` CLI also works. Keys go to `curl` on its standard input, never on the command line. Codex runs as `codex app-server` with every tool, MCP server and shell turned off, so it can only answer in text. Openfall never reads, stores or reuses the logins of the Claude, ChatGPT, Claude Code or Codex apps. **Continue with ChatGPT** is a permission of its own, given over [OpenAI's sign-in for other apps](https://developers.openai.com/siwc/token-sharing-open-source): it is kept in `chatgpt.json` (0600 on Mac and Linux) in the config folder, renewed every hour, and taken back by **Sign out of ChatGPT**.

Claude Code runs as the program you installed and signed in to. Openfall starts it with one tool, its own, and without Claude Code's tools, your hooks, plugins, MCP servers and settings, and no session is saved. What it does counts towards the limits of your plan, and [Anthropic's terms](https://code.claude.com/docs/en/legal-and-compliance) for it apply to you; they allow you to use Claude Code with your own subscription and do not mention a program like Openfall in particular. With an API key (**Claude API**) that question does not come up.

## Use from your agent (MCP)

```sh
openfall setup claude-code        # or: codex, antigravity   (add --demo for a safe practice app)
```

This is for using Openfall from within those programs. The Openfall bar needs it for Antigravity only.

Antigravity asks before it uses a tool and cannot ask when the Openfall bar starts it, so `openfall setup antigravity` also prints one rule for you to add to its settings. Openfall does not change that file.

Or add it by hand:

```json
{"mcpServers":{"openfall":{"command":"/absolute/path/to/openfall","args":["mcp"]}}}
```

| Tool | What it does |
|---|---|
| `observe {app?}` | The app's controls as numbered rows. Text from the screen is marked untrusted. |
| `act {steps}` | Up to 8 steps: `click`, `fill`, `type`, `key`, `scroll`, `focus`, `open`, `wait`, and for apps without readable controls `look` (returns a screenshot) and `click_at {x, y, label}`. Each one is risk-checked, shown on the overlay, performed, and verified; the batch stops at the first step that fails. Returns what changed. |
| `status` | Recent receipts (what was done and whether it was verified, never what was typed). |
| `browser_observe {url?}` | Open an isolated HTTPS page (with approval) or list controls in Openfall's own browser profile (omitted in `--demo`). |
| `browser_act {op, id, value?}` | Click, fill, check, select or submit a control in Openfall's own browser profile after review (omitted in `--demo`). |

Try `openfall mcp --demo`: a practice notes app in memory, so you can watch an agent fill, save and get asked before "Delete note".

## Optional extras

- **Browser extension (off by default):** work in one background tab of your own browser ([how](extension.md)).
- **Linked memory:** share remembered facts and send tasks between your devices ([how](linked-memory.md)).
- **External MCP tools (off by default):** `openfall tools` (and **Connections** in the settings) connects external stdio or HTTPS MCP servers listed in `tools.json`.

## Installers

`sh scripts/package-mac.sh` makes `dist/Openfall-macOS.dmg` for Apple silicon and Intel (ad hoc signed unless a signing identity is set). `scripts/package-windows.ps1` and `scripts/package-linux.sh` make a Windows zip plus installer and a Linux tarball plus AppImage. A push to `main` that changes the app builds all three and publishes them ([how](releasing.md)).

## Settings

| Variable | Effect |
|---|---|
| `OPENFALL_APPROVE=all` | Ask before every step, not only risky ones. It also counts while auto mode is on. |
| `OPENFALL_PACE=slow` | Openfall acts as fast as the app takes it and the pointer darts along. `slow` moves, clicks and types like a quick person, so that you can follow every step. |
| `OPENFALL_OVERLAY=0` | No overlay. |
| `OPENFALL_EFFORT=none\|low\|medium\|high` | Fixed reasoning effort for every reply, also for OpenRouter, Ollama, LM Studio and your own servers. Without it, the OpenAI API thinks at `low` for the plan and after trouble and at `none` in between; Codex uses `none` (models that refuse it are retried at `low`). |
| `OPENFALL_SOCKET=off` | With an OpenAI key, one connection stays open during a task, which made each turn about two and a half times quicker in our test, at the same price. This goes back to one request per turn. Other providers and local models are not affected. |
| `OPENFALL_TRACE=1` | Log each model turn and step with timings to stderr. |
| `OPENFALL_VISION=1` | Send screenshots to a server that does not say whether its model can see. Ollama and LM Studio say so, and their vision models get screenshots without this. |
| `OPENFALL_OVERLAY_IN_CAPTURES=1` | Let the overlay appear in screen recordings, for demos. |
