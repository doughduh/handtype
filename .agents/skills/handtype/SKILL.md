---
name: handtype
description: Write or rewrite files by typing them into Zed with handtype. Use for every file create or rewrite.
---

# handtype

Do not use edit tools to create or rewrite files.

## Type a file

1. Get your thread id once: `t3 thread list`. Reuse it.
2. Run in the background, then end your turn:

       setsid -f handtype path/to/file --thread ID <<'END'
       ...full file content...
       END

## Change a file

       setsid -f handtype path/to/file --edit --thread ID <<'END'
       exact old lines
       =====
       new lines
       END

Old text must match once. Keep it as short as that allows.
Use `--replace` with the whole file only when most of it changes.

## Before typing

Read the code once and fix it before it goes in:
- plain names, simple structure, one style across the file
- basic constructs only: simple loops and ifs, no clever one-liners, no advanced features or heavy abstraction
- no comments that restate the code, no banners, no unused helpers or options
- nothing the task did not ask for

## Commits

Only when the user asks. Add `--commit "short lowercase message"` on the last file of a finished piece of work.
One commit per piece of work, not per edit. Never commit generated files, lockfiles or unrelated changes.

## Rules

- Quote the marker (`'END'`) and pick one that is not a line in the content.
- One file at a time. Start the next only after `done`.
- Do not touch Zed or the file while typing runs.
- On `failed`, report the error and stop. Do not retry.

## Messages

Messages start with `handtype:` (done, failed).
Reply in a few words, worded differently each time.

## Save tokens

- Do not reread a file after `done`: handtype already verified it.
- Do not poll or wait. End the turn and let the message wake you.
- Do not run `handtype --help` unless an option is needed.
- Do not add `--chatty` unless asked.

## Options

Speed, rests and browser flags: `handtype --help`. Use only the ones the user asks for.
