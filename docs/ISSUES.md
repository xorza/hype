# Open issues

- **A build on Windows sometimes ends in "permission denied" at the executable it writes**, where many
  builds write to one folder at once. In CI run 51488490391 it was `conditions-aarch64-macos.exe`, in
  `self_hosted::a_program_gives_what_its_case_says`; both Linux systems passed, and macOS was cancelled.
  `whole_file.write` of `compiler/hype/driver` asks again for two seconds where the move is refused,
  and at once gives up where the folder it writes in, or the file, is.
