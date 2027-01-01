//! What to give each assistant so that it starts Armarius: the program's own path and `--mcp`,
//! written the way that assistant takes it. Armarius writes no file of another program: the user
//! copies the text, where the window tells them.

use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    pub command: String,
    pub args: Vec<String>,
    /// The assistant's settings file the text goes into, when the user opens it by hand and its
    /// maker says where it is (each maker's page, read again on 2026-12-23).
    pub file: Option<String>,
    /// What to copy: a piece of that file, or a line for the terminal.
    pub text: String,
    /// Whether a file can be made for it instead, that it opens (see `bundle`).
    pub bundle: bool,
    /// Whether this Armarius runs from a place that will not be there tomorrow: nothing above is
    /// worth copying then, and the window says what to do.
    pub fleeting: bool,
}

/// What to give this kind of assistant; one not known here gets what most of them take. `data` is
/// the data folder when it was chosen (`ARMARIUS_DATA_DIR`): the assistant starts the relay
/// without that variable, so the folder is said on the line.
pub fn launch(kind: &str, data: Option<&Path>) -> Launch {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    // (the packaged Claude Desktop does not keep it where its maker's page says)
    let packaged = folder("LOCALAPPDATA").and_then(|local| packaged_claude(&local));
    let claude = packaged.or_else(|| Some(folder("APPDATA")?.join("Claude").join(CLAUDE_FILE)));
    let program = program();
    let mut launch = written(kind, &program.to_string_lossy(), data, &home, claude.as_deref());
    launch.fleeting = fleeting(&program);
    launch
}

/// Whether the system runs this program from a folder of the moment. A Mac does it of an
/// application opened from where it was downloaded, until the user moves it ("App Translocation"):
/// the path is another one the next time, and an assistant given it would find nothing there.
pub fn fleeting(program: &Path) -> bool {
    cfg!(target_os = "macos") && in_a_folder_of_the_moment(program)
}

fn in_a_folder_of_the_moment(program: &Path) -> bool {
    program.components().any(|part| part.as_os_str() == "AppTranslocation")
}

const CLAUDE_FILE: &str = "claude_desktop_config.json";

/// The settings file of a Claude Desktop installed as a Windows package, when it has one:
/// `Claude-Data\<its package>\` in the local application folder, seen there on 2026-12-23. The one
/// written last, when there are several. Only looked for by its name, never opened.
fn packaged_claude(local: &Path) -> Option<PathBuf> {
    let folders = std::fs::read_dir(local.join("Claude-Data")).ok()?;
    let files = folders.flatten().map(|folder| folder.path().join(CLAUDE_FILE)).filter_map(|file| Some((std::fs::metadata(&file).ok()?.modified().ok()?, file)));
    files.max().map(|(_, file)| file)
}

/// The program to start: this one, or the AppImage it is in (its own path is only there while it
/// runs).
pub(super) fn program() -> PathBuf {
    let image = std::env::var_os("APPIMAGE").filter(|path| cfg!(target_os = "linux") && !path.is_empty()).map(PathBuf::from);
    image.or_else(|| std::env::current_exe().ok()).unwrap_or_else(|| "Armarius".into())
}

/// The file of the data folder that says where this Armarius is, while its connector is on: for a
/// program that has to start `Armarius --mcp` and was told of no path (the plugin of Claude's
/// directory, `plugins/armarius`, which is the same for every computer). An Armarius from before
/// the connector never wrote it, and would open its window if it were started that way. The
/// program's size and the date it was written are said beside its path: another one put in its
/// place since (an older version installed over it) is not taken for it.
pub const WHERE: &str = "connector.json";

/// Says where this Armarius is, or takes it back once the connector is off. Said again by each
/// Armarius that opens with its connector on: the last one opened is the one started.
pub fn tell_where(data: &Path, on: bool) -> std::io::Result<()> {
    let program = program();
    say_where(data, on, &program, fleeting(&program))
}

/// Nothing is written when the file says it already. A place that will not be there tomorrow is
/// not said, and takes nothing back: what an Armarius in its own place said before still holds.
fn say_where(data: &Path, on: bool, program: &Path, of_the_moment: bool) -> std::io::Result<()> {
    let file = data.join(WHERE);
    if !on {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    if of_the_moment {
        return Ok(());
    }
    let mut said = json!({ "program": program.to_string_lossy() });
    if let Some((size, modified)) = marks(program) {
        said["size"] = json!(size);
        said["modified"] = json!(modified);
    }
    let said = said.to_string();
    if std::fs::read_to_string(&file).is_ok_and(|there| there == said) {
        return Ok(());
    }
    crate::durable::write(&file, said.as_bytes())
}

/// What tells a program from another put in its place: its size, and when it was written, in
/// milliseconds since 1970.
fn marks(program: &Path) -> Option<(u64, u64)> {
    let file = std::fs::metadata(program).ok()?;
    let written = file.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some((file.len(), u64::try_from(written.as_millis()).ok()?))
}

fn written(kind: &str, command: &str, data: Option<&Path>, home: &Path, claude: Option<&Path>) -> Launch {
    let mut args = vec!["--mcp".to_string()];
    if let Some(data) = data {
        args.extend(["--data-dir".to_string(), data.to_string_lossy().into_owned()]);
    }
    // (for a terminal: a path between quotes, which every shell takes as long as it holds none)
    let quoted: Vec<String> = args.iter().map(|arg| if arg.starts_with("--") { arg.clone() } else { format!("\"{arg}\"") }).collect();
    let quoted = quoted.join(" ");
    let file = match kind {
        "claudeDesktop" if cfg!(windows) => claude.map(Path::to_path_buf),
        "claudeDesktop" if cfg!(target_os = "macos") => Some(home.join("Library/Application Support/Claude").join(CLAUDE_FILE)),
        "claudeDesktop" => Some(home.join(".config/Claude").join(CLAUDE_FILE)),
        "codex" => Some(home.join(".codex").join("config.toml")),
        _ => None,
    };
    let text = match kind {
        "claudeCode" => format!("claude mcp add --scope user --transport stdio armarius -- \"{command}\" {quoted}"),
        "geminiCli" => format!("gemini mcp add --scope user armarius \"{command}\" -- {quoted}"),
        "grok" => format!("grok mcp add armarius -- \"{command}\" {quoted}"),
        "codex" => {
            let args: Vec<String> = args.iter().map(|arg| toml(arg)).collect();
            format!("[mcp_servers.armarius]\ncommand = {}\nargs = [{}]", toml(command), args.join(", "))
        }
        _ => serde_json::to_string_pretty(&json!({ "mcpServers": { "armarius": { "command": command, "args": args } } })).expect("a launch serializes"),
    };
    // (its maker's page: a bundle is opened on Windows and on a Mac)
    let bundle = kind == "claudeDesktop" && cfg!(any(windows, target_os = "macos"));
    Launch { command: command.to_string(), args, file: file.map(|file| file.to_string_lossy().into_owned()), text, bundle, fleeting: false }
}

/// A string as TOML takes it: as it is between simple quotes (a path of Windows), or escaped when
/// it holds one. (JSON's escapes are TOML's.)
fn toml(text: &str) -> String {
    if text.contains('\'') || text.contains(char::is_control) { serde_json::to_string(text).unwrap_or_default() } else { format!("'{text}'") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = r"C:\Program Files\Armarius\Armarius.exe";

    fn of(kind: &str, data: Option<&str>) -> Launch {
        written(kind, PROGRAM, data.map(Path::new), Path::new("/home/ada"), Some(&Path::new("roaming").join(CLAUDE_FILE)))
    }

    #[test]
    fn each_assistant_is_given_what_it_takes() {
        // the file most of them read: whole, and JSON
        let claude = of("claudeDesktop", None);
        let read: serde_json::Value = serde_json::from_str(&claude.text).unwrap();
        assert_eq!(read, json!({ "mcpServers": { "armarius": { "command": PROGRAM, "args": ["--mcp"] } } }));
        assert_eq!((claude.command.as_str(), claude.args.as_slice()), (PROGRAM, ["--mcp".to_string()].as_slice()));
        assert!(claude.file.as_deref().is_some_and(|file| file.ends_with("claude_desktop_config.json")));
        for kind in ["lmStudio", "jan", "other", "one of tomorrow's"] {
            assert_eq!(of(kind, None), Launch { file: None, bundle: false, ..claude.clone() }, "{kind}");
        }
        assert_eq!(of("claudeCode", None).text, format!("claude mcp add --scope user --transport stdio armarius -- \"{PROGRAM}\" --mcp"));
        assert_eq!(of("geminiCli", None).text, format!("gemini mcp add --scope user armarius \"{PROGRAM}\" -- --mcp"));
        assert_eq!(of("grok", None).text, format!("grok mcp add armarius -- \"{PROGRAM}\" --mcp"));
        assert_eq!(of("codex", None).text, format!("[mcp_servers.armarius]\ncommand = '{PROGRAM}'\nargs = ['--mcp']"));
        assert!(of("codex", None).file.unwrap().ends_with("config.toml"));
    }

    #[test]
    fn where_armarius_is_is_said_while_the_connector_is_on() {
        let data = std::env::temp_dir().join(format!("armarius-where-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let file = data.join(WHERE);
        let read = || std::fs::read_to_string(&file).ok().map(|text| serde_json::from_str::<serde_json::Value>(&text).unwrap());
        // off, and nothing to take back: nothing is said, and it is no fault
        tell_where(&data, false).unwrap();
        assert_eq!(read(), None);
        tell_where(&data, true).unwrap();
        // this program, with what tells it from another put in its place
        let (size, modified) = marks(&program()).unwrap();
        assert!(size > 0 && modified > 1_600_000_000_000, "{size} bytes, written at {modified}");
        let here = json!({ "program": program().to_string_lossy(), "size": size, "modified": modified });
        assert_eq!(read(), Some(here.clone()));
        // said already: the file is left as it is
        let written = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        tell_where(&data, true).unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), written);
        // another Armarius opened since: the last one is the one said (this one is not on the disk:
        // its path alone is said)
        say_where(&data, true, Path::new(PROGRAM), false).unwrap();
        assert_eq!(read(), Some(json!({ "program": PROGRAM })));
        assert!(std::fs::read_dir(&data).unwrap().flatten().all(|entry| entry.file_name() == WHERE), "nothing else is left there");
        tell_where(&data, false).unwrap();
        assert_eq!(read(), None);
        // one opened from a folder of the moment says nothing of itself, and takes nothing back
        // of what the one in its own place said; turned off, it is taken back all the same
        let moment = Path::new("/private/var/folders/zz/AppTranslocation/0B1C/d/Armarius.app/Contents/MacOS/Armarius");
        say_where(&data, true, moment, true).unwrap();
        assert_eq!(read(), None);
        tell_where(&data, true).unwrap();
        say_where(&data, true, moment, true).unwrap();
        assert_eq!(read(), Some(here));
        say_where(&data, false, moment, true).unwrap();
        assert_eq!(read(), None);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_folder_of_the_moment_is_known() {
        let moment = "/private/var/folders/zz/abc/X/AppTranslocation/0B1C-22/d/Armarius.app/Contents/MacOS/Armarius";
        assert!(in_a_folder_of_the_moment(Path::new(moment)));
        assert_eq!(fleeting(Path::new(moment)), cfg!(target_os = "macos"));
        for kept in ["/Applications/Armarius.app/Contents/MacOS/Armarius", "/Users/ada/AppTranslocation notes/Armarius.app/Contents/MacOS/Armarius", PROGRAM] {
            assert!(!in_a_folder_of_the_moment(Path::new(kept)), "{kept}");
        }
    }

    #[test]
    fn a_packaged_claude_desktop_has_its_file_elsewhere() {
        let local = std::env::temp_dir().join(format!("armarius-hosts-{}", std::process::id()));
        assert_eq!(packaged_claude(&local), None);
        let package = local.join("Claude-Data").join("claude_abc");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(local.join("Claude-Data").join("README.txt"), "").unwrap();
        assert_eq!(packaged_claude(&local), None, "a package without the file yet");
        std::fs::write(package.join(CLAUDE_FILE), "{}").unwrap();
        assert_eq!(packaged_claude(&local), Some(package.join(CLAUDE_FILE)));
        let _ = std::fs::remove_dir_all(&local);
    }

    #[test]
    fn a_data_folder_that_was_chosen_is_said_on_the_line() {
        let trial = of("claudeCode", Some(r"D:\a trial\data"));
        assert!(trial.text.ends_with(r#" --mcp --data-dir "D:\a trial\data""#), "{}", trial.text);
        assert_eq!(trial.args, ["--mcp", "--data-dir", r"D:\a trial\data"]);
        // a quote in a folder's name does not break the file
        assert!(of("codex", Some("/home/ada/l'essai")).text.ends_with(r#"args = ['--mcp', '--data-dir', "/home/ada/l'essai"]"#));
    }
}
