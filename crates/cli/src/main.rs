use clap::{Parser, ValueEnum};
use std::path::PathBuf;
use std::str::FromStr;
use wuerfel_engine::{
    solve, CompositionSpec, FragmentLibrary, Key, Mode, PieceTemplate, PitchClass, SolverConfig,
    StylePack, TimeSignature, VoiceRole,
};
use wuerfel_output::{write_midi_file, GmInstrumentMap};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StyleArg {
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

impl From<StyleArg> for StylePack {
    fn from(s: StyleArg) -> Self {
        match s {
            StyleArg::Maestro => Self::Maestro,
            StyleArg::Fusion => Self::Fusion,
            StyleArg::Classical => Self::Classical,
            StyleArg::Bach => Self::Bach,
            StyleArg::Beethoven => Self::Beethoven,
            StyleArg::Chopin => Self::Chopin,
            StyleArg::Mendelssohn => Self::Mendelssohn,
            StyleArg::Debussy => Self::Debussy,
            StyleArg::Tchaikovsky => Self::Tchaikovsky,
            StyleArg::Puccini => Self::Puccini,
            StyleArg::Romantic => Self::Romantic,
            StyleArg::Baroque => Self::Baroque,
            StyleArg::Jazz => Self::Jazz,
            StyleArg::Ambient => Self::Ambient,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FormArg {
    /// Use the default form for the chosen --style
    Auto,
    /// 16-bar All-Styles Fusion (Fibonacci 3+5+8)
    Fusion16,
    /// 8-bar Mozart-style period with Golden Ratio climax (bar 5-6)
    Classical8,
    /// 16-bar Fibonacci phrase structure (3 + 5 + 8 bars) with nested tension arcs
    Fibonacci16,
    /// 12-bar J.S. Bach Invention / Goldberg ground-bass arc
    Bach12,
    /// 16-bar Beethoven Symphonic exposition
    Beethoven16,
    /// 16-bar Chopin Piano Nocturne
    Chopin16,
    /// 16-bar Mendelssohn Song Without Words
    Mendelssohn16,
    /// 16-bar Debussy Impressionist canvas
    Debussy16,
    /// 16-bar Tchaikovsky Ballet Waltz (3/4)
    Tchaikovsky16,
    /// 16-bar Puccini Italian Opera Aria
    Puccini16,
    /// 16-bar Classical Romantic Nocturne/Ballade with deceptive climax
    Romantic16,
    /// 12-bar Baroque circle-of-fifths sequence
    Baroque12,
    /// 12-bar Jazz/Modal ii7-V7-Imaj7 progression
    Jazz12,
    /// 16-bar Ambient/Minimalist modal drift
    Ambient16,
}

#[derive(Parser, Debug)]
#[command(
    name = "wuerfel",
    about = "Glass-box combinatorial & proportional music composition engine"
)]
struct Args {
    /// Built-in harmonic style DNA pack
    #[arg(long, value_enum, default_value_t = StyleArg::Classical)]
    style: StyleArg,

    /// Musical form / macro-architecture preset (ignored if --template is provided)
    #[arg(long, value_enum, default_value_t = FormArg::Auto)]
    form: FormArg,

    /// Load a custom TOML/JSON composition spec (custom chords, curve, and solver weights)
    #[arg(long)]
    template: Option<PathBuf>,

    /// Key tonic (e.g., C, D, F#, Bb)
    #[arg(long, default_value = "C")]
    key: String,

    /// Scale mode (major, minor, harmonic_minor, dorian, lydian, mixolydian)
    #[arg(long, default_value = "major")]
    mode: String,

    /// Tempo in BPM (overrides preset/template BPM)
    #[arg(long)]
    bpm: Option<u16>,

    /// Time signature (e.g., 4/4, 3/4, 6/8, 2/4, 5/4, 7/8)
    #[arg(long = "time-sig")]
    time_sig: Option<String>,

    /// RNG seed for reproducible Mozart-style dice rolls
    #[arg(long)]
    seed: Option<u64>,

    /// Dice-roll randomness temperature (0.0 = deterministic optimum, 0.2 = balanced, 0.5 = wild)
    #[arg(long)]
    temperature: Option<f32>,

    /// Beam search width
    #[arg(long)]
    beam_width: Option<usize>,

    /// Solver weight: tension curve tracking
    #[arg(long)]
    w_tension: Option<f32>,

    /// Solver weight: horizontal voice-leading smoothness across barlines
    #[arg(long)]
    w_seam: Option<f32>,

    /// Solver weight: staying inside each voice's comfortable tessitura
    #[arg(long)]
    w_tessitura: Option<f32>,

    /// Solver weight: avoiding immediate fragment repetition
    #[arg(long)]
    w_variety: Option<f32>,

    /// Solver weight: outer-voice counterpoint (anti-crossing, anti-parallels, contrary motion)
    #[arg(long)]
    w_counterpoint: Option<f32>,

    /// Optional extra TOML/JSON fragment library file to merge with the style pool
    #[arg(long)]
    library: Option<PathBuf>,

    /// Lock a melody fragment at a 1-indexed bar (format: BAR=FRAGMENT_ID, repeatable)
    #[arg(long = "lock-melody")]
    lock_melody: Vec<String>,

    /// Insert a pivot-chord key change at a 1-indexed bar (format: BAR:KEY:MODE, e.g. 9:G:major)
    #[arg(long = "modulate")]
    modulate: Vec<String>,

    /// Output Standard MIDI file path
    #[arg(short, long, default_value = "composition.mid")]
    output: PathBuf,

    /// Audition immediately using a .sf2 SoundFont file
    #[arg(long)]
    soundfont: Option<PathBuf>,

    /// Disable passing-tone micro-glue across barlines
    #[arg(long)]
    no_glue: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let (style, mut template, mut config, spec_instruments) = if let Some(tpl_path) = &args.template
    {
        let spec = CompositionSpec::from_file(tpl_path)?;
        (spec.style, spec.template, spec.solver, spec.instruments)
    } else {
        let style: StylePack = args.style.into();
        let tonic = PitchClass::from_str(&args.key)?;
        let mode = Mode::from_str(&args.mode)?;
        let key = Key::new(tonic, mode);

        let template = match args.form {
            FormArg::Auto => match style {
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
            },
            FormArg::Fusion16 => PieceTemplate::fusion_16_bar(key),
            FormArg::Classical8 => PieceTemplate::classical_8_bar(key),
            FormArg::Fibonacci16 => PieceTemplate::fibonacci_16_bar(key),
            FormArg::Bach12 => PieceTemplate::bach_invention_12_bar(key),
            FormArg::Beethoven16 => PieceTemplate::beethoven_symphonic_16_bar(key),
            FormArg::Chopin16 => PieceTemplate::chopin_nocturne_16_bar(key),
            FormArg::Mendelssohn16 => PieceTemplate::mendelssohn_song_16_bar(key),
            FormArg::Debussy16 => PieceTemplate::debussy_impression_16_bar(key),
            FormArg::Tchaikovsky16 => PieceTemplate::tchaikovsky_dance_16_bar(key),
            FormArg::Puccini16 => PieceTemplate::puccini_aria_16_bar(key),
            FormArg::Romantic16 => PieceTemplate::romantic_16_bar(key),
            FormArg::Baroque12 => PieceTemplate::baroque_12_bar(key),
            FormArg::Jazz12 => PieceTemplate::jazz_12_bar(key),
            FormArg::Ambient16 => PieceTemplate::ambient_16_bar(key),
        };
        (style, template, SolverConfig::default(), None)
    };

    if let Some(bpm) = args.bpm {
        template.bpm = bpm;
    }
    if let Some(ts_str) = &args.time_sig {
        template.time_signature = TimeSignature::from_str(ts_str)?;
    }
    if let Some(seed) = args.seed {
        config.seed = seed;
    }
    if let Some(temp) = args.temperature {
        config.temperature = temp;
    }
    if let Some(bw) = args.beam_width {
        config.beam_width = bw;
    }
    if let Some(w) = args.w_tension {
        config.w_tension = w;
    }
    if let Some(w) = args.w_seam {
        config.w_seam = w;
    }
    if let Some(w) = args.w_tessitura {
        config.w_tessitura = w;
    }
    if let Some(w) = args.w_variety {
        config.w_variety = w;
    }
    if let Some(w) = args.w_counterpoint {
        config.w_counterpoint = w;
    }
    if args.no_glue {
        config.enable_glue = false;
    }

    for spec in &args.lock_melody {
        let (bar_str, frag_id) = spec
            .split_once('=')
            .ok_or_else(|| format!("invalid --lock-melody '{spec}', expected BAR=FRAGMENT_ID"))?;
        let bar_1: usize = bar_str.parse()?;
        if bar_1 == 0 || bar_1 > template.bars.len() {
            return Err(format!(
                "bar {bar_1} out of range (1..={})",
                template.bars.len()
            )
            .into());
        }
        template.bars[bar_1 - 1].lock(VoiceRole::Melody, frag_id);
    }

    for spec in &args.modulate {
        let parts: Vec<&str> = spec.split(':').collect();
        if parts.len() != 3 {
            return Err(format!("invalid --modulate '{spec}', expected BAR:KEY:MODE (e.g. 9:G:major)").into());
        }
        let bar_1: usize = parts[0].parse()?;
        if bar_1 == 0 || bar_1 > template.bars.len() {
            return Err(format!("modulation bar {bar_1} out of range (1..={})", template.bars.len()).into());
        }
        let target_key = Key::new(PitchClass::from_str(parts[1])?, Mode::from_str(parts[2])?);
        let msg = template.apply_pivot_modulation(bar_1 - 1, target_key);
        println!("{msg}");
    }

    let mut lib = FragmentLibrary::for_style(style);
    if let Some(lib_path) = &args.library {
        let extra = FragmentLibrary::from_file(lib_path)?;
        lib.merge(extra);
    }

    let comp = solve(&template, &lib, &config)?;
    println!("{}", comp.summary_table());

    let instruments = spec_instruments
        .map(GmInstrumentMap::from_tuple)
        .unwrap_or_else(|| GmInstrumentMap::for_style(style));

    write_midi_file(&comp, &args.output, instruments)?;
    println!("Wrote MIDI to {}", args.output.display());

    if let Some(sf_path) = &args.soundfont {
        println!("Playing via SoundFont {} ...", sf_path.display());
        wuerfel_output::play_composition(&comp, sf_path, instruments)?;
    }

    Ok(())
}
