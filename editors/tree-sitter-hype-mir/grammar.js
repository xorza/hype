// The bodies `Program::dump_mir` of `compiler/rust/crates/sema` writes, as `Mir::dump` writes each: the
// function's path, its locals, then its blocks.

const rules = require("../dump_rules.js");
const { commas } = rules;

const word = ($) => $._name;

module.exports = grammar({
  name: "hype_mir",

  // Every blank and line end is part of the format.
  extras: (_) => [],

  conflicts: ($) => [[$._fn_effects], [$._item], [$._type_part, $._item], [$._type_part, $.pointer_owner]],

  rules: {
    file: ($) => repeat($.function),

    function: ($) =>
      seq(
        field("path", $.path),
        optional($.args),
        "\n",
        repeat($.local),
        repeat1($.block),
      ),

    // `_1: i64 n`: the local, its type, and the name it has in the source, if any.
    local: ($) =>
      seq(
        "    ",
        field("local", $.local_id),
        ": ",
        field("type", $._type),
        optional(seq(" ", field("name", choice($.name, alias("?", $.name))))),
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

    _statement: ($) => choice($.assign, $.storage_live, $.storage_dead, $.deinit),

    assign: ($) => seq(field("place", $.place), " = ", field("value", $._rvalue)),

    // Where a local's storage begins, and where it ends.
    storage_live: ($) => seq("StorageLive", "(", field("local", $.local_id), ")"),

    storage_dead: ($) => seq("StorageDead", "(", field("local", $.local_id), ")"),

    // What the place held is taken apart.
    deinit: ($) => seq("Deinit", "(", field("place", $.place), ")"),

    _terminator: ($) => choice($.goto, $.switch, $.call, $.drop, $.assert, $.return),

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

    case: ($) => seq(field("value", alias($._plain_int, $.case_value)), ": ", field("target", $.block_id), ", "),

    call: ($) =>
      seq(
        field("dest", $.place),
        " = ",
        choice("call", "await"),
        " ",
        choice(
          seq(field("callee", $.path), optional($.args)),
          // The function of a `fn` or a `dyn`, which its table holds.
          seq(optional(seq("slot", " ", alias($._plain_int, $.int), " of ")), $._reached),
        ),
        "(",
        optional(commas($._operand)),
        ")",
        " -> ",
        field("next", $.block_id),
      ),

    // `drop _1.pack -> bb2`: what a place holds ends.
    drop: ($) =>
      seq("drop", " ", field("place", $.place), " -> ", field("next", $.block_id)),

    // `assert(_5, "index out of bounds") -> bb1`: on where it holds, and else a panic.
    assert: ($) =>
      seq(
        "assert",
        "(",
        field("cond", $._operand),
        ", ",
        field("message", $.string),
        ")",
        " -> ",
        field("next", $.block_id),
      ),

    return: (_) => "return",

    _reached: ($) => field("callee", choice($.place, $.move)),

    _rvalue: ($) =>
      choice($._operand, $.operation, $.measure, $.aggregate, $.tuple, $.array, $.ref, $.function_address),

    // `&mut *_1`: a reference to a place, and `&const main.TABLE`, to data of the program.
    ref: ($) =>
      seq("&", choice(seq(optional(seq("mut", " ")), field("place", $.place)), $.const)),

    // `extern fn main.by_age`: the address of a function that is called as C's are.
    function_address: ($) => seq("extern", " ", "fn", " ", field("function", $.path)),

    // A `comptime` binding's data by its path, and a constant's as its type and its bytes, then
    // what each reference in it refers to: `const Array[&Str, 1] "0000…" (0: "red")`. One of an
    // `impl` block with parameters has their arguments: `const main.Grid.WIDE[T]`.
    const: ($) =>
      seq(
        "const",
        " ",
        choice(
          seq($.path, optional($.args)),
          seq($._type, " ", $.string, optional(seq(" (", commas($.link), ")"))),
        ),
      ),

    // `8: const main.K + 4`: where the reference is, and how far into the data it points.
    link: ($) =>
      seq(
        field("at", alias($._plain_int, $.int)),
        ": ",
        field("target", choice($.string, $.const)),
        optional(seq(" + ", field("offset", alias($._plain_int, $.int)))),
      ),

    // `Add(_1, 2_i64)`: an operator, by the name of its variant, over one operand or two. A
    // conversion and a step of a pointer write a word or a sign between: `Exact(_1 to u8)`,
    // `Erase(_3 as dyn Shape)`, `Offset(_2 + 1_usize)`.
    operation: ($) =>
      seq(
        field("op", alias($.name, $.op)),
        "(",
        field("operand", $._operand),
        optional(
          choice(
            seq(choice(", ", " + ", " - "), field("operand", $._operand)),
            seq(choice(" as ", " to "), field("type", $._type)),
          ),
        ),
        ")",
      ),

    // `SizeOf(i64)`, of a type.
    measure: ($) =>
      seq(
        field("op", alias(choice("SizeOf", "AlignOf"), $.op)),
        "(",
        field("type", $._type),
        ")",
      ),

    // `Point(x: 1_i64, y: _2)`, a struct with a value for each field, and `Shape.Rect(w: _1)` or
    // `Shape.Empty`, a variant of an enum.
    aggregate: ($) =>
      seq(
        field("type", alias($.name, $.type)),
        optional($.args),
        choice(
          $._field_values,
          seq(".", field("variant", $.variant), optional($._field_values)),
        ),
      ),

    // `(a: _1, b: 2_i32)`: a tuple is written as its value is, with no name.
    tuple: ($) => seq("(", commas($.field_value), ")"),

    _field_values: ($) => seq("(", optional(commas($.field_value)), ")"),

    array: ($) => seq("[", optional(commas($._operand)), "]"),

    field_value: ($) =>
      seq(
        optional($.package),
        field("field", $.field),
        repeat(seq(".", field("field", $.field))),
        ": ",
        field("value", $._operand),
      ),

    variant: ($) => $._name,

    _operand: ($) => choice($.place, $.move, $._constant),

    move: ($) => seq("move", " ", field("place", $.place)),

    // A local, then the fields and the values of an array it is read through. A `*` reads
    // through the reference the place after it holds, and stands in parentheses with it where a
    // part of that is read: `(*_1).hp`, and `*_1.hp` through the reference the field holds. So
    // does a variant: `(_1 as Circle).r`. What a closure holds for an effect is a field named by the
    // path of its definition: `(*_1).corpus.lib/files.Fs`.
    place: ($) =>
      seq(
        optional("*"),
        $._place_base,
        repeat(choice(seq(".", optional($.package), field("field", $.field)), $.index)),
      ),

    _place_base: ($) =>
      choice(
        field("local", $.local_id),
        seq(
          "(",
          field("base", $.place),
          optional(seq(" as ", field("variant", $.variant))),
          ")",
        ),
      ),

    // `[_3]`, and `[_2.._3]` for a slice.
    index: ($) =>
      seq(
        "[",
        field("start", $.local_id),
        optional(seq("..", field("end", $.local_id))),
        "]",
      ),

    // A parameter that is a value is written as its name.
    _constant: ($) =>
      choice(
        $.int,
        $.float,
        $.true,
        $.false,
        $.unit,
        $.char,
        $.string,
        alias($.name, $.type),
      ),

    // `Value`'s alternate form: the number, then its type.
    int: (_) => /-?[0-9]+_[iu]([0-9]+|size)/,

    // Rust's `Debug` of the float: an exponent past its range, and the three that are no number.
    float: (_) => /-?([0-9]+(\.[0-9]+)?(e-?[0-9]+)?|inf|NaN)_f(32|64)/,

    ...rules(word),

    // Above a name, which may be spelled so.
    local_id: (_) => token(prec(1, /_[0-9]+/)),

    block_id: (_) => /bb[0-9]+/,

    field: ($) => $._name,

    name: ($) => $._name,

    _name: (_) => /[A-Za-z_][A-Za-z0-9_]*/,
  },
});
