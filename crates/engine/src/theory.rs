use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

/// Pulses Per Quarter Note. 480 divides evenly by 2, 3, 4, 5, 6, 8, 12, 16, 24, 32.
pub const PPQN: u32 = 480;
pub type Tick = u32;

#[derive(Debug, Error)]
pub enum TheoryError {
    #[error("unknown pitch class: {0}")]
    InvalidPitchClass(String),
    #[error("unknown mode: {0}")]
    InvalidMode(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PitchClass {
    C = 0,
    Cs = 1,
    D = 2,
    Ds = 3,
    E = 4,
    F = 5,
    Fs = 6,
    G = 7,
    Gs = 8,
    A = 9,
    As = 10,
    B = 11,
}

impl PitchClass {
    pub fn semitone(self) -> i32 {
        self as i32
    }

    pub fn from_semitone(s: i32) -> Self {
        match s.rem_euclid(12) {
            0 => Self::C,
            1 => Self::Cs,
            2 => Self::D,
            3 => Self::Ds,
            4 => Self::E,
            5 => Self::F,
            6 => Self::Fs,
            7 => Self::G,
            8 => Self::Gs,
            9 => Self::A,
            10 => Self::As,
            _ => Self::B,
        }
    }
}

impl fmt::Display for PitchClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::C => "C",
            Self::Cs => "C#",
            Self::D => "D",
            Self::Ds => "D#",
            Self::E => "E",
            Self::F => "F",
            Self::Fs => "F#",
            Self::G => "G",
            Self::Gs => "G#",
            Self::A => "A",
            Self::As => "A#",
            Self::B => "B",
        };
        write!(f, "{name}")
    }
}

impl FromStr for PitchClass {
    type Err = TheoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "c" => Ok(Self::C),
            "c#" | "cs" | "db" => Ok(Self::Cs),
            "d" => Ok(Self::D),
            "d#" | "ds" | "eb" => Ok(Self::Ds),
            "e" => Ok(Self::E),
            "f" => Ok(Self::F),
            "f#" | "fs" | "gb" => Ok(Self::Fs),
            "g" => Ok(Self::G),
            "g#" | "gs" | "ab" => Ok(Self::Gs),
            "a" => Ok(Self::A),
            "a#" | "as" | "bb" => Ok(Self::As),
            "b" => Ok(Self::B),
            _ => Err(TheoryError::InvalidPitchClass(s.to_string())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    Major,
    NaturalMinor,
    HarmonicMinor,
    Dorian,
    Lydian,
    Mixolydian,
}

impl Mode {
    pub fn intervals(self) -> &'static [i32; 7] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::NaturalMinor => &[0, 2, 3, 5, 7, 8, 10],
            Self::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Lydian => &[0, 2, 4, 6, 7, 9, 11],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
        }
    }
}

impl FromStr for Mode {
    type Err = TheoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "major" | "maj" | "ionian" => Ok(Self::Major),
            "minor" | "min" | "natural_minor" | "aeolian" => Ok(Self::NaturalMinor),
            "harmonic_minor" | "hmin" => Ok(Self::HarmonicMinor),
            "dorian" => Ok(Self::Dorian),
            "lydian" => Ok(Self::Lydian),
            "mixolydian" => Ok(Self::Mixolydian),
            _ => Err(TheoryError::InvalidMode(s.to_string())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key {
    pub tonic: PitchClass,
    pub mode: Mode,
}

impl Key {
    pub fn new(tonic: PitchClass, mode: Mode) -> Self {
        Self { tonic, mode }
    }

    /// Converts a 0-indexed diatonic scale degree (can be negative or >= 7) plus chromatic accidental
    /// into a semitone offset relative to the key's tonic.
    pub fn scale_degree_to_semitones(&self, degree: i8, accidental: i8) -> i32 {
        let d = degree as i32;
        let octaves = d.div_euclid(7);
        let step = d.rem_euclid(7) as usize;
        octaves * 12 + self.mode.intervals()[step] + accidental as i32
    }

    /// Returns true if a concrete MIDI note belongs to this key's diatonic scale.
    pub fn is_in_scale(&self, midi: u8) -> bool {
        let rel = (midi as i32 - self.tonic.semitone()).rem_euclid(12);
        self.mode.intervals().contains(&rel)
    }

    /// Finds a diatonic passing tone strictly between `from` and `to` when they are 3 or 4 semitones apart.
    pub fn diatonic_passing_tone(&self, from: u8, to: u8) -> Option<u8> {
        let diff = to as i32 - from as i32;
        let abs_diff = diff.abs();
        if abs_diff != 3 && abs_diff != 4 {
            return None;
        }
        let step = diff.signum();
        // Prefer the diatonic pitch strictly between `from` and `to` (closest to midpoint).
        let mut candidates = Vec::new();
        let mut p = from as i32 + step;
        while p != to as i32 {
            if (0..=127).contains(&p) && self.is_in_scale(p as u8) {
                candidates.push(p as u8);
            }
            p += step;
        }
        if candidates.is_empty() {
            return None;
        }
        let mid = (from as f32 + to as f32) * 0.5;
        candidates.into_iter().min_by(|a, b| {
            let da = (*a as f32 - mid).abs();
            let db = (*b as f32 - mid).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// Returns the diatonic triad `(root_degree, ChordQuality)` for a 0-indexed scale degree in this key.
    pub fn diatonic_triad(&self, degree: u8) -> Chord {
        let d = degree % 7;
        let q = match self.mode {
            Mode::Major => match d {
                0 | 3 | 4 => ChordQuality::Major,
                1 | 2 | 5 => ChordQuality::Minor,
                _ => ChordQuality::Diminished,
            },
            Mode::NaturalMinor | Mode::HarmonicMinor => match d {
                0 | 3 => ChordQuality::Minor,
                2 | 5 => ChordQuality::Major,
                4 => ChordQuality::Major,
                1 => ChordQuality::Diminished,
                _ => ChordQuality::Major,
            },
            Mode::Dorian => match d {
                0 | 1 | 4 => ChordQuality::Minor,
                2 | 3 | 6 => ChordQuality::Major,
                _ => ChordQuality::Diminished,
            },
            Mode::Lydian => match d {
                0 | 1 | 4 => ChordQuality::Major,
                2 | 5 | 6 => ChordQuality::Minor,
                _ => ChordQuality::Diminished,
            },
            Mode::Mixolydian => match d {
                0 | 3 | 6 => ChordQuality::Major,
                1 | 4 | 5 => ChordQuality::Minor,
                _ => ChordQuality::Diminished,
            },
        };
        Chord::new(d, q)
    }

    /// Returns the relative Minor (from Major/Lydian/Mixolydian) or relative Major (from Minor/Dorian).
    pub fn relative_key(&self) -> Self {
        match self.mode {
            Mode::Major | Mode::Lydian | Mode::Mixolydian => Self::new(
                PitchClass::from_semitone(self.tonic.semitone() + 9),
                Mode::NaturalMinor,
            ),
            Mode::NaturalMinor | Mode::HarmonicMinor | Mode::Dorian => Self::new(
                PitchClass::from_semitone(self.tonic.semitone() + 3),
                Mode::Major,
            ),
        }
    }

    /// Key of the Dominant (+7 semitones, preserving mode).
    pub fn dominant_key(&self) -> Self {
        Self::new(
            PitchClass::from_semitone(self.tonic.semitone() + 7),
            self.mode,
        )
    }

    /// Key of the Subdominant (+5 semitones, preserving mode).
    pub fn subdominant_key(&self) -> Self {
        Self::new(
            PitchClass::from_semitone(self.tonic.semitone() + 5),
            self.mode,
        )
    }

    /// Romantic chromatic mediant key (bVI Major from Major, or bVI Major from Minor).
    pub fn chromatic_mediant_key(&self) -> Self {
        Self::new(
            PitchClass::from_semitone(self.tonic.semitone() + 8),
            Mode::Major,
        )
    }
}

/// Describes a harmonic pivot bridge from `from_key` to `to_key`.
#[derive(Debug, Clone)]
pub struct PivotBridge {
    /// Chord placed in the pivot bar (expressed in `from_key` if common-chord, or in `to_key` if secondary dominant).
    pub pivot_chord: Chord,
    pub pivot_function: HarmonicFunction,
    /// True if `pivot_chord` belongs to `from_key` (common-chord pivot); false if it is already in `to_key` (direct V7 bridge).
    pub pivot_in_old_key: bool,
    pub description: String,
}

/// Finds the strongest diatonic common-chord pivot between `from` and `to`.
/// Falls back to a Secondary Dominant (`V7` of `to`) for distant / chromatic-mediant keys.
pub fn find_pivot_bridge(from: &Key, to: &Key) -> PivotBridge {
    let triad_pcs = |key: &Key, chord: &Chord| -> [i32; 3] {
        let mut pcs = [
            (key.tonic.semitone() + chord.chord_tone_to_semitones(key, 0)).rem_euclid(12),
            (key.tonic.semitone() + chord.chord_tone_to_semitones(key, 1)).rem_euclid(12),
            (key.tonic.semitone() + chord.chord_tone_to_semitones(key, 2)).rem_euclid(12),
        ];
        pcs.sort_unstable();
        pcs
    };

    // Prefer chords that act as predominant (ii, IV, vi) in the target key!
    let target_pref = [1u8, 3, 5, 0, 2, 4];
    for &t_deg in &target_pref {
        let t_chord = to.diatonic_triad(t_deg);
        let t_pcs = triad_pcs(to, &t_chord);
        for f_deg in 0..7u8 {
            let f_chord = from.diatonic_triad(f_deg);
            if triad_pcs(from, &f_chord) == t_pcs {
                let func = match f_deg {
                    1 | 3 => HarmonicFunction::Predominant,
                    4 => HarmonicFunction::Dominant,
                    _ => HarmonicFunction::Tonic,
                };
                return PivotBridge {
                    pivot_chord: f_chord,
                    pivot_function: func,
                    pivot_in_old_key: true,
                    description: format!(
                        "Common-chord pivot: deg {} of {} = deg {} of {}",
                        f_deg + 1,
                        from.tonic,
                        t_deg + 1,
                        to.tonic
                    ),
                };
            }
        }
    }

    // Distant / chromatic key: bridge via V7 of the target key.
    PivotBridge {
        pivot_chord: Chord::new(4, ChordQuality::Dominant7),
        pivot_function: HarmonicFunction::Dominant,
        pivot_in_old_key: false,
        description: format!("Direct V7 bridge into {} {:?}", to.tonic, to.mode),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChordQuality {
    Major,
    Minor,
    Diminished,
    Augmented,
    Dominant7,
    Major7,
    Minor7,
    HalfDiminished7,
    Sus2,
    Sus4,
    Add9,
}

impl ChordQuality {
    pub fn intervals(self) -> &'static [i32] {
        match self {
            Self::Major => &[0, 4, 7],
            Self::Minor => &[0, 3, 7],
            Self::Diminished => &[0, 3, 6],
            Self::Augmented => &[0, 4, 8],
            Self::Dominant7 => &[0, 4, 7, 10],
            Self::Major7 => &[0, 4, 7, 11],
            Self::Minor7 => &[0, 3, 7, 10],
            Self::HalfDiminished7 => &[0, 3, 6, 10],
            Self::Sus2 => &[0, 2, 7],
            Self::Sus4 => &[0, 5, 7],
            Self::Add9 => &[0, 4, 7, 14],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Chord {
    /// 0-indexed diatonic root degree in the active Key (0 = I, 3 = IV, 4 = V, 5 = vi).
    pub root_degree: u8,
    #[serde(default)]
    pub accidental: i8,
    pub quality: ChordQuality,
}

impl Chord {
    pub fn new(root_degree: u8, quality: ChordQuality) -> Self {
        Self {
            root_degree,
            accidental: 0,
            quality,
        }
    }

    /// Semitone offset of the `index`-th chord tone (0 = root, 1 = 3rd, 2 = 5th, 3 = 7th, etc.)
    /// relative to the Key's tonic.
    pub fn chord_tone_to_semitones(&self, key: &Key, index: i8) -> i32 {
        let root_semi = key.scale_degree_to_semitones(self.root_degree as i8, self.accidental);
        let tones = self.quality.intervals();
        let n = tones.len() as i32;
        let idx = index as i32;
        let octaves = idx.div_euclid(n);
        let pos = idx.rem_euclid(n) as usize;
        root_semi + octaves * 12 + tones[pos]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VoiceRole {
    Melody,
    Bass,
    Accompaniment,
}

impl VoiceRole {
    /// Default base octave (where octave 4 => C4 = MIDI 60).
    pub fn base_octave(self) -> i8 {
        match self {
            Self::Melody => 4,
            Self::Accompaniment => 3,
            Self::Bass => 2,
        }
    }

    /// Comfortable MIDI tessitura range (inclusive) for scoring.
    pub fn tessitura(self) -> (u8, u8) {
        match self {
            Self::Melody => (60, 84),
            Self::Accompaniment => (48, 72),
            Self::Bass => (36, 58),
        }
    }

    /// Allowed octave shifts explored by the beam-search solver.
    pub fn allowed_octave_shifts(self) -> &'static [i8] {
        match self {
            Self::Melody => &[-1, 0, 1],
            Self::Accompaniment => &[-1, 0, 1],
            Self::Bass => &[-1, 0, 1],
        }
    }

    /// General MIDI channel index (0-based).
    pub fn midi_channel(self) -> u8 {
        match self {
            Self::Melody => 0,
            Self::Accompaniment => 1,
            Self::Bass => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HarmonicFunction {
    Tonic,
    Predominant,
    Dominant,
    Cadential,
    Passing,
}

/// Pitch target stored relative to the active `(Key, Chord)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PitchAnchor {
    ScaleDegree {
        degree: i8,
        #[serde(default)]
        accidental: i8,
    },
    ChordTone {
        index: i8,
    },
    Rest,
}

impl PitchAnchor {
    /// Resolves this relative pitch anchor to a concrete MIDI note (0..=127), or `None` for Rest.
    pub fn resolve(
        &self,
        key: &Key,
        chord: &Chord,
        base_octave: i8,
        octave_offset: i8,
    ) -> Option<u8> {
        let base_c = (base_octave as i32 + octave_offset as i32 + 1) * 12;
        let semi = match *self {
            Self::ScaleDegree { degree, accidental } => {
                key.scale_degree_to_semitones(degree, accidental)
            }
            Self::ChordTone { index } => chord.chord_tone_to_semitones(key, index),
            Self::Rest => return None,
        };
        let midi = (base_c + key.tonic.semitone() + semi).clamp(0, 127);
        Some(midi as u8)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelativeNote {
    pub offset: Tick,
    pub duration: Tick,
    pub pitch: PitchAnchor,
    #[serde(default)]
    pub octave_offset: i8,
    #[serde(default = "default_velocity")]
    pub velocity: u8,
}

fn default_velocity() -> u8 {
    84
}

/// Format a MIDI note number as a human-readable pitch name (e.g., 60 => "C4").
pub fn midi_to_name(midi: u8) -> String {
    let pc = PitchClass::from_semitone(midi as i32);
    let octave = (midi as i32 / 12) - 1;
    format!("{pc}{octave}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_degree_and_chord_tone_resolution() {
        let c_maj = Key::new(PitchClass::C, Mode::Major);
        let g7 = Chord::new(4, ChordQuality::Dominant7); // G7: G, B, D, F

        // Root of G7 at octave 4 => G4 (67)
        let root = PitchAnchor::ChordTone { index: 0 }.resolve(&c_maj, &g7, 4, 0);
        assert_eq!(root, Some(67));
        // 7th of G7 => F5 (77)
        let seventh = PitchAnchor::ChordTone { index: 3 }.resolve(&c_maj, &g7, 4, 0);
        assert_eq!(seventh, Some(77));
        // Negative scale degree -1 in C major => B3 (59)
        let leading = PitchAnchor::ScaleDegree {
            degree: -1,
            accidental: 0,
        }
        .resolve(&c_maj, &g7, 4, 0);
        assert_eq!(leading, Some(59));
    }

    #[test]
    fn diatonic_passing_tone_works() {
        let c_maj = Key::new(PitchClass::C, Mode::Major);
        // Between C4 (60) and E4 (64) -> D4 (62)
        assert_eq!(c_maj.diatonic_passing_tone(60, 64), Some(62));
        // Between E4 (64) and G4 (67) -> F4 (65)
        assert_eq!(c_maj.diatonic_passing_tone(64, 67), Some(65));
        // Stepwise (2 semitones) needs no passing tone
        assert_eq!(c_maj.diatonic_passing_tone(60, 62), None);
    }
}
