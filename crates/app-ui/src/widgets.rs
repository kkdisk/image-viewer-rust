//! 共用介面元件：分段控制、圖示按鈕、主要／危險按鈕、兩行式滑桿與細線分區。
//!
//! 配色一律取自 [`ThemeColors`]；重音色只用於主要動作、選取圖片與數值填色。

use crate::icons::{Icon, paint};
use crate::theme::{ThemeColors, font_size};
use egui::{
    Atom, Button, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Stroke, Ui,
    emath, lerp, pos2, vec2,
};
use std::ops::RangeInclusive;

/// 分段控制的外框；內容以 [`segment`] 逐項加入。
pub fn segmented<R>(ui: &mut Ui, add_segments: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(ThemeColors::BG_SEGMENT)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().interact_size.y = 22.0;
                ui.spacing_mut().button_padding = vec2(8.0, 2.0);
                let visuals = ui.visuals_mut();
                visuals.selection.bg_fill = ThemeColors::BG_SEGMENT_ON;
                visuals.selection.stroke = Stroke::new(1.0_f32, ThemeColors::TEXT_PRIMARY);
                visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                visuals.widgets.inactive.fg_stroke.color = ThemeColors::TEXT_SECONDARY;
                add_segments(ui)
            })
            .inner
        })
        .inner
}

/// 等寬分段時單一分段的寬度（扣除外框內距與間隔）。
pub fn segment_width(available: f32, count: usize) -> f32 {
    let count = count.max(1) as f32;
    ((available - 4.0 - (count - 1.0) * 2.0) / count)
        .floor()
        .max(20.0)
}

/// 分段控制中的一項；`width` 為 `None` 時依文字寬度。
pub fn segment(ui: &mut Ui, selected: bool, label: &str, width: Option<f32>) -> Response {
    segment_colored(ui, selected, label, width, None)
}

/// 同 [`segment`]，未選取時可指定文字色（直方圖與曲線的色版名稱）。
pub fn segment_colored(
    ui: &mut Ui,
    selected: bool,
    label: &str,
    width: Option<f32>,
    color: Option<Color32>,
) -> Response {
    if width.is_some() {
        // 等寬模式的寬度已決定，縮小內距避免窄側欄的文字撐寬。
        ui.spacing_mut().button_padding.x = 2.0;
    }
    let mut text = RichText::new(label);
    if let Some(color) = color {
        text = text.color(color);
    }
    ui.add(
        Button::selectable(selected, text)
            .corner_radius(CornerRadius::same(4))
            .min_size(vec2(width.unwrap_or(0.0), 22.0)),
    )
}

/// 可放入按鈕的向量圖示；未指定顏色時與按鈕文字同色。
pub fn icon_atom<'a>(icon: Icon, color: Option<Color32>) -> Atom<'a> {
    Atom::paint(vec2(14.0, 14.0), move |ui, args| {
        let color = color.unwrap_or(args.fallback_text_color);
        paint(ui.painter(), args.rect, icon, color);
    })
}

/// 向量圖示加文字的一般按鈕。
pub fn icon_button<'a>(icon: Icon, label: &'a str) -> Button<'a> {
    Button::new((icon_atom(icon, None), label))
}

/// 主要動作按鈕：重音色底、深色文字。
pub fn primary_button<'a>(icon: Option<Icon>, label: &str) -> Button<'a> {
    filled_button(icon, label, ThemeColors::ACCENT, ThemeColors::ON_ACCENT)
}

/// 刪除等危險動作按鈕。
pub fn danger_button<'a>(icon: Option<Icon>, label: &str) -> Button<'a> {
    filled_button(icon, label, ThemeColors::DANGER, Color32::WHITE)
}

fn filled_button<'a>(icon: Option<Icon>, label: &str, fill: Color32, color: Color32) -> Button<'a> {
    let text = RichText::new(label).strong().color(color);
    match icon {
        Some(icon) => Button::new((icon_atom(icon, Some(color)), text)),
        None => Button::new(text),
    }
    .fill(fill)
}

/// 分區標題。
pub fn section_title(ui: &mut Ui, text: &str) -> Response {
    ui.label(section_text(text))
}

/// 分區標題文字樣式（摺疊標題共用）。
pub fn section_text(text: &str) -> RichText {
    RichText::new(text)
        .size(font_size::SMALL)
        .strong()
        .color(ThemeColors::TEXT_SECONDARY)
}

/// 側欄分區之間的細線。
pub fn section_divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, divider_stroke());
    ui.add_space(4.0);
}

/// 面板與分區共用的細線樣式。
pub fn divider_stroke() -> Stroke {
    Stroke::new(1.0_f32, ThemeColors::BORDER)
}

/// 滑桿軌道的呈現方式。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Track {
    /// 由指定數值往目前數值填色（雙向滑桿以中央為起點）。
    FillFrom(f64),
    /// 以三色漸層本身作為軌道。
    Gradient([Color32; 3]),
}

/// 滑桿數值格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueFormat {
    /// 整數。
    Plain,
    /// 帶正負號的整數。
    Signed,
    /// 1.0 顯示為 100%。
    Percent,
}

impl ValueFormat {
    fn format(self, value: f64) -> String {
        match self {
            Self::Plain => format!("{value:.0}"),
            Self::Signed if value.round() > 0.0 => format!("+{value:.0}"),
            Self::Signed => format!("{:.0}", value.round() + 0.0),
            Self::Percent => format!("{:.0}%", value * 100.0),
        }
    }

    fn parse(self, text: &str) -> Option<f64> {
        let value: f64 = text
            .trim()
            .trim_end_matches(['%', '％'])
            .trim_start_matches('+')
            .replace('−', "-")
            .trim()
            .parse()
            .ok()?;
        Some(match self {
            Self::Percent => value / 100.0,
            Self::Plain | Self::Signed => value,
        })
    }
}

/// [`labeled_slider`] 的設定。
pub struct LabeledSlider<'a> {
    pub label: &'a str,
    pub hint: &'a str,
    pub range: RangeInclusive<f64>,
    /// 雙擊名稱時恢復的數值。
    pub default: f64,
    pub track: Track,
    pub format: ValueFormat,
}

/// 兩行式滑桿：上行為名稱與可直接輸入的數值，下行為滿寬軌道。回傳數值是否改變。
pub fn labeled_slider<N: emath::Numeric>(
    ui: &mut Ui,
    value: &mut N,
    options: &LabeledSlider<'_>,
) -> bool {
    let mut current = value.to_f64();
    let before = current;
    let format = options.format;
    let (min, max) = (*options.range.start(), *options.range.end());
    let speed = (max - min) / 200.0;
    // 小字列與軌道視為一組，間距比一般項目小。
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let name = ui
            .horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                let name = ui
                    .add(
                        egui::Label::new(
                            RichText::new(options.label)
                                .size(font_size::SMALL)
                                .color(ThemeColors::TEXT_PRIMARY),
                        )
                        .selectable(false)
                        .sense(Sense::click()),
                    )
                    .on_hover_text(options.hint)
                    .on_disabled_hover_text(options.hint);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 數值平時像純文字，懸停或編輯時才顯示外框。
                    let visuals = &mut ui.visuals_mut().widgets.inactive;
                    visuals.weak_bg_fill = Color32::TRANSPARENT;
                    visuals.bg_stroke = Stroke::NONE;
                    visuals.fg_stroke.color = ThemeColors::TEXT_SECONDARY;
                    ui.spacing_mut().button_padding = vec2(4.0, 1.0);
                    ui.style_mut().drag_value_text_style = egui::TextStyle::Monospace;
                    ui.add(
                        egui::DragValue::new(&mut current)
                            .range(options.range.clone())
                            .speed(speed)
                            .custom_formatter(move |value, _| format.format(value))
                            .custom_parser(move |text| format.parse(text)),
                    )
                    .labelled_by(name.id);
                });
                name
            })
            .inner;
        if name.double_clicked() {
            current = options.default;
        }

        let response = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = ui.available_width();
                ui.spacing_mut().interact_size.y = 18.0;
                // 沿用 egui 滑桿的拖曳、鍵盤與無障礙行為，外觀改由下方自行繪製。
                let widgets = &mut ui.visuals_mut().widgets;
                for visuals in [
                    &mut widgets.noninteractive,
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                ] {
                    visuals.bg_fill = Color32::TRANSPARENT;
                    visuals.fg_stroke = Stroke::NONE;
                }
                let mut slider = egui::Slider::new(&mut current, options.range.clone())
                    .show_value(false)
                    .trailing_fill(false)
                    .handle_shape(egui::style::HandleShape::Circle)
                    .clamping(egui::SliderClamping::Always);
                if N::INTEGRAL {
                    slider = slider.integer();
                }
                ui.add(slider)
            })
            .inner
            .on_hover_text(options.hint)
            .on_disabled_hover_text(options.hint);
        let response = response.labelled_by(name.id);
        // 軌道於數值確定後才繪製，拖曳時填色與握把不落後一幀。
        let normalized = |v: f64| ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let origin = match options.track {
            Track::FillFrom(origin) => Some(normalized(origin)),
            Track::Gradient(_) => None,
        };
        paint_track(ui, &response, normalized(current), origin, options.track);
    });
    if current != before {
        *value = N::from_f64(current);
    }
    value.to_f64() != before
}

/// 繪製軌道、填色與握把；幾何與 egui 滑桿的命中範圍一致。
fn paint_track(ui: &Ui, response: &Response, position: f32, origin: Option<f32>, track: Track) {
    let rect = response.rect;
    let inset = rect.height() / 2.5;
    let x_at = |t: f32| lerp(rect.left() + inset..=rect.right() - inset, t);
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width() - 2.0 * inset + 6.0, 4.0));
    let radius = CornerRadius::same(2);
    let painter = ui.painter();
    let handle = pos2(x_at(position), rect.center().y);
    let handle_color = match track {
        Track::Gradient(colors) => {
            let mut mesh = egui::Mesh::default();
            for (index, color) in colors.into_iter().enumerate() {
                let x = lerp(rail.x_range().min..=rail.x_range().max, index as f32 / 2.0);
                mesh.colored_vertex(pos2(x, rail.top()), color);
                mesh.colored_vertex(pos2(x, rail.bottom()), color);
            }
            for base in [0, 2] {
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base + 1, base + 2, base + 3);
            }
            painter.add(egui::Shape::mesh(mesh));
            ThemeColors::TEXT_PRIMARY
        }
        Track::FillFrom(_) => {
            painter.rect_filled(rail, radius, ThemeColors::TRACK);
            let origin = x_at(origin.unwrap_or(0.0));
            let fill =
                Rect::from_x_y_ranges(origin.min(handle.x)..=origin.max(handle.x), rail.y_range());
            painter.rect_filled(fill, radius, ThemeColors::ACCENT);
            ThemeColors::ACCENT
        }
    };
    let active = response.dragged() || response.has_focus();
    let size = if active || response.hovered() {
        7.0
    } else {
        6.0
    };
    // 底色外圈讓握把在漸層與填色上都清楚。
    painter.circle_filled(handle, size + 1.5, ThemeColors::BG_PANEL);
    painter.circle_filled(handle, size, handle_color);
    if response.has_focus() {
        painter.circle_stroke(
            handle,
            size + 3.0,
            Stroke::new(1.5_f32, ThemeColors::BORDER_FOCUS),
        );
    }
}

/// 名稱靠左、數值靠右的資訊列；數值過長時截斷並可懸停看全文。
pub fn info_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        ui.label(
            RichText::new(label)
                .size(font_size::SMALL)
                .color(ThemeColors::TEXT_SECONDARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(value)
                        .font(FontId::monospace(font_size::SMALL))
                        .color(ThemeColors::TEXT_PRIMARY),
                )
                .truncate(),
            )
            .on_hover_text(value);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{RunTestPass, ShowInRoot};

    fn frame(
        ctx: &egui::Context,
        width: f32,
        events: Vec<egui::Event>,
        mut add: impl FnMut(&mut Ui),
    ) -> egui::FullOutput {
        ctx.run_test_pass(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 200.0))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show_root(ctx, &mut add);
            },
        )
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    const SIGNED: LabeledSlider<'static> = LabeledSlider {
        label: "色溫",
        hint: "雙擊重設",
        range: -100.0..=100.0,
        default: 0.0,
        track: Track::FillFrom(0.0),
        format: ValueFormat::Signed,
    };

    #[test]
    fn value_formats_round_trip_and_accept_typed_symbols() {
        assert_eq!(ValueFormat::Signed.format(12.0), "+12");
        assert_eq!(ValueFormat::Signed.format(-0.2), "0");
        assert_eq!(ValueFormat::Percent.format(1.25), "125%");
        assert_eq!(ValueFormat::Percent.parse(" 150% "), Some(1.5));
        assert_eq!(ValueFormat::Signed.parse("+8"), Some(8.0));
        assert_eq!(ValueFormat::Signed.parse("−8"), Some(-8.0));
        assert_eq!(ValueFormat::Plain.parse("abc"), None);
    }

    #[test]
    fn idle_slider_keeps_value_and_drag_reaches_both_ends_in_narrow_panels() {
        for width in [216.0, 256.0, 416.0] {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx);
            let mut value = 20i32;
            let mut changed = false;
            for _ in 0..3 {
                let _ = frame(&ctx, width, vec![], |ui| {
                    changed |= labeled_slider(ui, &mut value, &SIGNED);
                });
            }
            assert!(!changed && value == 20, "未操作時不可改變數值");
            // 軌道位於名稱列（20pt）下方。
            let start = pos2(width * 0.5, 29.0);
            for (target, expected) in [(width + 50.0, 100), (-50.0, -100)] {
                let _ = frame(
                    &ctx,
                    width,
                    vec![egui::Event::PointerMoved(start), pointer(start, true)],
                    |ui| {
                        labeled_slider(ui, &mut value, &SIGNED);
                    },
                );
                let end = pos2(target, 29.0);
                let _ = frame(&ctx, width, vec![egui::Event::PointerMoved(end)], |ui| {
                    labeled_slider(ui, &mut value, &SIGNED);
                });
                assert_eq!(value, expected, "寬度 {width} 應可拖到端點");
                let _ = frame(&ctx, width, vec![pointer(end, false)], |ui| {
                    labeled_slider(ui, &mut value, &SIGNED);
                });
            }
        }
    }

    #[test]
    fn double_clicking_the_name_restores_the_default() {
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx);
        let mut value = 1.6f32;
        let options = LabeledSlider {
            label: "亮度",
            hint: "",
            range: 0.0..=2.0,
            default: 1.0,
            track: Track::FillFrom(1.0),
            format: ValueFormat::Percent,
        };
        let pos = pos2(8.0, 10.0);
        for _ in 0..2 {
            let _ = frame(&ctx, 256.0, vec![], |ui| {
                labeled_slider(ui, &mut value, &options);
            });
        }
        assert_eq!(value, 1.6);
        for _ in 0..2 {
            for pressed in [true, false] {
                let _ = frame(
                    &ctx,
                    256.0,
                    vec![egui::Event::PointerMoved(pos), pointer(pos, pressed)],
                    |ui| {
                        labeled_slider(ui, &mut value, &options);
                    },
                );
            }
        }
        assert_eq!(value, 1.0);
    }

    #[test]
    fn equal_width_segments_fit_the_available_width() {
        for width in [216.0, 256.0, 416.0] {
            let ctx = egui::Context::default();
            crate::theme::apply_theme(&ctx);
            let mut used = Rect::NOTHING;
            for _ in 0..3 {
                let _ = frame(&ctx, width, vec![], |ui| {
                    let each = segment_width(ui.available_width(), 5);
                    segmented(ui, |ui| {
                        for label in ["RGB", "紅", "綠", "藍", "亮度"] {
                            segment(ui, label == "RGB", label, Some(each));
                        }
                    });
                    used = ui.min_rect();
                });
            }
            assert!(used.right() <= width + 0.5, "寬度 {width}：{used:?}");
        }
    }
}
