# Open issues


- `hype_syntax`'s `lexer::tests::design_md_examples_lex_clean` and
  `parser::tests::design_md_examples_parse_clean` fail on `DESIGN.md`'s examples since
  `7786e95`, and CI on `master` is red from that commit on: the lexer reports the strings
  with `${...}` and `\$`, and the parser `uses impl Fs`, `async fn` and `uses dyn Out`.
