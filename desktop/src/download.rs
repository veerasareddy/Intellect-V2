//! A file that the page saves (M1-86). The web view asks here before it writes: only what a page of
//! the app made is taken, under a name that is made safe, and no file is ever overwritten.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tauri::Url;
use tauri::webview::DownloadEvent;

use crate::may_navigate;

/// What the app exports today.
const ENDINGS: [&str; 2] = [".json", ".csv"];
/// The longest name before its ending, so that every system takes it, also with a number.
const LONGEST: usize = 100;
/// The last number that is tried beside files of the same name.
const NUMBERS: u32 = 999;

/// Why a download is refused. None of them names the address, which can hold the file's content.
#[derive(Debug, PartialEq)]
pub(crate) enum Refused {
    Origin,
    NoFolder,
    Ending,
    Reserved,
    Folder(io::ErrorKind),
    Taken,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Origin => f.write_str("it was not made by a page of the app"),
            Self::NoFolder => f.write_str("there is no folder for downloads"),
            Self::Ending => write!(f, "its name has none of the endings {ENDINGS:?}"),
            Self::Reserved => f.write_str("its name is one that Windows keeps for a device"),
            Self::Folder(kind) => write!(f, "the folder cannot be read: {kind}"),
            Self::Taken => write!(f, "{NUMBERS} files of its name are there"),
        }
    }
}

impl std::error::Error for Refused {}

/// Whether `url` holds what a page of the app made: a `blob:` of one of its own addresses. The
/// inner address is read, because the origin of a `blob:` of the scheme `tauri` is opaque.
pub(crate) fn from_the_app(url: &Url, dev_server: Option<&Url>) -> bool {
    url.scheme() == "blob"
        && Url::parse(url.path()).is_ok_and(|inner| may_navigate(&inner, dev_server))
}

/// Answers the web view. `false` refuses the download.
pub(crate) fn answer(
    event: DownloadEvent<'_>,
    dev_server: Option<&Url>,
    folder: Option<&Path>,
) -> bool {
    match event {
        DownloadEvent::Requested { url, destination } => {
            match place(&url, dev_server, folder, destination) {
                Ok(path) => {
                    *destination = path;
                    true
                }
                Err(why) => {
                    tracing::warn!("a download was refused: {why}");
                    false
                }
            }
        }
        DownloadEvent::Finished { success, .. } => {
            if !success {
                tracing::warn!("a download failed");
            }
            true
        }
        // A kind of event that is not known here is not agreed to.
        _ => false,
    }
}

/// Where the download goes. `proposed` is what the web view would write to; only the name at its
/// end is used, and that name comes from the page.
fn place(
    url: &Url,
    dev_server: Option<&Url>,
    folder: Option<&Path>,
    proposed: &Path,
) -> Result<PathBuf, Refused> {
    if !from_the_app(url, dev_server) {
        return Err(Refused::Origin);
    }
    let folder = folder.filter(|folder| folder.is_absolute() && folder.is_dir());
    // Its parts are put together anew: WebView2 takes no `/` in a path, and `--data-dir` can hold one.
    let folder: PathBuf = folder.ok_or(Refused::NoFolder)?.components().collect();
    let (stem, ending) = name(proposed)?;
    for number in 0..=NUMBERS {
        let path = folder.join(match number {
            0 => format!("{stem}{ending}"),
            _ => format!("{stem} ({number}){ending}"),
        });
        // Not `exists`: a link that leads nowhere is taken too, and writing would follow it.
        match fs::symlink_metadata(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(path),
            Err(error) => return Err(Refused::Folder(error.kind())),
        }
    }
    Err(Refused::Taken)
}

/// The name without its ending, and the ending. Both separators count on every system, and only
/// plain characters stay.
fn name(proposed: &Path) -> Result<(String, &'static str), Refused> {
    let proposed = proposed.to_string_lossy();
    let last = proposed.rsplit(['/', '\\']).next().unwrap_or_default();
    let plain: String = last
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || " -_.()".contains(c) => c,
            _ => '_',
        })
        .collect();
    // No hidden file.
    let plain = plain.trim_start_matches(['.', ' ']);
    let mut endings = ENDINGS.into_iter();
    let parts = endings.find_map(|ending| Some((plain.strip_suffix(ending)?, ending)));
    let (stem, ending) = parts.ok_or(Refused::Ending)?;
    let stem = stem.get(..LONGEST).unwrap_or(stem);
    // Not empty: what was left began with neither a dot nor a space, and had an ending after it.
    let stem = stem.trim_end_matches([' ', '.']);
    if is_a_device(stem) {
        return Err(Refused::Reserved);
    }
    Ok((stem.to_owned(), ending))
}

/// Windows reads these names as devices, also with an ending.
fn is_a_device(stem: &str) -> bool {
    let first = stem.split('.').next().unwrap_or(stem);
    let first = first.trim_end().to_ascii_uppercase();
    let numbered = first
        .strip_prefix("COM")
        .or_else(|| first.strip_prefix("LPT"));
    matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered.is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    const DEV: &str = "http://127.0.0.1:5373";

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn own() -> Url {
        url(&format!("blob:{APP}/1b4e28ba-2fa1-11d2-883f-0016d3cca427"))
    }

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-download-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn t_sec_002_only_a_blob_of_a_page_of_the_app_is_a_download() {
        let dev = url(DEV);
        assert!(from_the_app(&own(), None));
        assert!(from_the_app(&url(&format!("blob:{DEV}/x")), Some(&dev)));
        let foreign = if cfg!(windows) {
            "blob:tauri://localhost/x"
        } else {
            "blob:http://tauri.localhost/x"
        };
        for other in [
            foreign,
            &format!("blob:{DEV}/x"),
            "blob:https://example.com/x",
            "blob:null/x",
            &format!("blob:blob:{APP}/x"),
            &format!("{APP}/index.html"),
            "data:application/json,%7B%7D",
            &format!("data:{APP}/x"),
            "https://example.com/a.json",
            "file:///etc/hosts",
        ] {
            assert!(!from_the_app(&url(other), None), "{other}");
        }
        assert!(!from_the_app(
            &url("blob:http://127.0.0.1:5374/x"),
            Some(&dev)
        ));
    }

    fn named(proposed: &str) -> Result<String, Refused> {
        name(Path::new(proposed)).map(|(stem, ending)| format!("{stem}{ending}"))
    }

    #[test]
    fn the_name_is_the_last_part_in_plain_characters_with_a_known_ending() {
        for (proposed, expected) in [
            ("intellect-config-v2.json", "intellect-config-v2.json"),
            (
                "/Users/a/Downloads/portfolio_2026-12-24.csv",
                "portfolio_2026-12-24.csv",
            ),
            (r"C:\Users\a\Downloads\a (1).csv", "a (1).csv"),
            ("../../etc/a.json", "a.json"),
            (r"..\..\a.json", "a.json"),
            ("..hidden.json", "hidden.json"),
            (" . a.json", "a.json"),
            ("a:b*c?d\"e<f>g|h\ni.csv", "a_b_c_d_e_f_g_h_i.csv"),
            ("é€.json", "__.json"),
            ("a$b.json", "a_b.json"),
            ("a. .json", "a.json"),
            ("com.json", "com.json"),
            ("COM10.json", "COM10.json"),
            ("LPTx.json", "LPTx.json"),
            ("console.csv", "console.csv"),
        ] {
            assert_eq!(named(proposed).as_deref(), Ok(expected), "{proposed}");
        }
        let long = format!("{}.json", "a".repeat(300));
        assert_eq!(named(&long), Ok(format!("{}.json", "a".repeat(100))));
        // The cut leaves no dot or space before the ending.
        let cut = format!("{}. tail.csv", "a".repeat(98));
        assert_eq!(named(&cut), Ok(format!("{}.csv", "a".repeat(98))));
    }

    #[test]
    fn other_endings_empty_names_and_the_devices_of_windows_are_refused() {
        for proposed in [
            "a.txt",
            "a.exe",
            "a.json.exe",
            "a.JSON",
            "a",
            "json",
            ".json",
            ".csv",
            "a.json/",
            r"a.json\",
            "a.json ",
            "a.json.",
            "",
        ] {
            assert_eq!(named(proposed), Err(Refused::Ending), "{proposed:?}");
        }
        assert_eq!(named("x/_/ ..json"), Err(Refused::Ending));
        assert_eq!(named("x..json"), Ok("x.json".to_owned()));
        for proposed in [
            "CON.json",
            "con.csv",
            "Prn.json",
            "aux.json",
            "NUL.csv",
            "nul .json",
            "NUL.tar.json",
            "NUL .tar.json",
            "COM1.json",
            "com0.json",
            "lpt9.csv",
        ] {
            assert_eq!(named(proposed), Err(Refused::Reserved), "{proposed}");
        }
    }

    #[test]
    fn a_file_that_is_there_is_never_overwritten_the_new_one_gets_a_number() {
        let temp = Temp::new("numbers");
        let place = || place(&own(), None, Some(&temp.0), Path::new("/x/a.json"));
        assert_eq!(place(), Ok(temp.0.join("a.json")));
        fs::write(temp.0.join("a.json"), "1").unwrap();
        assert_eq!(place(), Ok(temp.0.join("a (1).json")));
        // A folder of that name is taken as well.
        fs::create_dir(temp.0.join("a (1).json")).unwrap();
        assert_eq!(place(), Ok(temp.0.join("a (2).json")));
        for number in 2..999 {
            fs::write(temp.0.join(format!("a ({number}).json")), "").unwrap();
        }
        assert_eq!(place(), Ok(temp.0.join("a (999).json")));
        fs::write(temp.0.join("a (999).json"), "").unwrap();
        assert_eq!(place(), Err(Refused::Taken));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_nowhere_is_taken_too() {
        let temp = Temp::new("link");
        std::os::unix::fs::symlink(temp.0.join("nowhere"), temp.0.join("a.json")).unwrap();
        let placed = place(&own(), None, Some(&temp.0), Path::new("a.json"));
        assert_eq!(placed, Ok(temp.0.join("a (1).json")));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_takes_no_file() {
        use std::os::unix::fs::PermissionsExt;
        let temp = Temp::new("rights");
        let rights = |mode| fs::set_permissions(&temp.0, fs::Permissions::from_mode(mode));
        rights(0o000).unwrap();
        let placed = place(&own(), None, Some(&temp.0), Path::new("a.json"));
        rights(0o700).unwrap();
        let denied = Refused::Folder(io::ErrorKind::PermissionDenied);
        assert_eq!(placed, Err(denied));
    }

    #[cfg(windows)]
    #[test]
    fn the_place_has_only_the_separators_of_windows() {
        let temp = Temp::new("separators");
        let folder = PathBuf::from(temp.0.to_str().unwrap().replace('\\', "/"));
        let placed = place(&own(), None, Some(&folder), Path::new("a.json")).unwrap();
        assert!(!placed.to_str().unwrap().contains('/'), "{placed:?}");
    }

    #[test]
    fn without_a_folder_nothing_is_saved() {
        let temp = Temp::new("folder");
        let file = temp.0.join("file");
        fs::write(&file, "").unwrap();
        let gone = temp.0.join("gone");
        for folder in [None, Some(&gone), Some(&file), Some(&PathBuf::from("."))] {
            let folder = folder.map(PathBuf::as_path);
            let placed = place(&own(), None, folder, Path::new("a.json"));
            assert_eq!(placed, Err(Refused::NoFolder), "{folder:?}");
        }
    }

    #[test]
    fn the_web_view_gets_the_place_or_a_refusal() {
        let temp = Temp::new("answer");
        let ask = |address: Url, proposed: &str| {
            let mut destination = PathBuf::from(proposed);
            let event = DownloadEvent::Requested {
                url: address,
                destination: &mut destination,
            };
            (answer(event, None, Some(&temp.0)), destination)
        };
        assert_eq!(ask(own(), "/d/a.csv"), (true, temp.0.join("a.csv")));
        let refused = |proposed: &str| (false, PathBuf::from(proposed));
        assert_eq!(ask(url("data:,x"), "/d/a.csv"), refused("/d/a.csv"));
        assert_eq!(ask(own(), "/d/a.sh"), refused("/d/a.sh"));
        for success in [true, false] {
            let event = DownloadEvent::Finished {
                url: own(),
                path: None,
                success,
            };
            assert!(answer(event, None, Some(&temp.0)));
        }
    }

    #[test]
    fn a_reason_says_why_in_one_line() {
        for why in [
            Refused::Origin,
            Refused::NoFolder,
            Refused::Ending,
            Refused::Reserved,
            Refused::Folder(io::ErrorKind::PermissionDenied),
            Refused::Taken,
        ] {
            let said = why.to_string();
            assert!(!said.is_empty() && !said.contains('\n'), "{said}");
        }
    }
}
