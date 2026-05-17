# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Simulator for placing non-attacking knight-style pieces on an infinite board, creating fractal patterns. Inspired by Neil Sloane's Numberphile video. Produces PNG visualizations.

## Commands

### Rust (primary implementation)

```bash
# Run native GUI
cargo run --bin gui

# Run CLI (outputs PNG), see all options
cargo run --bin cli -- --help

# Run CLI examples
cargo run --release --bin cli -- -t 1000000              # 2-player, 1M turns
cargo run --release --bin cli -- -p 4 -m 1,2 -m 2,2 -m 1,3 -m 2,3  # 4 players with different moves
cargo run --release --bin cli -- -m 2,2 -o alfil.png    # Alfil pieces

# Run tests
cargo test

# WebAssembly (requires trunk: cargo install trunk)
trunk serve
trunk build --release --public-url /projects/red-and-black-knights/
```

### Python (prototype)
```bash
python python/main.py  # Requires Python 3.12+, PyQt5, matplotlib
```

## Architecture

### Core: `src/simulation.rs`
- **Spiral coordinate system**: `coord_to_index()` / `index_to_coord()` convert between Cartesian (x,y) and spiral traversal order (center outward). This is how "first available square" is computed.
- **Board**: sparse `Vec<u64>` bitset tracks which players attack each cell. Each player has a bitmask ID (bit N for player N).
- **Player**: holds move patterns and a cursor into the spiral. `place_next_piece()` advances the spiral cursor until it finds a cell not attacked by non-ignored players, then marks it placed and marks all attacked cells.
- `knight_style_movement()`: expands a single `(dx, dy)` into all 8 symmetric variants.
- `oklch_to_rgb()`: perceptual color space → RGB for visually distinct player colors.

### CLI: `src/cli.rs`
- Uses `clap` for argument parsing. Key flags: `-t` (turns), `-p` (players), `-m dx,dy` (move shape per player), `-o` (output file).
- Renders PNG via the `image` crate with a progress bar (`indicatif`).

### GUI: `src/gui.rs`
- Uses `egui`/`eframe`. Compiles to both native desktop and WebAssembly (via `wasm-bindgen`).
- Features: real-time pan/zoom visualization, per-player camera follow, configurable TPS, PNG export, threat ignore matrix.

### Python prototype: `python/main.py`
- Mirrors Rust logic (same spiral, movement, color algorithms). Uses PyQt5 for UI. Slower but useful for rapid algorithm experimentation.

## Move Shapes
| Name | dx,dy | Notes |
|------|-------|-------|
| Knight (default) | 1,2 | Chess knight |
| Alfil | 2,2 | Diagonal jumper |
| Camel | 1,3 | |
| Zebra | 2,3 | |
