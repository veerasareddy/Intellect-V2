//! The data directory: where it is on each system, and the names inside it (10 §1, 25 §7).

use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The version and the commit of this build. Only the build that makes a release sets the two
/// variables.
pub const BUILD: Option<&str> = option_env!("INTELLECT_BUILD_VERSION");
pub const COMMIT: Option<&str> = option_env!("INTELLECT_BUILD_COMMIT");

/// Both in one text. `None` when the build was not told both.
pub fn build_name(build: Option<&str>, commit: Option<&str>) -> Option<String> {
    Some(format!("{} {}", build?, commit?))
}

/// The data directory. It exists once `open` has returned it; the entries inside are created by
/// their writers.
#[derive(Clone, Debug)]
pub struct DataDir(PathBuf);

impl DataDir {
    /// Creates the directory if it is missing. `given` replaces the system's own place and is the
    /// data directory itself. Without it a build that has no name is refused: it could migrate the
    /// owner's data, and no journal would say which build did it.
    pub fn open(given: Option<&Path>) -> Result<Self, PathsError> {
        let has_name = build_name(BUILD, COMMIT).is_some();
        let dir = locate(given, has_name, System::HOST, |name| env::var_os(name))?;
        match fs::create_dir_all(&dir) {
            Ok(()) => Ok(Self(dir)),
            Err(error) => Err(PathsError::NotCreated(dir, error)),
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn instance_lock(&self) -> PathBuf {
        self.0.join("instance.lock")
    }

    pub fn raise_request(&self) -> PathBuf {
        self.0.join("raise.request")
    }

    pub fn intellect_db(&self) -> PathBuf {
        self.0.join("intellect.db")
    }

    pub fn market_db(&self) -> PathBuf {
        self.0.join("market.db")
    }

    pub fn emergency_log(&self) -> PathBuf {
        self.0.join("emergency.log")
    }

    pub fn recordings(&self) -> PathBuf {
        self.0.join("recordings")
    }

    pub fn backups(&self) -> PathBuf {
        self.0.join("backups")
    }

    pub fn logs(&self) -> PathBuf {
        self.0.join("logs")
    }
}

#[derive(Debug)]
pub enum PathsError {
    /// The environment variable that names the system's place is missing.
    VariableMissing(&'static str),
    /// Its value is empty or not an absolute path.
    VariableNotAbsolute(&'static str, PathBuf),
    /// The directory given by the caller is empty or not an absolute path.
    GivenNotAbsolute(PathBuf),
    /// No directory was given to a build without a name.
    NotGiven,
    NotCreated(PathBuf, io::Error),
}

impl fmt::Display for PathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VariableMissing(name) => {
                write!(f, "the environment variable {name} is not set")
            }
            Self::VariableNotAbsolute(name, value) => {
                write!(f, "{name} is not an absolute path: \"{}\"", value.display())
            }
            Self::GivenNotAbsolute(dir) => write!(
                f,
                "the given data directory is not an absolute path: \"{}\"",
                dir.display()
            ),
            Self::NotGiven => f.write_str(
                "this build has no version and commit, so it does not open the data of the \
                 installed app: give it a data directory of its own with --data-dir <path>",
            ),
            Self::NotCreated(dir, error) => write!(
                f,
                "cannot create the data directory \"{}\": {error}",
                dir.display()
            ),
        }
    }
}

impl std::error::Error for PathsError {}

#[derive(Debug, Clone, Copy, PartialEq)]
enum System {
    MacOs,
    Windows,
    Linux,
}

impl System {
    const HOST: Self = if cfg!(target_os = "macos") {
        Self::MacOs
    } else if cfg!(target_os = "windows") {
        Self::Windows
    } else {
        Self::Linux
    };

    /// `Path::is_absolute` knows only the rule of the system it was built for.
    fn is_absolute(self, path: &OsStr) -> bool {
        let path = path.as_encoded_bytes();
        match self {
            Self::MacOs | Self::Linux => path.starts_with(b"/"),
            Self::Windows => match path {
                [drive, b':', b'\\' | b'/', ..] => drive.is_ascii_alphabetic(),
                _ => path.starts_with(br"\\"),
            },
        }
    }
}

/// The data directory of `system`, from the environment that `variable` reads. The path is built
/// as text, because `Path::join` writes the separator of the system it was built for.
fn locate(
    given: Option<&Path>,
    has_name: bool,
    system: System,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, PathsError> {
    if let Some(dir) = given {
        return if dir.is_absolute() {
            Ok(dir.to_owned())
        } else {
            Err(PathsError::GivenNotAbsolute(dir.to_owned()))
        };
    }
    if !has_name {
        return Err(PathsError::NotGiven);
    }
    let (name, tail) = match system {
        System::MacOs => ("HOME", "/Library/Application Support/IntellectV2"),
        System::Windows => ("APPDATA", r"\IntellectV2"),
        System::Linux => ("HOME", "/.local/share/IntellectV2"),
    };
    let mut dir = variable(name).ok_or(PathsError::VariableMissing(name))?;
    if !system.is_absolute(&dir) {
        return Err(PathsError::VariableNotAbsolute(name, dir.into()));
    }
    dir.push(tail);
    Ok(dir.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// A fresh folder under the system's temporary folder, removed at the end of the test.
    struct Temp(PathBuf);

    impl Temp {
        fn new(test: &str) -> Self {
            let name = format!("intellect-paths-{}-{test}", std::process::id());
            let dir = env::temp_dir().join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn entries(dir: &Path) -> Vec<OsString> {
        let entries = fs::read_dir(dir).unwrap();
        entries.map(|entry| entry.unwrap().file_name()).collect()
    }

    /// The rule of `system` when only `variable` is set. The result is text: as paths, `/` and `\`
    /// are equal on Windows.
    fn rule(system: System, variable: &str, value: &str) -> Result<String, String> {
        let lookup = |name: &str| {
            assert!(["HOME", "APPDATA"].contains(&name), "read {name}");
            (name == variable).then(|| value.into())
        };
        match locate(None, true, system, lookup) {
            Ok(dir) => Ok(dir.to_str().unwrap().to_owned()),
            Err(error) => Err(error.to_string()),
        }
    }

    #[test]
    fn each_system_has_its_place() {
        let places = [
            (
                System::MacOs,
                "HOME",
                "/Users/v",
                "/Users/v/Library/Application Support/IntellectV2",
            ),
            (
                System::Windows,
                "APPDATA",
                r"C:\Users\v\AppData\Roaming",
                r"C:\Users\v\AppData\Roaming\IntellectV2",
            ),
            (
                System::Linux,
                "HOME",
                "/home/v",
                "/home/v/.local/share/IntellectV2",
            ),
        ];
        for (system, variable, value, place) in places {
            assert_eq!(rule(system, variable, value), Ok(place.to_owned()));
        }
    }

    #[test]
    fn a_variable_that_names_no_absolute_path_is_refused() {
        let systems = [
            (System::MacOs, "HOME", r"C:\Users\v"),
            (System::Windows, "APPDATA", "/Users/v"),
            (System::Linux, "HOME", r"C:\Users\v"),
        ];
        for (system, variable, foreign) in systems {
            assert_eq!(
                rule(system, "OTHER", "/x"),
                Err(format!("the environment variable {variable} is not set"))
            );
            for value in ["", "v", "./v", "~/v", foreign] {
                let message = format!("{variable} is not an absolute path: \"{value}\"");
                assert_eq!(rule(system, variable, value), Err(message));
            }
        }
    }

    #[test]
    fn an_absolute_path_is_what_the_system_calls_one() {
        let samples = [
            // (path, absolute on Windows, absolute on macOS and Linux)
            (r"C:\v", true, false),
            ("c:/v", true, false),
            (r"\\server\share", true, false),
            (r"\v", false, false),
            ("C:v", false, false),
            ("C:", false, false),
            (r"1:\v", false, false),
            ("/v", false, true),
            ("v/w", false, false),
            ("", false, false),
        ];
        for (path, windows, unix) in samples {
            let text = OsStr::new(path);
            assert_eq!(System::Windows.is_absolute(text), windows, "{path}");
            assert_eq!(System::MacOs.is_absolute(text), unix, "{path}");
            assert_eq!(System::Linux.is_absolute(text), unix, "{path}");
            // The rule written here agrees with the standard library's rule for the host.
            let host = Path::new(path).is_absolute();
            assert_eq!(System::HOST.is_absolute(text), host, "{path}");
        }
    }

    #[test]
    fn the_host_is_the_system_the_test_runs_on() {
        let host = match env::consts::OS {
            "macos" => System::MacOs,
            "windows" => System::Windows,
            "linux" => System::Linux,
            other => panic!("no rule for {other}"),
        };
        assert_eq!(System::HOST, host);
    }

    #[test]
    fn a_given_directory_is_taken_as_it_is_and_no_variable_is_read() {
        let given = env::temp_dir().join("given");
        for has_name in [true, false] {
            let read = |name: &str| panic!("read {name}");
            let dir = locate(Some(&given), has_name, System::HOST, read);
            assert_eq!(dir.unwrap(), given);
        }
    }

    #[test]
    fn a_build_without_a_name_never_opens_the_place_of_the_system() {
        for system in [System::MacOs, System::Windows, System::Linux] {
            let dir = locate(None, false, system, |name| panic!("read {name}"));
            let message = "this build has no version and commit, so it does not open the data of \
                           the installed app: give it a data directory of its own with \
                           --data-dir <path>";
            assert_eq!(dir.unwrap_err().to_string(), message);
        }
    }

    const PLACE: &str = "INTELLECT_TEST_PLACE";

    /// Not a test of its own: the next one starts it with another home folder.
    #[test]
    fn the_process_with_another_home() {
        if env::var_os(PLACE).is_none() {
            return;
        }
        let opened = DataDir::open(None);
        let has_name = build_name(BUILD, COMMIT).is_some();
        assert_eq!(opened.is_ok(), has_name, "{opened:?}");
    }

    /// The tests of the gate have no name; a run with the two variables of a release has one.
    #[test]
    fn only_a_build_with_a_name_opens_the_place_of_the_system() {
        let temp = Temp::new("place");
        let name = "paths::tests::the_process_with_another_home";
        let run = Command::new(env::current_exe().unwrap())
            .args([name, "--exact"])
            .env(PLACE, "")
            .env("HOME", &temp.0)
            .env("APPDATA", &temp.0)
            .output()
            .unwrap();
        let output = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success(), "{output}");
        assert!(output.contains("1 passed"), "{output}");
        let has_name = build_name(BUILD, COMMIT).is_some();
        assert_eq!(entries(&temp.0).len(), usize::from(has_name));
    }

    /// Otherwise the installed app would refuse to start for the owner, and the smoke test, which
    /// always gives a directory, would not see it.
    #[test]
    fn a_release_sets_the_two_variables_that_are_read_here() {
        let release = include_str!("../../../xtask/src/release.rs");
        let here = include_str!("paths.rs");
        for name in ["INTELLECT_BUILD_VERSION", "INTELLECT_BUILD_COMMIT"] {
            let sets = format!(".env(\"{name}\", ");
            assert!(release.contains(&sets), "{name}");
            let reads = format!("= option_env!(\"{name}\");");
            assert!(here.contains(&reads), "{name}");
        }
    }

    #[test]
    fn a_given_directory_that_is_not_absolute_is_refused_and_not_created() {
        for given in ["", "relative-data-dir"] {
            let error = DataDir::open(Some(Path::new(given))).unwrap_err();
            let message = format!("the given data directory is not an absolute path: \"{given}\"");
            assert_eq!(error.to_string(), message);
        }
        assert!(!Path::new("relative-data-dir").exists());
    }

    #[test]
    fn the_directory_is_created_once_and_nothing_outside_it() {
        let temp = Temp::new("created");
        let given = temp.0.join("parent").join("data");

        let dir = DataDir::open(Some(&given)).unwrap();
        assert_eq!(dir.path(), given);
        assert_eq!(entries(&temp.0), ["parent"]);
        assert_eq!(entries(&temp.0.join("parent")), ["data"]);
        assert!(entries(&given).is_empty());

        fs::write(dir.intellect_db(), "kept").unwrap();
        let again = DataDir::open(Some(&given)).unwrap();
        assert_eq!(fs::read(again.intellect_db()).unwrap(), b"kept");
        assert_eq!(entries(&temp.0), ["parent"]);
        assert_eq!(entries(&temp.0.join("parent")), ["data"]);
        assert_eq!(entries(&given), ["intellect.db"]);
    }

    #[test]
    fn a_directory_that_cannot_be_created_is_an_error() {
        let temp = Temp::new("not-created");
        let file = temp.0.join("file");
        fs::write(&file, "").unwrap();
        let error = DataDir::open(Some(&file)).unwrap_err().to_string();
        let start = format!("cannot create the data directory \"{}\": ", file.display());
        assert!(error.starts_with(&start), "{error}");
        assert!(error.len() > start.len(), "the cause is missing: {error}");
    }

    #[test]
    fn the_entries_have_the_names_of_the_specification() {
        let root = env::temp_dir();
        let dir = DataDir(root.clone());
        let entries = [
            (dir.instance_lock(), "instance.lock"),
            (dir.raise_request(), "raise.request"),
            (dir.intellect_db(), "intellect.db"),
            (dir.market_db(), "market.db"),
            (dir.emergency_log(), "emergency.log"),
            (dir.recordings(), "recordings"),
            (dir.backups(), "backups"),
            (dir.logs(), "logs"),
        ];
        for (path, name) in entries {
            assert_eq!(path, root.join(name));
        }
    }
}
