// What the bodies of `hype check --dump hir` and `--dump mir` have alike: the
// types, as `TyName` writes one, and the paths, as `DefPath` and `ItemName` do.

const commas = (rule) => seq(rule, repeat(seq(", ", rule)));

// The rules over `word`, a name, which each grammar spells its own way.
module.exports = (word) => ({
  _type: ($) =>
    choice($._named, alias("()", $.type), $.reference, $.pointer, $.slice, $.record, $.fn_type, $.dyn, $.implementation),

  // `Player`, `Array[u8, 3]`, `S.Item`, an associated type of a parameter, `main.run.{closure#0}`
  // and `main.<Vec2 as Add>.add.{closure#0}`, a closure's own, and `{integer}`.
  _named: ($) =>
    prec.right(
      seq(
        optional($.package),
        $._type_part,
        repeat(seq(".", choice($._type_part, $.impl, alias($._quoted, $.type)))),
      ),
    ),

  _type_part: ($) =>
    prec.right(seq(choice(alias(word($), $.type), alias($._braced, $.type)), optional($.args))),

  // A test's name.
  _quoted: (_) => /"[^"\n]+"/,

  _braced: (_) => /\{[a-z]+(#[0-9]+)?\}/,

  // The arguments of a type and of a call: a type, or a value with no type after it; behind those of
  // a `dyn`'s trait, what it states.
  args: ($) => seq("[", commas(choice($._type, $._plain_value, $.stated_type)), "]"),

  // `Item = i32`
  stated_type: ($) => seq(field("name", alias(word($), $.type)), " = ", field("value", $._type)),

  // `&mut Player`, and `&&u8` for a reference to one.
  reference: ($) => seq("&", optional(seq("mut", " ")), field("pointee", $._type)),

  pointer: ($) => seq("*", optional(seq("mut", " ")), field("pointee", $._type)),

  slice: ($) => seq("[", field("item", $._type), "]"),

  // `(a: i32, b: bool)`, a tuple.
  record: ($) => seq("(", commas($.record_field), ")"),

  record_field: ($) =>
    seq(field("name", alias(word($), $.field)), ": ", field("type", $._type)),

  // The bracket is of the word, as `()` is a type of its own.
  fn_type: ($) =>
    prec.right(
      seq(
        optional(seq(choice("async", "extern"), " ")),
        "fn(",
        optional(commas(choice($._type, $.record_field))),
        ")",
        optional(seq(" -> ", field("result", $._type), optional($._from))),
        optional($._fn_effects),
      ),
    ),

  // A comma goes on to one more effect or ends the type, a parameter's: what follows it tells.
  _fn_effects: ($) => seq(" uses ", commas(field("effect", $.dyn))),

  // `from p0`, `from (inner(p0), p2)`, `from static`: the parameters the result borrows from, by
  // their positions.
  _from: ($) =>
    seq(" from ", choice($._source, seq("(", commas($._source), ")"), $.static)),

  _source: ($) => choice(field("source", alias(word($), $.field)), $.inner),

  inner: ($) => seq("inner(", field("source", alias(word($), $.field)), ")"),

  static: (_) => "static",

  // `dyn Shape + Send + Sync`: what is known of the value behind it stands last.
  dyn: ($) =>
    prec.right(
      seq("dyn", " ", $._trait, optional($.args), repeat(seq(" + ", field("marker", alias(word($), $.type))))),
    ),

  // `Out` or `main.Out`, and `corpus.lib/main.Out` of a dependency.
  _trait: ($) =>
    seq(
      optional($.package),
      repeat(seq(field("module", alias(word($), $.name)), ".")),
      field("trait", alias(word($), $.type)),
    ),

  // `impl Clock`, the type of what a function is given for an effect.
  implementation: ($) => seq("impl", " ", field("effect", alias(word($), $.type))),

  // A package that is a dependency by its folder, a module's names, then the definition's: a
  // function of a type has the type's before it, written as a module's is.
  path: ($) => seq(optional($.package), $._item),

  _item: ($) =>
    seq(
      repeat(
        seq(
          choice(
            field("module", alias(choice(word($), $._quoted), $.name)),
            $.impl,
            $.pointer_owner,
            // `take[i64].{closure#0}`: an instance of a function, before a closure of it.
            seq(field("name", alias(word($), $.name)), $.args),
          ),
          ".",
        ),
      ),
      field("name", choice(alias(word($), $.name), alias($._braced, $.name), alias($._quoted, $.name))),
    ),

  // `<Vec2 as Add[Vec2]>`, before a function of an impl of a trait.
  impl: ($) =>
    seq(
      "<",
      field("type", $._type),
      " as ",
      $._trait,
      optional($.args),
      ">",
    ),

  // `*T` or `*mut T`, before a function of a pointer.
  pointer_owner: ($) => seq("*", optional(seq("mut", " ")), alias(word($), $.type)),

  // `corpus.lib/`: the owner and the package.
  package: (_) => /[A-Za-z0-9_-]+(\.[A-Za-z0-9_-]+)?\//,

  // `Value`'s plain form: a number with no type after it, a character, a quoted text, or the name of a
  // parameter that is a value.
  _plain_value: ($) =>
    choice(alias($._plain_int, $.int), alias($._plain_float, $.float), $.true, $.false, $.char, $.string),

  _plain_int: (_) => /-?[0-9]+/,

  // Rust's `Debug` of the float: an exponent past its range, and the three that are no number.
  _plain_float: (_) => /-?([0-9]+\.[0-9]+(e-?[0-9]+)?|[0-9]+e-?[0-9]+|inf|NaN)/,

  true: (_) => "true",

  false: (_) => "false",

  unit: (_) => "()",

  // A string literal's text, quoted: each character Rust's `escape_debug` escapes as it does,
  // and a `$` before a `{` as `\$`.
  string: (_) => /"([^"\\]|\\.)*"/,

  char: (_) => /'([^'\\]|\\u\{[0-9a-f]+\}|\\.)'/,
});

module.exports.commas = commas;
