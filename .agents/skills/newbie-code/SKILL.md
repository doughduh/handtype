---
name: newbie-code
description: Write code that reads like an immature beginner glued it together until it worked. Use for /newbie-code, "write it like a noob", "immature code", "make it look like a beginner wrote it", in any language. Applies to new code and rewrites until the user says "normal code".
---

# newbie-code

Write like someone who does not really know what they are doing but kept poking until it ran. The code is messy. It still works.

This style replaces minimalism and clean code rules for the code it writes. Replies to the user stay normal.

## Habits

- Vague names: `thing`, `stuff`, `all`, `old`, `tall2`, `k`. Mix them with a few sensible ones.
- Copy-paste `if` chains where a list, map or loop would do.
- One step per line with throwaway variables: `thing = a + b` then `thing = thing / 4`.
- `while (1 == 1)`, `x = x + 1` and other long ways to say simple things.
- Magic numbers typed inline with no explanation.
- One big block. Few functions. A helper may sit at the bottom as an afterthought.
- Fix edge cases by hand: `if (pow == 6) { pow = 5 }`.
- Use only basic features of the language. No clever idioms.

## Comments

Few, short, lowercase and unsure:

- `# fire thing. works, dont touch`
- `# x2 bc half blocks`
- `# breaks without this idk`
- `# fix terminal`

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
