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
    To create or rewrite a file, do not use edit tools. Use handtype:

    handtype path/to/file <<'END'
    ...full file content...
    END

    Run `handtype --help` first and follow it.

## Options
    --wpm 70      typing speed
    --window TEXT focus and type only in the Zed window with TEXT in its title
    --list        print the open Zed window titles
    --typos 2     percent chance of a typo (then corrected); 0 disables
    HANDTYPE_ZED  Zed launcher name (e.g. zeditor on Arch)
