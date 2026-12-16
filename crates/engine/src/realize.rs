use crate::fragment::{Fragment, FragmentId, TensionMetrics};
use crate::theory::{Chord, Key, Tick};
use serde::{Deserialize, Serialize};

/// A concrete note event with bar-local (or piece-global) tick offsets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiNoteEvent {
    pub offset: Tick,
    pub duration: Tick,
    pub midi: u8,
    pub velocity: u8,
}

/// A fragment realized against a specific `(Key, Chord, octave_shift)` context,
/// pre-computing pitch boundaries for fast beam-search scoring.
#[derive(Debug, Clone)]
pub struct RealizedCandidate {
    pub fragment_id: FragmentId,
    pub octave_shift: i8,
    pub tension: TensionMetrics,
    pub allow_tail_glue: bool,
    pub notes: Vec<MidiNoteEvent>,
    pub entry_midi: Option<u8>,
    pub exit_midi: Option<u8>,
    pub min_midi: Option<u8>,
    pub max_midi: Option<u8>,
}

/// Realizes a relative `Fragment` into concrete `MidiNoteEvent`s for a bar.
pub fn realize_fragment(
    fragment: &Fragment,
    key: &Key,
    chord: &Chord,
    octave_shift: i8,
    bar_ticks: Tick,
) -> RealizedCandidate {
    let base_oct = fragment.role.base_octave();
    let mut notes = Vec::with_capacity(fragment.notes.len());

    for rn in &fragment.notes {
        if rn.offset >= bar_ticks {
            continue;
        }
        if let Some(midi) = rn.pitch.resolve(key, chord, base_oct, rn.octave_offset + octave_shift) {
            let max_dur = bar_ticks.saturating_sub(rn.offset);
            let mut dur = rn.duration.min(max_dur).max(1);
            // If this is a sustained pad/pedal note spanning most of the fragment and the bar is longer
            // (e.g. 5/4 = 2400 ticks with a 1920-tick fragment), extend it to fill the bar cleanly.
            if bar_ticks > fragment.length
                && rn.offset == 0
                && rn.duration + 120 >= fragment.length
            {
                dur = bar_ticks.saturating_sub(40).max(1);
            }
            notes.push(MidiNoteEvent {
                offset: rn.offset,
                duration: dur,
                midi,
                velocity: rn.velocity.clamp(1, 127),
            });
        }
    }

    // For longer meters (e.g., 5/4 = 2400 ticks) when the fragment is shorter (e.g., 1920 ticks)
    // and not a single sustained whole-bar pad, repeat the opening motif into the remaining ticks
    // so there is no dead silent beat at the end of the bar.
    if bar_ticks > fragment.length && fragment.length > 0 {
        let already_fills_tail = notes
            .iter()
            .any(|n| n.offset + n.duration + 120 >= bar_ticks);
        if !already_fills_tail {
            let extra_start = fragment.length;
            let extra_span = bar_ticks - extra_start;
            let mut tail_notes = Vec::new();
            for rn in &fragment.notes {
                if rn.offset >= extra_span {
                    continue;
                }
                if let Some(midi) =
                    rn.pitch
                        .resolve(key, chord, base_oct, rn.octave_offset + octave_shift)
                {
                    let offset = extra_start + rn.offset;
                    let max_dur = bar_ticks.saturating_sub(offset);
                    let dur = rn.duration.min(max_dur).max(1);
                    tail_notes.push(MidiNoteEvent {
                        offset,
                        duration: dur,
                        midi,
                        velocity: rn.velocity.saturating_sub(4).clamp(1, 127),
                    });
                }
            }
            notes.extend(tail_notes);
        }
    }

    notes.sort_by_key(|n| (n.offset, n.midi));

    let entry_midi = notes.first().map(|n| n.midi);
    let exit_midi = notes.last().map(|n| n.midi);
    let min_midi = notes.iter().map(|n| n.midi).min();
    let max_midi = notes.iter().map(|n| n.midi).max();

    RealizedCandidate {
        fragment_id: fragment.id.clone(),
        octave_shift,
        tension: fragment.effective_tension(),
        allow_tail_glue: fragment.allow_tail_glue,
        notes,
        entry_midi,
        exit_midi,
        min_midi,
        max_midi,
    }
}
