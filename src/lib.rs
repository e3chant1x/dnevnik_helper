pub mod backend;
pub mod grab_ff;
pub mod ui_theme;

use backend::{build_query, fetch_homework_sync, load_config, preset_books, save_config, search_online_sync, Config, HomeworkItem, SearchHit};
use eframe::egui::{self, Color32, Margin, RichText, Stroke};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use ui_theme::{accent_button, apply_madness_style, glass_card, nav_pill, subject_badge, PALETTES};

#[derive(PartialEq)]
enum Tab { Homework, Settings }

enum BgEvent {
    Hw(Result<(Vec<HomeworkItem>, String), String>),
    Sol(Result<Vec<SearchHit>, String>),
}

pub struct App {
    tab: Tab,
    pal_idx: usize,
    cfg: Config,
    filter: String,
    custom_query: String,
    status: String,
    loading_hw: bool,
    loading_sol: bool,
    items: Vec<HomeworkItem>,
    selected: Option<usize>,
    solutions: Vec<SearchHit>,
    tx: Sender<BgEvent>,
    rx: Receiver<BgEvent>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_madness_style(&cc.egui_ctx, PALETTES[0]);
        let cfg = load_config().unwrap_or_default();
        let (tx, rx) = channel();
        let mut app = Self {
            tab: if cfg.cookie.trim().is_empty() { Tab::Settings } else { Tab::Homework },
            pal_idx: 0,
            cfg,
            filter: String::new(),
            custom_query: String::new(),
            status: "Готово".into(),
            loading_hw: false,
            loading_sol: false,
            items: Vec::new(),
            selected: None,
            solutions: Vec::new(),
            tx,
            rx,
        };
        if !app.cfg.cookie.trim().is_empty() {
            app.load_hw(cc.egui_ctx.clone());
        }
        app
    }

    fn load_hw(&mut self, ctx: egui::Context) {
        self.loading_hw = true;
        self.status = "Загрузка ДЗ...".into();
        let (cookie, tx) = (self.cfg.cookie.clone(), self.tx.clone());
        thread::spawn(move || {
            let _ = tx.send(BgEvent::Hw(fetch_homework_sync(&cookie).map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
    }

    fn run_search(&mut self, query: String, ctx: egui::Context) {
        self.loading_sol = true;
        self.status = "Поиск решения...".into();
        self.solutions.clear();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(BgEvent::Sol(search_online_sync(&query).map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let pal = PALETTES[self.pal_idx];
        let ac = pal.accent;
        let is_mobile = ctx.content_rect().width() < 650.0;

        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                BgEvent::Hw(Ok((list, fresh_cookie))) => {
                    self.cfg.cookie = fresh_cookie;
                    self.loading_hw = false;
                    for it in &list { self.cfg.books.entry(it.subject.clone()).or_default(); }
                    self.status = format!("Заданий: {}", list.len());
                    self.items = list;
                }
                BgEvent::Hw(Err(e)) => { self.loading_hw = false; self.status = e; self.tab = Tab::Settings; }
                BgEvent::Sol(Ok(hits)) => { self.loading_sol = false; self.status = format!("Найдено: {}", hits.len()); self.solutions = hits; }
                BgEvent::Sol(Err(e)) => { self.loading_sol = false; self.status = format!("Ошибка: {}", e); }
            }
        }

        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::NONE.fill(pal.panel).inner_margin(Margin::symmetric(10, 8)).stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 50))))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("⚡ DNEVNIK").size(15.0).strong().color(ac));
                    if nav_pill(ui, "📚 ДЗ", self.tab == Tab::Homework, ac) { self.tab = Tab::Homework; self.selected = None; }
                    if nav_pill(ui, "⚙ Настройки", self.tab == Tab::Settings, ac) { self.tab = Tab::Settings; }
                    if ui.button("🎨").clicked() {
                        self.pal_idx = (self.pal_idx + 1) % PALETTES.len();
                        apply_madness_style(ctx, PALETTES[self.pal_idx]);
                    }
                    if ui.add_enabled(!self.loading_hw, egui::Button::new("🔄")).clicked() { self.load_hw(ctx.clone()); }
                });
            });

        egui::TopBottomPanel::bottom("bot")
            .frame(egui::Frame::NONE.fill(pal.panel).inner_margin(Margin::symmetric(10, 5)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.loading_hw || self.loading_sol { ui.spinner(); }
                    ui.label(RichText::new(format!("● {}", self.status)).small().color(ac));
                });
            });

        if self.tab == Tab::Settings {
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(pal.bg).inner_margin(12.0)).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    glass_card(ui, pal, false, |ui| {
                        ui.label(RichText::new("АВТОРИЗАЦИЯ И ПРЕФИКС").strong().color(Color32::WHITE));
                        ui.label("Cookie из Дневник.ру:");
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.cookie).desired_width(ui.available_width()).hint_text("DnevnikAuth_a=..."));
                        ui.label("Префикс запроса:");
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.global_prefix).desired_width(ui.available_width()));
                    });
                    ui.add_space(8.0);
                    glass_card(ui, pal, false, |ui| {
                        ui.label(RichText::new("УЧЕБНИКИ И ТПО").strong().color(Color32::WHITE));
                        for (subj, book) in self.cfg.books.iter_mut() {
                            ui.horizontal(|ui| {
                                subject_badge(ui, subj, ac);
                                ui.strong(subj);
                                egui::ComboBox::from_id_salt(subj).selected_text("База...").width(120.0).show_ui(ui, |ui| {
                                    for &preset in preset_books(subj) {
                                        if ui.selectable_label(*book == preset, preset).clicked() { *book = preset.to_string(); }
                                    }
                                });
                            });
                            ui.add(egui::TextEdit::singleline(book).desired_width(ui.available_width()).hint_text("Автор / ТПО..."));
                        }
                        ui.add_space(6.0);
                        if accent_button(ui, "💾 Сохранить", ac, 160.0).clicked() {
                            let _ = save_config(&self.cfg);
                            self.tab = Tab::Homework;
                            self.load_hw(ctx.clone());
                        }
                    });
                });
            });
            return;
        }
        if !is_mobile || self.selected.is_none() {
            if !is_mobile {
                egui::SidePanel::left("left").frame(egui::Frame::NONE.fill(pal.bg).inner_margin(10.0)).default_width(330.0).show(ctx, |ui| {
                    self.render_hw_list(ui, pal, ac, ctx);
                });
            } else {
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(pal.bg).inner_margin(10.0)).show(ctx, |ui| {
                    self.render_hw_list(ui, pal, ac, ctx);
                });
                return;
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(pal.bg).inner_margin(10.0)).show(ctx, |ui| {
            if is_mobile {
                if ui.button("⬅ Назад").clicked() { self.selected = None; return; }
                ui.add_space(4.0);
            }
            let Some(it) = self.selected.and_then(|i| self.items.get(i).cloned()) else {
                ui.centered_and_justified(|ui| { ui.label("👈 Выбери задание слева"); });
                return;
            };

            glass_card(ui, pal, true, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("{} • {}", it.subject, it.date)).strong().color(Color32::WHITE));
                ui.label(RichText::new(&it.text).color(ac));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.custom_query).desired_width((ui.available_width() - 60.0).max(120.0)));
                    if accent_button(ui, "🔎", ac, 42.0).clicked() { self.run_search(self.custom_query.clone(), ctx.clone()); }
                });
            });
            ui.add_space(8.0);

            if self.loading_sol { ui.spinner(); return; }
            let ya_url = format!("https://ya.ru{}", urlencoding::encode(&self.custom_query));

            if self.solutions.is_empty() {
                ui.label("Сниппетов не найдено.");
                ui.hyperlink_to("🌐 Открыть в Яндексе", ya_url);
                return;
            }
            ui.horizontal(|ui| {
                if accent_button(ui, "📋 Копировать", ac, 130.0).clicked() {
                    let txt = self.solutions.iter().map(|s| format!("{}\n{}\n{}", s.title, s.snippet, s.url)).collect::<Vec<_>>().join("\n\n");
                    ctx.copy_text(txt);
                    self.status = "Скопировано!".into();
                }
                ui.hyperlink_to("🌐 Яндекс", ya_url);
            });
            egui::ScrollArea::vertical().show(ui, |ui| {
                for s in &self.solutions {
                    glass_card(ui, pal, false, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(&s.title).strong().color(Color32::WHITE));
                        ui.label(RichText::new(&s.snippet).color(Color32::from_rgb(195, 205, 220)));
                        if !s.url.is_empty() { ui.hyperlink_to(RichText::new("🔗 Открыть").color(ac), &s.url); }
                    });
                    ui.add_space(6.0);
                }
            });
        });
    }
}

impl App {
    fn render_hw_list(&mut self, ui: &mut egui::Ui, pal: ui_theme::ThemePalette, ac: Color32, ctx: &egui::Context) {
        ui.add(egui::TextEdit::singleline(&mut self.filter).desired_width(ui.available_width()).hint_text("🔍 Фильтр..."));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            let flt = self.filter.to_lowercase();
            let mut clicked = None;
            for (i, it) in self.items.iter().enumerate() {
                if !flt.is_empty() && !it.subject.to_lowercase().contains(&flt) { continue; }
                let sel = self.selected == Some(i);
                let resp = glass_card(ui, pal, sel, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        subject_badge(ui, &it.subject, ac);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&it.subject).strong().color(if sel { ac } else { Color32::WHITE }));
                            ui.label(RichText::new(&it.date).small().color(Color32::from_rgb(145, 160, 185)));
                        });
                    });
                    ui.label(RichText::new(&it.text).color(Color32::from_rgb(215, 222, 235)));
                }).interact(egui::Sense::click());
                if resp.clicked() { clicked = Some((i, it.clone())); }
                ui.add_space(6.0);
            }
            if let Some((i, it)) = clicked {
                self.selected = Some(i);
                self.custom_query = build_query(&self.cfg, &it.subject, &it.text);
                self.run_search(self.custom_query.clone(), ctx.clone());
            }
        });
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    let mut options = eframe::NativeOptions::default();
    options.android_app = Some(app);
    let _ = eframe::run_native("Dnevnik Helper", options, Box::new(|cc| Ok(Box::new(App::new(cc)))));
}
