<p align="center">
  <img src="android/icon_master_512.png" alt="Wuerfel — Inspired by Mozart" width="140" />
</p>

<h1 align="center">Wuerfel</h1>

<p align="center">
  <strong>A Glass-Box Combinatorial, Proportional &amp; Dual-AI Music Composition Studio in Pure Rust</strong><br/>
  Inspired by Wolfgang Amadeus Mozart's <em>Musikalisches Würfelspiel</em> (1787)
</p>

---

## What is Wuerfel?

Most AI music tools are black boxes that hand you a flat audio file you cannot edit. **Wuerfel** is a **glass-box symbolic composer**: every note, chord, modulation, ornament, and tension arc is transparent, editable in a Hookpad-style piano roll, playable live through real **`.sf2` SoundFonts** (3 independent voice slots), and exportable as multi-track **Standard MIDI (`.mid`)** for any DAW.

### Highlights
- **14 Built-in Composer & Style DNA Libraries**: `Maestro` (mined from 2,730 Piano-e-Competition Disklavier performances), `Fusion` (all-styles mix), `Bach`, `Beethoven`, `Chopin`, `Mendelssohn`, `Debussy`, `Tchaikovsky`, `Puccini`, `Classical`, `Romantic`, `Baroque`, `Jazz`, and `Ambient`.
- **Golden Ratio ($\Phi = 61.8\%$) & Fibonacci Tension Arcs**: Layered stochastic beam search (`Bass → Melody → Accompaniment`) with voice-crossing and parallel-5th/8ve avoidance, pivot-chord modulations, 6 Theme & Variations transforms, and 3-voice Canons & Fugues.
- **Two Local, Zero-Cloud 10M Neural Models (`micro-ai`, ~10 MB Int8 Q8 each)**:
  1. **Command AI (`wuerfel_10m_q8.mai`)** — Translates natural-language moods and `;`-chained instructions into Wuerfel AIEP JSON in ~50 ms.
  2. **Piano Melody AI (`wuerfel_piano_10m_q8.mai`)** — Trained on 2,730 real Piano-e-Competition performances; generates singing, stepwise legato melodies locked to the active chord progression, accompaniment register, and Golden Ratio curve — complete with **grace notes, turns, inverted turns, trills, triplets, quintuplets, dotted-staccato, ties, accents, arpeggios, tremolos, and glissandos**.
- **3-Voice `.sf2` SoundFont Studio**: Import **1 General MIDI `.sf2`** across all three voices *or* **3 separate `.sf2` files** independently for **Melody**, **Accompaniment**, and **Bass** (with per-voice preset pickers, volume faders, stereo reverb/chorus, and live Sustain Pedal CC64).
- **Expression Controls**: Dial **Ornaments (`0–100%`)**, **Dynamics (`Cresc/Dim`)**, **Sustain Pedal (`CC64`)**, and **Rubato (`0–100%`)** for human MIDI playback and DAW export.
- **AIEP v0.1 + MCP Server (`wuerfel-ai`)**: Native CLI (`info`, `schema`, `render`, `pipe`, `mcp`, `ai`) so external AI agents can compose directly with Wuerfel.
- **Cross-Platform**: Native macOS, Linux, and Windows desktop app (`egui`/`eframe`), plus an offline WebAssembly Android tablet APK.

---

## Quick Start & Installation

### Prerequisites
- **Rust** (stable toolchain, 1.80+): install via [rustup.rs](https://rustup.rs)
- **Audio backend**:
  - **macOS**: CoreAudio (built-in, no extra packages)
  - **Windows**: WASAPI (built-in, no extra packages)
  - **Linux**: install ALSA dev headers (`sudo apt install libasound2-dev pkg-config` on Debian/Ubuntu)

### 1. Clone & Build
```bash
git clone https://github.com/<your-username>/wuerfel.git
cd wuerfel
cargo build --release -p wuerfel-ui -p wuerfel-aiep -p wuerfel-cli
```

### 2. Add a High-Quality SoundFont (`.sf2`) — *Highly Recommended!*
Wuerfel includes a zero-config built-in synth so it makes sound immediately, **but loading a `.sf2` SoundFont transforms it into a concert-grade instrument.**

Great free `.sf2` SoundFonts to drop into `./soundfonts/`:
- **[GeneralUser GS](https://schristiancollins.com/generaluser.php)** (~30 MB) — balanced, musical General MIDI bank (great default for all 14 styles!)
- **[FluidR3_GM](https://musical-artifacts.com/artifacts/738)** (~140 MB) — classic rich orchestral & piano GM bank
- **[Salamander Grand Piano SF2](https://musical-artifacts.com/artifacts/1234)** — lush concert grand piano for the Melody slot

**Two ways to load SoundFonts in Wuerfel:**
1. **Auto-load on startup**: Create a `soundfonts/` folder in the repo root and drop any `.sf2` file inside — Wuerfel loads it automatically on launch!
2. **In-App 3-Voice SF2 Mixer**: Click **`Load SF2...`** in the top AI bar to:
   - Click **`Load 1 GM .sf2 (All 3)...`** to load one GM bank across Melody, Accompaniment, and Bass (and pick any 3 instruments from the preset dropdowns), **or**
   - Click **`Import .sf2...`** separately on **Melody**, **Accomp**, and **Bass** to combine 3 completely different SoundFont files (e.g., Grand Piano + String Ensemble + Solo Cello).

### 3. Launch the Desktop Studio
```bash
cargo run --release -p wuerfel-ui --bin wuerfel-ui
```

---

## How the Two AIs Work Together

1. **Step 1 — Command AI (`1. Command AI` Prompt Bar)**
   Describe a mood, composer, key, meter, or chain commands with `;` and press **Enter**:
   - `"something dreamy and floating"`
   - `"write a 16-bar Chopin nocturne in E minor 6/8 at 72 bpm; modulate to dominant at bar 9; add an ornamented variation"`
   - `"switch to Maestro concert piano"`
   - `"add a 3-voice fugue"`
2. **Step 2 — Piano Melody AI (`2. AI Piano Melody` button)**
   Generates a fresh, singing concert-piano melody locked to the chords, key, accompaniment ceiling, and Golden Ratio arc you set in Step 1. Use the **Ornaments** slider (`0.00` = pure legato, `0.45` = balanced classical, `1.00` = virtuoso) to taste.
3. **Step 3 — Play, Edit & Export**
   - Press **`Space`** to play/stop, **`R`** to roll fresh accompaniment/bass permutations.
   - Edit individual notes or chords in the **Hookpad Piano Roll**.
   - Click **`Save .mid...`** or **`Save Full Work .mid...`** to export Format-1 MIDI with **Dynamics**, **Sustain Pedal (CC64)**, and **Rubato** straight into Logic, Ableton, Reaper, Cubase, or MuseScore.
   - Click **`Help / How-To`** anytime inside the app for interactive 1-click prompt examples.

---

## CLI, AIEP v0.1 & MCP Server (`wuerfel-ai`)

Compose from the terminal with natural language:
```bash
cargo run --release -p wuerfel-aiep --bin wuerfel-ai -- ai \
  "compose a 16-bar Debussy impression in F# lydian 3/4 at 84 bpm; modulate to dominant at bar 9; add an ornamented variation" \
  -o debussy_piece.mid
```

Or connect Wuerfel as an **MCP server** to any AI coding/creative agent:
```json
{
  "mcpServers": {
    "wuerfel": {
      "command": "/path/to/wuerfel/target/release/wuerfel-ai",
      "args": ["mcp"]
    }
  }
}
```

---

## Workspace Architecture

| Crate | Purpose |
|---|---|
| `crates/engine` | Pure-Rust music theory, 14 style DNA libraries (`library/*.toml`, `library/maestro.json`), Golden Ratio / Fibonacci solver, variations, and 3-voice canon/fugue engine |
| `crates/output` | Multi-section Format-1 MIDI exporter (with Sustain Pedal CC64 & Rubato tempo breathing) + `rustysynth` CLI playback |
| `crates/aiep` | AIEP v0.1 engine (`wuerfel-ai`), MCP server, MIDI corpus miner, Command AI compiler, and 10M Neural Piano Melody generator |
| `crates/ui` | Cross-platform `egui`/`eframe` studio with Hookpad editor, 3-voice `.sf2` SoundFont mixer, AI Prompt Bar, and interactive Help Guide |
| `crates/cli` | Standalone headless CLI (`wuerfel`) with TOML template & SoundFont playback support |

---

## Running Tests
```bash
cargo test --workspace
```

## License
MIT — see [Cargo.toml](Cargo.toml).
