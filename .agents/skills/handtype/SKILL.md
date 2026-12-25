---
name: handtype
description: Write or rewrite files by typing them into Zed with handtype. Use for every file create or rewrite.
---

# handtype

Do not use edit tools to create or rewrite files.

## Type a file

1. Get your thread id once: `t3 thread list`. Reuse it.
2. Run in the background with `--stream`, then end your turn:

       setsid -f handtype path/to/file --stream --thread ID <<'END'
       END

handtype asks for the next chunk when typed text runs out: reply with
only the next raw lines (including newlines, no code fence), or `done`
when the file is complete.

## Change a file

       setsid -f handtype path/to/file --edit --thread ID <<'END'
       exact old lines
       =====
       new lines
       END

Old text must match once. Keep it as short as that allows.
Use `--replace` with the whole file only when most of it changes.

## Rules

- Quote the marker (`'END'`) and pick one that is not a line in the content.
- One file at a time. Start the next only after `done`.
- Do not touch Zed or the file while typing runs.
- On `failed`, report the error and stop. A failed `--check` is the exception: fix it with `--edit`.

## Messages

Messages start with `handtype:`. Reply as asked:
- Speed and rest questions: only a number.
- Next chunk questions: only the next raw lines, or `done` at the end.
- Chatty and done/failed messages: a few words, worded differently each time.

## Save tokens

- handtype does not compare the saved file with your input: after `done`, check it yourself.
- Do not poll or wait. End the turn and let the message wake you.
- Do not run `handtype --help` unless an option is needed.
- Do not add `--chatty` unless asked.

## Options

See `.agents/AGENTS.md` for the flags and what to vary each run.

## Before every run
- Ask the user to turn WakaTime/Hackatime off in that Zed and terminal, so typed code is never logged as their time.
- Do not run until they confirm. `sync_ai_disabled` does not count, it only stops AI detection.
