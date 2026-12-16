use crate::arc::PieceTemplate;
use crate::realize::MidiNoteEvent;
use crate::solver::SolvedBar;
use crate::theory::{Tick, PPQN};

/// Runs the post-selection micro-glue pass on a voice track:
/// 1. Clamps all note durations to stay strictly within each bar boundary (no stuck/overlapping MIDI).
/// 2. Optionally bridges 3–4 semitone melodic seams by splitting a sufficiently long final note
///    and inserting a diatonic passing tone in that bar's effective key.
///
/// Returns the number of passing-tone glue edits inserted.
pub fn apply_micro_glue(
    bars: &mut [SolvedBar],
    template: &PieceTemplate,
    bar_ticks: Tick,
    enable_passing_tones: bool,
) -> usize {
    // Pass A: Articulation & boundary guard on every bar.
    for bar in bars.iter_mut() {
        for note in &mut bar.notes {
            let max_dur = bar_ticks.saturating_sub(note.offset);
            if note.duration > max_dur {
                note.duration = max_dur.max(1);
            }
        }
    }

    if !enable_passing_tones || bars.len() < 2 {
        return 0;
    }

    // Pass B: Passing-tone bridge across barlines.
    let mut edits = 0usize;
    for i in 0..(bars.len() - 1) {
        if !bars[i].allow_tail_glue {
            continue;
        }
        let next_entry = match bars[i + 1].notes.first() {
            Some(n) => n.midi,
            None => continue,
        };
        let last_note = match bars[i].notes.last().cloned() {
            Some(n) => n,
            None => continue,
        };

        // Only split if the last note is at least 1 beat long and reaches near the barline.
        let ends_near_barline = last_note.offset + last_note.duration + (PPQN / 4) >= bar_ticks;
        if last_note.duration < PPQN || !ends_near_barline {
            continue;
        }

        let bar_key = template.effective_key(i);
        if let Some(passing_midi) = bar_key.diatonic_passing_tone(last_note.midi, next_entry) {
            // Split off an eighth-note (PPQN / 2) tail for the passing tone.
            let bridge_dur = PPQN / 2;
            let main_dur = last_note.duration - bridge_dur;
            if main_dur >= PPQN / 2 {
                if let Some(tail) = bars[i].notes.last_mut() {
                    tail.duration = main_dur;
                }
                bars[i].notes.push(MidiNoteEvent {
                    offset: last_note.offset + main_dur,
                    duration: bridge_dur,
                    midi: passing_midi,
                    velocity: last_note.velocity.saturating_sub(6).max(40),
                });
                edits += 1;
            }
        }
    }

    edits
}
