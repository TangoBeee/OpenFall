<p align="center"><img src="site/brand/share.png" width="820" alt="Say it. Consider it done. Openfall mates in a game of chess."></p>

# Openfall

[![App](../../actions/workflows/app.yml/badge.svg)](../../actions/workflows/app.yml) [![Website](../../actions/workflows/site.yml/badge.svg)](../../actions/workflows/site.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

Openfall is a free, open source computer agent for Mac, Windows and Linux. It lets the AI you already use work on your computer, with a cursor of its own that you can watch. You say or type what you want, and it does the clicking and typing in your real apps and your own browser.

It is a small local program, free and open source. The thinking is done by the AI you choose: your ChatGPT plan, Codex or Claude Code with your own sign-in, your own OpenAI, Anthropic, Gemini or OpenRouter key, or a model on your computer through Ollama or LM Studio.

**[Download](../../releases/latest)** · [Website](https://openfall.app) · [Guide](docs/guide.md) · [Safety](SECURITY.md)

> **Early alpha.** The Mac app is the furthest along. Windows and Linux have a simpler command bar, which few people have used so far. Watch it while it works, and expect mistakes.

<table>
<tr>
<td width="33%"><img src="docs/images/form.webp" alt="An application form being filled in on Windows"></td>
<td width="33%"><img src="docs/images/files.webp" alt="Files being sorted on a Mac"></td>
<td width="33%"><img src="docs/images/pulls.webp" alt="Pull requests being reviewed on Linux"></td>
</tr>
<tr>
<td align="center">Fills in the form</td>
<td align="center">Sorts the files</td>
<td align="center">Goes through the pull requests</td>
</tr>
</table>

<p align="center"><sub>Pictures from the demo on the website.</sub></p>

## What it can do

- **Whole jobs.** Fill in a form and attach your resume, find the cheapest offer, work through every link in a message, sort files, draw a picture, play a game to its end.
- **Voice.** On the Mac you click the microphone once and talk, also while it works. Speech becomes text on your Mac.
- **The quick way first.** Menu commands, shortcuts and one line for the shell come before clicking. Clear requests such as "open Notes" need no model at all.
- **Checked steps.** After every step it reads the app again and says what really changed.
- **Your mouse stays yours.** On the Mac it works with its own pointer in most apps, and it stops when you take over.
- **Asks when it matters.** Paying, wiping out a lot, or letting someone in needs your yes. An optional auto mode asks nothing.
- **Several at once.** Give it more than one task, or say “at the same time”: each part gets its own agent with its own cursor.
- **Later.** "Every weekday at 9 open my calendar", "remind me at 6 to call mum".
- **A job for hours.** "Your job today is to sort my inbox and update the notes, until 6 pm". It works through it piece by piece and tells you what needs you.
- **For other agents too.** `openfall mcp` gives any MCP agent the same hands.

More in [What Openfall does](docs/features.md), with a table of [what works on which system](docs/features.md#on-which-system). An [Android version](docs/android.md) is being built. Optional extras: [browser extension](docs/extension.md) and [linked memory](docs/linked-memory.md). What is still missing is in [Coverage and open gaps](docs/coverage.md), and measured times are in [Speed notes](docs/comparison.md).

## Get started

| | |
|---|---|
| **Mac** (Apple silicon or Intel, macOS 14 or later) | Open the [`.dmg`](../../releases/latest) and drag Openfall to Applications. Apple has not checked it yet: open it once, then choose **Open Anyway** in System Settings → Privacy & Security. |
| **Windows** | Run [`Openfall-Windows-Setup.exe`](../../releases/latest), or unpack the `.zip`. Microsoft has not checked it yet: if a warning comes up, choose **More info**, then **Run anyway**. |
| **Linux** (x86-64) | Make the [`.AppImage`](../../releases/latest) executable and start it, or unpack the `.tar.gz`. |

On the Mac, allow **Accessibility** and **Screen Recording** when it asks. Then press Option-Space and speak when it says **Listening**, or start typing. On Linux, desktop accessibility has to be on ([how](docs/guide.md#windows-and-linux)).

The [guide](docs/guide.md) has the rest: choosing a model, keys, use from other agents, and settings.

## Build it yourself

You need [Rust](https://rustup.rs). The right version is picked by itself.

**Mac** (Apple silicon or Intel, macOS 14 or later; building needs the command line tools with the macOS 26 SDK, `xcode-select --install`)

```sh
sh scripts/mac-app.sh
open dist/Openfall.app
```

macOS asks for both permissions again after each new build.

**Windows and Linux**

```sh
cargo build --workspace --release --locked
./target/release/openfall doctor     # what is missing, if anything
./target/release/openfall            # the command bar
```

On Linux, first install `libxkbcommon-dev libwayland-dev libgl1-mesa-dev libx11-dev libasound2-dev pkg-config`.

**Try it without touching your apps:** `openfall mcp --demo` gives your agent a practice notes app that exists only in memory.

## Privacy and safety

There is no account and no server of ours. What the AI you chose needs to see of your screen goes to that AI. Words that have to be looked up go to the search service. A downloaded version also asks GitHub once a day whether there is a newer one, which you can switch off in the settings. Everything else stays on your computer.

Openfall can act in your real apps, so please read [SECURITY.md](SECURITY.md) before you rely on it. It says what leaves your computer, what is asked first and where the limits are.

To keep an app or site out of reach, say or type “never touch Paper” or “stay out of vault.example” in the bar. Use the app’s actual name or the site’s domain. You can also edit `keep-out` in the Openfall settings folder, one name or domain per line. Remove entries there yourself. The list is read again for each task. An absent or empty file leaves this off.

Site rules include subdomains. Openfall stops in recognized browsers when it cannot verify the page address. Some actions such as opening folders, running shell commands and following web redirects are limited while protections are on. This cannot prevent another app from redirecting a link or showing embedded content.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) says how to build, test and send a change. [Publishing](docs/releasing.md) says how the website and new versions go online.

## Data and work of others

Weather and places: [Open-Meteo.com](https://open-meteo.com/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); its free service is for non-commercial use, so a product built on Openfall needs its own plan there. Exchange rates: [Frankfurter](https://frankfurter.dev/). Coin prices: Coinbase. Searches: DuckDuckGo and Wikipedia.

The model that hears the end of a sentence is [Smart Turn](https://github.com/pipecat-ai/smart-turn) ([BSD 2-Clause](native/macos/turn/LICENSE)). Icons, photos and the font of the website are listed in [ICONS-LICENSE.txt](site/art/ICONS-LICENSE.txt) and [OFL.txt](site/fonts/OFL.txt).

## License

[MIT](LICENSE)
