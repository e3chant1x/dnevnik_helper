use anyhow::Result;

#[cfg(not(target_os = "android"))]
pub fn grab_firefox_cookies() -> Result<String> {
    use anyhow::Context;
    use rusqlite::Connection;
    use std::collections::HashMap;
    use std::fs;

    let home = dirs::home_dir().context("Не найдена домашняя директория")?;
    let mut map = HashMap::new();

    for base in [home.join(".mozilla/firefox"), home.join(".config/mozilla/firefox")] {
        if let Ok(entries) = fs::read_dir(&base) {
            for entry in entries.flatten() {
                let db = entry.path().join("cookies.sqlite");
                if db.exists() {
                    let tmp = std::env::temp_dir().join("dn_ff_c.sqlite");
                    if fs::copy(&db, &tmp).is_ok() {
                        if let Ok(conn) = Connection::open(&tmp) {
                            if let Ok(mut stmt) = conn.prepare("SELECT name, value FROM moz_cookies WHERE host LIKE '%dnevnik.ru'") {
                                if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                                    for (k, v) in rows.flatten() { map.insert(k, v); }
                                }
                            }
                        }
                        let _ = fs::remove_file(&tmp);
                    }
                }
            }
        }
    }

    if !map.contains_key("DnevnikAuth_a") {
        anyhow::bail!("Вставь Cookie в настройках");
    }
    Ok(map.into_iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join("; "))
}

#[cfg(target_os = "android")]
pub fn grab_firefox_cookies() -> Result<String> {
    anyhow::bail!("На Android вставь Cookie в настройках")
}
