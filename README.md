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

## Glossary

Key terms used throughout this project:

| Term | Definition |
|------|------------|
| **Attack** | The set of squares a placed piece controls, based on its move pattern. |
| **Board** | The infinite 2D grid on which pieces are placed. |
| **First available square** | The nearest square (in spiral order) on which a piece can legally be placed — not attacked by any non-ignored opponent. |
| **Fractal patterns** | The self-similar visual patterns that emerge naturally from the non-attacking placement algorithm. |
| **Ignore threats** | Treating a specific opponent's attacks as non-blocking when placing pieces; configured via the threat matrix. |
| **Move / Move pattern** | The set of relative offsets defining which squares a piece attacks; specified as `dx,dy` (e.g., `1,2`) or a compound expression (see [Move Shapes](#move-shapes)). |
| **Non-attacking** | The core placement rule: a piece may only be placed on a square not attacked by any non-ignored opponent. |
| **Piece** | A single unit placed on the board; belongs to one player and attacks squares according to that player's move pattern. |
| **Player** | A competing color/team; each player has a unique move pattern and places one piece per turn. |
| **Spiral** | The center-outward traversal order used to determine placement priority when finding the first available square. |
| **Threat** | An attack from a specific opponent player; can be ignored via the threat matrix. |
| **Threat matrix** | A grid (in the GUI) that controls which players' threats each player ignores. See also: ignore threats. |
| **Turn** | One round in which each player places one piece. |

## Credits

- Inspired by [Numberphile](https://www.youtube.com/watch?v=UiX4CFIiegM) (Brady Haran), featuring Neil Sloane ([OEIS](https://oeis.org/))
- Thanks to [Jonas Karlsson](https://jonka364.github.io/)
- Made with love by Jonah Sussman, 2026
