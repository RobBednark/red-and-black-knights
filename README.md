# Red & Black Knights

A simulator for placing non-attacking knight-style pieces on an infinite board, inspired by [this Numberphile video](https://www.youtube.com/watch?v=UiX4CFIiegM) featuring Neil Sloane (founder of the [OEIS](https://oeis.org/)).

Multiple players take turns placing pieces using a spiral coordinate system. Each piece is placed on the first available square (in spiral order) that isn't attacked by any non-ignored player. The result is surprisingly beautiful fractal-like patterns.

## Building

Requires [Rust](https://rustup.rs/).

```bash
# Native GUI
cargo run --bin gui

# CLI (headless, outputs a PNG)
cargo run --bin cli -- --help

# WebAssembly (requires trunk: cargo install trunk)
trunk serve

# WebAssembly for deployment under a subpath (e.g. jonahsussman.net/projects/red-and-black-knights/)
trunk build --release --public-url /projects/red-and-black-knights/
# Relative to the index.html directory (".")
trunk build --release --public-url ./
```

## GUI

The GUI provides real-time visualization with pan/zoom, per-player camera follow, adjustable simulation speed, and PNG export.

## CLI

```
Usage: cli [OPTIONS]

Options:
  -t, --turns <TURNS>      Number of turns to simulate [default: 100000]
  -p, --players <PLAYERS>  Number of players [default: 2]
  -m, --move <MOVES>       Movement shape as x,y (e.g. 1,2 for chess knight)
  -o, --output <OUTPUT>    Output file path [default: output.png]
```

Examples:

```bash
# Classic 2-player chess knights, 1 million turns
cargo run --release --bin cli -- -t 1000000

# 4 players with different move shapes
cargo run --release --bin cli -- -p 4 -m 1,2 -m 2,2 -m 1,3 -m 2,3

# Alfil/elephant pieces
cargo run --release --bin cli -- -m 2,2 -o alfil.png
```

## Move Shapes

The X and Y values define the knight-style move shape:

| X, Y | Piece |
|------|-------|
| 1, 2 | Chess knight |
| 2, 2 | Alfil / elephant |
| 1, 3 | Camel |
| 2, 3 | Zebra |

## Credits

- Inspired by [Numberphile](https://www.youtube.com/watch?v=UiX4CFIiegM) (Brady Haran), featuring Neil Sloane ([OEIS](https://oeis.org/))
- Thanks to [Jonas Karlsson](https://jonka364.github.io/)
- Made with love by Jonah Sussman, 2026
