use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

pub fn paint_chat_mark(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.40;
    let st = Stroke::new(1.65_f32, color);
    // Speech bubble circle + tail bottom-left
    let steps = 20;
    let start = 2.65_f32;
    let sweep = std::f32::consts::TAU * 0.84;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + sweep * (i as f32 / steps as f32);
            Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r)
        })
        .collect();
    painter.add(egui::Shape::line(pts, st));
    let tail = Pos2::new(c.x - r * 0.88, c.y + r * 0.86);
    painter.line_segment([Pos2::new(c.x + start.cos() * r, c.y + start.sin() * r), tail], st);
    let end_a = start + sweep;
    painter.line_segment([tail, Pos2::new(c.x + end_a.cos() * r, c.y + end_a.sin() * r)], st);
    // Inner monogram stroke
    painter.line_segment(
        [Pos2::new(c.x - r * 0.34, c.y - r * 0.12), Pos2::new(c.x + r * 0.34, c.y - r * 0.12)],
        st,
    );
    painter.line_segment(
        [Pos2::new(c.x - r * 0.22, c.y + r * 0.22), Pos2::new(c.x + r * 0.22, c.y + r * 0.22)],
        st,
    );
}

pub fn paint_plus(painter: &egui::Painter, rect: Rect, color: Color32) {
    // Compose / New Chat icon: rounded pad + diagonal pencil
    let stroke = Stroke::new(1.45_f32, color);
    let p = rect.shrink(rect.width() * 0.17);
    let mid_x = p.center().x;
    let mid_y = p.center().y;
    // Open top-right box
    let box_pts = vec![
        Pos2::new(mid_x + p.width() * 0.06, p.top()),
        Pos2::new(p.left() + 2.0, p.top()),
        Pos2::new(p.left(), p.top() + 2.0),
        Pos2::new(p.left(), p.bottom() - 2.0),
        Pos2::new(p.left() + 2.0, p.bottom()),
        Pos2::new(p.right() - 2.0, p.bottom()),
        Pos2::new(p.right(), p.bottom() - 2.0),
        Pos2::new(p.right(), mid_y - p.height() * 0.06),
    ];
    painter.add(egui::Shape::line(box_pts, stroke));
    // Diagonal pencil from top-right into center
    let tip = Pos2::new(mid_x - p.width() * 0.08, mid_y + p.height() * 0.08);
    let top_r = Pos2::new(p.right() + 0.5, p.top() - 0.5);
    painter.line_segment([tip, top_r], Stroke::new(1.65_f32, color));
}

pub fn paint_reset(painter: &egui::Painter, rect: Rect, color: Color32) {
    // True Logout icon: left door frame + right-pointing exit arrow
    let stroke = Stroke::new(1.5_f32, color);
    let p = rect.shrink(rect.width() * 0.17);
    let door_x = p.center().x - p.width() * 0.04;
    let door_pts = vec![
        Pos2::new(door_x, p.top()),
        Pos2::new(p.left() + 1.5, p.top()),
        Pos2::new(p.left(), p.top() + 1.5),
        Pos2::new(p.left(), p.bottom() - 1.5),
        Pos2::new(p.left() + 1.5, p.bottom()),
        Pos2::new(door_x, p.bottom()),
    ];
    painter.add(egui::Shape::line(door_pts, stroke));
    let cy = p.center().y;
    let ax0 = p.center().x - p.width() * 0.14;
    let ax1 = p.right();
    painter.line_segment([Pos2::new(ax0, cy), Pos2::new(ax1, cy)], stroke);
    let head = p.width() * 0.24;
    painter.line_segment([Pos2::new(ax1 - head, cy - head), Pos2::new(ax1, cy)], stroke);
    painter.line_segment([Pos2::new(ax1 - head, cy + head), Pos2::new(ax1, cy)], stroke);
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
    // Tilted pushpin icon
    let stroke = Stroke::new(1.3_f32, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;
    painter.line_segment(
        [Pos2::new(c.x - r * 0.1, c.y - r * 0.85), Pos2::new(c.x + r * 0.85, c.y + r * 0.1)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - r * 0.45, c.y - r * 0.15), Pos2::new(c.x + r * 0.15, c.y + r * 0.45)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - r * 0.1, c.y - r * 0.65), Pos2::new(c.x - r * 0.35, c.y - r * 0.05)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x + r * 0.65, c.y + r * 0.1), Pos2::new(c.x + r * 0.05, c.y + r * 0.35)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - r * 0.15, c.y + r * 0.15), Pos2::new(c.x - r * 0.85, c.y + r * 0.85)],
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

pub fn paint_paste(painter: &egui::Painter, rect: Rect, color: Color32) {
    let st = Stroke::new(1.45_f32, color);
    let p = rect.shrink(rect.width() * 0.16);
    let body = Rect::from_min_max(Pos2::new(p.left(), p.top() + 3.0), p.max);
    painter.rect_stroke(body, 2.5, st, egui::StrokeKind::Inside);
    let clip = Rect::from_center_size(
        Pos2::new(p.center().x, p.top() + 2.5),
        Vec2::new(p.width() * 0.44, 4.5),
    );
    painter.rect_stroke(clip, 1.5, st, egui::StrokeKind::Inside);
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
        Color32::TRANSPARENT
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
