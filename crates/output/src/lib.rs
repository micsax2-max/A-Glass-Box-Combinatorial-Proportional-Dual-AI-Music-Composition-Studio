pub mod midi;

#[cfg(feature = "audio")]
pub mod synth;

pub use midi::{
    to_midi_bytes, to_midi_bytes_with_expression, work_to_midi_bytes,
    work_to_midi_bytes_with_expression, write_midi_file, GmInstrumentMap, MidiError,
    MidiExpression,
};

#[cfg(feature = "audio")]
pub use synth::{play_composition, AudioError};
