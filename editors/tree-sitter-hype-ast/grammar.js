// The parser corpus's expectations: a `.ast` file is a tree as `Ast::dump` of
// `compiler/rust/crates/syntax` writes it, and a `.err` file the diagnostics `Diagnostic::render` of
// `compiler/rust/crates/source` writes, a blank line, and that tree; the checker's `.err` files of
// `compiler/rust/crates/sema` hold the diagnostics alone.
//
// The tree is read a line at a time and not nested: what an editor colors is in the line.

// The kinds of `node.rs` with no field: such a node prints its one token, whatever its text, so
// `StrText a=b` is a text and no attribute. A kind missing here reads as one with fields, and a
// text after it is an error on its line.
const LEAF_KINDS = [
  "Name",
  "Int",
  "Float",
  "Char",
  "True",
  "False",
  "StrText",
  "LineEnd",
  "Doc",
  "Unit",
  "Break",
  "Continue",
  "Static",
  "Wildcard",
  "Rest",
  "Error",
];

module.exports = grammar({
  name: "hype_ast",

  // Every blank and line end is part of the format.
  extras: (_) => [],

  rules: {
    // A tree is under its diagnostics after a blank line, and a checker's `.err` has none.
    file: ($) =>
      choice(
        seq(repeat1(choice($.diagnostic, $.remark)), optional(seq("\n", repeat($._line)))),
        repeat($._line),
      ),

    // `path:line:col: error: message`, the source line, and the carets under the place. What is
    // about a file itself is `path: error: message` alone.
    diagnostic: ($) =>
      choice(
        seq(
          field("location", $.location),
          ": ",
          field("severity", $.severity),
          ": ",
          field("message", $.message),
          "\n",
          optional(field("source", $.source)),
          "\n",
          field("carets", $.carets),
          "\n",
        ),
        seq(
          field("location", alias($._file, $.location)),
          ": ",
          field("severity", $.severity),
          ": ",
          field("message", $.message),
          "\n",
        ),
      ),

    // A note with no place.
    remark: ($) => seq(field("severity", $.severity), ": ", field("message", $.message), "\n"),

    location: (_) => /[^:\n]+:[0-9]+:[0-9]+/,

    // A source file's path, so the tree's first line, `File`, is none.
    _file: (_) => /[^:\s][^:\n]*\.hype/,

    severity: (_) => choice("error", "warning", "note"),

    message: (_) => /[^\n]+/,

    source: (_) => /[^\n]+/,

    carets: (_) => / *\^+/,

    _line: ($) => seq(optional(/ +/), choice($.list, $.node), "\n"),

    // `items:`, over the nodes of a list.
    list: ($) => seq(field("name", $.field), ":"),

    node: ($) =>
      seq(
        optional(seq(field("label", $.field), ": ")),
        choice(
          seq(
            field("kind", alias(choice(...LEAF_KINDS), $.kind)),
            optional(seq(" ", field("text", $.text))),
          ),
          // Its name is a text with blanks, to the end of the line.
          seq(
            field("kind", alias("Test", $.kind)),
            " ",
            $.attribute,
            " ",
            $.attribute,
            " ",
            alias($._named, $.attribute),
          ),
          seq(field("kind", $.kind), repeat(seq(" ", $.attribute))),
        ),
      ),

    // A token or a tag of the node. A format is the one value with blanks in it, and is last.
    attribute: ($) =>
      choice(
        seq(field("name", $.field), "=", field("value", $.value)),
        seq(field("name", alias("spec", $.field)), "=", field("value", alias(/[^\n]+/, $.value))),
      ),

    _named: ($) =>
      seq(field("name", alias("name", $.field)), "=", field("value", alias(/[^\n]+/, $.value))),

    field: (_) => /[a-z_]+/,

    kind: (_) => /[A-Z][A-Za-z]*/,

    value: (_) => /[^ \n]+/,

    text: (_) => /[^\n]+/,
  },
});
