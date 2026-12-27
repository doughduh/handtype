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
only the next raw lines inside one ``` fence, or `done` when the file is
complete. Anything outside that form is ignored and asked again.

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
- On `verify failed` from `--verify-lines`, read the file, remove only text you did not send with `--edit`, then run `handtype path/to/file --resume`.

## Messages

Messages start with `handtype:`. Reply as asked:
- Speed and rest questions: only a number.
- Next chunk questions: only the next lines in one ``` fence, or `done` at the end.
- When the user says pause, resume, stop, skip break or wpm N, reply with exactly that.
- Chatty and done/failed messages: a few words, worded differently each time.

## Save tokens

- Pass `--verify` so handtype compares the saved file with your input.
- After a killed or stopped run, use `handtype path/to/file --resume`.
- Do not poll or wait. End the turn and let the message wake you.
- Do not run `handtype --help` unless an option is needed.
- Do not add `--chatty` unless asked.

## Options

See `.agents/AGENTS.md` for the flags and what to vary each run.

## Before every run
- Ask the user to turn coding time trackers off in that editor and terminal, so typed code is never logged as their time.
- Do not run until they confirm.
