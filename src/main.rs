mod grab_ff;
mod backend;
mod ui_theme;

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

struct App {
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
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_madness_style(&cc.egui_ctx, PALETTES[0]);
        let cfg = load_config().unwrap_or_default();
        let (tx, rx) = channel();
        let mut app = Self {
            tab: Tab::Homework,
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
        app.load_hw(cc.egui_ctx.clone());
        app
    }

    fn load_hw(&mut self, ctx: egui::Context) {
        self.loading_hw = true;
        self.status = "Синхронизация с Дневник.ру...".into();
        let (cookie, tx) = (self.cfg.cookie.clone(), self.tx.clone());
        thread::spawn(move || {
            let _ = tx.send(BgEvent::Hw(fetch_homework_sync(&cookie).map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
    }

    fn run_search(&mut self, query: String, ctx: egui::Context) {
        self.loading_sol = true;
        self.status = format!("Поиск: {}", query);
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

        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                BgEvent::Hw(Ok((list, fresh_cookie))) => { self.cfg.cookie = fresh_cookie;
                    self.loading_hw = false;
                    for it in &list { self.cfg.books.entry(it.subject.clone()).or_default(); }
                    self.status = format!("Загружено заданий: {}", list.len());
                    self.items = list;
                }
                BgEvent::Hw(Err(e)) => { self.loading_hw = false; self.status = e; self.tab = Tab::Settings; }
                BgEvent::Sol(Ok(hits)) => { self.loading_sol = false; self.status = format!("Найдено решений: {}", hits.len()); self.solutions = hits; }
                BgEvent::Sol(Err(e)) => { self.loading_sol = false; self.status = format!("Ошибка: {}", e); }
            }
        }

        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::NONE.fill(pal.panel).inner_margin(Margin::symmetric(14, 10)).stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 50))))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("⚡ DNEVNIK HELPER").size(16.0).strong().color(ac));
                    ui.add_space(10.0);
                    if nav_pill(ui, "📚 ДЗ и Решения", self.tab == Tab::Homework, ac) { self.tab = Tab::Homework; }
                    if nav_pill(ui, "⚙ Учебники и База", self.tab == Tab::Settings, ac) { self.tab = Tab::Settings; }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("🎨 Тема").clicked() {
                            self.pal_idx = (self.pal_idx + 1) % PALETTES.len();
                            apply_madness_style(ctx, PALETTES[self.pal_idx]);
                        }
                        if ui.add_enabled(!self.loading_hw, egui::Button::new("🔄 Обновить")).clicked() { self.load_hw(ctx.clone()); }
                        if self.tab == Tab::Homework {
                            ui.add(egui::TextEdit::singleline(&mut self.filter).desired_width(140.0).hint_text("🔍 Предмет..."));
                        }
                    });
                });
            });

        egui::TopBottomPanel::bottom("bot")
            .frame(egui::Frame::NONE.fill(pal.panel).inner_margin(Margin::symmetric(14, 6)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.loading_hw || self.loading_sol { ui.spinner(); }
                    ui.label(RichText::new(format!("● {}", self.status)).small().color(ac));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(pal.name).monospace().size(10.5).color(Color32::from_rgb(115, 130, 155)));
                    });
                });
            });

        if self.tab == Tab::Settings {
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(pal.bg).inner_margin(16.0)).show(ctx, |ui| {
                glass_card(ui, pal, false, |ui| {
                    ui.label(RichText::new("НАСТРОЙКА ПЕРЕМЕННЫХ ПОИСКА").size(15.0).strong().color(Color32::WHITE));
                    ui.horizontal(|ui| {
                        ui.label("Префикс:");
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.global_prefix).desired_width(280.0));
                        ui.label("Cookie:");
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.cookie).desired_width(180.0).password(true)); if ui.button("📋 Вставить").clicked() { if let Ok(mut cb) = arboard::Clipboard::new() { if let Ok(txt) = cb.get_text() { self.cfg.cookie = txt.trim().to_string(); let _ = save_config(&self.cfg); self.load_hw(ctx.clone()); } } }
                    });
                });
                ui.add_space(10.0);
                glass_card(ui, pal, false, |ui| {
                    ui.label(RichText::new("БАЗА УЧЕБНИКОВ И ТПО").size(15.0).strong().color(Color32::WHITE));
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        egui::Grid::new("books_grid").striped(true).num_columns(3).spacing([14.0, 8.0]).show(ui, |ui| {
                            for (subj, book) in self.cfg.books.iter_mut() {
                                ui.horizontal(|ui| { subject_badge(ui, subj, ac); ui.strong(subj); });
                                egui::ComboBox::from_id_salt(subj).selected_text("Из базы...").width(160.0).show_ui(ui, |ui| {
                                    for &preset in preset_books(subj) {
                                        if ui.selectable_label(*book == preset, preset).clicked() { *book = preset.to_string(); }
                                    }
                                });
                                ui.add(egui::TextEdit::singleline(book).desired_width(280.0).hint_text("Автор / ТПО..."));
                                ui.end_row();
                            }
                        });
                    });
                    ui.add_space(8.0);
                    if accent_button(ui, "💾 Сохранить настройки", ac, 190.0).clicked() {
                        let _ = save_config(&self.cfg);
                        self.status = "Настройки сохранены!".into();
                        self.tab = Tab::Homework;
                    }
                });
            });
            return;
        }
        egui::SidePanel::left("left")
            .frame(egui::Frame::NONE.fill(pal.bg).inner_margin(Margin::same(12)))
            .default_width(340.0)
            .show(ctx, |ui| {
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
                            ui.add_space(4.0);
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
            });

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(pal.bg).inner_margin(Margin::same(12))).show(ctx, |ui| {
            let Some(it) = self.selected.and_then(|i| self.items.get(i).cloned()) else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("👈 Выбери задание слева, чтобы найти решение").size(15.0).color(Color32::from_rgb(145, 160, 185)));
                });
                return;
            };

            glass_card(ui, pal, true, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    subject_badge(ui, &it.subject, ac);
                    ui.label(RichText::new(format!("{} • {}", it.subject, it.date)).size(17.0).strong().color(Color32::WHITE));
                });
                ui.add_space(4.0);
                ui.label(RichText::new(&it.text).size(14.5).color(ac));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.custom_query).desired_width(400.0));
                    if accent_button(ui, "🔎 Искать", ac, 95.0).clicked() {
                        self.run_search(self.custom_query.clone(), ctx.clone());
                    }
                });
            });
            ui.add_space(10.0);

            if self.loading_sol {
                ui.horizontal(|ui| { ui.spinner(); ui.label("Ищем решение в сети..."); });
                return;
            }
            let ya_url = format!("https://ya.ru{}", urlencoding::encode(&self.custom_query));

            if self.solutions.is_empty() {
                ui.label("Поисковик не отдал текстовые сниппеты.");
                ui.hyperlink_to("🌐 Открыть в Яндексе", ya_url);
                return;
            }
            ui.horizontal(|ui| {
                if accent_button(ui, "📋 Скопировать всё", ac, 155.0).clicked() {
                    let txt = self.solutions.iter().map(|s| format!("{}\n{}\n{}", s.title, s.snippet, s.url)).collect::<Vec<_>>().join("\n\n");
                    ctx.copy_text(txt);
                    self.status = "Скопировано в буфер обмена!".into();
                }
                ui.add_space(8.0);
                ui.hyperlink_to("🌐 Ещё в Яндексе", ya_url);
            });
            ui.add_space(8.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                for s in &self.solutions {
                    glass_card(ui, pal, false, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(&s.title).strong().size(14.0).color(Color32::WHITE));
                        ui.add_space(2.0);
                        ui.label(RichText::new(&s.snippet).color(Color32::from_rgb(195, 205, 220)));
                        if !s.url.is_empty() {
                            ui.add_space(4.0);
                            ui.hyperlink_to(RichText::new("🔗 Открыть источник").color(ac), &s.url);
                        }
                    });
                    ui.add_space(6.0);
                }
            });
        });
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([980.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native("Dnevnik Helper", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
