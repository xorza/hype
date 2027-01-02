// The grammar of a `.hype` file, as `compiler/hype/syntax` reads one: a rule for each `Node` of
// `node.hype`, under its name in snake_case and with its fields, so a tree here and a tree the
// compiler dumps name the same things. Where the parser calls one function for a type, a pattern
// and an expression, so does this grammar.
//
// It takes more than the compiler does where taking less would cost a level of rules: a pattern
// is any operand, and a line end closes a statement wherever one may end, whatever its last token.

// `Power` of `parser/expression.rs`, loosest first. `TAIL` is below them all: a `return`, a
// `fail`, a closure and a function type take everything to their right that fits.
const POWER = {
  TAIL: -1,
  ASSIGNMENT: 1,
  ELSE: 2,
  RANGE: 3,
  OR: 4,
  AND: 5,
  COMPARISON: 6,
  BIT_OR: 7,
  BIT_XOR: 9,
  BIT_AND: 10,
  SHIFT: 11,
  SUM: 12,
  PRODUCT: 13,
  PREFIX: 14,
  POSTFIX: 15,
};

const BINARY_OPS = [
  ["||", POWER.OR],
  ["&&", POWER.AND],
  ["==", POWER.COMPARISON],
  ["!=", POWER.COMPARISON],
  ["<=", POWER.COMPARISON],
  [">", POWER.COMPARISON],
  [">=", POWER.COMPARISON],
  ["|", POWER.BIT_OR],
  ["^", POWER.BIT_XOR],
  ["&", POWER.BIT_AND],
  ["<<", POWER.SHIFT],
  [">>", POWER.SHIFT],
  ["+", POWER.SUM],
  ["-", POWER.SUM],
  ["*", POWER.PRODUCT],
  ["/", POWER.PRODUCT],
  ["%", POWER.PRODUCT],
];

// Those that a type may have, as a `>` closes a list of types: all else stands in parentheses there.
const TYPE_OPS = BINARY_OPS.filter(([_, power]) => power >= POWER.SUM);

const ASSIGNMENT_OPS = ["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>="];

const DIGITS = /[0-9][0-9_]*/;
const EXPONENT = /[eE][+-]?[0-9][0-9_]*/;
// What follows a number's digits is part of it, so `5u8` is one wrong number.
const NUMBER_REST = /[0-9a-zA-Z_]*/;

// `Parser.comma_list`, between its brackets.
function commaList(rule) {
  return optional(seq(rule, repeat(seq(",", rule)), optional(",")));
}

// `Parser.commas`: one item or more, with no brackets.
function beside(rule) {
  return seq(rule, repeat(seq(",", rule)));
}

// `Parser.brace_list`: items between commas, and blocks that need none after them.
function braceList(name, item, block) {
  const separated = seq(field(name, item), ",");
  const entry =
    block === undefined ? separated : choice(separated, seq(field(name, block), optional(",")));
  return seq("{", repeat(entry), optional(field(name, item)), "}");
}

// `Parser.comma_list` of items beside blocks of more of them, which need no comma after.
function mixedList($, name, item, block) {
  const more = seq(field(name, block), optional($._newline), optional(","));
  return seq(repeat(choice(seq(field(name, item), ","), more)), optional(field(name, item)));
}

// Items or statements, a line each.
function lines($, rule) {
  return seq(rule, repeat(seq($._newline, rule)), optional($._newline));
}

// `Parser.visibility`
function visibility() {
  const level = choice("export", "pub", "local");
  return optional(field("visibility", level));
}

// Those that a value parameter may be told from a type parameter by.
const LANGUAGE_TYPES = [
  "bool",
  "char",
  "Never",
  "Str",
  "f16",
  "f32",
  "f64",
  "isize",
  "usize",
  ...Array.from({ length: 64 }, (_, i) => [`i${i + 1}`, `u${i + 1}`]).flat(),
];

function comptimeCheck($) {
  return seq("comptime", field("name", $.wildcard), "=", field("value", $._expression));
}

function comptimeBinding($) {
  return seq(
    "comptime",
    field("name", $.name),
    optional(seq(":", field("ty", $._type))),
    "=",
    field("value", $._expression),
  );
}

function infix(operand, op, power) {
  return prec.left(power, seq(field("lhs", operand), field("op", op), field("rhs", operand)));
}

function prefix(operand) {
  return prec(
    POWER.PREFIX,
    seq(
      field("op", choice("-", "!", "*", seq("*", "mut"), "&", seq("&", "mut"))),
      field("operand", operand),
    ),
  );
}

module.exports = grammar({
  name: "hype",

  // `src/scanner.c`: the line end that closes a statement. Then the tokens of a block, a
  // text of several lines, and every other line end, as a block ends by how far in the line
  // stands that opens it. Then a `<` that opens a list of types, one that is "less than", a `{` before
  // the effects of a call, and the letters of a name that is put together: a word that a `${` touches, which
  // may be a keyword by itself, and what touches a `}`. A token of the grammar for the last has the parser
  // half as large again.
  externals: ($) => [
    $._newline,
    $._block_start,
    $._block_text,
    $._block_line,
    $._block_escape,
    $._block_subst,
    $._block_end,
    $._line_break,
    $._types_open,
    $._less,
    $._effects_open,
    $._name_start,
    $._name_rest,
  ],

  extras: ($) => [/[ \t\r]/, $._line_break, $.comment],

  word: ($) => $._word,

  rules: {
    // The items of a `.hype` file, or the one value of a `.hon`: the compiler tells them apart by the ending, which no
    // grammar is given.
    file: ($) =>
      choice(
        seq(
          repeat(field("docs", alias($.module_doc, $.doc))),
          optional(seq(field("when", $.when), "module", optional($._newline))),
          optional(lines($, field("items", $._item))),
        ),
        seq(field("value", $._operand), optional($._newline)),
      ),

    doc: (_) => /\/\/\/([^\/\r\n][^\r\n]*)?/,

    module_doc: (_) => /\/\/![^\r\n]*/,

    _docs: ($) => repeat1(field("docs", $.doc)),

    // What stands above an item, a field or a variant. A rule of its own, as each optional part
    // of a rule doubles the parser's table.
    _above: ($) => choice($._docs, $._attributes, seq($._docs, $._attributes)),

    _item: ($) =>
      choice(
        $.fn,
        $.test,
        $.struct,
        $.enum,
        $.trait,
        $.effect,
        $.effect_set,
        $.impl,
        $.assoc_type,
        $.extern_let,
        $.use,
        $.let,
        alias($._item_comptime_let, $.comptime_let),
        alias($._item_comptime_check, $.comptime_check),
      ),

    _attributes: ($) =>
      repeat1(
        seq(
          choice(field("attributes", $.attribute), field("when", $.when)),
          optional($._newline),
        ),
      ),

    attribute: ($) => seq("@", field("value", $._postfix)),

    // `when` and `module` are no keywords: names wherever none of these starts.
    when: ($) => seq("@", "when", "(", field("condition", $._expression), ")"),

    fn: ($) => seq(optional($._above), $._fn_start, field("name", $.name), $._fn_rest),

    // Of a loop in a block of items, by whose words its name may be put together.
    _looped_fn: ($) =>
      seq(
        optional($._above),
        $._fn_start,
        choice(field("name", $.name), field("made_name", $.made_name)),
        $._fn_rest,
      ),

    _fn_rest: ($) =>
      seq(
        optional($._generics),
        optional($._effects),
        $._params,
        optional(seq("->", field("ret", $._type), optional($._from))),
        optional(field("body", $.block)),
      ),

    // `test` and `bench` are no keywords: each is a name wherever no item starts.
    test: ($) =>
      seq(
        optional($._above),
        choice("test", "bench"),
        '"',
        field("name", $.str_text),
        '"',
        $._test_head,
        field("body", $.block),
      ),

    _test_head: ($) =>
      seq(
        optional($._newline),
        optional(field("asyncness", "async")),
        "fn",
        optional($._effects),
        $._params,
      ),

    // Rules of their own, as `_above` is one.
    _fn_start: ($) =>
      seq(
        visibility(),
        optional(field("stage", choice("comptime", "gpu"))),
        optional(field("asyncness", "async")),
        optional(field("safety", "unsafe")),
        optional(seq(field("linkage", "extern"), optional($._library))),
        "fn",
      ),

    _library: ($) => seq('"', field("library", $.str_text), '"'),

    // A variable of a library.
    extern_let: ($) =>
      seq(
        optional($._above),
        $._extern_let_start,
        field("name", $.name),
        ":",
        field("ty", $._type),
      ),

    _extern_let_start: ($) =>
      seq(
        visibility(),
        optional(field("safety", "unsafe")),
        "extern",
        optional($._library),
        field("mutability", choice("let", "mut")),
      ),

    _params: ($) =>
      seq(
        "(",
        optional(
          choice(
            seq(
              field("params", $.param),
              repeat(seq(",", field("params", $.param))),
              optional(seq(",", $._variadic)),
              optional(","),
            ),
            seq($._variadic, optional(",")),
          ),
        ),
        ")",
      ),

    // More arguments after the last parameter, of an external function.
    _variadic: ($) => field("variadic", alias("...", $.ellipsis)),

    param: ($) =>
      seq(
        optional(field("mutability", "mut")),
        field("name", $.name),
        ":",
        field("ty", $._type),
      ),

    // Above an array, and its names above names: after `impl`, a `[` opens generics and never a
    // slice (`Parser.implementation`).
    _generics: ($) =>
      prec(1, seq(alias($._types_open, "<"), commaList($._generic_param), ">")),

    _generic_param: ($) => field("generics", choice($.type_param, $.value_param)),

    type_param: ($) =>
      prec(
        1,
        seq(
          repeat(field("attributes", $.attribute)),
          field("name", $.name),
          optional(seq(":", field("bound", $._type))),
          optional(seq("=", field("default", $._type))),
        ),
      ),

    // Above a type parameter: what no trait is spelled as, a type of the language or a reference, is that of a value.
    value_param: ($) =>
      prec(
        2,
        seq(
          field("name", $.name),
          ":",
          field("ty", choice(alias($._language_type, $.name), alias($._type_unary, $.unary))),
        ),
      ),

    _language_type: (_) => choice(...LANGUAGE_TYPES),

    // `from` is a word after the type of a result alone.
    _from: ($) =>
      seq(
        "from",
        choice(
          field("from", $._from_name),
          seq(
            "(",
            field("from", $._from_name),
            repeat1(seq(",", field("from", $._from_name))),
            optional(","),
            ")",
          ),
        ),
      ),

    // `inner` is a name where no parenthesis follows it.
    _from_name: ($) => choice($.name, alias("inner", $.name), $.inner, $.static),

    static: (_) => "static",

    inner: ($) => prec(1, seq("inner", "(", field("param", $.name), ")")),

    // Above a block, which a type after `impl` may start with.
    _effects: ($) =>
      prec(1, seq("{", beside(field("effects", $.used_effect)), optional(","), "}")),

    used_effect: ($) =>
      prec(1, seq(optional(field("form", "dyn")), field("effect", $._postfix))),

    struct: ($) =>
      seq(
        optional($._above),
        visibility(),
        "struct",
        field("name", $.name),
        optional($._generics),
        braceList("members", $.field_decl, alias($._member_comptime, $.comptime)),
      ),

    field_decl: ($) =>
      seq(
        optional($._above),
        visibility(),
        field("name", choice($.name, $.made_name)),
        ":",
        field("ty", $._type),
        optional(seq("=", field("default", $._expression))),
      ),

    // Above a block: a `comptime` that starts a member holds members, and is no field's name.
    members: ($) =>
      prec(1, braceList("members", $.field_decl, alias($._member_comptime, $.comptime))),

    _member_comptime: ($) =>
      seq(
        "comptime",
        field("inner", choice(alias($._member_if, $.if), alias($._member_for, $.for))),
      ),

    _member_if: ($) =>
      seq(
        "if",
        field("condition", $._operand),
        field("then", $.members),
        optional(seq("else", field("otherwise", choice(alias($._member_if, $.if), $.members)))),
      ),

    _member_for: ($) =>
      seq(
        "for",
        field("pattern", $._operand),
        "in",
        field("iterable", $._operand),
        field("body", $.members),
      ),

    enum: ($) =>
      seq(
        optional($._above),
        visibility(),
        "enum",
        field("name", $.name),
        optional($._generics),
        braceList("variants", $.variant),
      ),

    variant: ($) =>
      seq(
        optional($._above),
        field("name", $.name),
        optional(
          seq(
            "(",
            mixedList($, "fields", $.field_decl, alias($._member_comptime, $.comptime)),
            ")",
          ),
        ),
      ),

    trait: ($) =>
      seq(
        optional($._above),
        visibility(),
        optional(field("safety", "unsafe")),
        "trait",
        field("name", $.name),
        optional($._generics),
        optional(seq(":", field("bounds", $._type))),
        $._item_body,
      ),

    effect: ($) =>
      seq(
        optional($._above),
        visibility(),
        "effect",
        field("name", $.name),
        $._item_body,
      ),

    effect_set: ($) =>
      seq(
        optional($._above),
        visibility(),
        "effect",
        field("name", $.name),
        "=",
        $._effects,
      ),

    impl: ($) =>
      seq(
        optional($._above),
        optional(field("safety", "unsafe")),
        "impl",
        optional($._generics),
        optional($._effects),
        choice(
          seq(field("implemented", $._type), "for", field("ty", $._type)),
          field("ty", $._type),
        ),
        $._item_body,
      ),

    // `type` is no keyword: a name wherever no item starts.
    assoc_type: ($) =>
      seq(
        optional($._above),
        "type",
        field("name", $.name),
        optional(seq(":", field("bounds", $._type))),
        optional(seq("=", field("ty", $._type))),
      ),

    _item_body: ($) =>
      seq(
        "{",
        optional(lines($, field("items", choice($._item, alias($._item_comptime, $.comptime))))),
        "}",
      ),

    _item_comptime: ($) =>
      seq("comptime", field("inner", choice(alias($._item_if, $.if), alias($._item_for, $.for)))),

    // Above a block: a `comptime` that starts an item holds items, and is no value.
    items: ($) =>
      prec(
        1,
        seq(
          "{",
          optional(
            lines(
              $,
              field(
                "items",
                choice(alias($._looped_fn, $.fn), alias($._item_comptime, $.comptime)),
              ),
            ),
          ),
          "}",
        ),
      ),

    _item_if: ($) =>
      seq(
        "if",
        field("condition", $._operand),
        field("then", $.items),
        optional(seq("else", field("otherwise", choice(alias($._item_if, $.if), $.items)))),
      ),

    _item_for: ($) =>
      seq(
        "for",
        field("pattern", $._operand),
        "in",
        field("iterable", $._operand),
        field("body", $.items),
      ),

    // `Parser.use_path`
    use: ($) =>
      seq("use", field("path", $._use_path), optional(seq(".", braceList("names", $.name)))),

    _use_path: ($) => choice($.name, alias($._use_field, $.field)),

    _use_field: ($) => seq(field("base", $._use_path), ".", field("name", $.name)),

    _statement: ($) => choice($.let, $.comptime_let, $.comptime_check, $.defer, $._expression),

    // Above an expression that starts with `mut name`, and above an assignment to what holds
    // values, which is none: a statement that does is a binding.
    let: ($) =>
      prec(
        1,
        seq(
          field("pattern", choice($._worded, $.mut_bind, $._split)),
          optional(seq(":", field("ty", $._type))),
          "=",
          field("value", $._expression),
        ),
      ),

    // A pattern after the word of each name in it, `mut` before a name alone being a `mut_bind`.
    _worded: ($) => choice(seq("let", $._operand), seq("mut", $._split)),

    _split: ($) => prec(1, choice($.tuple, $.call, $.binary)),

    comptime_let: ($) => comptimeBinding($),

    // It names nothing.
    comptime_check: ($) => comptimeCheck($),

    _item_comptime_check: ($) => seq(optional($._above), comptimeCheck($)),

    _item_comptime_let: ($) =>
      seq(optional($._above), visibility(), comptimeBinding($)),

    defer: ($) => seq("defer", field("value", $._expression)),

    // `Parser.expression`: every operator.
    _expression: ($) => choice($._handled, alias($._assignment, $.binary)),

    // What a `return` and a `fail` take: all but an assignment.
    _handled: ($) => choice($._operand, $.else, $.catch),

    // `Parser.head`: no assignment, no `else` and no `catch`.
    _operand: ($) => choice($.binary, $.range, $.is, $._prefixed),

    // `Parser.ty`: no operator that binds as loosely as a shift.
    _type: ($) => choice(alias($._type_binary, $.binary), $._type_prefixed),

    _type_prefixed: ($) => choice(alias($._type_unary, $.unary), $.dyn, $._postfix),

    _type_unary: ($) => prefix($._type_prefixed),

    // The result of a function type, whose marks are the function's: a `dyn` with its own stands in parentheses.
    _type_given: ($) =>
      choice(alias($._type_given_unary, $.unary), alias($._type_given_dyn, $.dyn), $._postfix),

    _type_given_unary: ($) => prefix($._type_given),

    _type_given_dyn: ($) => prec(POWER.PREFIX, seq("dyn", field("ty", $._type_given))),

    _type_binary: ($) => choice(...TYPE_OPS.map(([op, power]) => infix($._type, op, power))),

    _prefixed: ($) => choice($.unary, $.dyn, $._postfix, $.closure, $.return, $.fail),

    _postfix: ($) => choice($._primary, $.call, $.index, $.generic, $.field, $.made_field, $.await, $.try),

    _primary: ($) =>
      choice(
        $.name,
        $.variant_name,
        $.wildcard,
        $.int,
        $.float,
        $.char,
        $.true,
        $.false,
        $.str,
        $.unit,
        $.paren,
        $.tuple,
        $.array,
        $.block,
        $.unsafe,
        $.if,
        $.match,
        $.while,
        $.loop,
        $.for,
        $.comptime,
        $.with,
        $.break,
        $.continue,
        $.fn_type,
        $.extern_fn_type,
        $.mut_bind,
      ),

    _assignment: ($) =>
      prec.right(
        POWER.ASSIGNMENT,
        seq(
          field("lhs", $._handled),
          field("op", choice(...ASSIGNMENT_OPS)),
          field("rhs", $._expression),
        ),
      ),

    else: ($) =>
      prec.right(
        POWER.ELSE,
        seq(field("value", $._handled), "else", field("otherwise", $._handled)),
      ),

    catch: ($) =>
      prec.right(
        POWER.ELSE,
        seq(
          field("value", $._handled),
          "catch",
          choice(field("name", $.name), "_"),
          field("handler", $.block),
        ),
      ),

    binary: ($) =>
      choice(
        ...BINARY_OPS.map(([op, power]) => infix($._operand, op, power)),
        infix($._operand, alias($._less, "<"), POWER.COMPARISON),
      ),

    range: ($) =>
      prec.left(
        POWER.RANGE,
        seq(field("start", $._operand), choice("..", "..="), field("end", $._operand)),
      ),

    // `Parser.index_argument`: an end of a range in the brackets of an index may be left out.
    _index_argument: ($) => choice($._expression, alias($._open_range, $.range)),

    // An associated type that a trait is written with, `Item = i32` of `dyn Iterator<Item = i32>`.
    stated_type: ($) => prec(1, seq(field("name", $.name), "=", field("value", $._type))),

    _open_range: ($) =>
      choice(
        prec.left(POWER.RANGE, seq(choice("..", "..="), field("end", $._operand))),
        prec.left(POWER.RANGE, seq(field("start", $._operand), "..")),
      ),

    is: ($) =>
      prec.left(
        POWER.COMPARISON,
        seq(field("value", $._operand), "is", field("pattern", $._operand)),
      ),

    // Where the lexer has one `&&`, the grammar reads two `&`: no rule takes `&&` at the start
    // of an operand.
    unary: ($) => prefix($._prefixed),

    // Right: a `+` after it is its own and no sum (`Parser.marks`).
    dyn: ($) => prec.right(POWER.PREFIX, seq("dyn", field("ty", $._type_prefixed), optional($._marks))),

    // Above the type it ends, and right, so each `+` after the first goes on with the marks.
    _marks: ($) =>
      prec.right(POWER.POSTFIX, seq("+", field("marks", $.name), optional($._marks))),

    call: ($) =>
      prec(
        POWER.POSTFIX,
        seq(
          field("callee", $._postfix),
          optional(
            seq(
              alias($._effects_open, "{"),
              beside(field("effects", $.used_effect)),
              optional(","),
              "}",
            ),
          ),
          "(",
          mixedList($, "args", $._argument, alias($._field_comptime, $.comptime)),
          ")",
        ),
      ),

    index: ($) =>
      prec(
        POWER.POSTFIX,
        seq(field("base", $._postfix), "[", field("index", $._index_argument), "]"),
      ),

    generic: ($) =>
      prec(
        POWER.POSTFIX,
        seq(
          field("base", choice($.name, $.field, $.made_field)),
          alias($._types_open, "<"),
          commaList(field("args", choice($._type, $.stated_type))),
          ">",
        ),
      ),

    field: ($) =>
      prec(
        POWER.POSTFIX,
        seq(field("base", $._postfix), ".", field("name", choice($.name, alias(choice("move", "drop"), $.name)))),
      ),

    made_field: ($) =>
      prec(POWER.POSTFIX, seq(field("base", $._postfix), ".", field("name", $.made_name))),

    // Letters and `${ }` with nothing between them.
    made_name: ($) =>
      seq(
        choice(
          seq(field("pieces", alias($._name_start, $.name_text)), $._name_piece),
          seq("${", field("pieces", $._expression), "}"),
        ),
        repeat(choice($._name_piece, field("pieces", alias($._name_rest, $.name_text)))),
      ),

    _name_piece: ($) => seq(token.immediate("${"), field("pieces", $._expression), "}"),

    await: ($) =>
      prec(POWER.POSTFIX, seq(field("value", $._postfix), ".", "await", "(", ")")),

    try: ($) => prec(POWER.POSTFIX, seq(field("value", $._postfix), "?")),

    _argument: ($) => choice($.labeled, $.rest, $._worded, $._expression),

    // `x:` alone is short for `x: x`, whose value the compiler's tree has at the same token.
    // `mut x:` is short for `x: mut x`.
    labeled: ($) =>
      choice(
        seq(
          field("name", $.name),
          ":",
          optional(field("value", choice($._worded, $._expression))),
        ),
        seq(choice("let", "mut"), field("name", $.name), ":"),
      ),

    rest: (_) => "..",

    // Above a block: a `comptime` that starts an argument holds fields, and is no value.
    fields: ($) =>
      prec(1, braceList("fields", $.field_value, alias($._field_comptime, $.comptime))),

    field_value: ($) =>
      seq(field("name", choice($.name, $.made_name)), ":", optional(field("value", $._expression))),

    _field_comptime: ($) =>
      prec(
        1,
        seq(
          "comptime",
          field("inner", choice(alias($._field_if, $.if), alias($._field_for, $.for))),
        ),
      ),

    _field_if: ($) =>
      seq(
        "if",
        field("condition", $._operand),
        field("then", $.fields),
        optional(seq("else", field("otherwise", choice(alias($._field_if, $.if), $.fields)))),
      ),

    _field_for: ($) =>
      seq(
        "for",
        field("pattern", $._operand),
        "in",
        field("iterable", $._operand),
        field("body", $.fields),
      ),

    unit: (_) => seq("(", ")"),

    paren: ($) => seq("(", field("inner", $._expression), optional(","), ")"),

    // More than one field, or one with a name.
    tuple: ($) =>
      seq(
        "(",
        choice(
          seq(
            field("fields", choice($.labeled, $.rest)),
            repeat(seq(",", field("fields", $._argument))),
          ),
          seq(field("fields", choice($._worded, $._expression)), repeat1(seq(",", field("fields", $._argument)))),
        ),
        optional(","),
        ")",
      ),

    array: ($) => seq("[", commaList(field("items", $._expression)), "]"),

    block: ($) => seq("{", optional(lines($, field("statements", $._statement))), "}"),

    unsafe: ($) => seq("unsafe", field("body", $.block)),

    // Right: an `else` after the block is this `if`'s, not the operator's.
    if: ($) =>
      prec.right(
        seq(
          "if",
          field("condition", $._operand),
          field("then", $.block),
          optional(seq("else", field("otherwise", choice($.if, $.block)))),
        ),
      ),

    match: ($) =>
      seq(
        "match",
        beside(field("scrutinees", $._operand)),
        braceList("arms", $.arm, alias($._arm_comptime, $.comptime)),
      ),

    // Above a block: a `comptime` that starts an arm holds arms, and is no pattern.
    arms: ($) => prec(1, braceList("arms", $.arm, alias($._arm_comptime, $.comptime))),

    _arm_comptime: ($) =>
      prec(
        1,
        seq("comptime", field("inner", choice(alias($._arm_if, $.if), alias($._arm_for, $.for)))),
      ),

    _arm_if: ($) =>
      seq(
        "if",
        field("condition", $._operand),
        field("then", $.arms),
        optional(seq("else", field("otherwise", choice(alias($._arm_if, $.if), $.arms)))),
      ),

    _arm_for: ($) =>
      seq(
        "for",
        field("pattern", $._operand),
        "in",
        field("iterable", $._operand),
        field("body", $.arms),
      ),

    arm: ($) =>
      seq(
        beside(field("patterns", $._operand)),
        optional(seq("if", field("guard", $._operand))),
        "=>",
        field("value", $._expression),
      ),

    while: ($) => seq("while", field("condition", $._operand), field("body", $.block)),

    loop: ($) => seq("loop", field("body", $.block)),

    for: ($) =>
      seq(
        "for",
        field("pattern", $._operand),
        "in",
        field("iterable", $._operand),
        field("body", $.block),
      ),

    comptime: ($) => seq("comptime", field("inner", choice($.if, $.for, $.match))),

    with: ($) =>
      seq(
        "with",
        field("effect", $._type),
        "=",
        field("value", $._operand),
        field("body", $.block),
      ),

    closure: ($) =>
      prec.right(
        POWER.TAIL,
        seq(
          optional(field("asyncness", "async")),
          optional(field("capture", "move")),
          $._closure_params,
          choice(
            field("body", $._expression),
            seq("->", field("ret", $._type), field("body", $.block)),
          ),
        ),
      ),

    // Left: a `|` after the last comma closes the list, and opens no closure in a pattern.
    _closure_params: ($) =>
      prec.left(choice("||", seq("|", commaList(field("params", $.closure_param)), "|"))),

    closure_param: ($) =>
      seq(field("pattern", $._postfix), optional(seq(":", field("ty", $._type)))),

    return: ($) => prec.right(POWER.TAIL, seq("return", optional(field("value", $._handled)))),

    break: (_) => "break",

    continue: (_) => "continue",

    fail: ($) => prec.right(POWER.TAIL, seq("fail", field("value", $._handled))),

    // A `param` in it is one that `from` names, with no `mut`.
    fn_type: ($) =>
      prec.right(
        POWER.TAIL,
        seq(
          $._fn_type_head,
          optional($._fn_type_result),
          optional($._marks),
        ),
      ),

    // Rules of their own, as `_above` is one.
    _fn_type_head: ($) =>
      seq(optional(field("asyncness", "async")), "fn", optional($._effects), $._fn_type_params),

    _fn_type_params: ($) =>
      seq("(", commaList(field("params", choice($._type, $.param))), ")"),

    _fn_type_result: ($) =>
      prec.right(POWER.TAIL, seq("->", field("ret", $._type_given), optional($._from))),

    extern_fn_type: ($) =>
      prec.right(
        POWER.TAIL,
        seq(
          "extern",
          "fn",
          $._extern_fn_type_params,
          optional(seq("->", field("ret", $._type_given))),
        ),
      ),

    _extern_fn_type_params: ($) => seq("(", commaList(field("params", $._type)), ")"),

    // Below a name that is an operand: `&mut a` is one operator on `a`.
    mut_bind: ($) => prec(-1, seq("mut", field("name", $.name))),

    // Its text closes on its line. A run of it is above a comment, so `"//"` is a string.
    str: ($) =>
      choice(
        seq('"', repeat(field("pieces", choice($.str_text, $.subst))), '"'),
        seq(
          alias($._block_start, '"'),
          repeat(
            field(
              "pieces",
              choice(
                alias($._block_str_text, $.str_text),
                alias($._block_line, $.line_end),
                alias($._block_subst_whole, $.subst),
              ),
            ),
          ),
          alias($._block_end, '"'),
        ),
      ),

    // A `$` is text where no `{` follows it: there the longer `${` is taken.
    str_text: ($) =>
      prec.right(
        repeat1(
          choice(token.immediate(prec(1, /[^"\\$\n\r]+/)), token.immediate("$"), $.escape),
        ),
      ),

    _block_str_text: ($) =>
      prec.right(repeat1(choice($._block_text, alias($._block_escape, $.escape)))),

    subst: ($) =>
      seq(
        token.immediate("${"),
        field("value", $._expression),
        optional(field("spec", $.fmt_spec)),
        "}",
      ),

    _block_subst_whole: ($) =>
      seq(
        alias($._block_subst, "${"),
        field("value", $._expression),
        optional(field("spec", $.fmt_spec)),
        "}",
      ),

    fmt_spec: (_) => /:[^}"\n\r]*/,

    char: ($) =>
      seq(
        "'",
        choice(token.immediate(prec(1, /[^\\'\n\r]/)), $.escape),
        token.immediate("'"),
      ),

    escape: (_) => token.immediate(/\\([nrt0\\"'$]|x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]{1,6}\})/),

    int: (_) => token(seq(/[0-9]/, NUMBER_REST)),

    // Above an integer, which takes the same text where an exponent follows the digits.
    float: (_) =>
      token(
        prec(
          1,
          choice(
            seq(DIGITS, ".", DIGITS, optional(EXPONENT), NUMBER_REST),
            seq(DIGITS, EXPONENT, NUMBER_REST),
          ),
        ),
      ),

    true: (_) => "true",

    false: (_) => "false",

    // `.Circle` in a pattern.
    variant_name: ($) => seq(".", field("name", $.name)),

    wildcard: (_) => "_",

    // Those are names too where the lexer looks for what each starts. `local (` is no word and a name.
    name: ($) => choice($._word, "test", "bench", "gpu", prec(1, "local")),

    _word: (_) => /[a-zA-Z_][a-zA-Z0-9_]*/,

    // Three slashes alone and `//!` are documentation, four a comment.
    comment: (_) => token(choice(/\/\/([^\/!\n][^\n]*)?/, /\/\/\/\/[^\n]*/)),
  },
});
