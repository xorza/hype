// The bodies `Program::dump_mir` of `crates/hype_sema` writes, as `Mir::dump` writes each: the
// function's path, its locals, then its blocks.

module.exports = grammar({
  name: "hype_mir",

  // Every blank and line end is part of the format.
  extras: (_) => [],

  rules: {
    file: ($) => repeat($.function),

    function: ($) =>
      seq(field("path", $.path), "\n", repeat($.local), repeat1($.block)),

    // `_1: i64 n`: the local, its type, and the name it has in the source, if any.
    local: ($) =>
      seq(
        "    ",
        field("local", $.local_id),
        ": ",
        field("type", $._type),
        optional(seq(" ", field("name", $.name))),
        "\n",
      ),

    // The label takes its colon, so `bb0:` is a block and a function named `bb0` stays a path.
    block: ($) =>
      seq(
        field("label", $.label),
        "\n",
        repeat(seq("    ", $._statement, "\n")),
        "    ",
        field("terminator", $._terminator),
        "\n",
      ),

    label: (_) => /bb[0-9]+:/,

    _statement: ($) => choice($.assign, $.storage_live, $.storage_dead),

    assign: ($) => seq(field("place", $.place), " = ", field("value", $._rvalue)),

    // Where a local's storage begins, and where it ends.
    storage_live: ($) => seq("StorageLive", "(", field("local", $.local_id), ")"),

    storage_dead: ($) => seq("StorageDead", "(", field("local", $.local_id), ")"),

    _terminator: ($) => choice($.goto, $.switch, $.call, $.drop, $.return),

    goto: ($) => seq("goto", " ", field("target", $.block_id)),

    switch: ($) =>
      seq(
        "switch",
        " ",
        field("value", $._operand),
        " ",
        "[",
        repeat($.case),
        "else",
        ": ",
        field("otherwise", $.block_id),
        "]",
      ),

    case: ($) => seq(field("value", $.case_value), ": ", field("target", $.block_id), ", "),

    call: ($) =>
      seq(
        field("dest", $.place),
        " = ",
        "call",
        " ",
        field("callee", $.path),
        "(",
        optional(seq($._operand, repeat(seq(", ", $._operand)))),
        ")",
        " -> ",
        field("next", $.block_id),
      ),

    // `drop _1.pack -> bb2`: what a place holds ends.
    drop: ($) =>
      seq("drop", " ", field("place", $.place), " -> ", field("next", $.block_id)),

    return: (_) => "return",

    _rvalue: ($) => choice($._operand, $.operation, $.aggregate, $.ref),

    // `&mut *_1`: a reference to a place.
    ref: ($) => seq("&", optional(seq("mut", " ")), field("place", $.place)),

    // `Add(_1, 2_i64)`: an operator, by the name of its variant, over one operand or two.
    operation: ($) =>
      seq(
        field("op", alias($.name, $.op)),
        "(",
        field("operand", $._operand),
        optional(seq(", ", field("operand", $._operand))),
        ")",
      ),

    // `Point(x: 1_i64, y: _2)`: a struct, a value for each field.
    aggregate: ($) =>
      seq(
        field("type", alias($.name, $.type)),
        "(",
        optional(seq($.field_value, repeat(seq(", ", $.field_value)))),
        ")",
      ),

    field_value: ($) => seq(field("field", $.field), ": ", field("value", $._operand)),

    _operand: ($) => choice($.place, $.move, $._constant),

    move: ($) => seq("move", " ", field("place", $.place)),

    // A local, then the fields it is read through. A `*` reads through the reference the place
    // after it holds, and stands in parentheses with it where a field of that is read:
    // `(*_1).hp`, and `*_1.hp` through the reference the field holds.
    place: ($) =>
      seq(optional("*"), $._place_base, repeat(seq(".", field("field", $.field)))),

    _place_base: ($) => choice(field("local", $.local_id), seq("(", field("base", $.place), ")")),

    _constant: ($) => choice($.int, $.float, $.true, $.false, $.unit, $.string),

    // `Value`'s alternate form: the number, then its type.
    int: (_) => /-?[0-9]+_[iu]([0-9]+|size)/,

    // Rust's `Debug` of the float: an exponent past its range, and the three that are no number.
    float: (_) => /-?([0-9]+(\.[0-9]+)?(e-?[0-9]+)?|inf|NaN)_f(32|64)/,

    true: (_) => "true",

    false: (_) => "false",

    unit: (_) => "()",

    // A string literal's text, quoted: each character Rust's `escape_debug` escapes as it does,
    // and a `$` before a `{` as `\$`.
    string: (_) => /"([^"\\]|\\.)*"/,

    // A module's names, then the definition's.
    // A function of a type has the type's name before it, written as a module's is.
    path: ($) => seq(repeat(seq(field("module", $.name), ".")), field("name", $.name)),

    _type: ($) => choice(alias($.name, $.type), alias("()", $.type), $.reference),

    // `&mut Player`, and `&&u8` for a reference to one.
    reference: ($) => seq("&", optional(seq("mut", " ")), field("pointee", $._type)),

    local_id: (_) => /_[0-9]+/,

    block_id: (_) => /bb[0-9]+/,

    case_value: (_) => /[0-9]+/,

    field: (_) => /[A-Za-z_][A-Za-z0-9_]*/,

    name: (_) => /[A-Za-z_][A-Za-z0-9_]*/,
  },
});
