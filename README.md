# snake

[![CI](https://github.com/jvzantvoort/snake/actions/workflows/ci.yml/badge.svg)](https://github.com/jvzantvoort/snake/actions/workflows/ci.yml)

A classic Snake game for the terminal, written in Rust.

> **Note:** I did not write a single line of this code. The entire project
> (game, tests, GitHub workflows and this README) was written by
> [Claude Code](https://claude.com/claude-code), Anthropic's AI coding agent,
> based on my prompts.

## Features

- Board fills the whole terminal and adapts when the window is resized
- Speed increases as your score goes up
- High score is saved between runs
- Buffered input, so quick turns aren't lost
- Works on Linux, macOS and Windows (via [crossterm](https://crates.io/crates/crossterm))

## Running

```sh
cargo run --release
```

Or download a prebuilt binary from the
[releases page](https://github.com/jvzantvoort/snake/releases).

The terminal must be at least 22×12 characters.

## Controls

| Key                        | Action               |
| -------------------------- | -------------------- |
| Arrow keys, WASD, `h/j/k/l` | Move                |
| `p` / Space                | Pause / resume       |
| `r`                        | Restart after losing |
| `q` / Esc / Ctrl-C         | Quit                 |

## High score

The best score is saved to a `snake/highscore` file in your data directory:

| OS      | Location                                                 |
| ------- | -------------------------------------------------------- |
| Linux   | `$XDG_DATA_HOME/snake/highscore` (`~/.local/share/...`)  |
| macOS   | `~/Library/Application Support/snake/highscore`          |
| Windows | `%APPDATA%\snake\highscore`                               |

Set `SNAKE_HIGHSCORE_FILE` to use a different file. Delete the file to reset
the high score.

## Releasing

Push a tag starting with `v` (for example `v0.1.0`) and the release workflow
builds binaries for Linux, macOS (Intel and Apple Silicon) and Windows and
attaches them to a GitHub release.
