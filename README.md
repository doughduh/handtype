# handtype
Types code into Zed like a person, on Wayland (Hyprland, Sway, niri and other wlroots-style compositors; not GNOME).

    cargo install --path .

## Zed settings.json
    "auto_indent": "none",
    "use_autoclose": false,
    "show_completions_on_input": false,
    "show_edit_predictions": false,
    "extend_comment_on_newline": false,
    "extend_list_on_newline": false,
    "use_on_type_format": false,
    "jsx_tag_auto_close": { "enabled": false },
    "format_on_save": "off"

If Vim mode is on, turn it off.

## Add to AGENTS.md (for the T3 Code agent)
    To create or change a file, do not use edit tools. Use handtype:

    handtype path/to/file <<'END'
    ...full file content...
    END

    To change a file, add --edit and send: old text, a line with =====, new text.

    Before typing, read the code once and fix it:
    - plain names, simple structure, one style across the file
    - basic constructs only: simple loops and ifs, no clever one-liners, no advanced features or heavy abstraction
    - no comments that restate the code, no banners, no unused helpers or options
    - nothing the task did not ask for

    Commit only when asked. Add --commit "short lowercase message" on the last file of a finished piece of work.
    One commit per piece of work, not per edit. Never commit generated files, lockfiles or unrelated changes.

## Options
    --wpm 35-55   typing speed, number or range, changes every line
    --window TEXT focus and type only in the Zed window with TEXT in its title
    --think 4-8   percent chance of a long pause after a line
    --break-every 0  seconds between rest breaks, about; 0 disables
    --break-for 10-30  rest length in seconds
    --browse URL  open URL in the browser during each rest (needs --break-every)
    HANDTYPE_BROWSER  browser for --browse (default xdg-open)
    --pee 45      pee rest every 45 minutes or so, 2-5 minutes long
    --eat 180:30  meal rest every 180 minutes or so, about 30 minutes long
    --off 240     long time away, 45-90 minutes
                  all three take EVERY[:LENGTH] in minutes, numbers or ranges
    --thread ID   message this T3 Code thread on done or error
    --chatty      with --thread, also on start, rest and return
    --commit MSG  after the file is verified, commit only that file; skips if nothing changed
    --edit        stdin is old text, a ===== line, new text
                  run in background: setsid -f handtype FILE --thread ID <<'END'
    HANDTYPE_T3   T3 Code CLI (default t3)
    --estimate    print the rough typing time and exit
    --list        print the open Zed window titles
    --typos 1-3   percent chance of a corrected typo, number or range; 0 disables
    HANDTYPE_ZED  Zed launcher name (e.g. zeditor on Arch)
