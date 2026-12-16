//! Rich synthetic natural-language -> Wuerfel AIEP JSON dataset generator for `micro-ai`.

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn usize(&mut self, max: usize) -> usize {
        (self.next_u64() as usize) % max
    }

    fn bool(&mut self, pct: usize) -> bool {
        self.usize(100) < pct
    }

    fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        &slice[self.usize(slice.len())]
    }
}

const STYLES: &[(&str, &[&str])] = &[
    ("maestro", &["Maestro", "concert piano", "Maestro piano", "grand piano", "classical piano"]),
    ("fusion", &["fusion", "all-styles fusion", "mashup", "mixed style"]),
    ("classical", &["classical", "Mozart", "Classical Mozart", "Haydn"]),
    ("bach", &["Bach", "Bach invention", "baroque Bach"]),
    ("beethoven", &["Beethoven", "Beethoven symphonic", "symphonic Beethoven"]),
    ("chopin", &["Chopin", "Chopin nocturne", "romantic Chopin"]),
    ("mendelssohn", &["Mendelssohn", "Mendelssohn song", "song without words"]),
    ("debussy", &["Debussy", "Debussy impression", "impressionist Debussy"]),
    ("tchaikovsky", &["Tchaikovsky", "Tchaikovsky waltz", "Tchaikovsky dance", "ballet waltz"]),
    ("puccini", &["Puccini", "Puccini aria", "Puccini opera", "operatic Puccini"]),
    ("romantic", &["romantic", "Romantic nocturne"]),
    ("baroque", &["baroque", "Baroque sequence"]),
    ("jazz", &["jazz", "modal jazz", "Jazz"]),
    ("ambient", &["ambient", "ambient drift", "Ambient"]),
];

const KEYS: &[&str] = &[
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

const MODES: &[(&str, &[&str])] = &[
    ("major", &["major", "maj"]),
    ("minor", &["minor", "min", "natural minor"]),
    ("harmonic_minor", &["harmonic minor", "harmonic min"]),
    ("dorian", &["dorian", "Dorian"]),
    ("lydian", &["lydian", "Lydian"]),
    ("mixolydian", &["mixolydian", "Mixolydian"]),
];

const TIME_SIGS: &[(&str, &[&str])] = &[
    ("4/4", &["4/4", "in 4/4", "common time"]),
    ("3/4", &["3/4", "in 3/4", "waltz time"]),
    ("6/8", &["6/8", "in 6/8", "compound 6/8"]),
    ("2/4", &["2/4", "in 2/4", "march time"]),
    ("5/4", &["5/4", "in 5/4"]),
    ("7/8", &["7/8", "in 7/8"]),
];

const CURVES: &[(&str, &[&str])] = &[
    ("golden_ratio", &["golden ratio", "golden ratio arc", "phi climax"]),
    ("fibonacci", &["fibonacci", "fibonacci nested", "fibonacci tension"]),
    ("flat", &["flat", "flat tension", "even tension"]),
];

const VARIATIONS: &[(&str, &[&str])] = &[
    ("ornamented", &["ornamented variation", "ornamented 16th-note variation", "decorated variation", "ornamentation"]),
    ("parallel_mode", &["parallel mode variation", "parallel minor/major variation", "minore/maggiore variation", "flip mode variation"]),
    ("rhythmic_drive", &["rhythmic drive variation", "energetic variation", "driving variation", "faster rhythmic variation"]),
    ("inversion", &["melodic inversion variation", "inverted variation", "inversion variation", "upside-down melody variation"]),
    ("syncopated", &["syncopated variation", "syncopated 7ths variation", "jazzy syncopated variation"]),
    ("adagio_sparse", &["adagio variation", "sparse adagio variation", "slow nocturne variation", "tender slow variation"]),
];

const COUNTERPOINTS: &[(&str, &[&str])] = &[
    ("canon_octave", &["canon at the octave", "octave canon", "3-voice octave canon", "strict canon"]),
    ("canon_fifth", &["canon at the fifth", "fifth canon", "3-voice fifth canon", "tonal canon"]),
    ("mirror_canon", &["mirror canon", "mirror and augmentation canon", "inverted augmentation canon"]),
    ("fugue_3_voice", &["3-voice fugue", "three-voice fugue", "baroque fugue", "fugue with stretto"]),
];

const MOD_TARGETS: &[(&str, &[&str])] = &[
    ("dominant", &["dominant", "the dominant", "V"]),
    ("subdominant", &["subdominant", "the subdominant", "IV"]),
    ("relative", &["relative key", "relative minor", "relative major"]),
    ("chromatic_mediant", &["chromatic mediant", "the chromatic mediant", "bVI"]),
];

const CHORD_QUALITIES: &[(&str, &[&str])] = &[
    ("major", &["major", "maj"]),
    ("minor", &["minor", "min"]),
    ("diminished", &["diminished", "dim"]),
    ("dominant7", &["dominant 7th", "dom7", "7"]),
    ("major7", &["major 7th", "maj7"]),
    ("minor7", &["minor 7th", "min7"]),
    ("half_dim7", &["half diminished 7th", "m7b5"]),
    ("sus2", &["sus2"]),
    ("sus4", &["sus4"]),
    ("add9", &["add9"]),
];

const ROMAN_DEGREES: &[(u8, &[&str])] = &[
    (1, &["I", "1", "tonic"]),
    (2, &["ii", "2", "supertonic"]),
    (3, &["iii", "3", "mediant"]),
    (4, &["IV", "4", "subdominant"]),
    (5, &["V", "5", "dominant"]),
    (6, &["vi", "6", "submediant"]),
    (7, &["vii", "7", "leading tone"]),
];

const BPMS: &[u16] = &[
    56, 60, 64, 68, 72, 76, 80, 84, 88, 92, 96, 100, 104, 108, 112, 116, 120, 126, 132, 138, 144,
    152, 160, 168, 176,
];

const BARS: &[usize] = &[8, 12, 16, 24];

fn gen_compose(rng: &mut SplitMix64, is_add_section: bool) -> (String, String) {
    let (style_id, style_names) = *rng.pick(STYLES);
    let style_label = *rng.pick(style_names);
    let key = *rng.pick(KEYS);
    let (mode_id, mode_names) = *rng.pick(MODES);
    let mode_label = *rng.pick(mode_names);

    let include_key = rng.bool(88);
    let include_ts = rng.bool(55);
    let include_bpm = rng.bool(65);
    let include_bars = rng.bool(55);
    let include_curve = rng.bool(28);

    let (ts_id, ts_names) = *rng.pick(TIME_SIGS);
    let ts_label = *rng.pick(ts_names);
    let bpm = *rng.pick(BPMS);
    let bars = *rng.pick(BARS);
    let (curve_id, curve_names) = *rng.pick(CURVES);
    let curve_label = *rng.pick(curve_names);

    let verb = if is_add_section {
        *rng.pick(&[
            "add a new section:",
            "add a contrasting",
            "append a",
            "new section in",
            "add section",
        ])
    } else {
        *rng.pick(&[
            "compose a",
            "write a",
            "create a",
            "generate a",
            "make a",
            "",
        ])
    };

    let mut prompt_parts: Vec<String> = Vec::new();
    let mut head = String::new();
    if !verb.is_empty() {
        head.push_str(verb);
        head.push(' ');
    }
    if include_bars {
        head.push_str(&format!("{bars}-bar "));
    }
    head.push_str(style_label);
    if !is_add_section && rng.bool(35) {
        head.push_str(*rng.pick(&[" piece", " theme", " study", " section"]));
    }
    prompt_parts.push(head);

    if include_key {
        prompt_parts.push(format!("in {key} {mode_label}"));
    }
    if include_ts {
        if ts_label.starts_with("in ") {
            prompt_parts.push(ts_label.to_string());
        } else {
            prompt_parts.push(format!("{ts_label}"));
        }
    }
    if include_bpm {
        let bpm_phrase = match rng.usize(3) {
            0 => format!("at {bpm} bpm"),
            1 => format!("tempo {bpm}"),
            _ => format!("{bpm} bpm"),
        };
        prompt_parts.push(bpm_phrase);
    }
    if include_curve {
        prompt_parts.push(format!("with {curve_label}"));
    }

    let prompt = prompt_parts.join(" ");

    let cmd_name = if is_add_section { "add_section" } else { "compose" };
    let mut fields = vec![
        format!("\"cmd\":\"{cmd_name}\""),
        format!("\"style\":\"{style_id}\""),
    ];
    if include_key {
        fields.push(format!("\"key\":\"{key}\""));
        fields.push(format!("\"mode\":\"{mode_id}\""));
    }
    if include_ts {
        fields.push(format!("\"time_sig\":\"{ts_id}\""));
    }
    if include_bpm {
        fields.push(format!("\"bpm\":{bpm}"));
    }
    if include_bars {
        fields.push(format!("\"bars\":{bars}"));
    }
    if include_curve {
        fields.push(format!("\"curve\":\"{curve_id}\""));
    }

    let json = format!("{{{}}}", fields.join(","));
    (prompt, json)
}

fn gen_set_tempo(rng: &mut SplitMix64) -> (String, String) {
    let bpm = *rng.pick(BPMS);
    let prompt = match rng.usize(6) {
        0 => format!("set tempo to {bpm} bpm"),
        1 => format!("change tempo to {bpm}"),
        2 => format!("tempo {bpm} bpm"),
        3 => format!("bpm {bpm}"),
        4 => format!("play at {bpm} bpm"),
        _ => format!("speed {bpm} bpm"),
    };
    (prompt, format!("{{\"cmd\":\"set_tempo\",\"bpm\":{bpm}}}"))
}

fn gen_set_key(rng: &mut SplitMix64) -> (String, String) {
    let key = *rng.pick(KEYS);
    let (mode_id, mode_names) = *rng.pick(MODES);
    let mode_label = *rng.pick(mode_names);
    let prompt = match rng.usize(5) {
        0 => format!("set key to {key} {mode_label}"),
        1 => format!("change key to {key} {mode_label}"),
        2 => format!("transpose to {key} {mode_label}"),
        3 => format!("switch to {key} {mode_label}"),
        _ => format!("key {key} {mode_label}"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"set_key\",\"key\":\"{key}\",\"mode\":\"{mode_id}\"}}"),
    )
}

fn gen_set_time_sig(rng: &mut SplitMix64) -> (String, String) {
    let (ts_id, ts_names) = *rng.pick(TIME_SIGS);
    let ts_label = *rng.pick(ts_names);
    let prompt = match rng.usize(4) {
        0 => format!("set time signature to {ts_id}"),
        1 => format!("change meter to {ts_label}"),
        2 => format!("switch time signature to {ts_id}"),
        _ => format!("meter {ts_id}"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"set_time_sig\",\"time_sig\":\"{ts_id}\"}}"),
    )
}

fn gen_set_style(rng: &mut SplitMix64) -> (String, String) {
    let (style_id, style_names) = *rng.pick(STYLES);
    let style_label = *rng.pick(style_names);
    let prompt = match rng.usize(10) {
        0 => format!("switch style to {style_label}"),
        1 => format!("change composer to {style_label}"),
        2 => format!("use {style_label} style"),
        3 => format!("make it sound like {style_label}"),
        4 => format!("style {style_label}"),
        5 => format!("now try {style_label}"),
        6 => format!("change to {style_label}"),
        7 => format!("switch to {style_label}"),
        8 => format!("try {style_label} instead"),
        _ => format!("do {style_label} next"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"set_style\",\"style\":\"{style_id}\"}}"),
    )
}

fn gen_piano_melody(rng: &mut SplitMix64) -> (String, String) {
    let prompt = *rng.pick(&[
        "generate a piano melody",
        "ai piano melody",
        "improvise a concert piano melody",
        "write a new piano melody",
        "create a singing piano melody",
        "compose a neural piano tune",
        "new piano melody",
        "play a concert piano melody",
    ]);
    let temps = ["0.45", "0.55", "0.65"];
    let t = *rng.pick(&temps);
    (
        prompt.to_string(),
        format!("{{\"cmd\":\"generate_piano_melody\",\"temperature\":{t}}}"),
    )
}

fn gen_creative_mood(rng: &mut SplitMix64) -> (String, String) {
    // Evocative mood/scene descriptions -> expressive, varied Wuerfel compose specs
    let (prompts, style, mode, ts, bpms, curve, temp): (
        &[&str],
        &str,
        &str,
        &str,
        &[u16],
        &str,
        &str,
    ) = match rng.usize(10) {
        0 => (
            &[
                "something dreamy and floating",
                "moonlit water impression",
                "shimmering pastel clouds",
                "dreamy impressionist waltz",
                "gentle watery piano piece",
                "misty morning in Paris",
            ],
            "debussy",
            "lydian",
            "3/4",
            &[76, 80, 84, 88],
            "golden_ratio",
            "0.45",
        ),
        1 => (
            &[
                "something dramatic and stormy",
                "epic heroic symphony",
                "dark thunderous orchestra",
                "intense passionate drama",
                "fiery tragic battle theme",
                "powerful cinematic minor",
            ],
            "beethoven",
            "harmonic_minor",
            "4/4",
            &[120, 132, 138, 144],
            "golden_ratio",
            "0.45",
        ),
        2 => (
            &[
                "something sad and tender",
                "melancholic midnight rain",
                "lonely candlelit nocturne",
                "heartbroken slow piano",
                "gentle nostalgic longing",
                "bittersweet evening song",
            ],
            "chopin",
            "minor",
            "6/8",
            &[64, 68, 72, 76],
            "golden_ratio",
            "0.4",
        ),
        3 => (
            &[
                "passionate italian opera aria",
                "soaring romantic love theme",
                "sweeping emotional crescendo",
                "grand theatrical heartbreak",
                "expressive operatic melody",
            ],
            "puccini",
            "major",
            "4/4",
            &[76, 84, 88, 92],
            "golden_ratio",
            "0.45",
        ),
        4 => (
            &[
                "magical winter ballet waltz",
                "joyful swirling ballroom dance",
                "festive russian fairy tale",
                "enchanted music box waltz",
                "lively theatrical dance",
            ],
            "tchaikovsky",
            "major",
            "3/4",
            &[120, 126, 132, 138],
            "golden_ratio",
            "0.45",
        ),
        5 => (
            &[
                "bright sunny and playful",
                "elegant Viennese parlor",
                "cheerful classical minuet",
                "lighthearted mozart charm",
                "happy sparkling theme",
            ],
            "classical",
            "major",
            "4/4",
            &[112, 116, 120, 126],
            "golden_ratio",
            "0.4",
        ),
        6 => (
            &[
                "intricate cathedral counterpoint",
                "intellectual baroque study",
                "flowing harpsichord weave",
                "structured classical invention",
            ],
            "bach",
            "harmonic_minor",
            "4/4",
            &[96, 104, 108, 112],
            "fibonacci",
            "0.35",
        ),
        7 => (
            &[
                "cool late night jazz lounge",
                "smoky midnight groove",
                "relaxed urban modal jazz",
                "laid back coffeehouse jazz",
            ],
            "jazz",
            "dorian",
            "4/4",
            &[88, 96, 104, 112],
            "golden_ratio",
            "0.5",
        ),
        8 => (
            &[
                "peaceful ambient stargazing",
                "ethereal floating meditation",
                "calm sunrise horizon",
                "spacious quiet sanctuary",
            ],
            "ambient",
            "lydian",
            "4/4",
            &[60, 64, 68, 72],
            "flat",
            "0.4",
        ),
        _ => (
            &[
                "surprise me",
                "give me something creative",
                "something unexpected and wild",
                "try something completely different",
                "creative mashup of everything",
                "invent something bold",
                "concert hall showpiece",
            ],
            if rng.bool(50) { "fusion" } else { "maestro" },
            if rng.bool(50) { "major" } else { "minor" },
            if rng.bool(70) { "4/4" } else { "3/4" },
            &[96, 108, 116, 126],
            "fibonacci",
            "0.55",
        ),
    };

    let base_prompt = *rng.pick(prompts);
    let key = *rng.pick(KEYS);
    let bpm = *rng.pick(bpms);

    let include_key = rng.bool(40);
    let prompt = if include_key {
        format!("{base_prompt} in {key}")
    } else {
        base_prompt.to_string()
    };

    let json = format!(
        "{{\"cmd\":\"compose\",\"style\":\"{style}\",\"key\":\"{key}\",\"mode\":\"{mode}\",\"time_sig\":\"{ts}\",\"bpm\":{bpm},\"curve\":\"{curve}\",\"temperature\":{temp}}}"
    );
    (prompt, json)
}

fn gen_set_curve(rng: &mut SplitMix64) -> (String, String) {
    let (curve_id, curve_names) = *rng.pick(CURVES);
    let curve_label = *rng.pick(curve_names);
    let prompt = match rng.usize(4) {
        0 => format!("use {curve_label} curve"),
        1 => format!("set tension arc to {curve_label}"),
        2 => format!("switch tension to {curve_label}"),
        _ => format!("tension curve {curve_label}"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"set_curve\",\"curve\":\"{curve_id}\"}}"),
    )
}

fn gen_modulate(rng: &mut SplitMix64) -> (String, String) {
    let bar = 2 + rng.usize(15); // bars 2..=16
    if rng.bool(60) {
        let (target_id, target_names) = *rng.pick(MOD_TARGETS);
        let target_label = *rng.pick(target_names);
        let prompt = match rng.usize(5) {
            0 => format!("modulate to {target_label} at bar {bar}"),
            1 => format!("pivot to {target_label} on bar {bar}"),
            2 => format!("at bar {bar} modulate to {target_label}"),
            3 => format!("shift key to {target_label} at bar {bar}"),
            _ => format!("modulation to {target_label} bar {bar}"),
        };
        (
            prompt,
            format!("{{\"cmd\":\"modulate\",\"bar\":{bar},\"target\":\"{target_id}\"}}"),
        )
    } else {
        let key = *rng.pick(KEYS);
        let (mode_id, mode_names) = *rng.pick(MODES);
        let mode_label = *rng.pick(mode_names);
        let prompt = match rng.usize(4) {
            0 => format!("modulate to {key} {mode_label} at bar {bar}"),
            1 => format!("pivot to {key} {mode_label} on bar {bar}"),
            2 => format!("at bar {bar} change key to {key} {mode_label}"),
            _ => format!("modulate bar {bar} to {key} {mode_label}"),
        };
        (
            prompt,
            format!(
                "{{\"cmd\":\"modulate\",\"bar\":{bar},\"key\":\"{key}\",\"mode\":\"{mode_id}\"}}"
            ),
        )
    }
}

fn gen_add_variation(rng: &mut SplitMix64) -> (String, String) {
    let (kind_id, kind_names) = *rng.pick(VARIATIONS);
    let kind_label = *rng.pick(kind_names);
    let prompt = match rng.usize(5) {
        0 => format!("add a {kind_label}"),
        1 => format!("create an {kind_label}"),
        2 => format!("generate {kind_label}"),
        3 => format!("make a {kind_label}"),
        _ => format!("variation: {kind_label}"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"add_variation\",\"kind\":\"{kind_id}\"}}"),
    )
}

fn gen_add_counterpoint(rng: &mut SplitMix64) -> (String, String) {
    let (kind_id, kind_names) = *rng.pick(COUNTERPOINTS);
    let kind_label = *rng.pick(kind_names);
    let prompt = match rng.usize(5) {
        0 => format!("add a {kind_label}"),
        1 => format!("create a {kind_label}"),
        2 => format!("turn this into a {kind_label}"),
        3 => format!("generate {kind_label}"),
        _ => format!("counterpoint {kind_label}"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"add_counterpoint\",\"kind\":\"{kind_id}\"}}"),
    )
}

fn gen_set_chord(rng: &mut SplitMix64) -> (String, String) {
    let bar = 1 + rng.usize(16);
    let (deg, deg_names) = *rng.pick(ROMAN_DEGREES);
    let deg_label = *rng.pick(deg_names);
    let (q_id, q_names) = *rng.pick(CHORD_QUALITIES);
    let q_label = *rng.pick(q_names);
    let prompt = match rng.usize(4) {
        0 => format!("set bar {bar} chord to {deg_label} {q_label}"),
        1 => format!("change chord at bar {bar} to degree {deg} {q_label}"),
        2 => format!("bar {bar} chord {deg_label} {q_label}"),
        _ => format!("put a {deg_label} {q_label} chord on bar {bar}"),
    };
    (
        prompt,
        format!(
            "{{\"cmd\":\"set_chord\",\"bar\":{bar},\"degree\":{deg},\"quality\":\"{q_id}\"}}"
        ),
    )
}

fn gen_reroll(rng: &mut SplitMix64) -> (String, String) {
    if rng.bool(45) {
        let temps = ["0.2", "0.35", "0.5", "0.7", "0.85"];
        let t = *rng.pick(&temps);
        let prompt = match rng.usize(3) {
            0 => format!("reroll with temperature {t}"),
            1 => format!("roll the dice at temperature {t}"),
            _ => format!("new permutation temperature {t}"),
        };
        (
            prompt,
            format!("{{\"cmd\":\"reroll\",\"temperature\":{t}}}"),
        )
    } else {
        let prompt = *rng.pick(&[
            "roll the dice",
            "reroll",
            "try another permutation",
            "give me a fresh take",
            "randomize fragments",
            "reshuffle this section",
        ]);
        (prompt.to_string(), "{\"cmd\":\"reroll\"}".to_string())
    }
}

fn gen_duplicate_section(rng: &mut SplitMix64) -> (String, String) {
    let prompt = *rng.pick(&[
        "duplicate section",
        "duplicate this section as A prime",
        "add a varied reprise",
        "copy section with new roll",
        "repeat section with variation",
    ]);
    (
        prompt.to_string(),
        "{\"cmd\":\"duplicate_section\"}".to_string(),
    )
}

fn gen_select_section(rng: &mut SplitMix64) -> (String, String) {
    let idx = 1 + rng.usize(6);
    let prompt = match rng.usize(3) {
        0 => format!("select section {idx}"),
        1 => format!("go to section {idx}"),
        _ => format!("switch to section {idx}"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"select_section\",\"index\":{idx}}}"),
    )
}

#[allow(dead_code)]
fn gen_set_temperature(rng: &mut SplitMix64) -> (String, String) {
    let temps = ["0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.75", "0.9"];
    let t = *rng.pick(&temps);
    let prompt = match rng.usize(3) {
        0 => format!("set temperature to {t}"),
        1 => format!("temperature {t}"),
        _ => format!("set randomness to {t}"),
    };
    (
        prompt,
        format!("{{\"cmd\":\"set_temperature\",\"temperature\":{t}}}"),
    )
}

/// Generates `count` deterministic synthetic `(prompt, aiep_json)` training pairs.
pub fn generate_wuerfel_dataset(count: usize, seed: u64) -> Vec<(String, String)> {
    let mut rng = SplitMix64::new(seed);
    let mut out = Vec::with_capacity(count);

    for _ in 0..count {
        let r = rng.usize(100);
        let pair = if r < 26 {
            gen_compose(&mut rng, false)
        } else if r < 40 {
            gen_creative_mood(&mut rng)
        } else if r < 46 {
            gen_compose(&mut rng, true)
        } else if r < 56 {
            gen_set_style(&mut rng)
        } else if r < 64 {
            gen_modulate(&mut rng)
        } else if r < 71 {
            gen_add_variation(&mut rng)
        } else if r < 77 {
            gen_add_counterpoint(&mut rng)
        } else if r < 82 {
            gen_piano_melody(&mut rng)
        } else if r < 86 {
            gen_set_tempo(&mut rng)
        } else if r < 90 {
            gen_set_key(&mut rng)
        } else if r < 93 {
            gen_set_time_sig(&mut rng)
        } else if r < 95 {
            gen_set_chord(&mut rng)
        } else if r < 97 {
            gen_set_curve(&mut rng)
        } else if r < 98 {
            gen_reroll(&mut rng)
        } else if r < 99 {
            gen_duplicate_section(&mut rng)
        } else {
            gen_select_section(&mut rng)
        };
        out.push(pair);
    }

    out
}
