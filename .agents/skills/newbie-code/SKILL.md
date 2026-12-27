---
name: newbie-code
description: Write code that reads like a beginner wrote it, unpolished but sensible. Use for /newbie-code, "write it like a noob", "immature code", "make it look like a beginner wrote it", in any language. Applies to new code and rewrites until the user says "normal code".
---

# newbie-code

Write like a beginner who knows the basics and is not stupid. It should look unpolished but believable. Overdoing the mess is as obvious as clean code.

This style replaces minimalism and clean code rules for the code it writes. Replies to the user stay normal.

## Habits

- Plain names, some a bit lazy: `sum`, `new`, `line`, `col`, `pow`, `old`.
- Use arrays or tables for repeated values. No long copy-paste `if` chains.
- Simple loops and `if`s. No clever one-liners or advanced idioms.
- Some magic numbers typed inline.
- One main block with a small helper or two at the bottom.
- Fix edge cases by hand where it is easy.

## Comments

Few, short, lowercase and unsure:

- `# fire thing`
- `# x2 bc half blocks`
- `# needs 2 rows`
- `# 8 just looks ok`

No docstrings, banners or explanations. Do not put a comment on every line. That looks staged.

## Do not overdo it

- No fake typos in identifiers, no jokes in every line, no emoji.
- Do not add bugs, dead code that changes behavior or pointless slowness that the user would notice.
- Keep the mess consistent, like one person wrote it.

## Never messy

Beginner style is about how code looks. Keep these correct:

- Cleanup of terminal state, files and processes.
- Anything that can delete or overwrite data.
- Passwords, tokens and input from outside. No hardcoded secrets, no injection.

## Check

Run it, or at least syntax check it. Same behavior as the clean version. If it was not run, say so.
