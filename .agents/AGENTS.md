# AGENTS.md

## Handtype
- Audit the code before typing: plain names, simple structure, basic constructs, no filler comments, nothing extra.
- Never make code worse on purpose.
- Typos go in comments, never in code.
- Commit only when asked, using `--commit`, one commit per finished piece of work.

## Running it
Vary the numbers each run, don't reuse the last set.

| flag | pick |
|---|---|
| `--wpm` | a range inside 30-65 |
| `--typos` | 1-4 |
| `--think` | 3-10 |
| `--save-every` | 20-90 |
| `--try CMD --try-every S` | a harmless build or syntax check, 60-240 |
| `--break-every S --break-for S` | long files only, 300-900 and 10-90 |
| `--browse URL` | only with breaks, a docs page for the language |
| `--pee`, `--eat`, `--off` | only when asked |

Other flags, use when the job needs them:
- `--edit` for a small change, `--replace` when most of the file changes, `--stream` to write in chunks
- `--thread ID`, `--chatty`, `--window TEXT`, `--trust`
- `--check CMD`, `--run CMD`, `--commit MSG`, `--estimate`, `--list`
- `--verify` every run (`--verify-lines` to stop at the first wrong line), `--resume` after a stopped or killed one
- `--ask-speed once|never|each-line|N`, `--max-breaks N`, `--skip-breaks`, `--stream-tail N`
- `--app-id TEXT` for another editor (shortcuts stay Zed's), `--seed N` to repeat a run
- several files in one run need `--stream` and empty stdin
- a `.handtype` file holds per-project defaults, one option per line

## When it's done
- Pass `--verify`. Without it, read the file back and match it against what you sent.
- Always pass `--check` with the project's build, test or syntax command.
- Only use `--commit` in a later run, after the file checks out.
- Read the result. If it fails, say so and fix it with `--edit`.

Follow every rule in this file strictly.
- Umm add thinking delays too the code section that u think would require thiking u need to add thinking delay there too
