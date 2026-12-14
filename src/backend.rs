use anyhow::{Context, Result};
use reqwest::header::{HeaderMap, HeaderValue, COOKIE, SET_COOKIE, USER_AGENT};
use rusqlite::Connection;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub cookie: String,
    #[serde(default = "default_prefix")]
    pub global_prefix: String,
    #[serde(default)]
    pub books: BTreeMap<String, String>,
}

fn default_prefix() -> String { "гдз 8 класс".to_string() }

impl Default for Config {
    fn default() -> Self {
        Self { cookie: String::new(), global_prefix: default_prefix(), books: BTreeMap::new() }
    }
}

#[derive(Clone, Debug)]
pub struct HomeworkItem { pub subject: String, pub date: String, pub text: String }

#[derive(Clone, Debug)]
pub struct SearchHit { pub title: String, pub snippet: String, pub url: String }

fn config_path() -> Result<PathBuf> {
    let mut path = dirs::config_dir().context("Не найдена папка ~/.config")?;
    path.push("dnevnik-cli");
    fs::create_dir_all(&path)?;
    path.push("config.toml");
    Ok(path)
}

pub fn save_config(cfg: &Config) -> Result<()> {
    fs::write(config_path()?, toml::to_string_pretty(cfg)?)?;
    Ok(())
}

pub fn load_config() -> Result<Config> {
    Ok(toml::from_str(&fs::read_to_string(config_path()?)?)?)
}

pub fn grab_firefox_cookies() -> Result<String> {
    let home = dirs::home_dir().context("Не найдена домашняя директория")?;
    let ff_dir = home.join(".mozilla/firefox");

    let mut newest_db: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(&ff_dir).context("Не найдена папка ~/.mozilla/firefox")? {
        let db = entry?.path().join("cookies.sqlite");
        if db.exists() {
            let wal = db.with_file_name("cookies.sqlite-wal");
            let t_db = fs::metadata(&db)?.modified()?;
            let t_wal = wal.exists().then(|| fs::metadata(&wal).and_then(|m| m.modified()).ok()).flatten().unwrap_or(t_db);
            let latest = t_db.max(t_wal);
            if newest_db.as_ref().map_or(true, |(t, _)| latest > *t) {
                newest_db = Some((latest, db));
            }
        }
    }

    let (_, db_path) = newest_db.context("Файл cookies.sqlite не найден")?;
    let tmp_dir = std::env::temp_dir();
    let tmp_db = tmp_dir.join("dnevnik_ff.sqlite");
    let tmp_wal = tmp_dir.join("dnevnik_ff.sqlite-wal");
    let tmp_shm = tmp_dir.join("dnevnik_ff.sqlite-shm");

    fs::copy(&db_path, &tmp_db)?;
    for (src, dst) in [(db_path.with_file_name("cookies.sqlite-wal"), &tmp_wal), (db_path.with_file_name("cookies.sqlite-shm"), &tmp_shm)] {
        if src.exists() { let _ = fs::copy(&src, dst); } else { let _ = fs::remove_file(dst); }
    }

    let conn = Connection::open(&tmp_db)?;
    let mut stmt = conn.prepare("SELECT name, value FROM moz_cookies WHERE host LIKE '%dnevnik.ru'")?;
    let mut map = HashMap::new();
    let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
    for r in rows.flatten() {
        map.insert(r.0, r.1);
    }

    drop(stmt);
    drop(conn);
    let _ = fs::remove_file(&tmp_db);
    let _ = fs::remove_file(&tmp_wal);
    let _ = fs::remove_file(&tmp_shm);

    if !map.contains_key("DnevnikAuth_a") {
        anyhow::bail!("В Firefox не найдена кука DnevnikAuth_a (зайди в дневник и обнови вкладку)");
    }

    let cookie_str = map.into_iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join("; ");
    Ok(cookie_str)
}
fn merge_cookies(base: &str, set_cookie_headers: &[&HeaderValue]) -> String {
    let mut map: HashMap<String, String> = base
        .split(';')
        .filter_map(|p| p.trim().split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();

    for val in set_cookie_headers {
        if let Ok(s) = val.to_str() {
            if let Some(first_part) = s.split(';').next() {
                if let Some((k, v)) = first_part.trim().split_once('=') {
                    if !v.is_empty() {
                        map.insert(k.trim().to_string(), v.trim().to_string());
                    }
                }
            }
        }
    }
    map.into_iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join("; ")
}

pub fn fetch_homework_sync(manual_cookie: &str) -> Result<(Vec<HomeworkItem>, String)> {
    // 1. Всегда пытаемся забрать самые свежие куки из Firefox; если не вышло — берём из конфига
    let mut cookie = match crate::grab_ff::grab_firefox_cookies() {
        Ok(ff_cookie) => ff_cookie,
        Err(_) => manual_cookie.trim().to_string(),
    };

    if cookie.is_empty() {
        anyhow::bail!("Куки не найдены: войди в Дневник.ру в Firefox и нажми Обновить");
    }

    let client = reqwest::blocking::Client::new();
    let mut headers = HeaderMap::new();
    headers.insert(COOKIE, HeaderValue::from_str(&cookie)?);
    headers.insert(USER_AGENT, HeaderValue::from_static("Mozilla/5.0 (X11; Linux x86_64; rv:130.0) Gecko/20100101 Firefox/130.0"));

    // Запрашиваем текущую неделю (с 14.12.2026 по 20.12.2026) или дефолтную страницу
    let url = ["https://", "schools.dnevnik.ru", "/v2/r/omsk/homework?school=1000000880644"].concat();
    let resp = client.get(&url).headers(headers).send()?;

    let set_cookies: Vec<&HeaderValue> = resp.headers().get_all(SET_COOKIE).iter().collect();
    if !set_cookies.is_empty() {
        cookie = merge_cookies(&cookie, &set_cookies);
    }

    let html = resp.text()?;
    if html.contains("login.dnevnik.ru") && !html.contains("table class=\"grid") {
        anyhow::bail!("Сессия истекла — обнови вкладку в Firefox (F5) и нажми Обновить");
    }

    // Сохраняем актуальную куку в config.toml, чтобы она не терялась
    if let Ok(mut cfg) = load_config() {
        if cfg.cookie != cookie {
            cfg.cookie = cookie.clone();
            let _ = save_config(&cfg);
        }
    }

    let doc = Html::parse_document(&html);
    let row_sel = Selector::parse("table.hmw tr").unwrap();
    let td_sel = Selector::parse("td").unwrap();
    let a_sel = Selector::parse("a").unwrap();

    let mut list = Vec::new();
    for row in doc.select(&row_sel) {
        let cells: Vec<_> = row.select(&td_sel).collect();
        if cells.len() < 4 { continue; }

        let text = cells[0].select(&a_sel).next()
            .map(|el| el.text().collect::<String>())
            .unwrap_or_else(|| cells[0].text().collect::<String>())
            .split_whitespace().collect::<Vec<_>>().join(" ");

        if text.len() < 3 || text == "." { continue; }

        let subject = cells[2].text().collect::<String>().trim().to_string();
        let date = cells[3].text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        list.push(HomeworkItem { subject, date, text });
    }
    Ok((list, cookie))
}

fn expand_school_abbr(text: &str) -> String {
    text.replace("ТПО", "рабочая тетрадь")
        .replace("тпо", "рабочая тетрадь")
        .replace("с.", "страница ")
        .replace("стр.", "страница ")
        .replace("упр.", "упражнение ")
        .replace("№", "номер ")
        .replace("§", "параграф ")
        .split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn build_query(cfg: &Config, subject: &str, task: &str) -> String {
    let book = cfg.books.get(subject).map(|s| s.trim()).unwrap_or("");
    let prefix = cfg.global_prefix.trim();
    let expanded_task = expand_school_abbr(task);

    let mut parts = Vec::new();
    if !prefix.is_empty() { parts.push(prefix.to_string()); }
    parts.push(subject.to_string());
    if !book.is_empty() { parts.push(book.to_string()); }
    parts.push(expanded_task);
    parts.join(" ")
}

pub fn search_online_sync(query: &str) -> Result<Vec<SearchHit>> {
    let client = reqwest::blocking::Client::new();
    let encoded_q = urlencoding::encode(query);

    let ddg_url = format!("https://{}/html/?q={}", ["html", "duckduckgo", "com"].join("."), encoded_q);
    if let Ok(resp) = client
        .get(&ddg_url)
        .header(USER_AGENT, "Mozilla/5.0 (X11; Linux x86_64; rv:130.0) Gecko/20100101 Firefox/130.0")
        .header("Accept-Language", "ru-RU,ru;q=0.9")
        .send()
    {
        if let Ok(html) = resp.text() {
            let doc = Html::parse_document(&html);
            let res_sel = Selector::parse(".result__body").unwrap();
            let title_sel = Selector::parse(".result__a").unwrap();
            let snip_sel = Selector::parse(".result__snippet").unwrap();

            let mut hits = Vec::new();
            for el in doc.select(&res_sel).take(5) {
                let a_tag = el.select(&title_sel).next();
                let title = a_tag.map(|a| a.text().collect::<String>().trim().to_string()).unwrap_or_default();
                let href = a_tag.and_then(|a| a.value().attr("href")).unwrap_or_default();
                let url = if href.starts_with("//") { format!("https:{}", href) } else { href.to_string() };
                let snippet = el.select(&snip_sel).next()
                    .map(|s| s.text().collect::<String>().trim().to_string()).unwrap_or_default();

                if !title.is_empty() && !url.contains("epson") {
                    hits.push(SearchHit { title, snippet, url });
                }
            }
            if !hits.is_empty() { return Ok(hits); }
        }
    }

    let gdz_query = format!("{} (gdz OR гдз OR reshak OR euroki OR megaresheba OR znanija)", query);
    let bing_url = format!("https://{}/search?q={}&setlang=ru", ["www", "bing", "com"].join("."), urlencoding::encode(&gdz_query));
    let html = client
        .get(&bing_url)
        .header(USER_AGENT, "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
        .header("Accept-Language", "ru-RU,ru;q=0.9")
        .send()?
        .text()?;

    let doc = Html::parse_document(&html);
    let li_sel = Selector::parse("li.b_algo").unwrap();
    let h2_sel = Selector::parse("h2 a").unwrap();
    let p_sel = Selector::parse(".b_caption p, p").unwrap();

    let mut hits = Vec::new();
    for el in doc.select(&li_sel).take(5) {
        let a_tag = el.select(&h2_sel).next();
        let title = a_tag.map(|a| a.text().collect::<String>().trim().to_string()).unwrap_or_default();
        let url = a_tag.and_then(|a| a.value().attr("href")).unwrap_or_default().to_string();
        let snippet = el.select(&p_sel).next()
            .map(|p| p.text().collect::<String>().trim().to_string()).unwrap_or_default();

        if !title.is_empty() { hits.push(SearchHit { title, snippet, url }); }
    }
    Ok(hits)
}

pub fn preset_books(subject: &str) -> &'static [&'static str] {
    let s = subject.to_lowercase();
    if s.contains("алгебр") { &["Макарычев Миндюк", "Мерзляк Полонский", "Мордкович", "Никольский"] }
    else if s.contains("геометр") { &["Атанасян Бутузов", "Атанасян рабочая тетрадь", "Мерзляк Полонский"] }
    else if s.contains("хими") { &["Габриелян Остроумов", "Габриелян рабочая тетрадь", "Рудзитис Фельдман"] }
    else if s.contains("физик") { &["Перышкин Иванов", "Перышкин рабочая тетрадь", "Грачев Погожев"] }
    else if s.contains("информат") { &["Босова Босова", "Босова рабочая тетрадь", "Поляков Еремин"] }
    else if s.contains("рус") { &["Ладыженская Тростенцова", "Бархударов Крючков", "Разумовская"] }
    else if s.contains("англий") || s.contains("ин.яз") { &["Spotlight Ваулина Дули", "Spotlight Workbook", "Биболетова"] }
    else if s.contains("биолог") { &["Пасечник Каменский", "Пасечник рабочая тетрадь", "Драгомилов Маш"] }
    else if s.contains("географ") { &["Алексеев Николина Полярная звезда", "Дронов Баринова"] }
    else if s.contains("истор") { &["Арсентьев Данилов История России", "Юдовская Всеобщая история"] }
    else if s.contains("обществ") { &["Боголюбов Лазебникова", "Боголюбов рабочая тетрадь"] }
    else if s.contains("литерат") { &["Коровина Журавлев", "Меркин"] }
    else { &["Учебник ФГОС", "Рабочая тетрадь"] }
}
