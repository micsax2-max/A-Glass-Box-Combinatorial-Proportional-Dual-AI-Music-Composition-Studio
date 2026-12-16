use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use wuerfel_engine::{
    midi_to_name, Chord, ChordQuality, FragmentLibrary, PieceTemplate, SolvedComposition, VoiceRole,
};

/// Actions emitted by user interaction with the Combinatorial Matrix.
pub enum MatrixAction {
    SelectBar(usize),
    ToggleLock(usize, VoiceRole),
    SwapFragment(usize, VoiceRole, String),
}

/// Formats a Chord as a concise Hookpad-style Roman numeral badge (e.g., "I", "iv", "V7", "vi").
pub fn chord_roman_badge(chord: &Chord) -> String {
    let base = match chord.root_degree % 7 {
        0 => "I",
        1 => "II",
        2 => "III",
        3 => "IV",
        4 => "V",
        5 => "VI",
        _ => "VII",
    };
    let numeral = match chord.quality {
        ChordQuality::Minor | ChordQuality::Minor7 | ChordQuality::Diminished | ChordQuality::HalfDiminished7 => {
            base.to_ascii_lowercase()
        }
        _ => base.to_string(),
    };
    let suffix = match chord.quality {
        ChordQuality::Major | ChordQuality::Minor => "",
        ChordQuality::Diminished => "°",
        ChordQuality::Augmented => "+",
        ChordQuality::Dominant7 => "7",
        ChordQuality::Major7 => "maj7",
        ChordQuality::Minor7 => "7",
        ChordQuality::HalfDiminished7 => "ø7",
        ChordQuality::Sus2 => "sus2",
        ChordQuality::Sus4 => "sus4",
        ChordQuality::Add9 => "add9",
    };
    format!("{numeral}{suffix}")
}

/// Maps tension `0.0..=1.0` to a smooth visual heat color (cool indigo -> amber -> warm crimson).
pub fn tension_color(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        let u = t * 2.0;
        Color32::from_rgb(
            (40.0 + u * 150.0) as u8,
            (90.0 + u * 75.0) as u8,
            (165.0 - u * 95.0) as u8,
        )
    } else {
        let u = (t - 0.5) * 2.0;
        Color32::from_rgb(
            (190.0 + u * 40.0) as u8,
            (165.0 - u * 105.0) as u8,
            (70.0 - u * 20.0) as u8,
        )
    }
}

/// Draws the proportional tension arc sparkline above the combinatorial matrix.
pub fn draw_tension_sparkline(
    ui: &mut Ui,
    template: &PieceTemplate,
    comp: &SolvedComposition,
    play_progress: Option<f32>,
) {
    let desired = Vec2::new(ui.available_width().max(320.0), 68.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 6.0, Color32::from_rgb(20, 23, 31));
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, Color32::from_rgb(48, 54, 70)));

    let pad_x = 18.0;
    let pad_y = 10.0;
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + pad_x, rect.top() + pad_y),
        Pos2::new(rect.right() - pad_x, rect.bottom() - pad_y),
    );

    // Golden ratio vertical guide at 61.8%
    let phi_x = inner.left() + inner.width() * 0.618;
    painter.line_segment(
        [Pos2::new(phi_x, inner.top()), Pos2::new(phi_x, inner.bottom())],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 200, 75, 110)),
    );
    painter.text(
        Pos2::new(phi_x + 4.0, inner.top() + 1.0),
        egui::Align2::LEFT_TOP,
        "Phi 61.8%",
        egui::FontId::proportional(10.0),
        Color32::from_rgb(245, 200, 75),
    );

    // Target tension curve (gold)
    let samples = 64;
    let mut target_pts = Vec::with_capacity(samples + 1);
    for i in 0..=samples {
        let p = i as f32 / samples as f32;
        let t = template.curve.eval(p);
        let x = inner.left() + p * inner.width();
        let y = inner.bottom() - t * inner.height();
        target_pts.push(Pos2::new(x, y));
    }
    painter.add(egui::Shape::line(
        target_pts,
        Stroke::new(2.0_f32, Color32::from_rgb(245, 198, 70)),
    ));

    // Realized melody tension per bar (cyan polyline + dots)
    if let Some(mel) = comp.tracks.get(&VoiceRole::Melody) {
        let n = mel.len().max(1);
        let mut actual_pts = Vec::with_capacity(n);
        for (i, bar) in mel.iter().enumerate() {
            let p = if n == 1 {
                0.0
            } else {
                i as f32 / (n - 1) as f32
            };
            let x = inner.left() + p * inner.width();
            let y = inner.bottom() - bar.actual_tension.clamp(0.0, 1.0) * inner.height();
            actual_pts.push(Pos2::new(x, y));
        }
        if actual_pts.len() >= 2 {
            painter.add(egui::Shape::line(
                actual_pts.clone(),
                Stroke::new(1.6_f32, Color32::from_rgb(76, 209, 232)),
            ));
        }
        for pt in actual_pts {
            painter.circle_filled(pt, 3.2, Color32::from_rgb(76, 209, 232));
        }
    }

    // Playhead indicator
    if let Some(prog) = play_progress {
        let px = inner.left() + prog * inner.width();
        painter.line_segment(
            [Pos2::new(px, rect.top()), Pos2::new(px, rect.bottom())],
            Stroke::new(2.0_f32, Color32::from_rgb(255, 105, 97)),
        );
    }

    // Legend
    painter.text(
        Pos2::new(rect.left() + 8.0, rect.top() + 3.0),
        egui::Align2::LEFT_TOP,
        "Tension Arc:  — Target   • Melody Realized",
        egui::FontId::proportional(10.5),
        Color32::from_rgb(175, 185, 205),
    );
}

/// Draws the interactive Combinatorial Matrix (columns = bars, rows = Melody / Accompaniment / Bass).
pub fn draw_combinatorial_matrix(
    ui: &mut Ui,
    template: &PieceTemplate,
    comp: &SolvedComposition,
    library: &FragmentLibrary,
    selected_bar: usize,
    play_progress: Option<f32>,
) -> Vec<MatrixAction> {
    let mut actions = Vec::new();
    let num_bars = template.bars.len();
    let active_play_bar = play_progress.map(|p| ((p * num_bars as f32) as usize).min(num_bars - 1));

    egui::ScrollArea::horizontal()
        .id_salt("matrix_scroll")
        .show(ui, |ui| {
            egui::Grid::new("wuerfel_matrix_grid")
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    // Header row: corner + Bar columns
                    ui.label(RichText::new("Voice \\ Bar").strong().color(Color32::from_rgb(160, 170, 190)));
                    for (i, slot) in template.bars.iter().enumerate() {
                        let is_sel = i == selected_bar;
                        let is_playing = active_play_bar == Some(i);
                        let bg = if is_playing {
                            Color32::from_rgb(95, 45, 55)
                        } else if is_sel {
                            Color32::from_rgb(45, 72, 110)
                        } else if slot.key_override.is_some() {
                            Color32::from_rgb(76, 48, 108)
                        } else if slot.is_pivot {
                            Color32::from_rgb(94, 72, 34)
                        } else {
                            Color32::from_rgb(28, 32, 42)
                        };
                        let mod_tag = if let Some(k) = slot.key_override {
                            format!(" [{}]", k.tonic)
                        } else if slot.is_pivot {
                            " [PIV]".to_string()
                        } else {
                            String::new()
                        };
                        let label = format!(
                            "{}{} {}{}",
                            i + 1,
                            if slot.phrase_end { "*" } else { "" },
                            chord_roman_badge(&slot.chord),
                            mod_tag
                        );
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .strong()
                                .size(12.5)
                                .color(Color32::WHITE),
                        )
                        .fill(bg)
                        .min_size(Vec2::new(112.0, 26.0));
                        if ui.add(btn).on_hover_text("Click to edit this bar below").clicked() {
                            actions.push(MatrixAction::SelectBar(i));
                        }
                    }
                    ui.end_row();

                    // Voice rows
                    for (role, role_label) in [
                        (VoiceRole::Melody, "Melody"),
                        (VoiceRole::Accompaniment, "Accomp"),
                        (VoiceRole::Bass, "Bass"),
                    ] {
                        ui.label(RichText::new(role_label).strong().size(13.0));
                        let track = comp.tracks.get(&role);

                        for (i, slot) in template.bars.iter().enumerate() {
                            let is_locked = slot.locked.contains_key(&role);
                            let solved = track.and_then(|t| t.get(i));
                            let (frag_id, tension, range_str) = match solved {
                                Some(sb) => {
                                    let e = sb.entry_midi().map(midi_to_name).unwrap_or("-".into());
                                    let x = sb.exit_midi().map(midi_to_name).unwrap_or("-".into());
                                    (sb.fragment_id.clone(), sb.actual_tension, format!("{e}->{x}"))
                                }
                                None => ("-".to_string(), 0.0, String::new()),
                            };

                            let tint = tension_color(tension);
                            let fill = Color32::from_rgba_unmultiplied(
                                tint.r() / 3 + 14,
                                tint.g() / 3 + 14,
                                tint.b() / 3 + 18,
                                255,
                            );
                            let border = if i == selected_bar {
                                Stroke::new(1.8_f32, Color32::from_rgb(100, 195, 255))
                            } else if is_locked {
                                Stroke::new(1.4_f32, Color32::from_rgb(245, 198, 70))
                            } else {
                                Stroke::new(1.0_f32, Color32::from_rgb(52, 58, 74))
                            };

                            egui::Frame::none()
                                .fill(fill)
                                .stroke(border)
                                .rounding(5.0)
                                .inner_margin(5.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(102.0);
                                    ui.set_max_width(112.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            let short_name = short_frag_label(&frag_id);
                                            if ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(short_name)
                                                            .size(11.0)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .sense(Sense::click()),
                                                )
                                                .on_hover_text(&frag_id)
                                                .clicked()
                                            {
                                                actions.push(MatrixAction::SelectBar(i));
                                            }
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let lock_icon = if is_locked { "L" } else { "·" };
                                                    let lock_color = if is_locked {
                                                        Color32::from_rgb(245, 198, 70)
                                                    } else {
                                                        Color32::from_rgb(130, 140, 160)
                                                    };
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(lock_icon)
                                                                    .size(10.0)
                                                                    .strong()
                                                                    .color(lock_color),
                                                            )
                                                            .frame(false),
                                                        )
                                                        .on_hover_text(if is_locked {
                                                            "Locked — click to unlock"
                                                        } else {
                                                            "Click to lock this fragment"
                                                        })
                                                        .clicked()
                                                    {
                                                        actions.push(MatrixAction::ToggleLock(
                                                            i, role,
                                                        ));
                                                    }
                                                },
                                            );
                                        });

                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("T:{:.2}", tension))
                                                    .size(10.0)
                                                    .color(tint),
                                            );
                                            ui.label(
                                                RichText::new(&range_str)
                                                    .size(10.0)
                                                    .color(Color32::from_rgb(185, 195, 210)),
                                            );
                                        });

                                        // Quick fragment swap dropdown on the selected bar
                                        if i == selected_bar {
                                            let mut cands =
                                                library.candidates(role, slot.function);
                                            if cands.is_empty() {
                                                cands = library.candidates(
                                                    role,
                                                    wuerfel_engine::HarmonicFunction::Tonic,
                                                );
                                            }
                                            egui::ComboBox::from_id_salt((
                                                "swap_frag",
                                                i,
                                                role as u8,
                                            ))
                                            .width(98.0)
                                            .selected_text(RichText::new("Swap...").size(10.0))
                                            .show_ui(
                                                ui,
                                                |ui| {
                                                    for c in cands {
                                                        let selected = c.id == frag_id;
                                                        let txt = format!(
                                                            "{} ({:.2})",
                                                            short_frag_label(&c.id),
                                                            c.effective_tension().overall
                                                        );
                                                        if ui
                                                            .selectable_label(selected, txt)
                                                            .clicked()
                                                        {
                                                            actions.push(
                                                                MatrixAction::SwapFragment(
                                                                    i,
                                                                    role,
                                                                    c.id.clone(),
                                                                ),
                                                            );
                                                        }
                                                    }
                                                },
                                            );
                                        }
                                    });
                                });
                        }
                        ui.end_row();
                    }
                });
        });

    actions
}

fn short_frag_label(id: &str) -> String {
    let stripped = id
        .trim_start_matches("fus_")
        .trim_start_matches("cls_")
        .trim_start_matches("bch_")
        .trim_start_matches("btv_")
        .trim_start_matches("chp_")
        .trim_start_matches("mnd_")
        .trim_start_matches("deb_")
        .trim_start_matches("tch_")
        .trim_start_matches("puc_")
        .trim_start_matches("rom_")
        .trim_start_matches("bar_")
        .trim_start_matches("jaz_")
        .trim_start_matches("amb_")
        .trim_start_matches("mel_")
        .trim_start_matches("acc_")
        .trim_start_matches("bas_");
    if stripped.len() > 13 {
        format!("{}...", &stripped[..10])
    } else {
        stripped.to_string()
    }
}
