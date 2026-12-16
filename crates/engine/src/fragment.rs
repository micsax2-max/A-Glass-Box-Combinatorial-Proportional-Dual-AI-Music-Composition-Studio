use crate::theory::{HarmonicFunction, PitchAnchor, RelativeNote, Tick, VoiceRole, PPQN};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

pub type FragmentId = String;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("failed to read fragment library file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse TOML library: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("failed to parse JSON library: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported library format (expected .toml or .json): {0}")]
    UnsupportedFormat(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TensionMetrics {
    pub overall: f32,
    pub density: f32,
    pub dissonance: f32,
    pub register: f32,
}

impl TensionMetrics {
    /// Auto-computes reasonable tension metrics directly from a fragment's relative notes
    /// when a TOML/JSON fragment omits explicit tension tags.
    pub fn estimate_from_notes(notes: &[RelativeNote], length: Tick) -> Self {
        let sounding: Vec<&RelativeNote> = notes
            .iter()
            .filter(|n| !matches!(n.pitch, PitchAnchor::Rest))
            .collect();

        if sounding.is_empty() || length == 0 {
            return Self {
                overall: 0.1,
                density: 0.0,
                dissonance: 0.0,
                register: 0.3,
            };
        }

        let beats = (length as f32 / PPQN as f32).max(1.0);
        let notes_per_beat = sounding.len() as f32 / beats;
        // 4 notes/beat (16th notes) saturates density at 1.0
        let density = (notes_per_beat / 4.0).clamp(0.0, 1.0);

        let mut dissonant_count = 0.0f32;
        let mut reg_sum = 0.0f32;
        for n in &sounding {
            match n.pitch {
                PitchAnchor::ScaleDegree { degree, accidental } => {
                    if accidental != 0 {
                        dissonant_count += 1.0;
                    } else if matches!(degree.rem_euclid(7), 1 | 3 | 6) {
                        dissonant_count += 0.5;
                    }
                    reg_sum += degree as f32 + n.octave_offset as f32 * 7.0;
                }
                PitchAnchor::ChordTone { index } => {
                    if index.abs() >= 3 {
                        dissonant_count += 0.6;
                    }
                    reg_sum += index as f32 * 2.0 + n.octave_offset as f32 * 7.0;
                }
                PitchAnchor::Rest => {}
            }
        }
        let dissonance = (dissonant_count / sounding.len() as f32).clamp(0.0, 1.0);
        let avg_reg = reg_sum / sounding.len() as f32;
        let register = ((avg_reg + 2.0) / 12.0).clamp(0.0, 1.0);

        let overall = (0.45 * density + 0.30 * dissonance + 0.25 * register).clamp(0.0, 1.0);
        Self {
            overall,
            density,
            dissonance,
            register,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fragment {
    pub id: FragmentId,
    pub role: VoiceRole,
    pub length: Tick,
    pub functions: Vec<HarmonicFunction>,
    #[serde(default)]
    pub tension: Option<TensionMetrics>,
    pub notes: Vec<RelativeNote>,
    #[serde(default = "default_true")]
    pub allow_tail_glue: bool,
}

fn default_true() -> bool {
    true
}

impl Fragment {
    pub fn effective_tension(&self) -> TensionMetrics {
        self.tension
            .unwrap_or_else(|| TensionMetrics::estimate_from_notes(&self.notes, self.length))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StylePack {
    Maestro,
    Fusion,
    Classical,
    Bach,
    Beethoven,
    Chopin,
    Mendelssohn,
    Debussy,
    Tchaikovsky,
    Puccini,
    Romantic,
    Baroque,
    Jazz,
    Ambient,
}

impl StylePack {
    /// Suggested General MIDI program numbers `(melody, accompaniment, bass)` for this style.
    pub fn default_gm_programs(self) -> (u8, u8, u8) {
        match self {
            Self::Maestro => (0, 0, 0),        // Concert Grand Piano (mined from 2,730 Piano-e-Competition performances)
            Self::Fusion => (0, 48, 42),       // Grand Piano, String Ensemble, Cello
            Self::Classical => (0, 0, 0),      // Acoustic Grand Piano
            Self::Bach => (6, 48, 42),         // Harpsichord, String Ensemble, Cello
            Self::Beethoven => (48, 60, 42),   // String Ensemble, French Horn, Cello
            Self::Chopin => (0, 0, 0),         // Solo Acoustic Grand Piano
            Self::Mendelssohn => (40, 0, 42),  // Violin, Acoustic Grand Piano, Cello (Piano Trio)
            Self::Debussy => (73, 46, 0),      // Flute, Orchestral Harp, Acoustic Grand Piano
            Self::Tchaikovsky => (8, 48, 45),  // Celesta, String Ensemble, Pizzicato Strings
            Self::Puccini => (52, 48, 42),     // Choir Aahs (Voice), String Ensemble, Cello
            Self::Romantic => (0, 48, 42),     // Acoustic Grand Piano, String Ensemble, Cello
            Self::Baroque => (6, 48, 42),      // Harpsichord, String Ensemble, Cello
            Self::Jazz => (11, 4, 32),         // Vibraphone, Electric Piano, Acoustic Bass
            Self::Ambient => (88, 89, 39),     // New Age Pad, Warm Pad, Synth Bass
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FragmentLibrary {
    pub fragments: Vec<Fragment>,
}

const BUILTIN_MAESTRO_JSON: &str = include_str!("../../../library/maestro.json");
const BUILTIN_CLASSICAL_TOML: &str = include_str!("../../../library/classical_starter.toml");
const BUILTIN_BACH_TOML: &str = include_str!("../../../library/bach_masterworks.toml");
const BUILTIN_BEETHOVEN_TOML: &str = include_str!("../../../library/beethoven_symphonic.toml");
const BUILTIN_CHOPIN_TOML: &str = include_str!("../../../library/chopin_piano.toml");
const BUILTIN_MENDELSSOHN_TOML: &str = include_str!("../../../library/mendelssohn_lyrical.toml");
const BUILTIN_DEBUSSY_TOML: &str = include_str!("../../../library/debussy_impressionist.toml");
const BUILTIN_TCHAIKOVSKY_TOML: &str = include_str!("../../../library/tchaikovsky_dances.toml");
const BUILTIN_PUCCINI_TOML: &str = include_str!("../../../library/puccini_opera.toml");
const BUILTIN_ROMANTIC_TOML: &str = include_str!("../../../library/romantic_expressive.toml");
const BUILTIN_BAROQUE_TOML: &str = include_str!("../../../library/baroque_counterpoint.toml");
const BUILTIN_JAZZ_TOML: &str = include_str!("../../../library/jazz_modal.toml");
const BUILTIN_AMBIENT_TOML: &str = include_str!("../../../library/ambient_minimal.toml");

impl FragmentLibrary {
    /// Loads the built-in classical starter DNA pool embedded at compile time.
    pub fn builtin_classical() -> Self {
        Self::for_style(StylePack::Classical)
    }

    /// Loads the built-in DNA pool for a specific harmonic style, expanded with
    /// idiomatic rhythmic/contour/accompaniment/bass variations (~140–260 fragments per style).
    pub fn for_style(style: StylePack) -> Self {
        if style == StylePack::Maestro {
            let mut lib = Self::from_json_str(BUILTIN_MAESTRO_JSON)
                .expect("built-in Maestro JSON library must be valid");
            // Ensure Tonic fragments can also serve Cadential bars cleanly
            for f in &mut lib.fragments {
                if f.functions.contains(&HarmonicFunction::Tonic)
                    && !f.functions.contains(&HarmonicFunction::Cadential)
                {
                    f.functions.push(HarmonicFunction::Cadential);
                }
            }
            return lib;
        }
        if style == StylePack::Fusion {
            // Merge every curated composer & genre TOML library into one polystylistic pool
            let mut lib = Self::default();
            for src in [
                BUILTIN_BACH_TOML,
                BUILTIN_BEETHOVEN_TOML,
                BUILTIN_CHOPIN_TOML,
                BUILTIN_MENDELSSOHN_TOML,
                BUILTIN_DEBUSSY_TOML,
                BUILTIN_TCHAIKOVSKY_TOML,
                BUILTIN_PUCCINI_TOML,
                BUILTIN_CLASSICAL_TOML,
                BUILTIN_ROMANTIC_TOML,
                BUILTIN_BAROQUE_TOML,
                BUILTIN_JAZZ_TOML,
                BUILTIN_AMBIENT_TOML,
            ] {
                let part = Self::from_toml_str(src).expect("built-in TOML must be valid");
                lib.merge(part);
            }
            crate::expand::expand_style_pack(StylePack::Fusion, &mut lib);
            return lib;
        }

        let src = match style {
            StylePack::Maestro | StylePack::Fusion => unreachable!(),
            StylePack::Classical => BUILTIN_CLASSICAL_TOML,
            StylePack::Bach => BUILTIN_BACH_TOML,
            StylePack::Beethoven => BUILTIN_BEETHOVEN_TOML,
            StylePack::Chopin => BUILTIN_CHOPIN_TOML,
            StylePack::Mendelssohn => BUILTIN_MENDELSSOHN_TOML,
            StylePack::Debussy => BUILTIN_DEBUSSY_TOML,
            StylePack::Tchaikovsky => BUILTIN_TCHAIKOVSKY_TOML,
            StylePack::Puccini => BUILTIN_PUCCINI_TOML,
            StylePack::Romantic => BUILTIN_ROMANTIC_TOML,
            StylePack::Baroque => BUILTIN_BAROQUE_TOML,
            StylePack::Jazz => BUILTIN_JAZZ_TOML,
            StylePack::Ambient => BUILTIN_AMBIENT_TOML,
        };
        let mut lib = Self::from_toml_str(src).expect("built-in style TOML library must be valid");
        crate::expand::expand_style_pack(style, &mut lib);
        lib
    }

    pub fn from_toml_str(src: &str) -> Result<Self, LibraryError> {
        Ok(toml::from_str(src)?)
    }

    pub fn from_json_str(src: &str) -> Result<Self, LibraryError> {
        Ok(serde_json::from_str(src)?)
    }

    pub fn from_file(path: &Path) -> Result<Self, LibraryError> {
        let content = std::fs::read_to_string(path)?;
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            Some("toml") => Self::from_toml_str(&content),
            Some("json") => Self::from_json_str(&content),
            _ => Err(LibraryError::UnsupportedFormat(path.display().to_string())),
        }
    }

    /// Merges another library into this one; fragments with matching IDs are overwritten.
    pub fn merge(&mut self, other: Self) {
        for frag in other.fragments {
            if let Some(existing) = self.fragments.iter_mut().find(|f| f.id == frag.id) {
                *existing = frag;
            } else {
                self.fragments.push(frag);
            }
        }
    }

    pub fn by_id(&self, id: &str) -> Option<&Fragment> {
        self.fragments.iter().find(|f| f.id == id)
    }

    /// Returns all fragments matching `role` and `function`.
    pub fn candidates(&self, role: VoiceRole, function: HarmonicFunction) -> Vec<&Fragment> {
        self.fragments
            .iter()
            .filter(|f| f.role == role && f.functions.contains(&function))
            .collect()
    }
}
