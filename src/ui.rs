use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Layout, Margin, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke,
    TextEdit, Ui, pos2, vec2,
};

use crate::{
    app::{App, Load, View},
    service::{Queue, Track},
    time::format_time,
};

const BG: Color32 = Color32::from_rgb(0, 0, 0);
const NAV: Color32 = Color32::from_rgb(0, 0, 0);
const SURFACE: Color32 = Color32::from_rgb(22, 22, 24);
const HOVER: Color32 = Color32::from_rgb(41, 41, 43);
const LINE: Color32 = Color32::from_rgb(50, 50, 53);
const TEXT: Color32 = Color32::from_rgb(255, 255, 255);
const MUTED: Color32 = Color32::from_rgb(157, 157, 162);
const ACCENT: Color32 = Color32::from_rgb(255, 222, 0);
const DARK_TEXT: Color32 = Color32::from_rgb(0, 0, 0);
const WARN: Color32 = Color32::from_rgb(255, 143, 119);

pub fn window_icon() -> egui::IconData {
    if let Ok(image) = image::load_from_memory(include_bytes!("../assets/icon.png")) {
        let rgba = image.into_rgba8();
        return egui::IconData {
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
        };
    }
    let size = 32;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let dx = x.abs_diff(x.clamp(7, 24));
            let dy = y.abs_diff(y.clamp(7, 24));
            let bars = [(8, 3), (12, 6), (16, 8), (20, 5), (24, 3)];
            let is_bar = bars
                .iter()
                .any(|&(column, height)| x == column && y.abs_diff(16) <= height);
            let color = if dx * dx + dy * dy > 49 {
                Color32::TRANSPARENT
            } else if is_bar {
                DARK_TEXT
            } else {
                ACCENT
            };
            rgba.extend_from_slice(&color.to_array());
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Some(root) = std::env::var_os("WINDIR") {
        let system = std::path::PathBuf::from(root).join("Fonts");
        for (name, filename) in [
            ("Segoe", "segoeui.ttf"),
            ("Segoe Semibold", "seguisb.ttf"),
            ("Wave", "seguibl.ttf"),
        ] {
            if let Ok(bytes) = std::fs::read(system.join(filename)) {
                fonts
                    .font_data
                    .insert(name.into(), FontData::from_owned(bytes).into());
                if name == "Segoe" {
                    fonts
                        .families
                        .entry(FontFamily::Proportional)
                        .or_default()
                        .insert(0, name.into());
                } else {
                    fonts.families.insert(
                        FontFamily::Name(if name == "Wave" { "wave" } else { "heading" }.into()),
                        vec![name.into(), "Ubuntu-Light".into()],
                    );
                }
            }
        }
    }
    if !fonts
        .families
        .contains_key(&FontFamily::Name("heading".into()))
    {
        let fallback = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("heading".into()), fallback);
    }
    let fallback = fonts.families[&FontFamily::Name("heading".into())].clone();
    fonts
        .families
        .entry(FontFamily::Name("wave".into()))
        .or_insert(fallback);
    ctx.set_fonts(fonts);

    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(9.0, 7.0);
        style.spacing.interact_size.y = 31.0;
        style.spacing.button_padding = vec2(13.0, 5.0);
        style.spacing.slider_width = 100.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(15.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.0));
        style.visuals = egui::Visuals::dark();
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.extreme_bg_color = NAV;
        style.visuals.panel_fill = BG;
        style.visuals.selection.bg_fill = Color32::from_rgb(94, 78, 8);
        style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        for widget in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            widget.corner_radius = CornerRadius::same(7);
        }
        style.visuals.widgets.inactive.bg_fill = SURFACE;
        style.visuals.widgets.inactive.weak_bg_fill = SURFACE;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
        style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, MUTED);
        style.visuals.widgets.hovered.bg_fill = HOVER;
        style.visuals.widgets.hovered.weak_bg_fill = HOVER;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MUTED);
        style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
        style.visuals.widgets.active.bg_fill = HOVER;
        style.visuals.widgets.active.weak_bg_fill = HOVER;
        style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT);
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.tick();
        if self.session.is_some() && !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                self.toggle_play();
            }
            if ctx.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight)) {
                self.next();
            }
            if ctx.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft)) {
                self.previous();
            }
        }
        egui::TopBottomPanel::bottom("transport")
            .frame(panel(NAV, Margin::symmetric(21, 10)).stroke(Stroke::new(1.0_f32, LINE)))
            .show(ctx, |ui| self.transport(ui));
        egui::SidePanel::left("sidebar")
            .exact_width(206.0)
            .resizable(false)
            .frame(panel(NAV, Margin::same(16)))
            .show(ctx, |ui| self.sidebar(ui));
        if self.show_queue {
            egui::SidePanel::right("up_next")
                .exact_width(242.0)
                .resizable(false)
                .frame(panel(NAV, Margin::same(14)).stroke(Stroke::new(1.0_f32, LINE)))
                .show(ctx, |ui| self.queue_panel(ui));
        }
        if self.show_lyrics {
            egui::SidePanel::right("lyrics_panel")
                .default_width(290.0)
                .frame(panel(NAV, Margin::same(16)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        heading(ui, "Текст песни", 21.0);
                        if ui.button("×").clicked() {
                            self.show_lyrics = false;
                        }
                    });
                    match &self.lyrics {
                        Load::Loading => loading(ui, "Загружаем текст…"),
                        Load::Ready(text) => {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                ui.label(text);
                            });
                        }
                        Load::Error(message) => {
                            ui.label(quiet(message, 13.0));
                            if let Some(track) = self.current() {
                                let mut url = url::Url::parse("https://genius.com/search").unwrap();
                                url.query_pairs_mut().append_pair(
                                    "q",
                                    &format!("{} {}", track.artists, track.title),
                                );
                                ui.hyperlink_to("Найти на Genius", url.as_str());
                            }
                        }
                        Load::Empty => {
                            ui.label(quiet("Выберите трек", 13.0));
                        }
                    }
                });
        }
        egui::CentralPanel::default()
            .frame(panel(BG, Margin::symmetric(27, 24)))
            .show(ctx, |ui| {
                if self.session.is_some() {
                    self.library(ui);
                } else {
                    self.login(ui);
                }
            });
    }
}

impl App {
    fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let logo = ui
                .ctx()
                .data_mut(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new("brand")));
            let logo = logo.unwrap_or_else(|| {
                let icon = window_icon();
                let tex = ui.ctx().load_texture(
                    "brand",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [icon.width as usize, icon.height as usize],
                        &icon.rgba,
                    ),
                    Default::default(),
                );
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new("brand"), tex.clone()));
                tex
            });
            ui.image((logo.id(), vec2(34., 34.)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new("RUSTEX MUSIC")
                        .strong()
                        .size(16.)
                        .color(ACCENT),
                );
                ui.label(quiet("Яндекс Музыка", 11.5));
            });
        });
        ui.add_space(35.0);
        for (view, icon, name) in [
            (View::Wave, Icon::Sound, "Моя волна"),
            (View::Search, Icon::Search, "Поиск"),
            (View::Liked, Icon::Heart, "Мне нравится"),
            (View::Playlists, Icon::Queue, "Плейлисты"),
        ] {
            let enabled = self.session.is_some() || self.view == view;
            if nav_button(ui, icon, name, self.view == view, enabled).clicked() {
                self.view = view;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if let Some(session) = &self.session {
                let name = session.name.clone();
                if ui.add(Button::new("Выйти").frame(false)).clicked() {
                    self.sign_out();
                }
                ui.add(egui::Label::new(quiet(name, 13.0)).truncate());
            } else {
                ui.label(quiet(
                    if self.connecting() {
                        "Подключение…"
                    } else {
                        "Вход не выполнен"
                    },
                    12.0,
                ));
            }
        });
    }

    fn login(&mut self, ui: &mut Ui) {
        let top = (ui.available_height() * 0.15).clamp(0.0, 82.0);
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(124.0, 116.0), Sense::hover());
            let center = rect.center();
            ui.painter().circle_filled(center, 55.0, SURFACE);
            for radius in [51.0, 43.0, 34.0] {
                ui.painter()
                    .circle_stroke(center, radius, Stroke::new(1.0_f32, LINE));
            }
            ui.painter().circle_filled(center, 22.0, ACCENT);
            paint_icon(ui.painter(), center, Icon::Sound, DARK_TEXT, 19.0);
            ui.add_space(13.0);
            if let Some(code) = self.code.clone() {
                heading(ui, "Подтвердите вход", 34.0);
                ui.label(quiet("Введите этот код на странице Яндекс ID.", 15.0));
                ui.add_space(8.0);
                let copy = ui.add(
                    Button::new(
                        RichText::new(&code.value)
                            .monospace()
                            .size(23.0)
                            .color(ACCENT),
                    )
                    .min_size(vec2(124.0, 43.0)),
                );
                if copy.on_hover_text("Скопировать код").clicked() {
                    ui.ctx().copy_text(code.value);
                }
                ui.add_space(4.0);
                if primary(ui, "Открыть Яндекс ID").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(code.url));
                }
                if ui.add(Button::new("Отмена").frame(false)).clicked() {
                    self.cancel_login();
                }
            } else {
                heading(ui, "Ваша музыка", 37.0);
                ui.label(quiet(
                    "Войдите, чтобы открыть поиск, лайки и плейлисты.",
                    15.0,
                ));
                ui.add_space(13.0);
                if self.connecting() {
                    ui.spinner();
                    if ui.add(Button::new("Отмена").frame(false)).clicked() {
                        self.cancel_login();
                    }
                } else if primary(ui, "Войти через Яндекс ID").clicked() {
                    self.start_login();
                }
            }
            if let Some(error) = &self.notice {
                ui.add_space(8.0);
                ui.label(RichText::new(error).size(13.0).color(WARN));
            }
        });
    }

    fn library(&mut self, ui: &mut Ui) {
        if let Some(message) = self.notice.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(message).color(WARN).size(13.0));
                if ui.add(Button::new("Закрыть").frame(false)).clicked() {
                    self.notice = None;
                }
            });
        }
        match self.view {
            View::Artist => {
                if ui.button("‹ Назад").clicked() {
                    self.view = self.artist_back;
                    return;
                }
                ui.add_space(12.);
                heading(ui, &self.artist_info.1, 30.);
                ui.label(quiet("Исполнитель · Популярные треки", 14.));
                ui.add_space(12.);
                match &self.artist_tracks {
                    Load::Ready(t) => self.track_list(
                        ui,
                        &t.clone(),
                        &format!("artist-{}", self.artist_info.0),
                        false,
                    ),
                    Load::Error(e) => {
                        if retry(ui, e) {
                            self.open_artist(self.artist_info.clone())
                        }
                    }
                    _ => loading(ui, "Загружаем треки…"),
                }
            }
            View::Wave => self.wave_view(ui),
            View::Search => self.search_view(ui),
            View::Liked => {
                heading(ui, "Мне нравится", 34.0);
                ui.add_space(14.0);
                match &self.liked {
                    Load::Ready(tracks) => {
                        self.track_list(ui, &tracks.clone(), "liked_tracks", false)
                    }
                    Load::Error(error) => {
                        if retry(ui, error) {
                            self.load_liked();
                        }
                    }
                    Load::Empty | Load::Loading => loading(ui, "Загружаем лайки…"),
                }
            }
            View::Playlists => self.playlists_view(ui),
        }
    }

    fn wave_view(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        let mut hero = area;
        if area.width() > 680. {
            if let Load::Ready(list) = &self.liked {
                let list = list.clone();
                let mut rail = area;
                rail.set_width((area.width() * 0.32).min(310.));
                hero.min.x = rail.right() + 16.;
                ui.scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                    heading(ui, "Мне нравится", 19.);
                    ui.add_space(12.);
                    egui::ScrollArea::vertical()
                        .id_salt("wave_favorites")
                        .show_rows(ui, 66., list.len(), |ui, range| {
                            for idx in range {
                                let t = &list[idx];
                                ui.horizontal(|ui| {
                                    if self.cover_image(ui, Some(t), 56., t.available).clicked() {
                                        self.play_from(&list, idx);
                                    }
                                    ui.vertical(|ui| {
                                        ui.set_width(ui.available_width());
                                        ui.add_space(6.);
                                        if ui
                                            .add_enabled(
                                                t.available,
                                                egui::Label::new(
                                                    RichText::new(&t.title)
                                                        .color(TEXT)
                                                        .strong()
                                                        .size(15.),
                                                )
                                                .truncate()
                                                .sense(Sense::click()),
                                            )
                                            .clicked()
                                        {
                                            self.play_from(&list, idx);
                                        }
                                        self.artist_links(ui, t);
                                    });
                                });
                                ui.add_space(10.);
                            }
                        });
                });
            }
        }
        let c = hero.center();
        let d = hero.width().min(hero.height() * 1.04);
        let id = egui::Id::new("wave_glow");
        let glow = ui
            .ctx()
            .data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
            .unwrap_or_else(|| {
                let mut img = egui::ColorImage::filled([384, 384], BG);
                for (i, p) in img.pixels.iter_mut().enumerate() {
                    let x = (i % 384) as f32 / 192. - 1.;
                    let y = (i / 384) as f32 / 192. - 1.;
                    let a = y.atan2(x);
                    let r = x.hypot(y)
                        * (1.
                            + 0.065 * (5. * a).sin()
                            + 0.042 * (9. * a).cos()
                            + 0.05 * (17. * a).sin().powi(8));
                    let core = 1. / (1. + (16. * (r - 0.47)).exp());
                    let rim = (-(r - 0.54).powi(2) * 35.).exp();
                    *p = Color32::from_rgb(
                        (209. * core + rim * (128. + 65. * x)) as u8,
                        (174. * core + rim * 28.) as u8,
                        (rim * (93. - 90. * x)) as u8,
                    );
                }
                let tex = ui.ctx().load_texture("wave_glow", img, Default::default());
                ui.ctx().data_mut(|data| data.insert_temp(id, tex.clone()));
                tex
            });
        let painter = ui.painter_at(hero);
        painter.image(
            glow.id(),
            Rect::from_center_size(c - vec2(0., d * 0.1), vec2(d, d)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            TEXT,
        );
        let title = c - vec2(0., d * 0.19);
        let font = FontId::new((d * 0.153).min(96.), FontFamily::Name("wave".into()));
        for dx in 0..2 {
            painter.text(
                title + vec2(dx as f32, 0.),
                Align2::CENTER_CENTER,
                "Моя волна",
                font.clone(),
                TEXT,
            );
        }
        let active = self.wave_active;
        if active {
            if let Some(t) = self.current().cloned() {
                let size = (d * 0.16).min(96.);
                let rect = Rect::from_center_size(c + vec2(0., d * 0.07), vec2(size, size));
                if let Some(tex) = t.cover.as_deref().and_then(|u| self.cover(u)) {
                    painter.image(
                        tex,
                        rect,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        TEXT,
                    );
                }
                let pill = Rect::from_center_size(
                    c + vec2(0., d * 0.24),
                    vec2((hero.width() - 16.).min(380.), 38.),
                );
                painter.rect_filled(pill, 19., SURFACE);
                ui.put(
                    pill.shrink2(vec2(14., 0.)),
                    egui::Label::new(RichText::new(t.title).strong().size(16.)).truncate(),
                );
            }
        }
        let busy = self.wave_busy() && self.current().is_none();
        let y = (c.y + d * 0.39).min(hero.bottom() - 32.);
        if busy {
            painter.text(
                pos2(c.x, y),
                Align2::CENTER_CENTER,
                "Подбираем треки…",
                FontId::proportional(16.),
                TEXT,
            );
        } else {
            let current = self.current().cloned();
            let offset = (hero.width() * 0.22).min(68.);
            for (side, icon, label, enabled) in [
                (-1., Icon::Previous, "Предыдущий", current.is_some()),
                (1., Icon::Next, "Следующий", self.can_next()),
            ] {
                let r = Rect::from_center_size(pos2(c.x + side * offset, y), vec2(40., 40.));
                ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                    if icon_button(ui, icon, label, enabled, false, 40.).clicked() {
                        if side < 0. {
                            self.previous()
                        } else {
                            self.next()
                        }
                    }
                });
            }
            if hero.width() >= 270. {
                let muted = self.volume == 0.;
                let (liked, enabled) = current
                    .as_ref()
                    .map(|t| self.like_status(t))
                    .unwrap_or_default();
                for (side, icon, label, enabled, on) in [
                    (
                        -1.,
                        Icon::Volume,
                        if muted {
                            "Включить звук"
                        } else {
                            "Выключить звук"
                        },
                        true,
                        muted,
                    ),
                    (
                        1.,
                        Icon::Heart,
                        if liked {
                            "Убрать лайк"
                        } else {
                            "Поставить лайк"
                        },
                        enabled,
                        liked,
                    ),
                ] {
                    let r = Rect::from_center_size(pos2(c.x + side * 112., y), vec2(38., 38.));
                    painter.circle_filled(r.center(), 19., SURFACE);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                        if icon_button(ui, icon, label, enabled, on, 38.).clicked() {
                            if side < 0. {
                                self.set_volume(if muted {
                                    self.previous_volume.max(0.01)
                                } else {
                                    0.
                                });
                            } else if let Some(t) = current.clone() {
                                self.toggle_like(t);
                            }
                        }
                    });
                }
            }
            let rect = Rect::from_center_size(pos2(c.x, y), vec2(60., 60.));
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                let paused = active && self.playing;
                if icon_button(
                    ui,
                    if paused { Icon::Pause } else { Icon::Play },
                    if paused {
                        "Пауза"
                    } else {
                        "Включить Мою волну"
                    },
                    true,
                    true,
                    60.,
                )
                .clicked()
                {
                    if active {
                        self.toggle_play()
                    } else {
                        self.start_wave()
                    }
                }
            });
        }
    }

    fn search_view(&mut self, ui: &mut Ui) {
        heading(ui, "Поиск", 34.0);
        ui.add_space(12.0);
        let mut submit = false;
        ui.horizontal(|ui| {
            let input = ui.add_sized(
                [(ui.available_width() - 92.0).max(85.0), 39.0],
                TextEdit::singleline(&mut self.search)
                    .hint_text("Трек или исполнитель")
                    .char_limit(180)
                    .id_salt("search_field")
                    .vertical_align(Align::Center)
                    .margin(Margin::symmetric(10, 7)),
            );
            submit = (input.has_focus() || input.lost_focus())
                && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if ui.add_sized([83.0, 39.0], Button::new("Найти")).clicked() {
                submit = true;
            }
        });
        if submit {
            self.submit_search();
        }
        ui.add_space(15.0);
        match &self.results {
            Load::Ready(tracks) if !tracks.is_empty() => {
                ui.add(
                    egui::Label::new(quiet(format!("Треки · {}", self.searched), 13.0)).truncate(),
                );
                self.track_list(ui, &tracks.clone(), "search_tracks", self.more);
            }
            Load::Ready(_) => empty(ui, Icon::Search, "По вашему запросу ничего не нашлось"),
            Load::Empty => empty(
                ui,
                Icon::Search,
                "Введите название трека или имя исполнителя",
            ),
            Load::Loading => loading(ui, "Ищем треки…"),
            Load::Error(error) => {
                if retry(ui, error) {
                    self.submit_search();
                }
            }
        }
    }

    fn playlists_view(&mut self, ui: &mut Ui) {
        if let Some(playlist) = self.playlist.clone() {
            if ui
                .add(Button::new("‹ Все плейлисты").frame(false))
                .clicked()
            {
                self.close_playlist();
                return;
            }
            heading(ui, &playlist.title, 33.0);
            ui.add_space(12.0);
            match &self.playlist_tracks {
                Load::Ready(tracks) => self.track_list(ui, &tracks.clone(), &playlist.key, false),
                Load::Error(error) => {
                    if retry(ui, error) {
                        self.open_playlist(playlist);
                    }
                }
                Load::Empty | Load::Loading => loading(ui, "Загружаем треки…"),
            }
            return;
        }
        heading(ui, "Плейлисты", 34.0);
        ui.add_space(14.0);
        match &self.playlists {
            Load::Ready(playlists) if playlists.is_empty() => {
                empty(ui, Icon::Queue, "У вас пока нет плейлистов")
            }
            Load::Ready(playlists) => {
                let playlists = playlists.clone();
                let mut selected = None;
                let columns = ((ui.available_width() / 158.0) as usize).max(1);
                egui::ScrollArea::vertical()
                    .id_salt("playlists")
                    .show(ui, |ui| {
                        for row in playlists.chunks(columns) {
                            ui.horizontal_top(|ui| {
                                for playlist in row {
                                    ui.vertical(|ui| {
                                        ui.set_width(142.0);
                                        let (rect, response) = ui.allocate_exact_size(
                                            vec2(142.0, 142.0),
                                            Sense::click(),
                                        );
                                        ui.painter().rect_filled(rect, 8.0, SURFACE);
                                        if let Some(texture) = playlist
                                            .cover
                                            .as_deref()
                                            .and_then(|url| self.cover(url))
                                        {
                                            ui.painter().image(
                                                texture,
                                                rect,
                                                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                                                Color32::WHITE,
                                            );
                                        } else {
                                            paint_icon(
                                                ui.painter(),
                                                rect.center(),
                                                Icon::Sound,
                                                MUTED,
                                                35.0,
                                            );
                                        }
                                        if response.clicked() {
                                            selected = Some(playlist.clone());
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&playlist.title).size(14.0),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&playlist.title);
                                        if let Some(count) = playlist.count {
                                            ui.label(quiet(format!("{count} треков"), 12.0));
                                        }
                                    });
                                }
                            });
                            ui.add_space(12.0);
                        }
                    });
                if let Some(playlist) = selected {
                    self.open_playlist(playlist);
                }
            }
            Load::Error(error) => {
                if retry(ui, error) {
                    self.load_playlists();
                }
            }
            Load::Empty | Load::Loading => loading(ui, "Загружаем плейлисты…"),
        }
    }

    fn track_list(&mut self, ui: &mut Ui, tracks: &Queue, key: &str, more: bool) {
        if tracks.is_empty() {
            empty(ui, Icon::Sound, "Здесь пока нет треков");
            return;
        }
        ui.add_space(4.0);
        if more {
            let reserved = 40.0;
            let height = (ui.available_height() - reserved).max(100.0);
            egui::ScrollArea::vertical()
                .id_salt((key, &self.searched))
                .max_height(height)
                .show_rows(ui, 52.0, tracks.len(), |ui, rows| {
                    for index in rows {
                        self.track_row(ui, tracks, index);
                    }
                });
            if ui
                .add_enabled(!self.search_busy(), Button::new("Ещё треки"))
                .clicked()
            {
                self.find_page(self.next_page);
            }
        } else {
            egui::ScrollArea::vertical()
                .id_salt((key, &self.searched))
                .show_rows(ui, 52.0, tracks.len(), |ui, rows| {
                    for index in rows {
                        self.track_row(ui, tracks, index);
                    }
                });
        }
    }

    fn artist_links(&mut self, ui: &mut Ui, track: &Track) {
        if track.credits.is_empty() {
            ui.label(quiet(&track.artists, 12.));
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let width = (ui.available_width() / track.credits.len() as f32 - 5.).max(20.);
            for (i, info) in track.credits.iter().enumerate() {
                if i > 0 {
                    ui.label(quiet(",", 12.));
                }
                let response = ui
                    .add_sized(
                        vec2(
                            width.min(
                                ui.painter()
                                    .layout_no_wrap(
                                        info.1.clone(),
                                        FontId::proportional(12.),
                                        MUTED,
                                    )
                                    .size()
                                    .x
                                    + 2.,
                            ),
                            16.,
                        ),
                        egui::Label::new(quiet(&info.1, 12.))
                            .truncate()
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(&info.1);
                if response.hovered() {
                    ui.painter().hline(
                        response.rect.x_range(),
                        response.rect.bottom(),
                        Stroke::new(1., ACCENT),
                    );
                }
                if response.clicked() {
                    self.open_artist(info.clone());
                }
            }
        });
    }
    fn track_row(&mut self, ui: &mut Ui, tracks: &Queue, index: usize) {
        let track = &tracks[index];
        let active = self.current().is_some_and(|item| item.id == track.id);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
        if ui.rect_contains_pointer(row) || active {
            ui.painter().rect_filled(row, 7.0, SURFACE);
        }
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(row.shrink2(vec2(5.0, 2.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    let play = icon_button(
                        ui,
                        Icon::Play,
                        "Воспроизвести",
                        track.available,
                        active,
                        30.0,
                    );
                    let cover = self.cover_image(ui, Some(track), 40.0, track.available);
                    if play.clicked() || cover.clicked() {
                        self.play_from(tracks, index);
                    }
                    let label_width = (ui.available_width() - 113.0).max(34.0);
                    ui.allocate_ui_with_layout(
                        vec2(label_width, 44.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_max_width(label_width);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(3.0);
                            let color = if active {
                                ACCENT
                            } else if track.available {
                                TEXT
                            } else {
                                MUTED
                            };
                            let title = ui.add(
                                egui::Label::new(
                                    RichText::new(&track.title).size(15.0).color(color),
                                )
                                .truncate()
                                .sense(if track.available {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                }),
                            );
                            if title.on_hover_text(&track.title).clicked() {
                                self.play_from(tracks, index);
                            }
                            self.artist_links(ui, track);
                        },
                    );
                    let (liked, enabled) = self.like_status(track);
                    let like_title = if liked {
                        "Убрать лайк"
                    } else {
                        "Поставить лайк"
                    };
                    if icon_button(ui, Icon::Heart, like_title, enabled, liked, 30.0).clicked() {
                        self.toggle_like(track.clone());
                    }
                    if icon_button(
                        ui,
                        Icon::Plus,
                        "Добавить в очередь",
                        track.available,
                        false,
                        30.0,
                    )
                    .clicked()
                    {
                        self.enqueue(track.clone());
                        self.show_queue = true;
                    }
                    let duration = format_time(track.duration, track.duration);
                    ui.add(egui::Label::new(quiet(duration, 11.0).monospace()).truncate());
                });
            },
        );
    }

    fn queue_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            heading(ui, "Очередь", 21.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Close, "Закрыть очередь", true, false, 28.0).clicked()
                {
                    self.show_queue = false;
                }
            });
        });
        ui.add_space(12.0);
        if self.queue.is_empty() {
            ui.label(quiet("Добавьте треки кнопкой «+».", 13.0));
            return;
        }
        let first = self.index.unwrap_or(0);
        egui::ScrollArea::vertical()
            .id_salt("queue_tracks")
            .show_rows(ui, 43.0, self.queue.len() - first, |ui, rows| {
                for offset in rows {
                    let index = first + offset;
                    let track = &self.queue[index];
                    let selected = Some(index) == self.index;
                    let title = format!("{}\n{}", track.title, track.artists);
                    let color = if selected { ACCENT } else { TEXT };
                    let row = ui.add_enabled(
                        track.available,
                        Button::new(RichText::new(title).color(color).size(13.0))
                            .min_size(vec2(ui.available_width(), 43.0))
                            .truncate(),
                    );
                    if row.on_hover_text(&track.title).clicked() {
                        self.play_index(index);
                    }
                }
            });
    }

    fn transport(&mut self, ui: &mut Ui) {
        let current = self.current().cloned();
        let progress = self.progress();
        let limit = if progress.duration > 0.0 {
            progress.duration
        } else {
            current.as_ref().map_or(0.0, |track| track.duration)
        };
        let advancing = self.playing && progress.advancing;
        let can_seek = progress.can_seek && limit > 0.0;
        if !can_seek {
            self.timeline.cancel_preview();
        }
        let mut position =
            self.timeline
                .position(progress.position, limit, advancing, Instant::now());
        ui.horizontal(|ui| {
            let (elapsed, _) = ui.allocate_exact_size(vec2(58.0, 15.0), Sense::hover());
            let width = (ui.available_width() - 67.0).max(40.0);
            let slider = ui
                .push_id(self.timeline.generation(), |ui| {
                    seek_slider(ui, &mut position, limit, width, can_seek)
                })
                .inner;
            if can_seek
                && let Some(target) = self.timeline.scrub(
                    position,
                    slider.changed(),
                    slider.dragged(),
                    slider.drag_stopped(),
                )
            {
                self.seek(target);
            }
            if (advancing && !slider.dragged()) || self.timeline.seek_pending() {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
            ui.painter().text(
                elapsed.center(),
                Align2::CENTER_CENTER,
                format_time(position, limit),
                FontId::monospace(11.0),
                MUTED,
            );
            ui.add_sized(
                [58.0, 15.0],
                egui::Label::new(quiet(format_time(limit, limit), 11.0).monospace()),
            );
        });
        ui.horizontal(|ui| {
            let width = ui.available_width();
            self.cover_image(ui, current.as_ref(), 42.0, false);
            let caption_width = (width * 0.5 - 125.0).max(100.0);
            ui.allocate_ui_with_layout(
                vec2(caption_width, 42.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(caption_width);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                current
                                    .as_ref()
                                    .map_or("Ничего не играет", |track| &track.title),
                            )
                            .size(14.0),
                        )
                        .truncate(),
                    );
                    if let Some(track) = current.as_ref()
                        && self.player_notice.is_none()
                        && !self.wave_busy()
                        && !progress.busy
                    {
                        self.artist_links(ui, track);
                        return;
                    }
                    let subtitle = if let Some(message) = self.player_notice.as_deref() {
                        (message, WARN)
                    } else if self.wave_busy() {
                        ("Подбираем треки…", MUTED)
                    } else if progress.busy {
                        ("Загрузка аудио…", MUTED)
                    } else {
                        (
                            current.as_ref().map_or("", |track| track.artists.as_str()),
                            MUTED,
                        )
                    };
                    ui.add(
                        egui::Label::new(RichText::new(subtitle.0).size(12.0).color(subtitle.1))
                            .truncate(),
                    )
                    .on_hover_text(subtitle.0);
                },
            );
            let has_track = current.is_some();
            if icon_button(
                ui,
                Icon::Previous,
                "Предыдущий · Alt + ←",
                has_track,
                false,
                34.0,
            )
            .clicked()
            {
                self.previous();
            }
            let (icon, label) = if self.playing {
                (Icon::Pause, "Пауза · Пробел")
            } else {
                (Icon::Play, "Воспроизвести · Пробел")
            };
            if icon_button(
                ui,
                icon,
                label,
                !self.wave_busy() && (has_track || self.next_index().is_some()),
                true,
                44.0,
            )
            .clicked()
            {
                self.toggle_play();
            }
            if icon_button(
                ui,
                Icon::Next,
                "Следующий · Alt + →",
                self.can_next(),
                false,
                34.0,
            )
            .clicked()
            {
                self.next();
            }
            if let Some(track) = current.clone() {
                let (liked, enabled) = self.like_status(&track);
                if icon_button(
                    ui,
                    Icon::Heart,
                    if liked {
                        "Убрать лайк"
                    } else {
                        "Поставить лайк"
                    },
                    enabled,
                    liked,
                    34.0,
                )
                .clicked()
                {
                    self.toggle_like(track);
                }
            } else {
                icon_button(ui, Icon::Heart, "Поставить лайк", false, false, 34.0);
            }
            let fade_button =
                Button::new(RichText::new("3 с").size(12.).strong().color(if self.fade {
                    DARK_TEXT
                } else {
                    MUTED
                }))
                .fill(if self.fade { ACCENT } else { HOVER })
                .corner_radius(11.)
                .min_size(vec2(34., 23.));
            if ui
                .add(fade_button)
                .on_hover_text(if self.fade {
                    "Выключить плавный переход"
                } else {
                    "Плавный переход · 3 секунды в начале и конце трека"
                })
                .clicked()
            {
                self.fade = !self.fade;
                self.set_volume(self.volume);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(
                    ui,
                    Icon::Queue,
                    "Очередь",
                    self.session.is_some(),
                    self.show_queue,
                    33.0,
                )
                .clicked()
                {
                    self.show_queue = !self.show_queue;
                }
                ui.add_space(8.0);
                let volume_button = icon_button(
                    ui,
                    Icon::Volume,
                    "Громкость",
                    true,
                    self.volume == 0.0,
                    33.0,
                );
                egui::Popup::from_toggle_button_response(&volume_button)
                    .align(egui::RectAlign::TOP)
                    .gap(6.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_min_width(58.0);
                        ui.vertical_centered(|ui| {
                            ui.label(quiet(
                                format!("{}%", (self.volume * 100.0).round() as u32),
                                13.0,
                            ));
                            ui.spacing_mut().slider_width = 140.0;
                            let mut value = self.volume;
                            if ui
                                .add(
                                    egui::Slider::new(&mut value, 0.0..=1.0)
                                        .vertical()
                                        .show_value(false)
                                        .smart_aim(false),
                                )
                                .on_hover_text("Громкость")
                                .changed()
                            {
                                self.set_volume(value);
                            }
                            if ui
                                .button(if self.volume > 0.0 {
                                    "Выкл."
                                } else {
                                    "Вкл."
                                })
                                .clicked()
                            {
                                self.set_volume(if self.volume > 0.0 {
                                    0.0
                                } else {
                                    self.previous_volume.max(0.01)
                                });
                            }
                        });
                    });
                if ui.add_enabled(has_track, Button::new("Текст")).clicked() {
                    self.toggle_lyrics();
                }
            });
        });
    }

    fn cover_image(
        &mut self,
        ui: &mut Ui,
        track: Option<&Track>,
        size: f32,
        clickable: bool,
    ) -> Response {
        let (rect, response) = ui.allocate_exact_size(
            vec2(size, size),
            if clickable {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if let Some(texture) = track
            .and_then(|track| track.cover.as_deref())
            .and_then(|url| self.cover(url))
        {
            ui.painter().image(
                texture,
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.painter().rect_filled(rect, 7.0, SURFACE);
            paint_icon(ui.painter(), rect.center(), Icon::Sound, MUTED, size * 0.42);
        }
        response
    }
}

fn seek_slider(
    ui: &mut Ui,
    position: &mut f64,
    duration: f64,
    width: f32,
    enabled: bool,
) -> Response {
    let response = ui
        .scope(|ui| {
            ui.set_opacity(0.0);
            ui.spacing_mut().slider_width = width;
            ui.add_enabled(
                enabled,
                egui::Slider::new(position, 0.0..=duration)
                    .show_value(false)
                    .smart_aim(false)
                    .handle_shape(egui::style::HandleShape::Circle),
            )
        })
        .inner;

    let rect = response.rect;
    if ui.is_rect_visible(rect) {
        // Match the horizontal range of egui's circular handle.
        let range = rect.x_range().shrink(rect.height() / 2.5);
        let y = rect.center().y;
        let painter = ui.painter();
        if duration > 0.0 {
            let head = egui::lerp(range, (*position / duration).clamp(0.0, 1.0) as f32);
            painter.line_segment(
                [pos2(head, y), pos2(range.max, y)],
                Stroke::new(3.0_f32, LINE),
            );

            let played = head - range.min;
            if played > 0.0 {
                let segments = (played / 2.0).ceil() as usize;
                let phase = (*position * 1.65).fract() as f32;
                let points = (0..=segments)
                    .map(|index| {
                        let x = played * index as f32 / segments as f32;
                        let taper = (x.min(played - x) / 8.0).clamp(0.0, 1.0);
                        let wave = ((x / 24.0 - phase) * std::f32::consts::TAU).sin();
                        pos2(range.min + x, y + wave * taper * 3.8)
                    })
                    .collect();
                painter.add(Shape::line(points, Stroke::new(2.5_f32, ACCENT)));
            }

            if enabled {
                let center = pos2(head, y);
                let held = response.dragged();
                let focus = ui.ctx().animate_bool_with_time(
                    response.id.with("seek_focus"),
                    response.hovered() || response.has_focus() || held,
                    0.12,
                );
                let held =
                    ui.ctx()
                        .animate_bool_with_time(response.id.with("seek_drag"), held, 0.12);
                painter.circle_filled(center, 9.0, ACCENT.gamma_multiply(0.2 * focus));
                painter.circle_filled(center, 4.0 + 1.5 * held, ACCENT);
            }
        } else {
            painter.line_segment(
                [pos2(range.min, y), pos2(range.max, y)],
                Stroke::new(3.0_f32, SURFACE),
            );
        }
    }

    if enabled {
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Перемотка")
    } else {
        response
    }
}

#[cfg(test)]
mod timeline_tests {
    use super::*;
    use crate::timeline::Timeline;

    #[test]
    fn slider_previews_pointer_motion_and_commits_on_release() {
        let ctx = egui::Context::default();
        let mut timeline = Timeline::default();
        let now = Instant::now();
        let mut frame = |events| {
            let mut result = None;
            let _output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 100.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut position = timeline.position(10.0, 100.0, false, now);
                        let response = seek_slider(ui, &mut position, 100.0, 300.0, true);
                        let target = timeline.scrub(
                            position,
                            response.changed(),
                            response.dragged(),
                            response.drag_stopped(),
                        );
                        result = Some((response.rect, position, target));
                    });
                },
            );
            result.unwrap()
        };
        let (bar, _, _) = frame(vec![]);
        let start = bar.center();
        let end = pos2(bar.lerp_inside(vec2(0.75, 0.5)).x, start.y);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        assert_eq!(
            frame(vec![egui::Event::PointerMoved(start), button(start, true)]).2,
            None
        );
        let (_, preview, commit) = frame(vec![egui::Event::PointerMoved(end)]);
        assert!(preview > 70.0);
        assert_eq!(commit, None);
        assert_eq!(frame(vec![button(end, false)]).2, Some(preview));
        assert_eq!(frame(vec![]).2, None);
    }
}

fn panel(fill: Color32, margin: Margin) -> Frame {
    Frame::new().fill(fill).inner_margin(margin)
}

fn heading(ui: &mut Ui, text: &str, size: f32) {
    ui.label(RichText::new(text).font(FontId::new(size, FontFamily::Name("heading".into()))));
}

fn quiet(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).size(size).color(MUTED)
}

fn primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(RichText::new(text).color(DARK_TEXT).strong().size(14.0))
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .min_size(vec2(176.0, 40.0))
            .corner_radius(8.0),
    )
}

fn loading(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(quiet(text, 14.0));
    });
}

fn empty(ui: &mut Ui, icon: Icon, text: &str) {
    ui.add_space(54.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(47.0, 47.0), Sense::hover());
        ui.painter().rect_filled(rect, 11.0, SURFACE);
        paint_icon(ui.painter(), rect.center(), icon, MUTED, 23.0);
        ui.label(quiet(text, 14.0));
    });
}

fn retry(ui: &mut Ui, error: &str) -> bool {
    ui.label(RichText::new(error).color(WARN));
    ui.button("Повторить").clicked()
}

fn nav_button(ui: &mut Ui, icon: Icon, label: &str, active: bool, enabled: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 46.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let foreground = if active {
        TEXT
    } else if enabled {
        MUTED
    } else {
        MUTED
    };
    if response.hovered() && enabled {
        ui.painter()
            .rect_filled(rect, 7.0, if active { HOVER } else { SURFACE });
    }
    paint_icon(
        ui.painter(),
        pos2(rect.left() + 19.0, rect.center().y),
        icon,
        foreground,
        17.0,
    );
    ui.painter().text(
        pos2(rect.left() + 37.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        foreground,
    );
    response
}

fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    active: bool,
    size: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(size, size),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let main_control = size >= 44.0 && enabled;
    if main_control || ((response.hovered() || response.has_focus()) && enabled) {
        ui.painter().circle_filled(
            rect.center(),
            size / 2.0,
            if main_control { ACCENT } else { HOVER },
        );
    }
    let color = if main_control {
        DARK_TEXT
    } else if active && enabled {
        ACCENT
    } else if enabled {
        TEXT
    } else {
        Color32::from_rgb(100, 100, 104)
    };
    paint_icon(ui.painter(), rect.center(), icon, color, size * 0.52);
    response.on_hover_text(label)
}

#[derive(Clone, Copy)]
enum Icon {
    Search,
    Heart,
    Queue,
    Sound,
    Play,
    Pause,
    Previous,
    Next,
    Plus,
    Close,
    Volume,
}

fn paint_icon(p: &Painter, center: Pos2, icon: Icon, color: Color32, size: f32) {
    let point = |x: f32, y: f32| center + vec2(x, y) * (size / 24.0);
    let stroke = Stroke::new(1.55_f32, color);
    let line = |x1, y1, x2, y2| p.line_segment([point(x1, y1), point(x2, y2)], stroke);
    let path = |coords: &[(f32, f32)]| {
        p.add(Shape::line(
            coords.iter().map(|&(x, y)| point(x, y)).collect(),
            stroke,
        ));
    };
    let triangle = |direction: f32, half: f32| {
        p.add(Shape::convex_polygon(
            vec![
                point(-half * direction, -half),
                point(half * direction, 0.0),
                point(-half * direction, half),
            ],
            color,
            Stroke::NONE,
        ));
    };
    match icon {
        Icon::Search => {
            p.circle_stroke(point(-2.0, -2.0), size * 0.28, stroke);
            line(3.0, 3.0, 9.0, 9.0);
        }
        Icon::Heart => path(&[
            (0., 8.),
            (-9., 0.),
            (-10., -4.),
            (-7., -8.),
            (-3., -8.),
            (0., -5.),
            (3., -8.),
            (7., -8.),
            (10., -4.),
            (9., 0.),
            (0., 8.),
        ]),
        Icon::Queue => {
            for y in [-7.0, 0.0, 7.0] {
                line(-8.0, y, 9.0, y);
            }
        }
        Icon::Sound => {
            for (x, y) in [
                (-8.0, 3.0),
                (-4.0, 7.0),
                (0.0, 10.0),
                (4.0, 6.0),
                (8.0, 3.0),
            ] {
                line(x, -y, x, y);
            }
        }
        Icon::Play => triangle(1.0, 8.0),
        Icon::Pause => {
            for x in [-4.25, 4.25] {
                p.line_segment([point(x, -7.5), point(x, 7.5)], Stroke::new(2.6_f32, color));
            }
        }
        Icon::Previous | Icon::Next => {
            let sign = if matches!(icon, Icon::Next) {
                1.0
            } else {
                -1.0
            };
            triangle(sign, 7.0);
            line(9.0 * sign, -7.0, 9.0 * sign, 7.0);
        }
        Icon::Plus => {
            line(0.0, -8.0, 0.0, 8.0);
            line(-8.0, 0.0, 8.0, 0.0);
        }
        Icon::Close => {
            line(-6.0, -6.0, 6.0, 6.0);
            line(6.0, -6.0, -6.0, 6.0);
        }
        Icon::Volume => {
            path(&[
                (-9., -3.),
                (-5., -3.),
                (0., -8.),
                (0., 8.),
                (-5., 3.),
                (-9., 3.),
                (-9., -3.),
            ]);
            path(&[(4., -4.), (6., -2.), (6., 2.), (4., 4.)]);
            path(&[(7., -7.), (10., -4.), (10., 4.), (7., 7.)]);
        }
    }
}
