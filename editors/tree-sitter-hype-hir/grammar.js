// The bodies `Hir::dump` of `compiler/rust/crates/sema` writes: a function's path, parameters and
// result, what it captures where it is a closure, then its expressions and patterns a line each,
// indented by depth, each with its type.

const rules = require("../dump_rules.js");
const { commas } = rules;

// The words `Hir::dump` writes a text after.
const TEXT_KINDS = [
  "Literal",
  "Comptime",
  "Chosen",
  "Binding",
  "Call",
  "Await",
  "Function",
  "Field",
  "Let",
  "Variant",
  "Convert",
  "Assign",
  "Ref",
  "captures",
];

// A name may be spelled as a kind: a struct `Literal`, a field `Call`. The lexer reads such a word
// as the kind's string wherever that is valid, so each place a name stands takes those strings too.
const word = ($) => choice($._name, ...TEXT_KINDS);

module.exports = grammar({
  name: "hype_hir",

  // Every blank and line end is part of the format.
  extras: (_) => [],

  // `Block: ()` is a kind and its type, `value: Block: ()` a label first: the line end tells.
  conflicts: ($) => [
    [$._fn_effects],
    [$._item],
    [$.label, $.kind],
    [$.label, $.expr],
  ],

  rules: {
    file: ($) => repeat($.function),

    // `main.log(mut level: u8) -> ()`, and `main.show[i32](x: &i32) -> ()`: the body of one
    // instance.
    function: ($) =>
      seq(
        optional(seq("async", " ")),
        field("path", $.path),
        optional($.args),
        "(",
        optional(commas($.param)),
        ")",
        " -> ",
        field("result", $._type),
        "\n",
        optional($.captures),
        repeat($.expr),
      ),

    param: ($) =>
      seq(optional(seq("mut", " ")), field("name", $._binding), ": ", field("type", $._type)),

    // `captures &mut total, name`: what a closure holds, and how.
    captures: ($) => seq(/ +/, "captures", " ", commas($.capture), "\n"),

    capture: ($) =>
      seq(optional(seq("&", optional(seq("mut", " ")))), field("name", $._binding)),

    // `value: Binding n: u32`: a label, where the expression's place does not say what it is to
    // the one it is under, its kind and text, and its type. A pattern is written alike.
    expr: ($) =>
      seq(
        / +/,
        optional(seq(optional($.package), field("label", $.label), ": ")),
        choice(
          seq(field("kind", alias("Literal", $.kind)), " ", field("value", $._value)),
          // `Comptime main.Grid.WIDE[T]`: one of an `impl` block with parameters.
          seq(
            field("kind", alias("Comptime", $.kind)),
            " ",
            field("value", $.path),
            optional($.args),
          ),
          // `Chosen 1`: which branch of a `comptime if` is compiled.
          seq(field("kind", alias("Chosen", $.kind)), " ", field("nth", alias($._plain_int, $.int))),
          seq(
            field("kind", alias("Binding", $.kind)),
            " ",
            // `Binding &x` is a pattern's, of a part behind a reference.
            optional("&"),
            optional(seq("mut", " ")),
            field("binding", $._binding),
          ),
          // `Call Player.heal`: a function of a type is called by the type's name and its own. One that
          // may wait is called by `Await`, and `Function` is the address of one.
          seq(
            field("kind", alias(choice("Call", "Await", "Function"), $.kind)),
            " ",
            optional(seq(choice(field("owner", $.name), $.impl, $.pointer_owner), ".")),
            field("callee", $.name),
            optional($.args),
          ),
          seq(field("kind", alias("Field", $.kind)), " ", field("field", $.name)),
          seq(field("kind", alias("Variant", $.kind)), " ", field("variant", $.name)),
          // `Let` alone has its pattern on the next line.
          seq(
            field("kind", alias("Let", $.kind)),
            optional(seq(" ", optional(seq("mut", " ")), field("declares", $._binding))),
          ),
          // `Convert Exact to u8`.
          seq(
            field("kind", alias("Convert", $.kind)),
            " ",
            field("op", $.op),
            " to ",
            field("to", $._type),
          ),
          seq(field("kind", alias("Assign", $.kind)), optional(seq(" ", field("op", $.op)))),
          seq(field("kind", alias("Ref", $.kind)), optional(seq(" ", "mut"))),
          field("kind", $.kind),
        ),
        ": ",
        field("type", $._type),
        "\n",
      ),

    // `files.Fs`, of an effect that a closure holds: the path of its definition.
    label: ($) => seq(word($), repeat(seq(".", word($)))),

    kind: ($) => $._name,

    name: ($) => word($),

    // `n`, `n#1` for a binding that hides one of its name, and `?` for one a `?` declares.
    _binding: ($) => alias(seq(choice(word($), "?"), optional(token.immediate(/#[0-9]+/))), $.name),

    op: ($) => $._name,

    _value: ($) => choice($._plain_value, $.unit, alias(word($), $.type)),

    ...rules(word),

    _name: (_) => /[A-Za-z_][A-Za-z0-9_]*/,
  },
});
