# Speed and design notes

## Where the time goes in a desktop agent

| Cost | Typical | What Openfall does |
|---|---|---|
| Model waits for the whole request, then starts from zero | 1–3 s per turn | Live session (OpenAI Realtime) stays open; the screen goes in before you finish; steps arrive as one batched tool call |
| One step per model turn | +1 turn per step | Stable element ids, so one look supports a batch; `done` travels with the batch and is ignored if a step fails |
| Screenshots every turn | large uploads, slow reading | Accessibility rows as text; screenshots only as a fallback |
| Fixed sleeps after each action | 300–700 ms per step | Event-driven re-reads (10–300 ms) until the app settles |
| Simple commands still go to a model | seconds | Instant local commands, no network |

## Measured on this Mac

Practice notes app (`--demo`), request "write Buy milk in the note and save it". First action = request received → first verified step; whole task = until `done` with every step verified.

| Route | First action | Whole task |
|---|---:|---:|
| Codex (`gpt-6-luna`), cold start, effort none | 3.57 s | 4.4 s |
| Codex, warm start (connected while typing) | 2.4–2.9 s | 3.1–3.5 s |
| OpenAI Realtime (`gpt-realtime-2.1-mini`), typed, batched tool call | 0.9–1.3 s | 0.9–1.5 s |
| OpenAI Realtime, **spoken** (time after you stop talking, includes 300 ms end-of-speech wait) | 1.33–1.39 s | 1.38–1.44 s |
| Local command, no model (`fill Note with hi`) | — | under 50 ms |

With the agent already waiting when the request comes, which is so for two minutes after a task while listening is on (Mac): a small request in the practice app, from the moment it was asked until all was done, took 1.9 s instead of 4.2 s with Codex (`gpt-6.1-terra`, low) and 1.0 s instead of 2.0 s with Claude Code. A waiting Codex takes about 120 MB of memory. Codex's faster service tier made no difference we could measure (1.7 s a turn with it, 1.4 s without) and counts 2.5 times towards the limits of the plan, so it is not used.

Time of one turn in longer tasks, when everything is connected (December 2026, this Mac, median): Codex with its model for using a computer (`gpt-6.1-terra`, low) 1.4 s, with a larger one (`gpt-6.3-astra`, low) 2.4 s; Claude Code with Haiku 2.5 s; the OpenAI API with `gpt-6-luna` 0.4 to 0.8 s.

Whole tasks: the 17 practice tasks of `crates/desktop/src/tests/practice.rs` (shopping, mail, a form, settings, a board game, in memory only, so without the time a real page needs to load), one after the other, on 27 December 2026. Each was run once per route, so differences of a second mean nothing.

| Route | Right | Time per task (mean) | Time per turn |
|---|---:|---:|---:|
| OpenAI API, `gpt-6-luna` | 17 of 17 | 2.7 s | 0.7 s |
| Claude Code, Haiku | 17 of 17 | 6.4 s | 1.7 s |
| Codex, `gpt-6.2-sol` (taken when none is chosen) | 17 of 17 | 9.9 s | 2.8 s |

Codex with `gpt-6.1-terra`, which was taken before, needed 18.2 s. Its speed changes with the hour: earlier in December it took 1.4 s a turn, that night 5 s. Asked in turn with `gpt-6.2-sol` on the same tasks, it needed 18.4 s and the other 6.0 s (5 and 6 runs).

Spoken runs used synthesized speech streamed in real time; a follow-up ("now change it to call mom") resolved "it" from the earlier request. Some runs need an extra turn when the model leaves out `done` (about 1 s more). These numbers come from the practice app, because the development terminal has no Accessibility permission. They show loop cost, not success rates on real apps.

## Next measurements

1. The same task set on real apps (Mail, Notes, Finder, a browser) on all three desktops.
2. Live voice with a real microphone and room noise (so far measured with synthesized speech).
3. An injection test set: pages and documents containing instructions, counting how many get through without a review.
