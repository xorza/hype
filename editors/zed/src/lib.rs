//! Finds `hype` and has Zed start it as the language server.

use zed_extension_api::settings::LspSettings;
use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct Hype;

impl zed::Extension for Hype {
    fn new() -> Self {
        Self
    }

    /// The `hype` that Zed's settings name, `"lsp": {"hype": {"binary": {"path": "…"}}}`, or the one on
    /// the project's path. It is not fetched, as no release holds one.
    fn language_server_command(
        &mut self,
        id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        let set = LspSettings::for_worktree(id.as_ref(), worktree)?.binary;
        let (path, arguments) = set.map_or((None, None), |it| (it.path, it.arguments));
        let command = path
            .or_else(|| worktree.which("hype"))
            .ok_or("no `hype` on the path, and none in the settings of `lsp.hype.binary.path`")?;
        Ok(Command {
            command,
            args: arguments.unwrap_or_else(|| vec![String::from("lsp")]),
            env: worktree.shell_env(),
        })
    }
}

zed::register_extension!(Hype);
