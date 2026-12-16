use crate::arc::PieceTemplate;
use crate::fragment::{FragmentId, FragmentLibrary};
use crate::glue::apply_micro_glue;
use crate::realize::{realize_fragment, MidiNoteEvent, RealizedCandidate};
use crate::theory::{VoiceRole, midi_to_name};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SolverError {
    #[error("piece template has no bars")]
    EmptyTemplate,
    #[error("no candidate fragments found for role {role:?} and function {function:?} at bar {bar}")]
    NoCandidates {
        role: VoiceRole,
        function: crate::theory::HarmonicFunction,
        bar: usize,
    },
    #[error("locked fragment '{id}' not found in library (bar {bar}, role {role:?})")]
    LockedFragmentNotFound {
        id: FragmentId,
        role: VoiceRole,
        bar: usize,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SolverConfig {
    /// Deterministic RNG seed for Mozart-style dice rolls.
    pub seed: u64,
    /// Stochastic jitter scale: 0.0 = deterministic optimum, 0.15..0.40 = lively variations.
    pub temperature: f32,
    /// Number of top partial paths kept at each bar in beam search.
    pub beam_width: usize,
    /// Weight for matching the proportional tension curve.
    pub w_tension: f32,
    /// Weight for smooth horizontal voice-leading across barlines.
    pub w_seam: f32,
    /// Weight for keeping notes inside each voice's comfortable tessitura.
    pub w_tessitura: f32,
    /// Weight for avoiding immediate fragment repetition.
    pub w_variety: f32,
    /// Weight for vertical counterpoint (contrary motion, no voice crossing / parallel 5ths & 8ves).
    pub w_counterpoint: f32,
    /// Enables the post-pass passing-tone micro-glue on the Melody voice.
    pub enable_glue: bool,
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self {
            seed: 1787, // Year of Mozart's Musikalisches Würfelspiel (K. 516f)
            temperature: 0.20,
            beam_width: 16,
            w_tension: 3.2,
            w_seam: 1.6,
            w_tessitura: 2.2,
            w_variety: 1.4,
            w_counterpoint: 2.2,
            enable_glue: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolvedBar {
    pub bar_index: usize,
    pub fragment_id: FragmentId,
    pub octave_shift: i8,
    pub target_tension: f32,
    pub actual_tension: f32,
    pub allow_tail_glue: bool,
    pub notes: Vec<MidiNoteEvent>,
}

impl SolvedBar {
    pub fn entry_midi(&self) -> Option<u8> {
        self.notes.first().map(|n| n.midi)
    }

    pub fn exit_midi(&self) -> Option<u8> {
        self.notes.last().map(|n| n.midi)
    }

    pub fn min_midi(&self) -> Option<u8> {
        self.notes.iter().map(|n| n.midi).min()
    }

    pub fn max_midi(&self) -> Option<u8> {
        self.notes.iter().map(|n| n.midi).max()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolvedComposition {
    pub template: PieceTemplate,
    pub seed: u64,
    pub tracks: HashMap<VoiceRole, Vec<SolvedBar>>,
    pub total_cost: f32,
    pub glue_edits: usize,
}

impl SolvedComposition {
    /// Returns a compact ASCII table summarizing the chosen fragments, tension arc, and seams.
    pub fn summary_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{} | Key: {} {:?} | BPM: {} | Seed: {} | Cost: {:.2} | Glue edits: {}\n",
            self.template.title,
            self.template.key.tonic,
            self.template.key.mode,
            self.template.bpm,
            self.seed,
            self.total_cost,
            self.glue_edits
        ));
        out.push_str(&format!(
            "{:<4} {:<11} {:<6} {:<24} {:<24} {:<20}\n",
            "Bar", "Function", "Tgt/M", "Melody", "Accompaniment", "Bass"
        ));
        out.push_str(&"-".repeat(95));
        out.push('\n');

        let mel = self.tracks.get(&VoiceRole::Melody);
        let acc = self.tracks.get(&VoiceRole::Accompaniment);
        let bas = self.tracks.get(&VoiceRole::Bass);

        for (i, slot) in self.template.bars.iter().enumerate() {
            let m = mel.and_then(|v| v.get(i));
            let a = acc.and_then(|v| v.get(i));
            let b = bas.and_then(|v| v.get(i));

            let m_str = m
                .map(|sb| {
                    let e = sb.entry_midi().map(midi_to_name).unwrap_or("-".into());
                    let x = sb.exit_midi().map(midi_to_name).unwrap_or("-".into());
                    format!("{} ({e}->{x})", sb.fragment_id)
                })
                .unwrap_or_else(|| "-".into());
            let a_str = a
                .map(|sb| sb.fragment_id.clone())
                .unwrap_or_else(|| "-".into());
            let b_str = b
                .map(|sb| sb.fragment_id.clone())
                .unwrap_or_else(|| "-".into());

            let tgt = self.template.target_tension(i);
            let act = m.map(|sb| sb.actual_tension).unwrap_or(0.0);
            let mark = if slot.phrase_end { "*" } else { " " };

            out.push_str(&format!(
                "{:>2}{mark}  {:<11} {:.2}/{:.2} {:<24} {:<24} {:<20}\n",
                i + 1,
                format!("{:?}", slot.function),
                tgt,
                act,
                truncate(&m_str, 24),
                truncate(&a_str, 24),
                truncate(&b_str, 20),
            ));
        }
        out
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max.saturating_sub(1)])
    }
}

/// Solves a complete multi-voice composition using Layered Stochastic Beam Search:
/// Pass 1: Bass foundation -> Pass 2: Melody with outer-voice counterpoint -> Pass 3: Accompaniment -> Pass 4: Micro-glue.
pub fn solve(
    template: &PieceTemplate,
    library: &FragmentLibrary,
    config: &SolverConfig,
) -> Result<SolvedComposition, SolverError> {
    if template.bars.is_empty() {
        return Err(SolverError::EmptyTemplate);
    }

    let mut rng = StdRng::seed_from_u64(config.seed);
    let mut total_cost = 0.0f32;

    // Pass 1: Bass layer
    let (mut bass_bars, bass_cost) =
        solve_voice_layer(VoiceRole::Bass, template, library, config, &mut rng, None, None)?;
    total_cost += bass_cost;

    // Pass 2: Melody layer (counterpoint against Bass)
    let (mut melody_bars, melody_cost) = solve_voice_layer(
        VoiceRole::Melody,
        template,
        library,
        config,
        &mut rng,
        Some(&bass_bars),
        None,
    )?;
    total_cost += melody_cost;

    // Pass 3: Accompaniment layer (fits neatly between Bass and Melody)
    let (mut accomp_bars, accomp_cost) = solve_voice_layer(
        VoiceRole::Accompaniment,
        template,
        library,
        config,
        &mut rng,
        Some(&bass_bars),
        Some(&melody_bars),
    )?;
    total_cost += accomp_cost;

    // Pass 4: Micro-glue (passing tones on Melody, articulation cleanup on all voices)
    let bar_ticks = template.time_signature.bar_ticks();
    let glue_edits = apply_micro_glue(&mut melody_bars, template, bar_ticks, config.enable_glue);
    apply_micro_glue(&mut bass_bars, template, bar_ticks, false);
    apply_micro_glue(&mut accomp_bars, template, bar_ticks, false);

    let mut tracks = HashMap::new();
    tracks.insert(VoiceRole::Bass, bass_bars);
    tracks.insert(VoiceRole::Melody, melody_bars);
    tracks.insert(VoiceRole::Accompaniment, accomp_bars);

    Ok(SolvedComposition {
        template: template.clone(),
        seed: config.seed,
        tracks,
        total_cost,
        glue_edits,
    })
}

#[derive(Clone)]
struct BeamNode {
    cost: f32,
    path: Vec<usize>, // candidate index chosen at each bar 0..=i
}

fn solve_voice_layer(
    role: VoiceRole,
    template: &PieceTemplate,
    library: &FragmentLibrary,
    config: &SolverConfig,
    rng: &mut StdRng,
    ref_bass: Option<&[SolvedBar]>,
    ref_melody: Option<&[SolvedBar]>,
) -> Result<(Vec<SolvedBar>, f32), SolverError> {
    let bar_ticks = template.time_signature.bar_ticks();
    let num_bars = template.bars.len();

    // Step 1: Realize candidate states per bar
    let mut bar_candidates: Vec<Vec<RealizedCandidate>> = Vec::with_capacity(num_bars);
    for (bar_idx, slot) in template.bars.iter().enumerate() {
        let frags = if let Some(locked_id) = slot.locked.get(&role) {
            let frag = library.by_id(locked_id).ok_or_else(|| {
                SolverError::LockedFragmentNotFound {
                    id: locked_id.clone(),
                    role,
                    bar: bar_idx,
                }
            })?;
            vec![frag]
        } else {
            let mut list = library.candidates(role, slot.function);
            // Graceful fallback: if Cadential has no dedicated fragments, allow Tonic fragments
            if list.is_empty() && slot.function == crate::theory::HarmonicFunction::Cadential {
                list = library.candidates(role, crate::theory::HarmonicFunction::Tonic);
            }
            if list.is_empty() {
                return Err(SolverError::NoCandidates {
                    role,
                    function: slot.function,
                    bar: bar_idx,
                });
            }
            list
        };

        let bar_key = template.effective_key(bar_idx);
        let mut realized = Vec::new();
        for frag in frags {
            for &oct_shift in role.allowed_octave_shifts() {
                realized.push(realize_fragment(
                    frag,
                    &bar_key,
                    &slot.chord,
                    oct_shift,
                    bar_ticks,
                ));
            }
        }
        bar_candidates.push(realized);
    }

    // Step 2: Beam search across bars 0..num_bars
    let beam_width = config.beam_width.max(1);
    let mut beam: Vec<BeamNode> = Vec::new();

    // Initialize bar 0
    let target_0 = template.target_tension(0);
    for (c_idx, cand) in bar_candidates[0].iter().enumerate() {
        let mut cost = unary_cost(cand, role, target_0, config, rng);
        cost += vertical_cost(
            cand,
            None,
            role,
            ref_bass.and_then(|b| b.get(0)),
            None,
            ref_melody.and_then(|m| m.get(0)),
            config,
        );
        beam.push(BeamNode {
            cost,
            path: vec![c_idx],
        });
    }
    beam.sort_by(|a, b| a.cost.partial_cmp(&b.cost).unwrap_or(std::cmp::Ordering::Equal));
    beam.truncate(beam_width);

    // Advance bars 1..num_bars
    for bar_idx in 1..num_bars {
        let target_t = template.target_tension(bar_idx);
        let mut next_beam: Vec<BeamNode> =
            Vec::with_capacity(beam.len() * bar_candidates[bar_idx].len());

        // Pre-roll jitter per candidate at this bar so beam paths compare fairly.
        let jitters: Vec<f32> = bar_candidates[bar_idx]
            .iter()
            .map(|_| rng.gen::<f32>() * config.temperature)
            .collect();

        for node in &beam {
            let prev_idx = *node.path.last().unwrap();
            let prev_cand = &bar_candidates[bar_idx - 1][prev_idx];

            for (c_idx, cand) in bar_candidates[bar_idx].iter().enumerate() {
                let mut step_cost =
                    unary_cost_no_jitter(cand, role, target_t, config) + jitters[c_idx];

                // Horizontal seam cost
                step_cost += seam_cost(prev_cand, cand, role, config);

                // Variety penalty: discourage repeating the same fragment within the last 4 bars
                let mut rep_penalty = 0.0f32;
                for back in 1..=4usize {
                    if bar_idx >= back {
                        let prev_k_idx = node.path[bar_idx - back];
                        if bar_candidates[bar_idx - back][prev_k_idx].fragment_id == cand.fragment_id
                        {
                            rep_penalty += 1.2 / back as f32;
                        }
                    }
                }
                step_cost += config.w_variety * rep_penalty;

                // Vertical counterpoint cost against already-solved layers
                step_cost += vertical_cost(
                    cand,
                    Some(prev_cand),
                    role,
                    ref_bass.and_then(|b| b.get(bar_idx)),
                    ref_bass.and_then(|b| b.get(bar_idx - 1)),
                    ref_melody.and_then(|m| m.get(bar_idx)),
                    config,
                );

                let mut new_path = node.path.clone();
                new_path.push(c_idx);
                next_beam.push(BeamNode {
                    cost: node.cost + step_cost,
                    path: new_path,
                });
            }
        }

        next_beam.sort_by(|a, b| a.cost.partial_cmp(&b.cost).unwrap_or(std::cmp::Ordering::Equal));
        next_beam.truncate(beam_width);
        beam = next_beam;
    }

    let best = beam.into_iter().next().unwrap();
    let solved_bars = best
        .path
        .into_iter()
        .enumerate()
        .map(|(bar_idx, c_idx)| {
            let cand = &bar_candidates[bar_idx][c_idx];
            SolvedBar {
                bar_index: bar_idx,
                fragment_id: cand.fragment_id.clone(),
                octave_shift: cand.octave_shift,
                target_tension: template.target_tension(bar_idx),
                actual_tension: cand.tension.overall,
                allow_tail_glue: cand.allow_tail_glue,
                notes: cand.notes.clone(),
            }
        })
        .collect();

    Ok((solved_bars, best.cost))
}

fn unary_cost(
    cand: &RealizedCandidate,
    role: VoiceRole,
    target_tension: f32,
    config: &SolverConfig,
    rng: &mut StdRng,
) -> f32 {
    unary_cost_no_jitter(cand, role, target_tension, config)
        + rng.gen::<f32>() * config.temperature
}

fn unary_cost_no_jitter(
    cand: &RealizedCandidate,
    role: VoiceRole,
    target_tension: f32,
    config: &SolverConfig,
) -> f32 {
    let tension_diff = (cand.tension.overall - target_tension).abs();
    let mut cost = config.w_tension * tension_diff;

    // Tessitura penalty for straying outside comfortable instrument range
    let (low, high) = role.tessitura();
    let mut tess_pen = 0.0f32;
    if let Some(min_m) = cand.min_midi {
        if min_m < low {
            tess_pen += (low - min_m) as f32 / 6.0;
        }
    }
    if let Some(max_m) = cand.max_midi {
        if max_m > high {
            tess_pen += (max_m - high) as f32 / 6.0;
        }
    }
    cost += config.w_tessitura * tess_pen;
    cost
}

fn seam_cost(
    prev: &RealizedCandidate,
    next: &RealizedCandidate,
    role: VoiceRole,
    config: &SolverConfig,
) -> f32 {
    let (Some(exit), Some(entry)) = (prev.exit_midi, next.entry_midi) else {
        return 0.0;
    };
    let leap = (entry as i32 - exit as i32).abs();

    let raw = match role {
        VoiceRole::Bass => match leap {
            0 => 0.20,      // repeated bass note slightly less dynamic
            1..=2 => 0.0,   // stepwise bass
            3..=5 => 0.10,  // 3rd/4th/5th bass motion is very natural
            6 => 0.90,      // tritone leap
            7 => 0.12,      // perfect 5th is great in bass
            8..=12 => 0.55, // large leap
            _ => 1.2 + (leap - 12) as f32 * 0.15,
        },
        VoiceRole::Melody | VoiceRole::Accompaniment => match leap {
            0 => 0.22,      // flat unison across barline
            1..=2 => 0.0,   // stepwise — ideal voice leading
            3..=4 => 0.12,  // 3rd (also eligible for passing-tone glue!)
            5 => 0.25,      // perfect 4th
            6 => 1.10,      // tritone — avoid
            7 => 0.40,      // perfect 5th
            8..=11 => 0.95, // large dissonant leap
            12 => 0.70,     // octave leap
            _ => 1.4 + (leap - 12) as f32 * 0.2,
        },
    };

    config.w_seam * raw
}

fn vertical_cost(
    cand: &RealizedCandidate,
    prev_cand: Option<&RealizedCandidate>,
    role: VoiceRole,
    bass_now: Option<&SolvedBar>,
    bass_prev: Option<&SolvedBar>,
    melody_now: Option<&SolvedBar>,
    config: &SolverConfig,
) -> f32 {
    let mut pen = 0.0f32;

    if let Some(bass) = bass_now {
        // 1. Voice crossing check: keep Melody & Accompaniment above Bass
        if let (Some(c_min), Some(b_max)) = (cand.min_midi, bass.max_midi()) {
            if c_min < b_max {
                pen += 2.0 + (b_max - c_min) as f32 * 0.25;
            }
        }

        // 2. Outer-voice counterpoint for Melody vs Bass across the barline
        if role == VoiceRole::Melody {
            if let (Some(prev_m), Some(prev_b)) = (prev_cand, bass_prev) {
                if let (Some(m1), Some(m2), Some(b1), Some(b2)) = (
                    prev_m.exit_midi,
                    cand.entry_midi,
                    prev_b.exit_midi(),
                    bass.entry_midi(),
                ) {
                    let dm = m2 as i32 - m1 as i32;
                    let db = b2 as i32 - b1 as i32;
                    let int1 = (m1 as i32 - b1 as i32).rem_euclid(12);
                    let int2 = (m2 as i32 - b2 as i32).rem_euclid(12);

                    // Penalize parallel octaves (0 -> 0) and parallel fifths (7 -> 7) in similar motion
                    if dm != 0 && db != 0 && dm.signum() == db.signum() {
                        if (int1 == 0 && int2 == 0) || (int1 == 7 && int2 == 7) {
                            pen += 1.5;
                        }
                    }

                    // Reward contrary motion between outer voices
                    if dm != 0 && db != 0 && dm.signum() != db.signum() {
                        pen -= 0.15;
                    }
                }
            }
        }
    }

    // 3. Keep Accompaniment below Melody's high register (avoid obscuring melody)
    if role == VoiceRole::Accompaniment {
        if let (Some(acc_max), Some(mel)) = (cand.max_midi, melody_now) {
            if let Some(mel_min) = mel.min_midi() {
                if acc_max > mel_min + 2 {
                    pen += 0.8 + (acc_max - mel_min) as f32 * 0.12;
                }
            }
        }
    }

    config.w_counterpoint * pen
}
