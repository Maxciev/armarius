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
    /// maker says where it is (each maker's page, read on 2026-12-22).
    pub file: Option<String>,
    /// What to copy: a piece of that file, or a line for the terminal.
    pub text: String,
}

/// What to give this kind of assistant; one not known here gets what most of them take. `data` is
/// the data folder when it was chosen (`ARMARIUS_DATA_DIR`): the assistant starts the relay
/// without that variable, so the folder is said on the line.
pub fn launch(kind: &str, data: Option<&Path>) -> Launch {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    written(kind, &program().to_string_lossy(), data, &home, std::env::var_os("APPDATA").map(PathBuf::from).as_deref())
}

/// The program to start: this one, or the AppImage it is in (its own path is only there while it
/// runs).
pub(super) fn program() -> PathBuf {
    let image = std::env::var_os("APPIMAGE").filter(|path| cfg!(target_os = "linux") && !path.is_empty()).map(PathBuf::from);
    image.or_else(|| std::env::current_exe().ok()).unwrap_or_else(|| "Armarius".into())
}

fn written(kind: &str, command: &str, data: Option<&Path>, home: &Path, roaming: Option<&Path>) -> Launch {
    let mut args = vec!["--mcp".to_string()];
    if let Some(data) = data {
        args.extend(["--data-dir".to_string(), data.to_string_lossy().into_owned()]);
    }
    // (for a terminal: a path between quotes, which every shell takes as long as it holds none)
    let quoted: Vec<String> = args.iter().map(|arg| if arg.starts_with("--") { arg.clone() } else { format!("\"{arg}\"") }).collect();
    let quoted = quoted.join(" ");
    let file = match kind {
        "claudeDesktop" if cfg!(windows) => roaming.map(|folder| folder.join("Claude").join("claude_desktop_config.json")),
        "claudeDesktop" if cfg!(target_os = "macos") => Some(home.join("Library/Application Support/Claude/claude_desktop_config.json")),
        "claudeDesktop" => Some(home.join(".config/Claude/claude_desktop_config.json")),
        "codex" => Some(home.join(".codex").join("config.toml")),
        _ => None,
    };
    let text = match kind {
        "claudeCode" => format!("claude mcp add --scope user --transport stdio armarius -- \"{command}\" {quoted}"),
        "geminiCli" => format!("gemini mcp add --scope user armarius \"{command}\" -- {quoted}"),
        "codex" => {
            let args: Vec<String> = args.iter().map(|arg| toml(arg)).collect();
            format!("[mcp_servers.armarius]\ncommand = {}\nargs = [{}]", toml(command), args.join(", "))
        }
        _ => serde_json::to_string_pretty(&json!({ "mcpServers": { "armarius": { "command": command, "args": args } } })).expect("a launch serializes"),
    };
    Launch { command: command.to_string(), args, file: file.map(|file| file.to_string_lossy().into_owned()), text }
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
        written(kind, PROGRAM, data.map(Path::new), Path::new("/home/ada"), Some(Path::new("roaming")))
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
            assert_eq!(of(kind, None), Launch { file: None, ..claude.clone() }, "{kind}");
        }
        assert_eq!(of("claudeCode", None).text, format!("claude mcp add --scope user --transport stdio armarius -- \"{PROGRAM}\" --mcp"));
        assert_eq!(of("geminiCli", None).text, format!("gemini mcp add --scope user armarius \"{PROGRAM}\" -- --mcp"));
        assert_eq!(of("codex", None).text, format!("[mcp_servers.armarius]\ncommand = '{PROGRAM}'\nargs = ['--mcp']"));
        assert!(of("codex", None).file.unwrap().ends_with("config.toml"));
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
