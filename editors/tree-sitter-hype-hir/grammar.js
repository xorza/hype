// The bodies `Hir::dump` of `crates/hype_sema` writes: a function's path, parameters and
// result, then its expressions a line each, indented by depth, each with its type.

// The kinds `Hir::dump` writes a text after.
const TEXT_KINDS = ["Literal", "Binding", "Call", "Field", "Let", "Assign", "Ref"];

// A name may be spelled as a kind: a struct `Literal`, a field `Call`. The lexer reads such a word
// as the kind's string wherever that is valid, so each place a name stands takes those strings too.
const word = ($) => choice($._name, ...TEXT_KINDS);

module.exports = grammar({
  name: "hype_hir",

  // Every blank and line end is part of the format.
  extras: (_) => [],

  // `Block: ()` is a kind and its type, `value: Block: ()` a label first: the line end tells.
  conflicts: ($) => [
    [$.label, $.kind],
    [$.label, $.expr],
  ],

  rules: {
    file: ($) => repeat($.function),

    // `main.log(mut level: u8) -> ()`.
    function: ($) =>
      seq(
        field("path", $.path),
        "(",
        optional(seq($.param, repeat(seq(", ", $.param)))),
        ")",
        " -> ",
        field("result", $._type),
        "\n",
        repeat($.expr),
      ),

    param: ($) =>
      seq(
        optional(seq("mut", " ")),
        field("name", alias(word($), $.name)),
        ": ",
        field("type", $._type),
      ),

    // `value: Binding n: u32`: a label, where the expression's place does not say what it is to
    // the one it is under, its kind and text, and its type.
    expr: ($) =>
      seq(
        / +/,
        optional(seq(field("label", $.label), ": ")),
        choice(
          seq(field("kind", alias("Literal", $.kind)), " ", field("value", $._value)),
          seq(field("kind", alias("Binding", $.kind)), " ", field("binding", $._binding)),
          // `Call Player.heal`: a function of a type is called by the type's name and its own.
          seq(
            field("kind", alias("Call", $.kind)),
            " ",
            optional(seq(field("owner", $.name), ".")),
            field("callee", $.name),
          ),
          seq(field("kind", alias("Field", $.kind)), " ", field("field", $.name)),
          seq(
            field("kind", alias("Let", $.kind)),
            " ",
            optional(seq("mut", " ")),
            field("declares", $._binding),
          ),
          seq(field("kind", alias("Assign", $.kind)), optional(seq(" ", field("op", $.op)))),
          seq(field("kind", alias("Ref", $.kind)), optional(seq(" ", "mut"))),
          field("kind", $.kind),
        ),
        ": ",
        field("type", $._type),
        "\n",
      ),

    label: ($) => word($),

    kind: ($) => $._name,

    name: ($) => word($),

    // `n`, and `n#1` for a binding that hides one of its name.
    _binding: ($) => alias(seq(word($), optional(token.immediate(/#[0-9]+/))), $.name),

    op: ($) => $._name,

    _type: ($) => choice($.type, $.reference),

    type: ($) => choice(word($), "()", /\{[a-z]+\}/),

    // `&mut Player`, and `&&u8` for a reference to one.
    reference: ($) => seq("&", optional(seq("mut", " ")), field("pointee", $._type)),

    // `Value`'s plain form: a number with no type after it, or a quoted text.
    _value: ($) => choice($.int, $.float, $.true, $.false, $.unit, $.string),

    int: (_) => /-?[0-9]+/,

    // Rust's `Debug` of the float: an exponent past its range, and the three that are no number.
    float: (_) => /-?([0-9]+\.[0-9]+(e-?[0-9]+)?|[0-9]+e-?[0-9]+|inf|NaN)/,

    true: (_) => "true",

    false: (_) => "false",

    unit: (_) => "()",

    // A string literal's text, quoted: each character Rust's `escape_debug` escapes as it does,
    // and a `$` before a `{` as `\$`.
    string: (_) => /"([^"\\]|\\.)*"/,

    // A module's names, then the definition's: a function of a type has the type's before it,
    // written as a module's is.
    path: ($) =>
      seq(
        repeat(seq(field("module", alias(word($), $.name)), ".")),
        field("name", alias(word($), $.name)),
      ),

    _name: (_) => /[A-Za-z_][A-Za-z0-9_]*/,
  },
});
