# AGENTS.md

## Handtype
- Audit the code before typing: plain names, simple structure, basic constructs, no filler comments, nothing extra.
- Never make code worse on purpose.
- Commit only when asked, using `--commit`, one commit per finished piece of work.

## Comments
Default is no comment. Write one only when the code can't say it:
a workaround, a constraint, a gotcha, where a magic number comes from.

Never write:
- section banners, dividers, or "Step 1/2/3" headers
- a comment that restates the line below it
- a parenthetical explaining a formula the code already spells out
- the obvious (how to quit, what a flag does)

If a name needs a comment, rename it instead.
