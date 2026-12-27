//! Finds `hype` and has Zed start it as the language server.

use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct Hype;

impl zed::Extension for Hype {
    fn new() -> Self {
        Self
    }

    /// The `hype` on the project's path. One that the settings name is started by Zed, which asks nothing
    /// here then. It is not fetched, as none is there to download.
    fn language_server_command(
        &mut self,
        _: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        let command = worktree
            .which("hype")
            .ok_or("no `hype` on the path, and none in the settings of `lsp.hype.binary`")?;
        Ok(Command {
            command,
            args: vec![String::from("lsp")],
            env: worktree.shell_env(),
        })
    }
}

zed::register_extension!(Hype);
