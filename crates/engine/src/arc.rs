use crate::fragment::{FragmentId, LibraryError, StylePack};
use crate::solver::SolverConfig;
use crate::theory::{
    find_pivot_bridge, Chord, ChordQuality, HarmonicFunction, Key, Mode, Tick, VoiceRole, PPQN,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimeSignature {
    pub numerator: u8,
    pub denominator: u8,
}

impl TimeSignature {
    pub const FOUR_FOUR: Self = Self {
        numerator: 4,
        denominator: 4,
    };

    pub const THREE_FOUR: Self = Self {
        numerator: 3,
        denominator: 4,
    };

    pub const SIX_EIGHT: Self = Self {
        numerator: 6,
        denominator: 8,
    };

    pub const TWO_FOUR: Self = Self {
        numerator: 2,
        denominator: 4,
    };

    pub const FIVE_FOUR: Self = Self {
        numerator: 5,
        denominator: 4,
    };

    pub const SEVEN_EIGHT: Self = Self {
        numerator: 7,
        denominator: 8,
    };

    pub const PRESETS: &'static [Self] = &[
        Self::FOUR_FOUR,
        Self::THREE_FOUR,
        Self::SIX_EIGHT,
        Self::TWO_FOUR,
        Self::FIVE_FOUR,
        Self::SEVEN_EIGHT,
    ];

    pub fn bar_ticks(&self) -> Tick {
        (PPQN * 4 / self.denominator.max(1) as u32) * self.numerator.max(1) as u32
    }

    /// Number of eighth-note grid steps in one bar (e.g., 8 for 4/4, 6 for 3/4 & 6/8, 10 for 5/4, 7 for 7/8).
    pub fn eighth_steps(&self) -> usize {
        ((self.bar_ticks() / (PPQN / 2)) as usize).max(1)
    }

    /// Number of eighth-note steps per primary beat accent (3 for compound 6/8, 2 for simple meters).
    pub fn accent_group_eighths(&self) -> usize {
        if self.denominator == 8 && self.numerator % 3 == 0 {
            3
        } else {
            2
        }
    }
}

impl std::fmt::Display for TimeSignature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.numerator, self.denominator)
    }
}

impl std::str::FromStr for TimeSignature {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (num_s, den_s) = s
            .trim()
            .split_once('/')
            .ok_or_else(|| format!("invalid time signature '{s}', expected N/D like 3/4 or 6/8"))?;
        let numerator: u8 = num_s
            .parse()
            .map_err(|_| format!("invalid numerator in '{s}'"))?;
        let denominator: u8 = den_s
            .parse()
            .map_err(|_| format!("invalid denominator in '{s}'"))?;
        if numerator == 0 || !matches!(denominator, 2 | 4 | 8 | 16) {
            return Err(format!(
                "unsupported time signature '{s}' (denominator must be 2, 4, 8, or 16)"
            ));
        }
        Ok(Self {
            numerator,
            denominator,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarSlot {
    pub chord: Chord,
    pub function: HarmonicFunction,
    #[serde(default)]
    pub phrase_end: bool,
    #[serde(default)]
    pub locked: HashMap<VoiceRole, FragmentId>,
    /// Optional key modulation starting at this bar (persists to subsequent bars until overridden).
    #[serde(default)]
    pub key_override: Option<Key>,
    /// Marks this bar as a harmonic pivot chord bridging into a new key.
    #[serde(default)]
    pub is_pivot: bool,
}

impl BarSlot {
    pub fn new(chord: Chord, function: HarmonicFunction) -> Self {
        Self {
            chord,
            function,
            phrase_end: false,
            locked: HashMap::new(),
            key_override: None,
            is_pivot: false,
        }
    }

    pub fn with_phrase_end(mut self) -> Self {
        self.phrase_end = true;
        self
    }

    pub fn lock(&mut self, role: VoiceRole, fragment_id: impl Into<FragmentId>) {
        self.locked.insert(role, fragment_id.into());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TensionCurve {
    /// Climaxes at `climax_pos` (e.g., 0.618 for the Golden Ratio) using smooth cosine easing.
    GoldenRatio {
        climax_pos: f32,
        start: f32,
        peak: f32,
        end: f32,
    },
    /// Combines a global Golden Ratio macro-envelope with nested local Fibonacci phrase arcs.
    FibonacciNested {
        phrase_lengths: Vec<usize>,
        global_peak: f32,
    },
    /// Piecewise-linear control points `(normalized_pos, target_tension)`.
    Custom { points: Vec<(f32, f32)> },
}

impl TensionCurve {
    pub fn golden_ratio_default() -> Self {
        Self::GoldenRatio {
            climax_pos: 0.618,
            start: 0.25,
            peak: 0.92,
            end: 0.20,
        }
    }

    /// Evaluates the target tension (`0.0..=1.0`) at a normalized position `pos ∈ 0.0..=1.0`.
    pub fn eval(&self, pos: f32) -> f32 {
        let p = pos.clamp(0.0, 1.0);
        match self {
            Self::GoldenRatio {
                climax_pos,
                start,
                peak,
                end,
            } => eval_golden(p, *climax_pos, *start, *peak, *end),
            Self::FibonacciNested {
                phrase_lengths,
                global_peak,
            } => {
                let global = eval_golden(p, 0.618, 0.25, *global_peak, 0.20);
                let total: usize = phrase_lengths.iter().sum();
                if total == 0 {
                    return global;
                }
                // Find local position inside the current Fibonacci phrase.
                let bar_f = p * total as f32;
                let mut acc = 0.0f32;
                let mut local_p = 0.5f32;
                for &len in phrase_lengths {
                    let len_f = len as f32;
                    if bar_f <= acc + len_f || acc + len_f >= total as f32 - 1e-4 {
                        local_p = ((bar_f - acc) / len_f.max(1.0)).clamp(0.0, 1.0);
                        break;
                    }
                    acc += len_f;
                }
                // Local phrase swell peaking at 61.8% of the phrase.
                let local_mod = eval_golden(local_p, 0.618, -0.10, 0.12, -0.12);
                (global + local_mod).clamp(0.05, 1.0)
            }
            Self::Custom { points } => {
                if points.is_empty() {
                    return 0.5;
                }
                if p <= points[0].0 {
                    return points[0].1.clamp(0.0, 1.0);
                }
                for w in points.windows(2) {
                    let (x0, y0) = w[0];
                    let (x1, y1) = w[1];
                    if p <= x1 && (x1 - x0).abs() > f32::EPSILON {
                        let t = (p - x0) / (x1 - x0);
                        return (y0 + t * (y1 - y0)).clamp(0.0, 1.0);
                    }
                }
                points.last().unwrap().1.clamp(0.0, 1.0)
            }
        }
    }
}

fn eval_golden(p: f32, climax: f32, start: f32, peak: f32, end: f32) -> f32 {
    let c = climax.clamp(0.05, 0.95);
    if p <= c {
        let t = p / c;
        let eased = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
        start + (peak - start) * eased
    } else {
        let t = (p - c) / (1.0 - c);
        let eased = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
        peak + (end - peak) * eased
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PieceTemplate {
    pub title: String,
    pub bpm: u16,
    pub key: Key,
    pub time_signature: TimeSignature,
    pub bars: Vec<BarSlot>,
    pub curve: TensionCurve,
}

impl PieceTemplate {
    /// Returns the diatonic triad quality for degree `0..7` in Major vs Minor modes.
    fn diatonic_quality(mode: Mode, degree: u8) -> ChordQuality {
        match mode {
            Mode::Major => match degree % 7 {
                0 | 3 | 4 => ChordQuality::Major,
                1 | 2 | 5 => ChordQuality::Minor,
                _ => ChordQuality::Diminished,
            },
            Mode::NaturalMinor | Mode::HarmonicMinor => match degree % 7 {
                0 | 3 => ChordQuality::Minor,
                2 | 5 => ChordQuality::Major,
                4 => ChordQuality::Major, // V in classical minor uses raised leading tone
                1 => ChordQuality::Diminished,
                _ => ChordQuality::Major,
            },
            Mode::Dorian => match degree % 7 {
                0 | 1 | 4 => ChordQuality::Minor,
                2 | 3 | 6 => ChordQuality::Major,
                _ => ChordQuality::Diminished,
            },
            Mode::Lydian => match degree % 7 {
                0 | 1 | 4 => ChordQuality::Major,
                2 | 5 | 6 => ChordQuality::Minor,
                _ => ChordQuality::Diminished,
            },
            Mode::Mixolydian => match degree % 7 {
                0 | 3 | 6 => ChordQuality::Major,
                1 | 4 | 5 => ChordQuality::Minor,
                _ => ChordQuality::Diminished,
            },
        }
    }

    /// Classic 8-bar Mozart-style period (I - IV - V - I | vi - IV - V7 - I)
    /// with a Golden Ratio climax at bar 5–6 (~62.5%).
    pub fn classical_8_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, q(4)), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic).with_phrase_end(),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Wuerfel 8-Bar in {} {:?}", key.tonic, key.mode),
            bpm: 112,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::golden_ratio_default(),
        }
    }

    /// 16-bar piece structured into Fibonacci phrases (3 + 5 + 8 bars)
    /// with nested Golden Ratio climax around bar 10 (62.5%).
    pub fn fibonacci_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (3 bars): Opening statement
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, q(4)), HarmonicFunction::Dominant).with_phrase_end(),
            // Phrase 2 (5 bars): Development
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic).with_phrase_end(),
            // Phrase 3 (8 bars): Ascent to Golden Ratio climax (bars 10-11) & resolution
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, q(4)), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Fibonacci 16-Bar (3+5+8) in {} {:?}", key.tonic, key.mode),
            bpm: 116,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::FibonacciNested {
                phrase_lengths: vec![3, 5, 8],
                global_peak: 0.94,
            },
        }
    }

    /// 16-bar Classical Romantic Nocturne/Ballade arc with mediant color, deceptive resolution
    /// at the Golden Ratio climax (bars 10–11), and a tender return to the tonic.
    pub fn romantic_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (4 bars): Tender nocturne statement
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 2 (4 bars): Lyrical mediant expansion
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(2, q(2)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 3 (4 bars): Passionate swell to Golden Ratio climax + deceptive V7 -> vi
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant).with_phrase_end(),
            // Phrase 4 (4 bars): Expressive descent & warm resolution
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Romantic 16-Bar Nocturne in {} {:?}", key.tonic, key.mode),
            bpm: 84,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.20,
                peak: 0.95,
                end: 0.15,
            },
        }
    }

    /// 16-bar Polystylistic Fusion canvas (Fibonacci 3+5+8 phrases) mixing classical,
    /// impressionist Add9/Sus2, jazz 7th, and operatic climax harmonies.
    pub fn fusion_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (3 bars): Classical / Impressionist opening
            BarSlot::new(Chord::new(0, ChordQuality::Major7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, ChordQuality::Add9), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Sus2), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 2 (5 bars): Baroque / Jazz harmonic turn
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(5, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, ChordQuality::Minor7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, ChordQuality::Major7), HarmonicFunction::Tonic)
                .with_phrase_end(),
            // Phrase 3 (8 bars): Symphonic / Operatic ascent to Golden Ratio climax & resolution
            BarSlot::new(Chord::new(3, ChordQuality::Major7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, ChordQuality::Minor7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(3, ChordQuality::Add9), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(2, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, ChordQuality::Add9), HarmonicFunction::Cadential)
                .with_phrase_end(),
        ];
        Self {
            title: format!("All-Styles Fusion 16-Bar in {} {:?}", key.tonic, key.mode),
            bpm: 104,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::FibonacciNested {
                phrase_lengths: vec![3, 5, 8],
                global_peak: 0.96,
            },
        }
    }

    /// 16-bar Puccini Italian Opera Aria (74 BPM) with lush Major7/Minor7 verismo harmonies
    /// and a towering Vincero-style Golden Ratio vocal climax (peak = 0.98).
    pub fn puccini_aria_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (4 bars): Intimate recitative-to-cantabile opening
            BarSlot::new(Chord::new(0, ChordQuality::Major7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(5, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, ChordQuality::Major7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 2 (4 bars): Soaring melodic expansion
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(2, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, ChordQuality::Minor7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 3 (4 bars): Operatic surge to towering Golden Ratio climax (bars 10-11)
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, ChordQuality::Minor7), HarmonicFunction::Predominant)
                .with_phrase_end(),
            // Phrase 4 (4 bars): Warm orchestral postlude & tender resolution
            BarSlot::new(Chord::new(3, ChordQuality::Major7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Puccini 16-Bar Opera Aria in {} {:?}", key.tonic, key.mode),
            bpm: 74,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.20,
                peak: 0.98,
                end: 0.16,
            },
        }
    }

    /// 16-bar Tchaikovsky Imperial Ballet Waltz in 3/4 time (136 BPM) with sweeping Nutcracker/Swan Lake
    /// phrase structure and a whirling Golden Ratio climax.
    pub fn tchaikovsky_dance_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (4 bars): Ballroom waltz opening
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic).with_phrase_end(),
            // Phrase 2 (4 bars): Lyrical ballet turn
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic).with_phrase_end(),
            // Phrase 3 (4 bars): Whirling crescendo to Golden Ratio Trepak/Waltz climax
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic).with_phrase_end(),
            // Phrase 4 (4 bars): Grand imperial cadence
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Tchaikovsky 16-Bar Ballet Waltz in {} {:?}", key.tonic, key.mode),
            bpm: 136,
            key,
            time_signature: TimeSignature::THREE_FOUR,
            bars,
            curve: TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.28,
                peak: 0.94,
                end: 0.22,
            },
        }
    }

    /// 16-bar Debussy Impressionist canvas with Major7, Add9, Sus2, and Minor7 planing colors
    /// and a liquid Golden Ratio swell (ideal in Major, Lydian, or Dorian).
    pub fn debussy_impression_16_bar(key: Key) -> Self {
        let bars = vec![
            // Phrase 1 (4 bars): Luminous opening mist
            BarSlot::new(Chord::new(0, ChordQuality::Major7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(2, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, ChordQuality::Add9), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Sus2), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 2 (4 bars): Planing modal drift
            BarSlot::new(Chord::new(5, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, ChordQuality::Major7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(1, ChordQuality::Minor7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Sus4), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 3 (4 bars): Shimmering Reflets/Arabesque swell to Golden Ratio climax
            BarSlot::new(Chord::new(3, ChordQuality::Major7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, ChordQuality::Add9), HarmonicFunction::Predominant)
                .with_phrase_end(),
            // Phrase 4 (4 bars): Sunken Cathedral dissolve
            BarSlot::new(Chord::new(3, ChordQuality::Sus2), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(2, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Sus2), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, ChordQuality::Add9), HarmonicFunction::Cadential)
                .with_phrase_end(),
        ];
        Self {
            title: format!("Debussy 16-Bar Impression in {} {:?}", key.tonic, key.mode),
            bpm: 72,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.18,
                peak: 0.90,
                end: 0.14,
            },
        }
    }

    /// 16-bar Mendelssohn "Song Without Words" lyrical arc with singing opening,
    /// soaring Violin-Concerto Golden Ratio climax, and graceful resolution.
    pub fn mendelssohn_song_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (4 bars): Singing cantabile statement
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, q(4)), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic).with_phrase_end(),
            // Phrase 2 (4 bars): Warm lyrical modulation color
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(2, q(2)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 3 (4 bars): Soaring Hebrides/Violin-Concerto swell to Golden Ratio peak
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant).with_phrase_end(),
            // Phrase 4 (4 bars): Luminous descent & gentle closing sigh
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Mendelssohn 16-Bar Song Without Words in {} {:?}", key.tonic, key.mode),
            bpm: 96,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.22,
                peak: 0.92,
                end: 0.16,
            },
        }
    }

    /// 16-bar Chopin Piano Nocturne with poetic bel-canto opening, lyrical mediant turn,
    /// passionate Ballade/Impromptu climax at the Golden Ratio, and a delicate whisper ending.
    pub fn chopin_nocturne_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (4 bars): Tender nocturne statement
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(2, q(2)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 2 (4 bars): Poetic harmonic color
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 3 (4 bars): Passionate swell to Golden Ratio climax (bars 10-11)
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant).with_phrase_end(),
            // Phrase 4 (4 bars): Delicate fioritura descent & poetic resolution
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Chopin 16-Bar Nocturne in {} {:?}", key.tonic, key.mode),
            bpm: 76,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.18,
                peak: 0.96,
                end: 0.14,
            },
        }
    }

    /// 16-bar Beethoven Symphonic Exposition with dramatic heroic build to a Golden Ratio ff climax.
    pub fn beethoven_symphonic_16_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            // Phrase 1 (4 bars): Bold opening statement
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic).with_phrase_end(),
            // Phrase 2 (4 bars): Symphonic expansion
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic).with_phrase_end(),
            // Phrase 3 (4 bars): Stormy ascent to Golden Ratio heroic climax (bars 10-11)
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant).with_phrase_end(),
            // Phrase 4 (4 bars): Driving dominant preparation & triumphant cadence
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Beethoven 16-Bar Symphonic in {} {:?}", key.tonic, key.mode),
            bpm: 118,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::GoldenRatio {
                climax_pos: 0.618,
                start: 0.28,
                peak: 0.96,
                end: 0.22,
            },
        }
    }

    /// 12-bar J.S. Bach Invention / Goldberg Ground-Bass progression (I - V - vi - iii | IV - I - ii - V7 | vi - IV - V7 - I).
    pub fn bach_invention_12_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, q(4)), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(2, q(2)), HarmonicFunction::Tonic).with_phrase_end(),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Bach 12-Bar Invention in {} {:?}", key.tonic, key.mode),
            bpm: 104,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::golden_ratio_default(),
        }
    }

    /// 12-bar Baroque circle-of-fifths sequence with Golden Ratio climax at bars 7–8.
    pub fn baroque_12_bar(key: Key) -> Self {
        let q = |deg| Self::diatonic_quality(key.mode, deg);
        let bars = vec![
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, q(4)), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(2, q(2)), HarmonicFunction::Tonic).with_phrase_end(),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, q(1)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            BarSlot::new(Chord::new(5, q(5)), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, q(3)), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, q(0)), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Baroque 12-Bar Sequence in {} {:?}", key.tonic, key.mode),
            bpm: 108,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::golden_ratio_default(),
        }
    }

    /// 12-bar Jazz/Modal progression built on ii7–V7–Imaj7 turnarounds and a modal climax bridge.
    pub fn jazz_12_bar(key: Key) -> Self {
        let is_minor = matches!(key.mode, Mode::NaturalMinor | Mode::HarmonicMinor | Mode::Dorian);
        let tonic_q = if is_minor {
            ChordQuality::Minor7
        } else {
            ChordQuality::Major7
        };
        let ii_q = if is_minor {
            ChordQuality::HalfDiminished7
        } else {
            ChordQuality::Minor7
        };
        let iv_q = if is_minor {
            ChordQuality::Minor7
        } else {
            ChordQuality::Major7
        };
        let bars = vec![
            BarSlot::new(Chord::new(0, tonic_q), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(5, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, ii_q), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            BarSlot::new(Chord::new(0, tonic_q), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, iv_q), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(1, ii_q), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant)
                .with_phrase_end(),
            BarSlot::new(Chord::new(2, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(1, ii_q), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Dominant7), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, tonic_q), HarmonicFunction::Cadential).with_phrase_end(),
        ];
        Self {
            title: format!("Jazz/Modal 12-Bar in {} {:?}", key.tonic, key.mode),
            bpm: 122,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::golden_ratio_default(),
        }
    }

    /// 16-bar Ambient/Minimalist modal drift with suspended/add9 harmonies and a slow Fibonacci swell.
    pub fn ambient_16_bar(key: Key) -> Self {
        let bars = vec![
            // Phrase 1 (3 bars)
            BarSlot::new(Chord::new(0, ChordQuality::Add9), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(0, ChordQuality::Sus2), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(4, ChordQuality::Sus4), HarmonicFunction::Dominant)
                .with_phrase_end(),
            // Phrase 2 (5 bars)
            BarSlot::new(Chord::new(5, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, ChordQuality::Major7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(1, ChordQuality::Minor7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Sus2), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, ChordQuality::Add9), HarmonicFunction::Tonic)
                .with_phrase_end(),
            // Phrase 3 (8 bars) — slow Golden Ratio swell
            BarSlot::new(Chord::new(3, ChordQuality::Major7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Add9), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(5, ChordQuality::Minor7), HarmonicFunction::Tonic),
            BarSlot::new(Chord::new(3, ChordQuality::Sus2), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Sus4), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(1, ChordQuality::Minor7), HarmonicFunction::Predominant),
            BarSlot::new(Chord::new(4, ChordQuality::Sus2), HarmonicFunction::Dominant),
            BarSlot::new(Chord::new(0, ChordQuality::Add9), HarmonicFunction::Cadential)
                .with_phrase_end(),
        ];
        Self {
            title: format!("Ambient 16-Bar Drift in {} {:?}", key.tonic, key.mode),
            bpm: 78,
            key,
            time_signature: TimeSignature::FOUR_FOUR,
            bars,
            curve: TensionCurve::FibonacciNested {
                phrase_lengths: vec![3, 5, 8],
                global_peak: 0.88,
            },
        }
    }

    /// Returns the active Key at `bar_index`, respecting any prior `key_override` modulations.
    pub fn effective_key(&self, bar_index: usize) -> Key {
        let mut active = self.key;
        for slot in self.bars.iter().take(bar_index + 1) {
            if let Some(k) = slot.key_override {
                active = k;
            }
        }
        active
    }

    /// Inserts a musical key change with an automatic pivot chord (or secondary dominant V7 for
    /// chromatic/distant keys) centered at `bar_index`. Returns a human-readable summary.
    pub fn apply_pivot_modulation(&mut self, bar_index: usize, target_key: Key) -> String {
        if self.bars.is_empty() || bar_index >= self.bars.len() {
            return "Invalid bar index".into();
        }
        if bar_index == 0 {
            self.key = target_key;
            self.bars[0].key_override = None;
            self.bars[0].is_pivot = false;
            return format!("Changed home key to {} {:?}", target_key.tonic, target_key.mode);
        }

        let num_bars = self.bars.len();
        let from_key = self.effective_key(bar_index - 1);
        let bridge = find_pivot_bridge(&from_key, &target_key);
        let new_tonic = target_key.diatonic_triad(0);

        // Bar `bar_index - 1` becomes the Pivot / Bridge chord
        let piv = &mut self.bars[bar_index - 1];
        piv.chord = bridge.pivot_chord;
        piv.function = bridge.pivot_function;
        piv.is_pivot = true;
        piv.locked.clear();
        if !bridge.pivot_in_old_key {
            // Direct V7 bridge belongs to the new key immediately
            piv.key_override = Some(target_key);
        }

        // Bar `bar_index` establishes the new key
        if bridge.pivot_in_old_key && bar_index + 1 < num_bars {
            // Textbook common-chord modulation: Pivot (bar-1) -> V7 (bar) -> I (bar+1)
            let dom_bar = &mut self.bars[bar_index];
            dom_bar.key_override = Some(target_key);
            dom_bar.chord = Chord::new(4, ChordQuality::Dominant7);
            dom_bar.function = HarmonicFunction::Dominant;
            dom_bar.is_pivot = false;
            dom_bar.locked.clear();

            let ton_bar = &mut self.bars[bar_index + 1];
            ton_bar.chord = new_tonic;
            ton_bar.function = if bar_index + 1 == num_bars - 1 {
                HarmonicFunction::Cadential
            } else {
                HarmonicFunction::Tonic
            };
            ton_bar.is_pivot = false;
            ton_bar.locked.clear();
        } else {
            // Direct V7 bridge (bar-1) -> I (bar), or modulation on final bar
            let ton_bar = &mut self.bars[bar_index];
            ton_bar.key_override = Some(target_key);
            ton_bar.chord = new_tonic;
            ton_bar.function = if bar_index == num_bars - 1 {
                HarmonicFunction::Cadential
            } else {
                HarmonicFunction::Tonic
            };
            ton_bar.is_pivot = false;
            ton_bar.locked.clear();
        }

        format!(
            "Modulated at Bar {} -> {} {:?} ({})",
            bar_index + 1,
            target_key.tonic,
            target_key.mode,
            bridge.description
        )
    }

    /// Removes any key change / pivot marker at `bar_index` (and its preceding pivot flag).
    pub fn clear_modulation_at(&mut self, bar_index: usize) {
        if let Some(slot) = self.bars.get_mut(bar_index) {
            slot.key_override = None;
            slot.is_pivot = false;
        }
        if bar_index > 0 {
            if let Some(prev) = self.bars.get_mut(bar_index - 1) {
                if prev.is_pivot {
                    prev.is_pivot = false;
                    prev.key_override = None;
                }
            }
        }
    }

    /// 16-bar Concert Piano (Maestro) template built for DNA mined from 2,730 Piano-e-Competition performances.
    pub fn maestro_concert_16_bar(key: Key) -> Self {
        let mut tpl = Self::chopin_nocturne_16_bar(key);
        tpl.title = "Concert Piano (Maestro 16-Bar)".into();
        tpl.bpm = 104;
        tpl.time_signature = TimeSignature::FOUR_FOUR;
        tpl
    }

    /// Target tension for bar index `i`.
    pub fn target_tension(&self, bar_index: usize) -> f32 {
        let n = self.bars.len().max(1);
        let pos = if n == 1 {
            0.0
        } else {
            bar_index as f32 / (n - 1) as f32
        };
        self.curve.eval(pos)
    }
}

/// Complete composition specification loadable from TOML or JSON.
/// Allows authoring custom chord progressions, tension curves, locked bars, and solver weights.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompositionSpec {
    #[serde(default = "default_style")]
    pub style: StylePack,
    pub template: PieceTemplate,
    #[serde(default)]
    pub solver: SolverConfig,
    /// Optional General MIDI program overrides `(melody, accompaniment, bass)`.
    #[serde(default)]
    pub instruments: Option<(u8, u8, u8)>,
}

fn default_style() -> StylePack {
    StylePack::Classical
}

impl CompositionSpec {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theory::PitchClass;

    #[test]
    fn golden_ratio_peaks_around_618() {
        let curve = TensionCurve::golden_ratio_default();
        let start = curve.eval(0.0);
        let peak = curve.eval(0.618);
        let end = curve.eval(1.0);
        assert!(peak > start + 0.5);
        assert!(peak > end + 0.5);
    }

    #[test]
    fn fibonacci_template_has_16_bars() {
        let tpl = PieceTemplate::fibonacci_16_bar(Key::new(PitchClass::D, Mode::Major));
        assert_eq!(tpl.bars.len(), 16);
        // Peak should occur near bar 10 (index 9 or 10)
        let peak_bar = (0..16)
            .max_by(|&a, &b| {
                tpl.target_tension(a)
                    .partial_cmp(&tpl.target_tension(b))
                    .unwrap()
            })
            .unwrap();
        assert!((9..=11).contains(&peak_bar), "peak was at bar {peak_bar}");
    }
}
