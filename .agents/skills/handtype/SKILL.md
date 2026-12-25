---
name: handtype
description: Write or rewrite files by typing them into Zed with handtype. Use for every file create or rewrite.
---

# handtype

Do not use edit tools to create or rewrite files.

## Type a file

1. Get your thread id: `t3 thread list`.
2. Run in the background, then end your turn:

       setsid -f handtype path/to/file --thread ID <<'END'
       ...full file content...
       END

Add `--replace` if the file is not empty.

## Rules

- Send the whole file, never a diff or a part.
- Quote the marker (`'END'`) and pick one that is not a line in the content.
- One file at a time. Start the next only after `done`.
- Do not touch Zed or the file while typing runs.
- On `failed`, report the error and stop. Do not retry.

## Messages

Messages start with `handtype:` (typing, rest, back, done, failed).
Reply in one short line, worded differently each time.

## Options

Speed, rests and browser flags: `handtype --help`. Use only the ones the user asks for.
