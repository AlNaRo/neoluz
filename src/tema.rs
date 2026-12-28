//! Aspecto de cristal: fondo con manchas de luz, paneles translúcidos y controles en píldora.

use eframe::egui::{self, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Mesh, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui};

pub const FONDO: Color32 = Color32::from_rgb(13, 13, 16);
pub const TENUE: Color32 = Color32::from_rgb(168, 170, 182);
pub const TEXTO: Color32 = Color32::from_rgb(240, 240, 245);
pub const ACENTO: Color32 = Color32::from_rgb(255, 231, 79);
pub const VERDE: Color32 = Color32::from_rgb(98, 222, 140);
pub const ROJO: Color32 = Color32::from_rgb(255, 125, 115);

pub fn blanco(a: u8) -> Color32 {
    Color32::from_white_alpha(a)
}

pub fn titulo(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("titulo".into()))
}

pub fn aplicar(ctx: &egui::Context) {
    // En Windows se usa Segoe UI, que ya está instalada; si no está, la fuente incluida.
    let mut f = egui::FontDefinitions::default();
    let mut familia = f.families[&FontFamily::Proportional].clone();
    let mut gruesa = familia.clone();
    for (nombre, archivo, lista) in [("segoe", "segoeui.ttf", &mut familia), ("segoe_sb", "seguisb.ttf", &mut gruesa)] {
        if let Ok(b) = std::fs::read(format!(r"C:\Windows\Fonts\{archivo}")) {
            f.font_data.insert(nombre.into(), std::sync::Arc::new(egui::FontData::from_owned(b)));
            lista.insert(0, nombre.into());
        }
    }
    f.families.insert(FontFamily::Proportional, familia);
    f.families.insert(FontFamily::Name("titulo".into()), gruesa);
    ctx.set_fonts(f);

    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXTO);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = Color32::from_rgba_premultiplied(26, 26, 32, 246);
    v.window_stroke = Stroke::new(1.0, blanco(34));
    v.window_corner_radius = CornerRadius::same(20);
    v.menu_corner_radius = CornerRadius::same(16);
    v.popup_shadow = egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(130) };
    v.window_shadow = v.popup_shadow;
    v.extreme_bg_color = Color32::from_black_alpha(90);
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(255, 231, 79, 60);
    v.selection.stroke = Stroke::new(1.0, ACENTO);
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    for (e, fondo, borde) in [(&mut w.inactive, 20, 22), (&mut w.hovered, 38, 52), (&mut w.active, 54, 80), (&mut w.open, 38, 52)] {
        e.weak_bg_fill = blanco(fondo);
        e.bg_fill = blanco(fondo + 14);
        e.bg_stroke = Stroke::new(1.0, blanco(borde));
        e.fg_stroke = Stroke::new(1.5, TEXTO);
        e.corner_radius = CornerRadius::same(14);
        e.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, blanco(20));
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 9.0);
        s.spacing.button_padding = vec2(13.0, 6.0);
        s.spacing.slider_width = 150.0;
        s.spacing.interact_size.y = 30.0;
        s.spacing.menu_margin = egui::Margin::same(10);
        s.spacing.combo_width = 180.0;
        for (estilo, f) in s.text_styles.iter_mut() {
            f.size = match estilo {
                egui::TextStyle::Heading => 19.0,
                egui::TextStyle::Small => 12.0,
                egui::TextStyle::Monospace => 13.0,
                _ => 14.5,
            };
            if *estilo == egui::TextStyle::Heading {
                f.family = FontFamily::Name("titulo".into());
            }
        }
    });
}

/// Mancha de luz: un disco que se desvanece hacia fuera. Ya nace borroso, no hace falta desenfocar.
fn mancha(p: &egui::Painter, centro: Pos2, radio: f32, c: Color32) {
    const N: u32 = 40;
    const ANILLOS: [(f32, f32); 4] = [(0.3, 0.8), (0.55, 0.42), (0.78, 0.13), (1.0, 0.0)];
    let mut m = Mesh::default();
    m.colored_vertex(centro, c);
    for (r, a) in ANILLOS {
        for i in 0..N {
            let g = i as f32 / N as f32 * std::f32::consts::TAU;
            m.colored_vertex(centro + vec2(g.cos(), g.sin()) * radio * r, c.gamma_multiply(a));
        }
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
        for anillo in 0..ANILLOS.len() as u32 - 1 {
            let (a, b) = (1 + anillo * N, 1 + (anillo + 1) * N);
            let j = (i + 1) % N;
            m.add_triangle(a + i, b + i, b + j);
            m.add_triangle(a + i, b + j, a + j);
        }
    }
    p.add(m);
}

/// El fondo coge los colores que hay puestos en el teclado y en el ratón.
pub fn fondo(ui: &Ui, luces: [Color32; 2], cristal: bool) {
    let r = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(r, 0.0, if cristal { Color32::from_rgba_unmultiplied(13, 13, 16, 205) } else { FONDO });
    let (w, h) = (r.width(), r.height());
    mancha(p, r.min + vec2(w * 0.36, h * 0.30), w * 0.42, luces[0].gamma_multiply(0.30));
    mancha(p, r.min + vec2(w * 0.95, h * 0.95), w * 0.40, luces[1].gamma_multiply(0.22));
    mancha(p, r.min + vec2(w * 0.02, h * 1.0), w * 0.34, Color32::from_rgb(92, 74, 255).gamma_multiply(0.22));
    mancha(p, r.min + vec2(w * 0.92, h * 0.02), w * 0.28, ACENTO.gamma_multiply(0.10));
}

/// Panel de cristal: relleno translúcido, borde fino y un reflejo en el canto de arriba.
pub fn cristal<R>(ui: &mut Ui, contenido: impl FnOnce(&mut Ui) -> R) -> R {
    let marco = egui::Frame::new()
        .fill(blanco(13))
        .stroke(Stroke::new(1.0, blanco(24)))
        .corner_radius(20)
        .inner_margin(16)
        .shadow(egui::Shadow { offset: [0, 8], blur: 26, spread: 0, color: Color32::from_black_alpha(56) });
    let r = marco.show(ui, contenido);
    reflejo(ui.painter(), r.response.rect, 20.0);
    r.inner
}

/// La línea clara de arriba, que se apaga hacia las esquinas, y un velo muy suave debajo.
pub fn reflejo(p: &egui::Painter, r: Rect, radio: f32) {
    let (x0, x1, y) = (r.left() + radio * 0.7, r.right() - radio * 0.7, r.top() + 0.5);
    let medio = (x0 + x1) / 2.0;
    let mut m = Mesh::default();
    for (x, a) in [(x0, 0), (medio, 120), (x1, 0)] {
        m.colored_vertex(Pos2::new(x, y), blanco(a));
        m.colored_vertex(Pos2::new(x, y + 1.3), blanco(a));
    }
    for k in [0, 2] {
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 2, k + 3);
    }
    p.add(m);
    let mut v = Mesh::default();
    let alto = (r.height() * 0.4).min(70.0);
    // Cuatro columnas: se apaga también hacia los lados, para que no se vean los cortes.
    let borde = (r.width() * 0.2).min(90.0);
    for (x, a) in [(x0, 0), (x0 + borde, 12), (x1 - borde, 12), (x1, 0)] {
        v.colored_vertex(Pos2::new(x, y + 1.0), blanco(a));
        v.colored_vertex(Pos2::new(x, y + alto), Color32::TRANSPARENT);
    }
    for k in [0, 2, 4] {
        v.add_triangle(k, k + 1, k + 2);
        v.add_triangle(k + 1, k + 2, k + 3);
    }
    p.add(v);
}

/// Pestañas en una sola píldora, con la elegida resaltada.
pub fn pestanas<T: Copy + PartialEq>(ui: &mut Ui, actual: &mut T, opciones: &[(T, &str)]) -> bool {
    let fuente = titulo(14.5);
    let anchos: Vec<f32> = opciones
        .iter()
        .map(|o| ui.painter().layout_no_wrap(o.1.into(), fuente.clone(), TEXTO).size().x + 34.0)
        .collect();
    let (caja, _) = ui.allocate_exact_size(vec2(anchos.iter().sum::<f32>() + 8.0, 40.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect(caja, 20.0, blanco(14), Stroke::new(1.0, blanco(26)), StrokeKind::Inside);
    reflejo(&p, caja, 20.0);
    let mut x = caja.left() + 4.0;
    let mut cambio = false;
    for (o, w) in opciones.iter().zip(anchos) {
        let r = Rect::from_min_size(Pos2::new(x, caja.top() + 4.0), vec2(w, 32.0));
        x += w;
        let resp = ui.interact(r, ui.scope_id().with(("pestana", o.1)), Sense::click());
        let elegida = *actual == o.0;
        if elegida {
            p.rect(r, 16.0, blanco(46), Stroke::new(1.0, blanco(70)), StrokeKind::Inside);
            reflejo(&p, r, 16.0);
        } else if resp.hovered() {
            p.rect_filled(r, 16.0, blanco(16));
        }
        p.text(r.center(), Align2::CENTER_CENTER, o.1, fuente.clone(), if elegida { TEXTO } else { TENUE });
        if resp.clicked() && !elegida {
            *actual = o.0;
            cambio = true;
        }
    }
    cambio
}

/// Interruptor deslizante.
pub fn interruptor(ui: &mut Ui, si: &mut bool, texto: &str) -> Response {
    let activo = ui.is_enabled();
    let galera = ui.painter().layout_no_wrap(texto.into(), egui::TextStyle::Body.resolve(ui.style()), if activo { TEXTO } else { TENUE });
    let (caja, mut r) = ui.allocate_exact_size(vec2(48.0 + galera.size().x, 24.0), Sense::click());
    if r.clicked() {
        *si = !*si;
        r.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(r.id, *si);
    let via = Rect::from_min_size(Pos2::new(caja.left(), caja.center().y - 11.0), vec2(38.0, 22.0));
    let mezcla = blanco(30).lerp_to_gamma(ACENTO, t);
    let p = ui.painter();
    p.rect(via, 11.0, if activo { mezcla } else { mezcla.gamma_multiply(0.5) }, Stroke::new(1.0, blanco(50)), StrokeKind::Inside);
    let bola = Pos2::new(egui::lerp(via.left() + 11.0..=via.right() - 11.0, t), via.center().y);
    p.circle_filled(bola + vec2(0.0, 1.0), 9.0, Color32::from_black_alpha(60));
    p.circle_filled(bola, 8.5, Color32::WHITE);
    p.galley(Pos2::new(caja.left() + 48.0, caja.center().y - galera.size().y / 2.0), galera, TEXTO);
    r
}

pub fn boton_principal(texto: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(texto).color(Color32::from_rgb(26, 26, 26)).font(titulo(14.5))).fill(ACENTO).corner_radius(16)
}

pub fn punto(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 6.0, color.gamma_multiply(0.25));
    ui.painter().circle_filled(r.center(), 3.5, color);
}

pub fn nota(ui: &mut Ui, texto: &str) {
    ui.label(egui::RichText::new(texto).color(TENUE).size(13.0));
}
