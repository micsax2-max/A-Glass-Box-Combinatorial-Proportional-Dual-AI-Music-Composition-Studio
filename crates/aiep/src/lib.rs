pub mod bridge;
pub mod dataset;
pub mod engine;
pub mod midi_miner;
pub mod piano_ai;
pub mod spec;

pub use bridge::{resolve_model_path, WuerfelAiCompiler};
pub use engine::{AiepSection, WuerfelAiepEngine};
pub use piano_ai::{
    apply_dynamic_phrasing, resolve_piano_model_path, PianoGenOptions, WuerfelPianoGenerator,
};
pub use spec::{
    apply_curve_name, parse_chord_quality, parse_counterpoint_kind, parse_mode, parse_pitch_class,
    parse_style, parse_time_sig, parse_variation_kind, resolve_modulation_key, template_for_style,
    ModulateSpec, SectionSpec, WuerfelCommand, WuerfelScene, SCHEMA,
};
