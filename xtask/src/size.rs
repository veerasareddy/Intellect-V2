//! The size of the Rust code (REQ-A-033, ADR-0059): product lines alone, for each file and each
//! function. `size.txt` beside this module names what was longer when the check was built, with its
//! size. It only shrinks. `cargo fmt` has laid out the code, so the end of an item is found by its
//! brackets and by how far it stands in.

use crate::arch::durable_command::sources;
use crate::golden::unreadable;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const FILE: usize = 500;
const FUNCTION: usize = 80;
const LIST: &str = "xtask/src/size.txt";

/// The one long generated file. The check of the settings compares it with what its generator writes.
const GENERATED: &str = "crates/core/src/config/manifest.rs";

/// By name, a file or `file::function`. One file can have several functions of one name.
type Sizes = BTreeMap<String, Vec<usize>>;

pub fn check(root: &Path) -> Result<(), String> {
    let found = violations(root)?;
    if found.is_empty() {
        println!("xtask: the size of the Rust code passed");
        return Ok(());
    }
    let (list, count) = (found.join("\n"), found.len());
    Err(format!(
        "{list}\nxtask: the check of the size failed: violations found: {count}"
    ))
}

fn violations(root: &Path) -> Result<Vec<String>, String> {
    let list = read(&root.join(LIST))?;
    let (mut sizes, mut listed) = (measured(root)?, Sizes::new());
    for line in list.lines() {
        let entry = line.rsplit_once(' ');
        let entry = entry.and_then(|(name, size)| Some((name, size.parse().ok()?)));
        let (name, size) = entry.ok_or_else(|| format!("{LIST}: no name and size: {line}"))?;
        listed.entry(name.to_owned()).or_default().push(size);
        sizes.entry(name.to_owned()).or_default();
    }
    let mut found = Vec::new();
    for (name, mut now) in sizes {
        let limit = if name.contains("::") { FUNCTION } else { FILE };
        let mut before = listed.remove(&name).unwrap_or_default();
        let exists = !now.is_empty();
        now.retain(|size| *size > limit);
        for sizes in [&mut now, &mut before] {
            sizes.sort_unstable_by(|one, other| other.cmp(one));
        }
        for at in 0..now.len().max(before.len()) {
            let wrong = match (before.get(at), now.get(at)) {
                (None, Some(now)) => format!("has {now} lines, and the limit is {limit}: split it"),
                (Some(old), Some(now)) if now > old => {
                    format!("grew from {old} to {now} lines, and {LIST} only shrinks: split it")
                }
                (Some(old), Some(now)) if now < old => {
                    format!("shrank: write {now} for {old} in {LIST}")
                }
                (Some(_), None) if exists => format!("fits by now: take it out of {LIST}"),
                (Some(_), None) => format!("does not exist: take it out of {LIST}"),
                _ => continue,
            };
            found.push(format!("{name}: {wrong}"));
        }
    }
    Ok(found)
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| unreadable(path, &error))
}

fn measured(root: &Path) -> Result<Sizes, String> {
    let (mut files, mut for_tests) = (Vec::new(), Vec::new());
    for folder in ["crates", "desktop", "xtask"] {
        let folder = root.join(folder);
        for path in sources(&folder).map_err(|error| unreadable(&folder, &error))? {
            let file = path.strip_prefix(root).unwrap_or(&path);
            let mut above = file.iter().take_while(|part| *part != "src");
            if above.any(|part| part == "tests" || part == "benches") {
                continue;
            }
            let mut lines = lines(&read(&path)?);
            let modules = leave_out_tests(&mut lines);
            let folder = match file.file_stem() {
                Some(stem) if stem != "lib" && stem != "main" && stem != "mod" => {
                    file.with_extension("")
                }
                _ => file.with_file_name(""),
            };
            for_tests.extend(modules.iter().map(|module| folder.join(module)));
            files.push((file.to_owned(), lines));
        }
    }
    let mut sizes = Sizes::new();
    for (file, lines) in files {
        let module = file.with_extension("");
        let name = name(&file);
        if name == GENERATED || for_tests.iter().any(|tests| module.starts_with(tests)) {
            continue;
        }
        for (at, line) in lines.iter().enumerate() {
            if let Some(function) = after_word(&line.bare, "fn ") {
                let whole = lines.get(at..).map_or(0, |rest| product(rest, item(rest)));
                let name = format!("{name}::{function}");
                sizes.entry(name).or_default().push(whole);
            }
        }
        sizes.insert(name, vec![product(&lines, lines.len())]);
    }
    Ok(sizes)
}

/// The same on every system.
fn name(file: &Path) -> String {
    let parts: Vec<_> = file.iter().map(|part| part.to_string_lossy()).collect();
    parts.join("/")
}

fn product(lines: &[Line], length: usize) -> usize {
    let lines = lines.iter().take(length);
    lines.filter(|line| line.counts).count()
}

struct Line {
    /// Without its comment, and with nothing between the quotes of a text or a letter.
    bare: String,
    /// Neither empty, nor a comment, nor for tests alone.
    counts: bool,
}

enum Inside {
    Code,
    /// Between `/*` and the next `*/`. What follows inside a nested one counts.
    Comment,
    /// With the number of `#` that end it, when it is a raw one.
    Text(Option<usize>),
}

fn lines(text: &str) -> Vec<Line> {
    let mut inside = Inside::Code;
    let of_one = |line: &str| {
        let (mut bare, mut counts) = (String::new(), false);
        let mut rest = line.chars();
        while let Some(letter) = rest.next() {
            let after = rest.as_str();
            let mut skipped = 0;
            match inside {
                Inside::Comment => {
                    if letter == '*' && after.starts_with('/') {
                        skipped = 1;
                        inside = Inside::Code;
                    }
                }
                Inside::Text(raw) => {
                    counts |= !letter.is_whitespace();
                    let hashes = after.chars().take_while(|letter| *letter == '#').count();
                    if letter == '\\' && raw.is_none() {
                        skipped = 1;
                    } else if letter == '"' && hashes >= raw.unwrap_or(0) {
                        inside = Inside::Code;
                        bare.push('"');
                    }
                }
                Inside::Code if letter == '/' && after.starts_with('/') => break,
                Inside::Code if letter == '/' && after.starts_with('*') => {
                    skipped = 1;
                    inside = Inside::Comment;
                }
                Inside::Code => {
                    counts |= !letter.is_whitespace();
                    if letter == '"' {
                        let start = bare.trim_end_matches('#');
                        let hashes = bare.len() - start.len();
                        inside = Inside::Text(start.ends_with('r').then_some(hashes));
                    } else if letter == '\'' {
                        skipped = quoted(after);
                    }
                    bare.push(letter);
                }
            }
            rest.by_ref().take(skipped).for_each(drop);
        }
        bare.truncate(bare.trim_end().len());
        Line { bare, counts }
    };
    text.lines().map(of_one).collect()
}

/// How many letters after a `'` belong to it: none after that of a lifetime.
fn quoted(after: &str) -> usize {
    let mut letters = after.chars();
    match (letters.next(), letters.next()) {
        // The letter after the `\` can be a `'` itself.
        (Some('\\'), Some(_)) => 3 + letters.take_while(|letter| *letter != '\'').count(),
        (Some(_), Some('\'')) => 2,
        _ => 0,
    }
}

/// Counts nothing of an item that only tests have, and names the modules among these items. No
/// feature of ours is on in the app: the architecture test sees to that.
fn leave_out_tests(mut lines: &mut [Line]) -> Vec<String> {
    let mut modules = Vec::new();
    while let Some(line) = lines.first() {
        let condition = line.bare.trim_start();
        let for_tests = condition == "#[cfg(test)]"
            || condition == "#[cfg(any(test, feature = \"\"))]"
            || condition.starts_with("#[cfg(all(test, ");
        let length = if for_tests { item(lines) } else { 1 };
        let (of_item, others) = lines.split_at_mut(length);
        if for_tests {
            let mut code = of_item.iter().map(|line| line.bare.trim_start());
            let defined = code.find(|line| !line.is_empty() && !line.starts_with('#'));
            let module = defined.and_then(|line| after_word(line, "mod "));
            modules.extend(module.map(str::to_owned));
            of_item.iter_mut().for_each(|line| line.counts = false);
        }
        lines = others;
    }
    modules
}

/// The number of lines of the item that starts here, with its attributes.
fn item(lines: &[Line]) -> usize {
    let stands_in = |line: &Line| line.bare.len() - line.bare.trim_start().len();
    let start = lines.first().map(stands_in);
    let mut open = 0;
    let end = lines.iter().position(|line| {
        open += line.bare.matches(['(', '[', '{']).count();
        open = open.saturating_sub(line.bare.matches([')', ']', '}']).count());
        // A `,` further in ends a line of a `where`.
        let comma = line.bare.ends_with(',') && Some(stands_in(line)) == start;
        open == 0 && (comma || line.bare.ends_with(['}', ';']))
    });
    end.map_or(lines.len(), |end| end + 1)
}

/// The name that follows the word. A type `fn(…)` has none.
fn after_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let (before, after) = line.split_once(word)?;
    let is_word = before.is_empty() || before.ends_with(char::is_whitespace);
    let name = after.split(['(', '<', ';', ' ']).next();
    name.filter(|_| is_word)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Temp;

    const LIB: &str = "crates/a/src/lib.rs";

    /// What the check finds in a tree of these files.
    fn found(list: &str, files: &[(&str, &str)]) -> Vec<String> {
        let tree = Temp::new("size");
        let empty = ["crates/x", "desktop/x", LIST].map(|path| (path, ""));
        for (path, text) in empty.iter().chain(files).chain(&[(LIST, list)]) {
            let path = tree.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        violations(&tree.0).unwrap()
    }

    /// A function of that many lines, with one inside it.
    fn long(name: &str, lines: usize) -> String {
        let body = "        work();\n".repeat(lines - 4);
        format!("pub(crate) fn {name}<T>() {{\n    fn inner() {{\n{body}    }}\n}}\n")
    }

    #[test]
    fn t_areq_033_a_file_has_500_lines_and_a_function_80() {
        let file = |lines| "use a;\n".repeat(lines);
        assert!(found("", &[(LIB, &file(500))]).is_empty());
        let one_more = found("", &[(LIB, &file(501))]);
        assert_eq!(
            one_more,
            [format!(
                "{LIB}: has 501 lines, and the limit is 500: split it"
            )]
        );

        assert!(found("", &[(LIB, &long("f", 80))]).is_empty());
        let one_more = found("", &[(LIB, &long("f", 81))]);
        assert_eq!(
            one_more,
            [format!(
                "{LIB}::f: has 81 lines, and the limit is 80: split it"
            )]
        );
        // The `where` of a signature does not end it, and `fn` ends other names too.
        let bound = long("f", 80).replace("() {\n    fn", "()\nwhere\n    T: A,\n{\n    fn");
        assert_eq!(found("", &[(LIB, &bound)]).len(), 1);
        let table = format!("static OF_fn : A = [\n{}];\n", "    a,\n".repeat(90));
        assert!(found("", &[(LIB, &table)]).is_empty());
    }

    #[test]
    fn t_areq_033_tests_comments_empty_lines_and_generated_files_do_not_count() {
        let more = long("g", 600);
        let count = |text: &str| product(&counted(text), usize::MAX);
        for (text, product) in [
            ("\n   \n// a\n/// b\n//! c\n/* d\n\"e */\nuse a;\n", 1),
            ("#[cfg(test)]\nmod tests {\n    use a;\n}\nuse b;\n", 1),
            (
                "#[cfg(test)]\n#[cfg(unix)]\n/// a\nuse a::{\n    b,\n};\nuse b;\n",
                1,
            ),
            (
                "#[cfg(any(test, feature = \"a\"))]\nfn a() {\n}\nuse b;\n",
                1,
            ),
            ("#[cfg(all(test, unix))]\nfn a() {\n}\nuse b;\n", 1),
            (
                "struct A {\n    #[cfg(test)]\n    a: B<C, D>,\n    b: B,\n}\n",
                3,
            ),
            // Each of these is in the app, or can be.
            ("#[cfg(not(test))]\nfn a() {\n}\n", 3),
            ("#[cfg(any(test, unix))]\nfn a() {\n}\n", 3),
            ("#[cfg_attr(test, derive(A))]\nstruct A;\n", 2),
            // What stands in a text is no comment, no end and no start.
            (
                "const A: &str = r#\"\n// a\"\n/*\n#[cfg(test)]\n\"#;\nuse b;\n",
                6,
            ),
            ("const A: &str = \"\\\"\n// a\n\";\nuse b;\n", 4),
            (
                "#[cfg(test)]\nfn a() {\n    b(r\"\n}\n\", '{', '\\'','\"');\n} // c\nuse b;\n",
                1,
            ),
            ("const A: &str = r\"\\\";\n// a\nuse b;\n", 2),
            ("fn a<'a>(b: &'a B) {} // '\"'\nuse b;\n", 2),
        ] {
            assert_eq!(count(text), product, "{text}");
        }
        let gated = "#[cfg(any(test, feature = \"a\"))]\n#[path = \"b/help.rs\"]\npub mod help;\n\
                     #[cfg(test)]\nmod tests {\n    mod more;\n}\n";
        let not_counted = [
            ("crates/a/tests/a.rs", &*more),
            ("crates/a/benches/a.rs", &more),
            (GENERATED, &more),
            (LIB, gated),
            ("crates/a/src/help.rs", &more),
            ("crates/a/src/help/deep/a.rs", &more),
            ("crates/a/src/tests/more.rs", &more),
            ("crates/a/src/b.rs", gated),
            ("crates/a/src/b/help.rs", &more),
            ("crates/a/src/c/mod.rs", gated),
            ("crates/a/src/c/help.rs", &more),
            ("desktop/src/main.rs", gated),
            ("desktop/src/help.rs", &more),
        ];
        assert_eq!(found("", &not_counted), [""; 0]);
        // The name of a file or a folder in `src` is no way out.
        for path in [
            "crates/a/src/tests.rs",
            "crates/a/src/tests/a.rs",
            "desktop/build.rs",
        ] {
            assert_eq!(found("", &[(path, &more)]).len(), 3, "{path}");
        }
    }

    fn counted(text: &str) -> Vec<Line> {
        let mut lines = lines(text);
        leave_out_tests(&mut lines);
        lines
    }

    #[test]
    fn t_areq_033_an_entry_that_grew_shrank_fits_or_names_nothing_fails() {
        // Two functions of one name, each with an entry of its own.
        let text = [long("f", 90), long("f", 100)].concat();
        let judged = |list: &str| found(&list.replace("LIB", LIB), &[(LIB, &text)]);
        assert_eq!(
            judged("LIB::f 90\nLIB::f 100\nLIB::inner 88\nLIB::inner 98"),
            [""; 0]
        );
        let inner = "LIB::inner 88\nLIB::inner 98\n";
        for (list, name, wrong) in [
            ("LIB::f 90\nLIB::f 99", "LIB::f", "grew from 99 to 100"),
            ("LIB::f 91\nLIB::f 100", "LIB::f", "shrank: write 90 for 91"),
            ("LIB::f 100", "LIB::f", "has 90 lines"),
            ("LIB::f 90\nLIB::f 100\nLIB 501", "LIB", "fits by now"),
            (
                "LIB::f 90\nLIB::f 100\nLIB::g 90",
                "LIB::g",
                "does not exist",
            ),
        ] {
            let found = judged(&format!("{inner}{list}"));
            let start = format!("{}: {wrong}", name.replace("LIB", LIB));
            assert!(
                found.len() == 1 && found[0].starts_with(&start),
                "{list}: {found:?}"
            );
        }
    }

    #[test]
    fn t_areq_033_the_repository_passes() {
        let package = std::env::var_os("CARGO_MANIFEST_DIR").unwrap();
        assert_eq!(check(Path::new(&package).parent().unwrap()), Ok(()));
    }
}
