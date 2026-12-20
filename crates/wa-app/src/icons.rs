use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

pub fn paint_chat_mark(painter: &egui::Painter, rect: Rect, color: Color32) {
    let p = rect.shrink(rect.width() * 0.14);
    painter.rect_stroke(p, 5.0, Stroke::new(1.6_f32, color), egui::StrokeKind::Inside);
    let cy = p.center().y;
    let l = p.left() + p.width() * 0.28;
    let r = p.right() - p.width() * 0.28;
    painter.line_segment([Pos2::new(l, cy), Pos2::new(r, cy)], Stroke::new(1.5_f32, color));
}

pub fn paint_plus(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.30;
    painter.line_segment([Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)], stroke);
    painter.line_segment([Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r)], stroke);
}

pub fn paint_reset(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.33;
    let steps = 16;
    let start = -0.35_f32;
    let sweep = std::f32::consts::TAU * 0.78;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + sweep * (i as f32 / steps as f32);
            Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r)
        })
        .collect();
    painter.add(egui::Shape::line(pts, stroke));
    let tip = Pos2::new(c.x + start.cos() * r, c.y + start.sin() * r);
    painter.line_segment([tip, Pos2::new(tip.x - r * 0.45, tip.y - r * 0.05)], stroke);
    painter.line_segment([tip, Pos2::new(tip.x - r * 0.08, tip.y - r * 0.48)], stroke);
}

pub fn paint_send(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.34;
    let pts = vec![
        Pos2::new(c.x - r * 0.75, c.y - r * 0.70),
        Pos2::new(c.x + r * 0.95, c.y),
        Pos2::new(c.x - r * 0.75, c.y + r * 0.70),
        Pos2::new(c.x - r * 0.30, c.y),
    ];
    painter.add(egui::Shape::convex_polygon(
        vec![pts[0], pts[1], pts[3]],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![pts[3], pts[1], pts[2]],
        color,
        Stroke::NONE,
    ));
}

pub fn paint_pin(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.3_f32, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.34;
    painter.circle_stroke(Pos2::new(c.x, c.y - r * 0.35), r * 0.55, stroke);
    painter.line_segment(
        [Pos2::new(c.x, c.y + r * 0.2), Pos2::new(c.x, c.y + r * 1.15)],
        stroke,
    );
}

pub fn paint_image(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    let p = rect.shrink(rect.width() * 0.14);
    painter.rect_stroke(p, 3.0, stroke, egui::StrokeKind::Inside);
    painter.circle_filled(
        Pos2::new(p.left() + p.width() * 0.32, p.top() + p.height() * 0.34),
        1.7,
        color,
    );
    let pts = vec![
        Pos2::new(p.left() + p.width() * 0.14, p.bottom() - p.height() * 0.2),
        Pos2::new(p.left() + p.width() * 0.48, p.top() + p.height() * 0.52),
        Pos2::new(p.left() + p.width() * 0.66, p.top() + p.height() * 0.68),
        Pos2::new(p.left() + p.width() * 0.80, p.top() + p.height() * 0.46),
        Pos2::new(p.right() - p.width() * 0.12, p.bottom() - p.height() * 0.2),
    ];
    painter.add(egui::Shape::line(pts, stroke));
}

pub fn paint_menu(painter: &egui::Painter, rect: Rect, color: Color32) {
    let l = rect.left() + rect.width() * 0.18;
    let r = rect.right() - rect.width() * 0.18;
    let st = Stroke::new(1.7_f32, color);
    for frac in [0.28, 0.50, 0.72] {
        let y = rect.top() + rect.height() * frac;
        painter.line_segment([Pos2::new(l, y), Pos2::new(r, y)], st);
    }
}

pub fn paint_ticks(painter: &egui::Painter, rect: Rect, status: i64, muted: Color32, read: Color32) {
    if status <= 0 {
        let c = rect.center();
        let rad = rect.height().min(rect.width()) * 0.34;
        painter.circle_stroke(c, rad, Stroke::new(1.1_f32, muted));
        painter.line_segment([c, Pos2::new(c.x, c.y - rad * 0.55)], Stroke::new(1.1_f32, muted));
        painter.line_segment([c, Pos2::new(c.x + rad * 0.45, c.y)], Stroke::new(1.1_f32, muted));
        return;
    }
    let color = if status >= 3 { read } else { muted };
    let st = Stroke::new(1.35_f32, color);
    let y_mid = rect.center().y + 1.0;
    let x0 = rect.left() + 1.0;
    let dx = if status >= 2 { 0.0 } else { 3.0 };
    // First checkmark
    let p1 = Pos2::new(x0 + dx, y_mid);
    let p2 = Pos2::new(x0 + dx + 3.0, y_mid + 3.0);
    let p3 = Pos2::new(x0 + dx + 8.5, y_mid - 3.5);
    painter.line_segment([p1, p2], st);
    painter.line_segment([p2, p3], st);
    if status >= 2 {
        let p4 = Pos2::new(x0 + 5.5, y_mid + 0.3);
        let p5 = Pos2::new(x0 + 8.3, y_mid + 3.0);
        let p6 = Pos2::new(x0 + 14.0, y_mid - 3.5);
        painter.line_segment([p4, p5], st);
        painter.line_segment([p5, p6], st);
    }
}

pub fn paint_smile(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let rad = rect.width().min(rect.height()) * 0.38;
    let st = Stroke::new(1.55_f32, color);
    painter.circle_stroke(c, rad, st);
    painter.circle_filled(Pos2::new(c.x - rad * 0.34, c.y - rad * 0.18), 1.3, color);
    painter.circle_filled(Pos2::new(c.x + rad * 0.34, c.y - rad * 0.18), 1.3, color);
    let y_s = c.y + rad * 0.16;
    let y_b = c.y + rad * 0.44;
    painter.line_segment([Pos2::new(c.x - rad * 0.36, y_s), Pos2::new(c.x, y_b)], st);
    painter.line_segment([Pos2::new(c.x, y_b), Pos2::new(c.x + rad * 0.36, y_s)], st);
}

pub fn paint_bell(painter: &egui::Painter, rect: Rect, color: Color32, muted: bool) {
    let c = rect.center();
    let w = rect.width() * 0.54;
    let h = rect.height() * 0.52;
    let st = Stroke::new(1.5_f32, color);
    let top = Pos2::new(c.x, c.y - h * 0.55);
    let bl = Pos2::new(c.x - w * 0.5, c.y + h * 0.35);
    let br = Pos2::new(c.x + w * 0.5, c.y + h * 0.35);
    painter.line_segment([Pos2::new(top.x - w * 0.25, top.y + 1.5), bl], st);
    painter.line_segment([Pos2::new(top.x + w * 0.25, top.y + 1.5), br], st);
    painter.line_segment([Pos2::new(top.x - w * 0.25, top.y + 1.5), Pos2::new(top.x + w * 0.25, top.y + 1.5)], st);
    painter.line_segment([bl, br], st);
    painter.circle_filled(Pos2::new(c.x, c.y + h * 0.55), 1.6, color);
    if muted {
        painter.line_segment(
            [Pos2::new(rect.left() + 3.0, rect.top() + 3.0), Pos2::new(rect.right() - 3.0, rect.bottom() - 3.0)],
            Stroke::new(1.6_f32, Color32::from_rgb(0xAE, 0x26, 0x1B)),
        );
    }
}

pub fn icon_button(
    ui: &mut egui::Ui,
    size: Vec2,
    tooltip: &str,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(0xE2, 0xDE, 0xD4)
    } else {
        Color32::from_rgb(0xFC, 0xFB, 0xF8)
    };
    let fg = if resp.hovered() {
        Color32::from_rgb(0x1C, 0x1B, 0x18)
    } else {
        Color32::from_rgb(0x6E, 0x69, 0x5F)
    };
    ui.painter().rect_filled(rect, 7.0, bg);
    paint(ui.painter(), rect.shrink(4.0), fg);
    resp.on_hover_text(tooltip)
}
