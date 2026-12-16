//! Declarative AIEP v0.1 scene and command specification for Wuerfel.

use serde::{Deserialize, Serialize};
use wuerfel_engine::{
    ChordQuality, CounterpointKind, Key, Mode, PieceTemplate, PitchClass, StylePack, TensionCurve,
    TimeSignature, VariationKind,
};

/// Token-budgeted AIEP v0.1 schema (~420 tokens).
pub const SCHEMA: &str = r#"# Wuerfel Music Engine (AIEP v0.1)
Domain: music | Formats: mid, json

## Scene (single-shot `render`)
{
  "title": "Optional title",
  "sections": [
    {
      "name": "Section A",
      "style": "fusion|classical|bach|beethoven|chopin|mendelssohn|debussy|tchaikovsky|puccini|romantic|baroque|jazz|ambient",
      "key": "C|C#|D|Eb|E|F|F#|G|Ab|A|Bb|B",
      "mode": "major|minor|harmonic_minor|dorian|lydian|mixolydian",
      "time_sig": "4/4|3/4|6/8|2/4|5/4|7/8",
      "bpm": 108,
      "bars": 16,
      "curve": "golden_ratio|fibonacci|flat",
      "seed": 1787,
      "modulate": { "bar": 9, "target": "dominant|subdominant|relative|chromatic_mediant", "key": "G", "mode": "major" }
    }
  ],
  "ops": [ <Command>, ... ]
}

## Commands (`pipe`, `mcp`, `ai`)
- {"cmd":"compose","style":"debussy","key":"F#","mode":"lydian","time_sig":"3/4","bpm":84,"bars":16,"curve":"golden_ratio","seed":42}
- {"cmd":"add_section","style":"tchaikovsky","key":"G","mode":"major","time_sig":"3/4","bpm":132}
- {"cmd":"duplicate_section"}
- {"cmd":"select_section","index":1}
- {"cmd":"set_style","style":"puccini"}
- {"cmd":"set_key","key":"D","mode":"harmonic_minor"}
- {"cmd":"set_tempo","bpm":112}
- {"cmd":"set_time_sig","time_sig":"6/8"}
- {"cmd":"set_curve","curve":"golden_ratio|fibonacci|flat"}
- {"cmd":"set_temperature","temperature":0.35}
- {"cmd":"modulate","bar":9,"target":"dominant|subdominant|relative|chromatic_mediant"}
- {"cmd":"modulate","bar":9,"key":"Eb","mode":"major"}
- {"cmd":"add_variation","kind":"ornamented|parallel_mode|rhythmic_drive|inversion|syncopated|adagio_sparse"}
- {"cmd":"add_counterpoint","kind":"canon_octave|canon_fifth|mirror_canon|fugue_3_voice"}
- {"cmd":"set_chord","bar":5,"degree":5,"quality":"major|minor|diminished|dominant7|major7|minor7|half_dim7|sus2|sus4|add9"}
- {"cmd":"reroll","temperature":0.35}
"#;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModulateSpec {
    /// 1-based bar index where the new key begins (pivot placed at bar - 1).
    pub bar: usize,
    /// Relative target: "dominant", "subdominant", "relative", "chromatic_mediant".
    #[serde(default)]
    pub target: Option<String>,
    /// Explicit target key tonic (e.g. "G", "Eb", "F#").
    #[serde(default)]
    pub key: Option<String>,
    /// Explicit target mode (e.g. "major", "minor", "harmonic_minor").
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SectionSpec {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub time_sig: Option<String>,
    #[serde(default)]
    pub bpm: Option<u16>,
    #[serde(default)]
    pub bars: Option<usize>,
    #[serde(default)]
    pub curve: Option<String>,
    #[serde(default)]
    pub seed: Option<u64>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub modulate: Option<ModulateSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WuerfelScene {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub sections: Vec<SectionSpec>,
    #[serde(default)]
    pub ops: Vec<WuerfelCommand>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum WuerfelCommand {
    /// Replace/recompose the active section with the requested musical parameters.
    Compose {
        #[serde(default)]
        style: Option<String>,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        time_sig: Option<String>,
        #[serde(default)]
        bpm: Option<u16>,
        #[serde(default)]
        bars: Option<usize>,
        #[serde(default)]
        curve: Option<String>,
        #[serde(default)]
        seed: Option<u64>,
        #[serde(default)]
        temperature: Option<f32>,
    },
    /// Append a new contrasting section to the multi-section work and select it.
    AddSection {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        style: Option<String>,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        time_sig: Option<String>,
        #[serde(default)]
        bpm: Option<u16>,
        #[serde(default)]
        bars: Option<usize>,
        #[serde(default)]
        curve: Option<String>,
        #[serde(default)]
        seed: Option<u64>,
    },
    /// Duplicate the active section as a varied reprise (e.g. A -> A') with a fresh seed.
    DuplicateSection,
    /// Select an active section by 1-based index.
    SelectSection { index: usize },
    /// Change the composer/style pack of the active section.
    SetStyle { style: String },
    /// Change the key and/or mode of the active section.
    SetKey {
        key: String,
        #[serde(default)]
        mode: Option<String>,
    },
    /// Change the tempo (BPM) of the active section.
    SetTempo { bpm: u16 },
    /// Change the time signature (e.g. "3/4", "6/8", "5/4") of the active section.
    SetTimeSig { time_sig: String },
    /// Change the tension arc ("golden_ratio", "fibonacci", "flat").
    SetCurve { curve: String },
    /// Adjust solver randomness temperature (0.0..1.0).
    SetTemperature { temperature: f32 },
    /// Apply a pivot-chord modulation starting at 1-based `bar`.
    Modulate {
        bar: usize,
        #[serde(default)]
        target: Option<String>,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        mode: Option<String>,
    },
    /// Generate a new Theme & Variations section from the active section.
    AddVariation { kind: String },
    /// Generate a new 3-voice Canon or Fugue section from the active section's melody.
    AddCounterpoint { kind: String },
    /// Override a bar's chord (1-based `bar`, 1-based scale `degree` 1..=7, optional `quality`).
    SetChord {
        bar: usize,
        degree: u8,
        #[serde(default)]
        quality: Option<String>,
    },
    /// Roll a fresh combinatorial permutation of the active section.
    Reroll {
        #[serde(default)]
        temperature: Option<f32>,
        #[serde(default)]
        seed: Option<u64>,
    },
    /// Generate a fresh concert-piano melody using the Piano-e-Competition 10M neural model.
    GeneratePianoMelody {
        #[serde(default)]
        temperature: Option<f32>,
        #[serde(default)]
        ornament_density: Option<f32>,
        #[serde(default)]
        dynamic_phrasing: Option<bool>,
    },
}

pub fn parse_style(s: &str) -> Result<StylePack, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "maestro" | "concert_piano" | "piano" | "concert" => Ok(StylePack::Maestro),
        "fusion" | "all" | "mix" | "mashup" => Ok(StylePack::Fusion),
        "classical" | "mozart" | "haydn" => Ok(StylePack::Classical),
        "bach" | "invention" => Ok(StylePack::Bach),
        "beethoven" | "symphonic" => Ok(StylePack::Beethoven),
        "chopin" | "nocturne" => Ok(StylePack::Chopin),
        "mendelssohn" | "song" => Ok(StylePack::Mendelssohn),
        "debussy" | "impression" | "impressionist" => Ok(StylePack::Debussy),
        "tchaikovsky" | "waltz" | "ballet" | "dance" => Ok(StylePack::Tchaikovsky),
        "puccini" | "opera" | "aria" => Ok(StylePack::Puccini),
        "romantic" => Ok(StylePack::Romantic),
        "baroque" => Ok(StylePack::Baroque),
        "jazz" | "modal" => Ok(StylePack::Jazz),
        "ambient" | "drift" => Ok(StylePack::Ambient),
        other => Err(format!("unknown style '{other}'")),
    }
}

pub fn parse_pitch_class(s: &str) -> Result<PitchClass, String> {
    s.trim().parse::<PitchClass>().map_err(|e| e.to_string())
}

pub fn parse_mode(s: &str) -> Result<Mode, String> {
    match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
        "major" | "maj" | "ionian" => Ok(Mode::Major),
        "minor" | "min" | "natural_minor" | "aeolian" => Ok(Mode::NaturalMinor),
        "harmonic_minor" | "hmin" | "harmonic" => Ok(Mode::HarmonicMinor),
        "dorian" => Ok(Mode::Dorian),
        "lydian" => Ok(Mode::Lydian),
        "mixolydian" => Ok(Mode::Mixolydian),
        other => Err(format!("unknown mode '{other}'")),
    }
}

pub fn parse_time_sig(s: &str) -> Result<TimeSignature, String> {
    s.trim().parse::<TimeSignature>()
}

pub fn parse_variation_kind(s: &str) -> Result<VariationKind, String> {
    match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
        "ornamented" | "ornament" | "ornamental" | "16ths" => Ok(VariationKind::Ornamented),
        "parallel_mode" | "parallel" | "minor_major" | "maggiore_minore" => {
            Ok(VariationKind::ParallelMode)
        }
        "rhythmic_drive" | "drive" | "energetic" | "rhythmic" => Ok(VariationKind::RhythmicDrive),
        "inversion" | "inverted" | "melodic_inversion" => Ok(VariationKind::Inversion),
        "syncopated" | "syncopation" | "jazz_7ths" => Ok(VariationKind::Syncopated),
        "adagio_sparse" | "adagio" | "sparse" | "nocturne" | "slow" => {
            Ok(VariationKind::AdagioSparse)
        }
        other => Err(format!("unknown variation kind '{other}'")),
    }
}

pub fn parse_counterpoint_kind(s: &str) -> Result<CounterpointKind, String> {
    match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
        "canon_octave" | "octave_canon" | "canon_8ve" | "canon" => Ok(CounterpointKind::CanonOctave),
        "canon_fifth" | "fifth_canon" | "canon_5th" => Ok(CounterpointKind::CanonFifth),
        "mirror_canon" | "mirror" | "augmentation_canon" => Ok(CounterpointKind::MirrorCanon),
        "fugue_3_voice" | "fugue" | "3_voice_fugue" | "three_voice_fugue" => {
            Ok(CounterpointKind::Fugue3Voice)
        }
        other => Err(format!("unknown counterpoint kind '{other}'")),
    }
}

pub fn parse_chord_quality(s: &str) -> Result<ChordQuality, String> {
    match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
        "major" | "maj" => Ok(ChordQuality::Major),
        "minor" | "min" => Ok(ChordQuality::Minor),
        "diminished" | "dim" => Ok(ChordQuality::Diminished),
        "dominant7" | "dom7" | "7" => Ok(ChordQuality::Dominant7),
        "major7" | "maj7" => Ok(ChordQuality::Major7),
        "minor7" | "min7" => Ok(ChordQuality::Minor7),
        "half_dim7" | "half_diminished7" | "m7b5" => Ok(ChordQuality::HalfDiminished7),
        "sus2" => Ok(ChordQuality::Sus2),
        "sus4" => Ok(ChordQuality::Sus4),
        "add9" => Ok(ChordQuality::Add9),
        other => Err(format!("unknown chord quality '{other}'")),
    }
}

pub fn template_for_style(style: StylePack, key: Key, bars_override: Option<usize>) -> PieceTemplate {
    let mut tpl = match style {
        StylePack::Maestro => PieceTemplate::maestro_concert_16_bar(key),
        StylePack::Fusion => PieceTemplate::fusion_16_bar(key),
        StylePack::Classical => PieceTemplate::classical_8_bar(key),
        StylePack::Bach => PieceTemplate::bach_invention_12_bar(key),
        StylePack::Beethoven => PieceTemplate::beethoven_symphonic_16_bar(key),
        StylePack::Chopin => PieceTemplate::chopin_nocturne_16_bar(key),
        StylePack::Mendelssohn => PieceTemplate::mendelssohn_song_16_bar(key),
        StylePack::Debussy => PieceTemplate::debussy_impression_16_bar(key),
        StylePack::Tchaikovsky => PieceTemplate::tchaikovsky_dance_16_bar(key),
        StylePack::Puccini => PieceTemplate::puccini_aria_16_bar(key),
        StylePack::Romantic => PieceTemplate::romantic_16_bar(key),
        StylePack::Baroque => PieceTemplate::baroque_12_bar(key),
        StylePack::Jazz => PieceTemplate::jazz_12_bar(key),
        StylePack::Ambient => PieceTemplate::ambient_16_bar(key),
    };
    if let Some(target_bars) = bars_override {
        let target_bars = target_bars.clamp(4, 32);
        if target_bars < tpl.bars.len() {
            // Preserve the final cadential bar when shortening.
            let last = tpl.bars.pop().unwrap();
            tpl.bars.truncate(target_bars - 1);
            tpl.bars.push(last);
        } else if target_bars > tpl.bars.len() {
            let base = tpl.bars.clone();
            let last = tpl.bars.pop().unwrap();
            let mut idx = 0;
            while tpl.bars.len() + 1 < target_bars {
                tpl.bars.push(base[idx % base.len()].clone());
                idx += 1;
            }
            tpl.bars.push(last);
        }
    }
    tpl
}

pub fn apply_curve_name(tpl: &mut PieceTemplate, curve: &str) -> Result<(), String> {
    match curve.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
        "golden_ratio" | "golden" | "phi" => {
            tpl.curve = TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.25,
                peak: 0.92,
                end: 0.20,
            };
            Ok(())
        }
        "fibonacci" | "fibonacci_nested" | "fib" => {
            let n = tpl.bars.len();
            let phrases = if n >= 16 {
                vec![3, 5, 8]
            } else if n >= 12 {
                vec![3, 4, 5]
            } else {
                vec![2, 3, n.saturating_sub(5).max(1)]
            };
            tpl.curve = TensionCurve::FibonacciNested {
                phrase_lengths: phrases,
                global_peak: 0.94,
            };
            Ok(())
        }
        "flat" | "none" | "even" => {
            tpl.curve = TensionCurve::Custom {
                points: vec![(0.0, 0.50), (1.0, 0.50)],
            };
            Ok(())
        }
        other => Err(format!("unknown tension curve '{other}'")),
    }
}

pub fn resolve_modulation_key(
    current: Key,
    target: Option<&str>,
    key_str: Option<&str>,
    mode_str: Option<&str>,
) -> Result<Key, String> {
    if let Some(t) = target {
        return match t.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
            "dominant" | "dom" | "v" => Ok(current.dominant_key()),
            "subdominant" | "subdom" | "iv" => Ok(current.subdominant_key()),
            "relative" | "relative_minor" | "relative_major" | "rel" => Ok(current.relative_key()),
            "chromatic_mediant" | "mediant" | "bvi" => Ok(current.chromatic_mediant_key()),
            "parallel" | "parallel_minor" | "parallel_major" => {
                let m = match current.mode {
                    Mode::Major | Mode::Lydian | Mode::Mixolydian => Mode::HarmonicMinor,
                    _ => Mode::Major,
                };
                Ok(Key::new(current.tonic, m))
            }
            other => Err(format!("unknown modulation target '{other}'")),
        };
    }
    if let Some(k) = key_str {
        let tonic = parse_pitch_class(k)?;
        let mode = match mode_str {
            Some(m) => parse_mode(m)?,
            None => current.mode,
        };
        return Ok(Key::new(tonic, mode));
    }
    Ok(current.dominant_key())
}
