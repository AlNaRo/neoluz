//! Las páginas «Ratón» y «Ajustes».

use crate::mando::{self, Accion, Macro, Paso, PerfilRaton, Repeticion};
use crate::tema::*;
use crate::{bandeja, idioma::{self, t}, teclado, tf, fila, frase, hid::Orden, salida, salida::Dibujo, salida::Estado, App};
use eframe::egui::{self, vec2, Color32, RichText, Sense, Slider, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq)]
pub enum Pagina {
    Teclado,
    Raton,
    Ajustes,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Apartado {
    Luz,
    Dpi,
    Rendimiento,
    Botones,
    Macros,
}

impl App {
    fn perfil_raton(&mut self) -> &mut PerfilRaton {
        let i = self.perfil.raton_sel.min(self.perfil.ratones.len() - 1);
        &mut self.perfil.ratones[i]
    }

    fn enviar_raton(&mut self, que: &str, mensajes: Vec<(mando::Mensaje, u64)>) {
        self.secuencia = self.secuencia.wrapping_add(mensajes.len() as u8);
        self.enviando = true;
        self.estado = tf!("Enviando {} al ratón…", que);
        let _ = self.ordenes.send(Orden::Ajustes { que: que.into(), mensajes });
    }

    fn boton_aplicar(&self, ui: &mut Ui, texto: &str) -> bool {
        ui.add_enabled(self.raton.is_some() && !self.enviando, boton_principal(texto)).clicked()
    }

    pub fn pagina_raton(&mut self, ui: &mut Ui) {
        egui::Panel::left("ratones").exact_size(304.0).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 8, top: 4, bottom: 12 })).show(ui, |ui| {
            cristal(ui, |ui| {
                ui.set_min_size(vec2(ui.available_width(), ui.available_height()));
                self.lista_perfiles_raton(ui);
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 16, top: 4, bottom: 12 })).show(ui, |ui| {
            pestanas(ui, &mut self.apartado, &[
                (Apartado::Luz, t("Luz")),
                (Apartado::Dpi, "DPI"),
                (Apartado::Rendimiento, t("Rendimiento")),
                (Apartado::Botones, t("Botones")),
                (Apartado::Macros, t("Macros")),
            ]);
            ui.add_space(4.0);
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.apartado {
                Apartado::Luz => cristal(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    self.zona_raton(ui)
                }),
                Apartado::Dpi => self.apartado_dpi(ui),
                Apartado::Rendimiento => self.apartado_rendimiento(ui),
                Apartado::Botones => self.apartado_botones(ui),
                Apartado::Macros => self.apartado_macros(ui),
            });
        });
    }

    fn lista_perfiles_raton(&mut self, ui: &mut Ui) {
        ui.heading("MadMouse");
        let (texto, color) = match self.raton {
            Some(como) => (tf!("Conectado {}", t(como)), VERDE),
            None => (t("No detectado").into(), TENUE),
        };
        ui.horizontal(|ui| {
            punto(ui, color);
            ui.add(egui::Label::new(RichText::new(texto).color(color)).truncate());
        });
        if let Some(e) = self.estado_raton {
            ui.label(tf!("Batería: {} %{}", e.bateria, if e.cargando { t(", cargando") } else { "" }));
        }
        if ui.button(t("Buscar otra vez")).clicked() {
            let _ = self.ordenes.send(Orden::Buscar);
        }
        ui.separator();
        ui.label(RichText::new(t("Perfiles")).font(titulo(16.0)));
        for i in 0..self.perfil.ratones.len() {
            let elegido = i == self.perfil.raton_sel;
            let b = egui::Button::selectable(elegido, self.perfil.ratones[i].nombre.clone()).truncate();
            if ui.add_sized([ui.available_width(), 32.0], b).clicked() {
                self.perfil.raton_sel = i;
            }
        }
        ui.horizontal(|ui| {
            if ui.button(t("Duplicar")).on_hover_text(t("Crea otro perfil a partir de este")).clicked() {
                let mut p = self.perfil_raton().clone();
                p.nombre = format!("{} 2", p.nombre);
                self.perfil.ratones.push(p);
                self.perfil.raton_sel = self.perfil.ratones.len() - 1;
            }
            if ui.add_enabled(self.perfil.ratones.len() > 1, egui::Button::new(t("Borrar"))).clicked() {
                self.perfil.ratones.remove(self.perfil.raton_sel);
                self.perfil.raton_sel = 0;
            }
        });
        nota(ui, t("Nombre"));
        let ancho = ui.available_width();
        ui.add(egui::TextEdit::singleline(&mut self.perfil_raton().nombre).desired_width(ancho));
        ui.add_space(4.0);
        if ui.add_enabled_ui(self.raton.is_some() && !self.enviando, |ui| ui.add_sized([ancho, 36.0], boton_principal(t("Aplicar todo el perfil")))).inner.clicked() {
            let sec = self.secuencia;
            let macros = self.perfil.macros.clone();
            let p = self.perfil_raton().clone();
            match p.mensajes_botones(&macros, sec) {
                Ok(b) => {
                    let m = [p.mensajes_dpi(sec), p.mensajes_rendimiento(sec), b].concat();
                    self.enviar_raton(t("el perfil"), m);
                }
                Err(e) => self.estado = frase(&e),
            }
        }
        nota(ui, t("DPI, rendimiento y botones se guardan dentro del ratón: solo hay que aplicarlos una vez. El ratón no deja leer lo que tiene puesto, así que revisa los valores antes."));
    }

    fn apartado_dpi(&mut self, ui: &mut Ui) {
        let nivel_real = self.estado_raton.map(|e| e.nivel as usize);
        cristal(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading(t("Niveles de DPI"));
            nota(ui, t("El botón de DPI del ratón va pasando por estos niveles, y su luz enseña el color de cada uno."));
            let p = self.perfil_raton();
            let mut quitar = None;
            let n = p.dpi.len();
            p.colores.resize(mando::NIVELES_MAX.max(n), [255, 255, 255]);
            for i in 0..n {
                ui.horizontal(|ui| {
                    if ui.radio(p.nivel == i, tf!("Nivel {}", i + 1)).on_hover_text(t("Nivel que queda puesto al aplicar")).clicked() {
                        p.nivel = i;
                    }
                    ui.color_edit_button_srgb(&mut p.colores[i]);
                    ui.spacing_mut().slider_width = 300.0;
                    ui.add(Slider::new(&mut p.dpi[i], mando::DPI_MIN..=mando::DPI_MAX).logarithmic(true).step_by(50.0).suffix(" DPI"));
                    if ui.add_enabled(n > 1, egui::Button::new(t("Quitar"))).clicked() {
                        quitar = Some(i);
                    }
                    if nivel_real == Some(i) {
                        ui.label(RichText::new(t("en uso")).color(VERDE));
                    }
                });
            }
            if let Some(i) = quitar {
                p.dpi.remove(i);
                let c = p.colores.remove(i);
                p.colores.push(c);
                p.nivel = p.nivel.min(p.dpi.len() - 1);
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(n < mando::NIVELES_MAX, egui::Button::new(t("+ Añadir nivel"))).clicked() {
                    p.dpi.push(1600);
                }
            });
        });
        if self.boton_aplicar(ui, t("Aplicar DPI")) {
            let sec = self.secuencia;
            let m = self.perfil_raton().mensajes_dpi(sec);
            self.enviar_raton(t("los DPI"), m);
        }
    }

    fn apartado_rendimiento(&mut self, ui: &mut Ui) {
        cristal(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let p = self.perfil_raton();
            ui.heading(t("Sondeo"));
            nota(ui, t("Veces por segundo que el ratón avisa al PC. 1000 Hz es lo normal; 4000 u 8000 gastan bastante más batería y CPU."));
            ui.horizontal_wrapped(|ui| {
                for (c, hz) in mando::SONDEOS {
                    ui.selectable_value(&mut p.sondeo, c, format!("{hz} Hz"));
                }
            });
            ui.separator();
            ui.heading(t("Altura de lectura (LOD)"));
            nota(ui, t("A qué altura deja de moverse el cursor al levantar el ratón."));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut p.lod, 1, "1 mm");
                ui.selectable_value(&mut p.lod, 2, "2 mm");
            });
            ui.separator();
            ui.heading(t("Reposo"));
            fila(ui, t("Dormir tras"), |ui| ui.add(Slider::new(&mut p.reposo, 1..=15).suffix(" min")));
            ui.separator();
            ui.heading(t("Sensor"));
            interruptor(ui, &mut p.motion_sync, "Motion Sync").on_hover_text(t("Sincroniza el sensor con el PC: movimiento más regular a cambio de un retardo mínimo."));
            interruptor(ui, &mut p.enderezar, t("Enderezar líneas (Angle Snap)")).on_hover_text(t("Endereza tus trazos. Para jugar, mejor apagado."));
            interruptor(ui, &mut p.ripple, t("Suavizar temblor (Ripple Control)")).on_hover_text(t("Solo ayuda a DPI muy altos."));
        });
        if self.boton_aplicar(ui, t("Aplicar rendimiento")) {
            let sec = self.secuencia;
            let m = self.perfil_raton().mensajes_rendimiento(sec);
            self.enviar_raton(t("el rendimiento"), m);
        }
    }

    fn apartado_botones(&mut self, ui: &mut Ui) {
        let macros: Vec<String> = self.perfil.macros.iter().map(|m| m.nombre.clone()).collect();
        let mut capturar = None;
        let capturando = self.capturando;
        cristal(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading(t("Qué hace cada botón"));
            let p = self.perfil_raton();
            for (i, nombre) in mando::BOTONES.iter().enumerate() {
                let a = &mut p.botones[i];
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(150.0, 26.0), Sense::hover());
                    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, t(nombre), titulo(14.5), TEXTO);
                    ui.menu_button(a.nombre(), |ui| {
                        for (grupo, acciones) in mando::ACCIONES {
                            ui.menu_button(t(grupo), |ui| {
                                for (n, c) in *acciones {
                                    if ui.button(t(n)).clicked() {
                                        *a = Accion::Simple(*c);
                                        ui.close();
                                    }
                                }
                            });
                        }
                        if ui.button(t("Disparo rápido")).clicked() {
                            *a = Accion::Disparo { intervalo: 50, cuantos: 0 };
                        }
                        if ui.button(t("Tecla o combinación")).clicked() {
                            *a = Accion::Combo { mods: 0, tecla: 0 };
                            capturar = Some(i);
                        }
                        ui.add_enabled_ui(!macros.is_empty(), |ui| {
                            ui.menu_button("Macro", |ui| {
                                for m in &macros {
                                    if ui.button(m).clicked() {
                                        *a = Accion::Macro(m.clone(), Repeticion::Veces(1));
                                        ui.close();
                                    }
                                }
                            });
                        });
                    });
                    match a {
                        Accion::Simple(_) => {}
                        Accion::Disparo { intervalo, cuantos } => {
                            ui.add(egui::DragValue::new(intervalo).range(5..=255).suffix(" ms"));
                            ui.add(egui::DragValue::new(cuantos).range(0..=255).suffix(t(" clics"))).on_hover_text(t("0 = mientras lo mantengas pulsado"));
                        }
                        Accion::Combo { mods, .. } => {
                            for (b, m) in mando::MODIFICADORES.iter().enumerate() {
                                let mut si = *mods >> b & 1 == 1;
                                if ui.selectable_label(si, t(m)).clicked() {
                                    si = !si;
                                    *mods = *mods & !(1 << b) | (si as u8) << b;
                                }
                            }
                            let rotulo = if capturando == Some(i) { t("Pulsa una tecla…") } else { t("Cambiar tecla") };
                            if ui.button(rotulo).clicked() {
                                capturar = Some(i);
                            }
                        }
                        Accion::Macro(_, r) => {
                            ui.selectable_value(r, Repeticion::HastaSoltar, t("Mientras lo mantengas"));
                            let mut veces = if let Repeticion::Veces(n) = r { *n } else { 1 };
                            if ui.selectable_label(matches!(r, Repeticion::Veces(_)), t("Veces:")).clicked() || ui.add(egui::DragValue::new(&mut veces).range(1..=255)).changed() {
                                *r = Repeticion::Veces(veces);
                            }
                            ui.selectable_value(r, Repeticion::HastaOtraTecla, t("Hasta pulsar otra"));
                        }
                    }
                });
            }
        });
        if capturar.is_some() {
            self.capturando = capturar;
        }
        ui.horizontal(|ui| {
            if self.boton_aplicar(ui, t("Aplicar botones")) {
                let sec = self.secuencia;
                let macros = self.perfil.macros.clone();
                match self.perfil_raton().mensajes_botones(&macros, sec) {
                    Ok(m) => self.enviar_raton(t("los botones"), m),
                    Err(e) => self.estado = frase(&e),
                }
            }
            if ui.button(t("Botones de serie")).clicked() {
                self.perfil_raton().botones = PerfilRaton::default().botones;
            }
        });
    }

    fn apartado_macros(&mut self, ui: &mut Ui) {
        ui.columns(2, |cols| {
            cristal(&mut cols[0], |ui| {
                ui.set_min_width(ui.available_width());
                ui.heading(t("Tus macros"));
                if self.perfil.macros.is_empty() {
                    nota(ui, t("Aún no hay ninguna."));
                }
                for i in 0..self.perfil.macros.len() {
                    let b = egui::Button::selectable(i == self.macro_sel, self.perfil.macros[i].nombre.clone()).truncate();
                    if ui.add_sized([ui.available_width(), 30.0], b).clicked() {
                        self.macro_sel = i;
                        self.grabando = false;
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(t("+ Nueva")).clicked() {
                        let mut n = self.perfil.macros.len() + 1;
                        while self.perfil.macros.iter().any(|m| m.nombre == format!("Macro {n}")) {
                            n += 1;
                        }
                        self.perfil.macros.push(Macro { nombre: format!("Macro {n}"), pasos: vec![] });
                        self.macro_sel = self.perfil.macros.len() - 1;
                    }
                    if ui.add_enabled(self.macro_sel < self.perfil.macros.len(), egui::Button::new(t("Borrar"))).clicked() {
                        let m = self.perfil.macros.remove(self.macro_sel);
                        // Los botones que la usaban se quedan sin hacer nada.
                        for a in self.perfil.ratones.iter_mut().flat_map(|p| &mut p.botones) {
                            if matches!(a, Accion::Macro(n, _) if *n == m.nombre) {
                                *a = Accion::Simple([96, 0, 0]);
                            }
                        }
                        self.macro_sel = 0;
                        self.grabando = false;
                    }
                });
                nota(ui, t("Asígnala en la pestaña Botones y pulsa «Aplicar botones»."));
            });
            let ui = &mut cols[1];
            if self.macro_sel >= self.perfil.macros.len() {
                return;
            }
            cristal(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let antes = self.perfil.macros[self.macro_sel].nombre.clone();
                let mut nombre = antes.clone();
                ui.add(egui::TextEdit::singleline(&mut nombre).desired_width(ui.available_width()));
                let libre = !nombre.trim().is_empty() && !self.perfil.macros.iter().any(|m| m.nombre == nombre);
                if nombre != antes && libre {
                    for a in self.perfil.ratones.iter_mut().flat_map(|p| &mut p.botones) {
                        if let Accion::Macro(n, _) = a {
                            if *n == antes {
                                n.clone_from(&nombre);
                            }
                        }
                    }
                    self.perfil.macros[self.macro_sel].nombre = nombre;
                }
                ui.horizontal(|ui| {
                    if self.grabando {
                        if ui.add(egui::Button::new(t("Parar")).fill(ROJO.gamma_multiply(0.6))).clicked() {
                            self.grabando = false;
                        }
                        ui.label(RichText::new(t("Grabando lo que escribes…")).color(ROJO));
                    } else if ui.add(boton_principal(t("Grabar teclas"))).clicked() {
                        self.grabando = true;
                        self.ultimo_paso = None;
                    }
                    let pasos = &mut self.perfil.macros[self.macro_sel].pasos;
                    if ui.button(t("Vaciar")).clicked() {
                        pasos.clear();
                    }
                    ui.menu_button(t("+ Clic"), |ui| {
                        for (n, boton) in [(t("Izquierdo"), 240), (t("Derecho"), 241), (t("Central"), 242)] {
                            if ui.button(n).clicked() && pasos.len() + 2 <= mando::PASOS_MAX {
                                pasos.extend([Paso { tecla: boton, pulsar: true, espera: 50 }, Paso { tecla: boton, pulsar: false, espera: 50 }]);
                            }
                        }
                    });
                });
                let pasos = &mut self.perfil.macros[self.macro_sel].pasos;
                nota(ui, &tf!("{} de {} pasos. La espera es el tiempo antes de cada uno.", pasos.len(), mando::PASOS_MAX));
                let mut quitar = None;
                for (i, p) in pasos.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut p.espera).range(0..=4095).suffix(" ms"));
                        ui.label(if p.pulsar { t("Pulsar") } else { t("Soltar") });
                        ui.label(RichText::new(mando::nombre_tecla(p.tecla)).font(titulo(14.5)));
                        if ui.small_button(t("Quitar")).clicked() {
                            quitar = Some(i);
                        }
                    });
                }
                if let Some(i) = quitar {
                    pasos.remove(i);
                }
            });
        });
    }

    /// El dibujo del teclado se hace al abrir, así que NeoLuz se vuelve a abrir solo.
    fn cambiar_forma(&mut self, f: teclado::Forma) {
        self.perfil.forma = f;
        self.guardar();
        let abierta = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(crate::admin::RELEVAR).spawn());
        if abierta.is_ok() {
            return;
        }
        self.estado = t("Cierra NeoLuz y vuelve a abrirla para ver el cambio.").into();
    }

    pub fn pagina_ajustes(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 16, top: 4, bottom: 12 })).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.columns(2, |cols| {
                    let ui = &mut cols[0];
                    cristal(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.heading(t("Segundo plano"));
                        interruptor(ui, &mut self.perfil.segundo_plano, t("Al cerrar la ventana, seguir junto al reloj"));
                        nota(ui, t("Los efectos siguen. Para cerrarla del todo: clic derecho en el icono > Salir."));
                        let libre = self.permiso.is_none();
                        let mut inicio = self.al_encender || self.con_admin;
                        if ui.add_enabled_ui(libre, |ui| interruptor(ui, &mut inicio, t("Abrir NeoLuz al encender el PC"))).inner.changed() {
                            if self.con_admin {
                                self.pedir_admin(false, &ui.ctx().clone());
                            } else {
                                match bandeja::iniciar_al_encender(inicio) {
                                Ok(()) => self.al_encender = inicio,
                                Err(e) => self.estado = tf!("No he podido cambiar el inicio: {}.", e),
                                }
                            }
                        }
                        nota(ui, t("Arranca escondida y pone tus efectos sola. Si mueves NeoLuz a otra carpeta, ábrela una vez para que se actualice."));
                        #[cfg(not(windows))]
                        {
                            if escritorio("GNOME") {
                                nota(ui, t("En GNOME el icono necesita la extensión AppIndicator. Si no lo ves, abre NeoLuz otra vez y volverá la ventana."));
                            }
                            let mut menu = bandeja::en_el_menu();
                            if interruptor(ui, &mut menu, t("Aparecer en el menú de aplicaciones")).changed() {
                                if let Err(e) = bandeja::poner_en_el_menu(menu) {
                                    self.estado = tf!("No he podido cambiarlo: {}.", e);
                                }
                            }
                        }
                        if cfg!(windows) {
                        let mut como = self.con_admin;
                        if ui.add_enabled_ui(libre, |ui| interruptor(ui, &mut como, t("Como administrador y sin preguntar"))).inner.changed() {
                            self.pedir_admin(como, &ui.ctx().clone());
                        }
                        nota(ui, t("Para que tus pulsaciones se vean también con el Administrador de tareas u otro programa de administrador delante. Windows pregunta solo al cambiarlo. Guarda una copia de NeoLuz en Archivos de programa."));
                        if self.anticuada && ui.add_enabled(libre, boton_principal(t("Actualizar esa copia"))).clicked() {
                            self.pedir_admin(true, &ui.ctx().clone());
                        }
                        nota(ui, if self.elevado { t("Ahora mismo va como administrador.") } else { t("Ahora mismo va como programa normal.") });
                        }
                    });
                    ui.add_space(6.0);
                    #[cfg(not(windows))]
                    if !crate::hid::simulado() {
                        cristal(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.heading(t("Privacidad de las teclas"));
                            self.zona_servicio(ui, true);
                        });
                        ui.add_space(6.0);
                    }
                    cristal(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.heading(t("Idioma y teclado"));
                        ui.horizontal_wrapped(|ui| {
                            for (codigo, nombre, _) in &idioma::IDIOMAS {
                                if ui.selectable_label(idioma::actual() == *codigo, *nombre).clicked() {
                                    idioma::poner(Some(codigo));
                                    self.perfil.idioma = Some(codigo.to_string());
                                    self.estado.clear();
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for (f, nombre) in [(teclado::Forma::Iso, t("Europea (ISO)")), (teclado::Forma::Ansi, t("Americana (ANSI)"))] {
                                if ui.selectable_label(self.perfil.forma == f, nombre).clicked() && self.perfil.forma != f {
                                    self.cambiar_forma(f);
                                }
                            }
                        });
                        nota(ui, t("La europea tiene el Intro alto. La americana es experimental: nadie la ha probado aún. Las letras del dibujo salen de la distribución que tengas puesta en el sistema."));
                    });
                    ui.add_space(6.0);
                    // En Linux, solo KDE sabe difuminar lo que hay detrás.
                    let kde = escritorio("KDE");
                    if cfg!(windows) || kde {
                        cristal(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.heading(t("Aspecto"));
                            if interruptor(ui, &mut self.perfil.cristal, if kde { t("Fondo de cristal de KDE") } else { t("Fondo de cristal de Windows 11") }).changed() {
                                bandeja::cristal(self.ventana, self.perfil.cristal);
                            }
                            nota(ui, t("Deja ver difuminado lo que hay detrás. Si se ve raro o va lento, apágalo."));
                        });
                        ui.add_space(6.0);
                    }
                    cristal(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.heading(t("Otras cosas"));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(t("Dispositivos USB…")).clicked() {
                                self.ver_dispositivos = true;
                                let _ = self.ordenes.send(Orden::Buscar);
                            }
                            let texto = if self.seguro { t("¿Seguro? Pulsa otra vez") } else { t("Ratón a valores de fábrica") };
                            let r = ui.add_enabled(self.raton.is_some() && !self.enviando, egui::Button::new(texto)).on_hover_text(t("Borra botones, DPI, macros y luz guardados dentro del ratón"));
                            // La pregunta no se queda armada si te vas a otro sitio.
                            self.seguro &= r.contains_pointer();
                            if r.clicked() {
                                if self.seguro {
                                    let m = mando::restablecer(self.secuencia);
                                    self.enviar_raton(t("el restablecimiento"), vec![(m, 0)]);
                                }
                                self.seguro = !self.seguro;
                            }
                        });
                        nota(ui, &tf!("NeoLuz {} · no es un programa oficial de MadKat", env!("CARGO_PKG_VERSION")));
                    });

                    let ui = &mut cols[1];
                    cristal(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.heading(t("Fluidez del teclado"));
                        ui.spacing_mut().slider_width = 220.0;
                        let r = ui.add(Slider::new(&mut self.perfil.envio.fps, 5..=60).suffix(" fps"));
                        if r.changed() && self.perfil.directo {
                            self.pintar(Dibujo::Efectos);
                        }
                        nota(ui, t("Fotogramas que la app envía cada segundo. Tu teclado enseña unos 17 como mucho, pero con 60 los movimientos salen más regulares. Bájalo si quieres que trabaje menos."));
                        interruptor(ui, &mut self.perfil.suave, t("Difuminar el movimiento"));
                        nota(ui, t("Las ondas dejan un poco de estela, como en el cine, y se notan menos los saltos."));
                        if self.perfil.envio.velocidad >= 5 {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(t("Refresco rápido activado")).color(VERDE));
                                if ui.button(t("Volver al normal")).clicked() {
                                    self.perfil.envio.velocidad = 4;
                                    self.reanudar();
                                }
                            });
                        } else if ui.horizontal(|ui| ui.add_enabled(self.perfil.graba == Some(false), egui::Button::new(t("Probar un refresco más rápido…")))).inner.on_hover_text(t("Usa la velocidad 6, que el teclado no documenta (va de 1 a 5). Podría ir más rápido, no hacer nada o dejar las luces raras hasta poner otro efecto.")).clicked() {
                            self.rapida = true;
                            self.pagina = Pagina::Teclado;
                            let e = crate::katboard::Envio { velocidad: 5, solo_cambios: false, fps: 60, ..self.perfil.envio };
                            self.salida.mandar(salida::Orden::Pintar(e, Dibujo::Punto));
                        }
                    });
                    ui.add_space(6.0);
                    cristal(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.heading(t("Pruebas del teclado"));
                        let listo = !matches!(self.salida.estado(), Estado::Desconectado | Estado::Error(_));
                        ui.add_enabled_ui(listo, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let mut ir = true;
                                if ui.button(t("Una tecla no se enciende")).clicked() {
                                    self.elige_buscada = true;
                                } else if ui.button(t("Memoria")).clicked() {
                                    self.probar_memoria();
                                } else if ui.button(t("Luces")).clicked() {
                                    self.probar(0);
                                } else if ui.button(t("Calibrar todas las teclas")).clicked() {
                                    self.calibrar();
                                } else {
                                    ir = false;
                                }
                                if ir {
                                    self.pagina = Pagina::Teclado;
                                }
                            });
                        });
                        if !listo {
                            nota(ui, t("Conecta antes el teclado."));
                        }
                    });
                    ui.add_space(6.0);
                    cristal(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        self.efectos_fabrica(ui);
                    });
                });
            });
        });
    }

    /// Prueba a ojo del refresco no documentado.
    pub fn pasos_rapida(&mut self, ui: &mut Ui) {
        ui.label(RichText::new(t("¿Cómo se mueve ahora el punto blanco por tu teclado?")).font(titulo(18.0)).color(ACENTO));
        nota(ui, t("Es la velocidad 6, sin documentar. Si algo se ve mal, contesta y vuelvo a la normal."));
        ui.horizontal(|ui| {
            let mut fin = false;
            if ui.button(t("Más fluido que antes")).clicked() {
                self.perfil.envio.velocidad = 5;
                self.estado = t("Activado. Se puede quitar en Ajustes.").into();
                fin = true;
            }
            if ui.button(t("Igual")).clicked() | ui.button(t("Raro, apagado o más lento")).clicked() {
                self.estado = t("Lo dejo en la velocidad normal.").into();
                fin = true;
            }
            if fin {
                self.rapida = false;
                self.reanudar();
            }
        });
    }
}

/// ¿Es este el escritorio de Linux? En Windows, ninguno.
fn escritorio(cual: &str) -> bool {
    cfg!(not(windows)) && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|e| e.contains(cual))
}

/// Una tecla de cristal con su luz por debajo.
pub fn tecla_cristal(p: &egui::Painter, r: egui::Rect, c: Color32) {
    p.rect_filled(r.expand(2.5), 10.0, c.gamma_multiply(0.30));
    p.rect_filled(r, 8.0, c.lerp_to_gamma(Color32::from_rgb(20, 20, 26), 0.10));
    p.rect(r, 8.0, Color32::TRANSPARENT, Stroke::new(1.0, blanco(60)), StrokeKind::Inside);
    // Brillo del canto superior del cristal.
    p.rect_filled(egui::Rect::from_min_max(r.min + vec2(4.0, 3.0), egui::Pos2::new(r.right() - 4.0, r.top() + r.height() * 0.36)), 5.0, blanco(26));
}

