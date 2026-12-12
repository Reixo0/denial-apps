//! Keyboard languages, as Gboard's Languages settings have them: English
//! and Spanish come with the phone, others are language packs downloaded
//! from the project's list (`index.json`, then `<id>.dkl` beside it) into
//! `$XDG_DATA_HOME/denial/keyboard/languages/`, where deniald and the
//! shell's keyboard find them. Each pack carries its layout, word list,
//! next words and credits (Denial's compositor/text-prediction/src/pack.rs).
//!
//! Every call here blocks; Settings runs them in the background.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use denial_text_prediction::pack::{self, Header, Pack};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Where the list of languages lives: the project's release of them.
const INDEX: &str =
    "https://github.com/Reixo0/denial-keyboard-languages/releases/download/keyboard-languages/index.json";
/// A file naming another list, for trying packs before they are published.
const INDEX_OVERRIDE: &str = "denial/keyboard-languages-url";
const USER_AGENT: &str = "denial-settings/1.0";
const MAX_INDEX: u64 = 1 << 20;
const MAX_PACK: u64 = 64 << 20;
const PACKS: &str = "denial/keyboard/languages";
const DICTIONARIES: &str = "denial/dictionaries";

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build()
        .into()
});

/// A language the list offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub id: String,
    /// Its own name ("Deutsch") and its English one ("German").
    pub name: String,
    pub english: String,
    pub version: String,
    pub license: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// Its letter rows, when the list says them.
    pub rows: Vec<String>,
}

/// A language on the phone.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub english: String,
    pub version: String,
    pub license: String,
    /// Downloaded into the user's folder, so it can be removed.
    pub downloaded: bool,
    /// Its three letter rows.
    pub rows: Vec<String>,
    /// A language pack, which carries credits; else a bare word list.
    pub pack: bool,
}

/// The letter rows of the languages built into the keyboard.
fn built_in_rows(id: &str) -> Vec<String> {
    let rows: &[&str] = match id {
        "es" => &["qwertyuiop", "asdfghjklñ", "zxcvbnm"],
        _ => &pack::QWERTY,
    };
    rows.iter().map(|row| (*row).to_owned()).collect()
}

/// A layout's name, as Gboard gives it: its first six letters, and the
/// one or two letters QWERTY lacks when it is QWERTY with them ("QWERTY
/// (Ñ)"); a layout of its own ("QWERTZ") goes by its letters alone.
pub fn layout_name(rows: &[String]) -> String {
    let letters: String = rows.concat();
    let lead: String = letters.chars().take(6).collect::<String>().to_uppercase();
    let extra: Vec<char> = letters
        .chars()
        .filter(|letter| !letter.is_ascii_lowercase())
        .collect();
    if lead == "QWERTY" && (1..=2).contains(&extra.len()) {
        let extra: String = extra.iter().collect::<String>().to_uppercase();
        format!("QWERTY ({extra})")
    } else {
        lead
    }
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .filter(|path| path.is_absolute())
}

fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
}

fn system_data() -> Vec<PathBuf> {
    std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned())
        .split(':')
        .filter(|path| path.starts_with('/'))
        .map(PathBuf::from)
        .collect()
}

/// The names Settings shows for the languages built into the keyboard.
fn built_in(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "en" => Some(("English", "English")),
        "es" => Some(("Español", "Spanish")),
        _ => None,
    }
}

/// English, then every language installed for the user or the system, by
/// English name.
pub fn installed() -> Vec<Installed> {
    let mut found = vec![Installed {
        id: "en".to_owned(),
        name: "English".to_owned(),
        english: "English".to_owned(),
        version: String::new(),
        license: "Apache-2.0".to_owned(),
        downloaded: false,
        rows: built_in_rows("en"),
        pack: false,
    }];
    let home = data_home();
    let directories = home.iter().cloned().chain(system_data());
    for directory in directories {
        let downloaded = home.as_ref() == Some(&directory);
        for (folder, suffix) in [(PACKS, pack::SUFFIX), (DICTIONARIES, ".words.gz")] {
            let Ok(entries) = std::fs::read_dir(directory.join(folder)) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                let Some(id) = name.strip_suffix(suffix) else {
                    continue;
                };
                if !pack::valid_id(id) || found.iter().any(|known| known.id == id) {
                    continue;
                }
                let header = if suffix == pack::SUFFIX {
                    match pack::read_header(&entry.path()) {
                        Ok(header) if header.id == id => header,
                        _ => continue,
                    }
                } else {
                    let (name, english) = built_in(id).unwrap_or((id, id));
                    Header {
                        id: id.to_owned(),
                        name: name.to_owned(),
                        english: english.to_owned(),
                        ..Header::default()
                    }
                };
                let rows = if header.rows.len() == 3 {
                    header.rows.clone()
                } else {
                    built_in_rows(id)
                };
                found.push(Installed {
                    rows,
                    id: id.to_owned(),
                    name: header.name,
                    english: header.english,
                    version: header.version,
                    license: header.license,
                    downloaded: downloaded && suffix == pack::SUFFIX,
                    pack: suffix == pack::SUFFIX,
                });
            }
        }
    }
    found[1..].sort_by(|a, b| a.english.cmp(&b.english));
    found
}

/// The list's address: the override file's first line, else the project's.
fn index_url() -> String {
    config_home()
        .and_then(|config| std::fs::read_to_string(config.join(INDEX_OVERRIDE)).ok())
        .and_then(|text| text.lines().next().map(|line| line.trim().to_owned()))
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .unwrap_or_else(|| INDEX.to_owned())
}

fn why(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(404) => "The list of languages is not published yet".to_owned(),
        ureq::Error::StatusCode(code) => format!("The server said {code}"),
        ureq::Error::Timeout(_) => "The server did not answer in time".to_owned(),
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => {
            "No connection to the server".to_owned()
        }
        ureq::Error::BodyExceedsLimit(_) => "The server sent too much".to_owned(),
        error => error.to_string(),
    }
}

/// The languages the list offers, by English name.
pub fn offered() -> Result<Vec<Offered>, String> {
    let url = index_url();
    let text = AGENT
        .get(&url)
        .call()
        .map_err(why)?
        .body_mut()
        .with_config()
        .limit(MAX_INDEX)
        .read_to_string()
        .map_err(why)?;
    parse_index(&url, &text)
}

fn parse_index(url: &str, text: &str) -> Result<Vec<Offered>, String> {
    let index: Value = serde_json::from_str(text).map_err(|_| "The list is damaged".to_owned())?;
    if index["format"].as_u64() != Some(1) {
        return Err("The list is newer than this Settings".to_owned());
    }
    let base = url.rsplit_once('/').map_or(url, |(base, _)| base);
    let mut offered: Vec<Offered> = index["languages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let text = |key: &str| entry[key].as_str().map(str::to_owned);
            let id = text("id")?;
            let file = text("file")?;
            let sha256 = text("sha256")?;
            let safe_file = !file.contains('/') && !file.starts_with('.');
            (pack::valid_id(&id) && safe_file && sha256.len() == 64).then(|| Offered {
                name: text("name").unwrap_or_else(|| id.clone()),
                english: text("english").unwrap_or_else(|| id.clone()),
                version: text("version").unwrap_or_default(),
                license: text("license").unwrap_or_default(),
                url: format!("{base}/{file}"),
                size: entry["size"].as_u64().unwrap_or(0),
                sha256: sha256.to_ascii_lowercase(),
                rows: entry["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|row| !row.is_empty() && row.chars().count() <= 14)
                    .map(str::to_owned)
                    .take(3)
                    .collect(),
                id,
            })
        })
        .collect();
    offered.sort_by(|a, b| a.english.cmp(&b.english));
    Ok(offered)
}

/// Downloads `language`, checks it is the file the list describes and a
/// pack of that language, and installs it for the user.
pub fn install(language: &Offered) -> Result<(), String> {
    // ureq refuses a body as long as its limit (the read that would see its
    // end finds none left), so the advertised size gets one byte more.
    let limit = if language.size > 0 {
        (language.size + 1).min(MAX_PACK)
    } else {
        MAX_PACK
    };
    let bytes = AGENT
        .get(&language.url)
        .call()
        .map_err(why)?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(why)?;
    let sum: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if sum != language.sha256 {
        return Err("The download is damaged; nothing was installed".to_owned());
    }
    let pack =
        Pack::parse_bytes(&bytes).map_err(|error| format!("Not a language pack: {error}"))?;
    if pack.header.id != language.id {
        return Err("The download is another language; nothing was installed".to_owned());
    }
    let folder = data_home().ok_or("No home folder")?.join(PACKS);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let target = folder.join(format!("{}{}", language.id, pack::SUFFIX));
    write_whole(&target, &bytes).map_err(|error| error.to_string())
}

/// Removes a downloaded language; built-in ones stay.
pub fn remove(id: &str) -> Result<(), String> {
    if !pack::valid_id(id) {
        return Err("Not a language".to_owned());
    }
    let path = data_home()
        .ok_or("No home folder")?
        .join(PACKS)
        .join(format!("{id}{}", pack::SUFFIX));
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// The credits a downloaded pack ships with.
pub fn credits(id: &str) -> Option<String> {
    let home = data_home();
    home.into_iter().chain(system_data()).find_map(|directory| {
        let path = directory.join(PACKS).join(format!("{id}{}", pack::SUFFIX));
        let bytes = std::fs::read(path).ok()?;
        Pack::parse_bytes(&bytes).ok().map(|pack| pack.credits)
    })
}

/// Written whole or not at all.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let partial = path.with_extension("dkl.partial");
    let mut file = std::fs::File::create(&partial)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_lists_safe_entries_beside_it() {
        let text = r#"{"format":1,"languages":[
            {"id":"de","name":"Deutsch","english":"German","version":"1",
             "file":"de.dkl","size":10,"sha256":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"},
            {"id":"xx","file":"../evil","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]}"#;
        let offered = parse_index("https://example.org/r/index.json", text).unwrap();
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].url, "https://example.org/r/de.dkl");
        assert_eq!(offered[0].sha256, "a".repeat(64));
        assert!(parse_index("x/index.json", r#"{"format":2}"#).is_err());
    }

    #[test]
    fn layouts_go_by_their_letters() {
        let rows = |rows: &[&str]| rows.iter().map(|row| (*row).to_owned()).collect::<Vec<_>>();
        assert_eq!(layout_name(&built_in_rows("en")), "QWERTY");
        assert_eq!(layout_name(&built_in_rows("es")), "QWERTY (Ñ)");
        assert_eq!(
            layout_name(&rows(&["qwertzuiopü", "asdfghjklöä", "yxcvbnm"])),
            "QWERTZ"
        );
    }
}
