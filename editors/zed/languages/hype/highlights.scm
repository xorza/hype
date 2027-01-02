; A later pattern wins over an earlier one, so the general ones come first.

(name) @variable

(field
  name: (name) @property)

(labeled
  name: (name) @property)

(field_decl
  name: (name) @property)

(name_text) @property

(call
  callee: (name) @function)

(call
  callee: (field
    name: (name) @function.method))

(call
  callee: (made_field
    name: (made_name
      (name_text) @function.method)))

; A type is written as an expression, so its name is told from a value's by its spelling alone.
((name) @type
  (#match? @type "^[A-Z]"))

((name) @constant
  (#match? @constant "^[A-Z][A-Z0-9_]+$"))

; What a file sees with no `use` (DESIGN.md, "Modules").
((name) @type.builtin
  (#match? @type.builtin "^([iu]([1-9]|[1-5][0-9]|6[0-4])|[iu]size|f16|f32|f64|bool|char)$"))

((name) @type.builtin
  (#any-of? @type.builtin "Str" "Fmt" "Never" "Array" "Option" "Result"))

((name) @variant
  (#any-of? @variant "Some" "None" "Ok" "Err"))

(fn
  name: (name) @function.definition)

(fn
  made_name: (made_name
    (name_text) @function.definition))

(param
  name: (name) @variable.parameter)

(closure_param
  pattern: (name) @variable.parameter)

((name) @variable.special
  (#eq? @variable.special "self"))

(wildcard) @variable.special
(catch "_" @variable.special)

(struct
  name: (name) @type)

(enum
  name: (name) @type)

(variant
  name: (name) @variant)

(variant_name
  name: (name) @variant)

(trait
  name: (name) @type.interface)

(effect
  name: (name) @type.interface)

(effect_set
  name: (name) @type.interface)

(assoc_type
  name: (name) @type)

(impl
  implemented: [
    (name) @type.interface
    (generic
      base: (name) @type.interface)
  ])

(type_param
  name: (name) @type)

(value_param
  name: (name) @constant)

(comptime_let
  name: (name) @constant)

(attribute
  "@" @attribute)

(attribute
  value: (name) @attribute)

(attribute
  value: (generic
    base: (name) @attribute))

(when
  ["@" "when"] @attribute)

(attribute
  value: (call
    callee: (name) @attribute))

(attribute
  value: (call
    callee: (generic
      base: (name) @attribute)))

[
  (int)
  (float)
] @number

[
  (true)
  (false)
] @boolean

(char) @string

(str) @string

(escape) @string.escape

(fmt_spec) @string.special

(comment) @comment

(doc) @comment.doc

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

[
  "."
  ","
  ":"
] @punctuation.delimiter

; After the brackets, which match the braces of a substitution too.
(subst
  "${" @punctuation.special
  "}" @punctuation.special) @embedded

[
  "="
  "+="
  "-="
  "*="
  "/="
  "%="
  "&="
  "|="
  "^="
  "<<="
  ">>="
  ".."
  "..="
  "||"
  "&&"
  "=="
  "!="
  "<"
  "<="
  ">"
  ">="
  "|"
  "^"
  "&"
  "<<"
  ">>"
  "+"
  "-"
  "*"
  "/"
  "%"
  "!"
  "?"
  "->"
  "=>"
  (ellipsis)
] @operator

(_
  "<" @punctuation.bracket
  ">" @punctuation.bracket)

(closure
  [
    "|"
    "||"
  ] @punctuation.bracket)

[
  "async"
  "comptime"
  "defer"
  "dyn"
  "effect"
  "enum"
  "export"
  "extern"
  "fn"
  "from"
  "impl"
  "inner"
  "let"
  "module"
  "move"
  "mut"
  "pub"
  (static)
  "struct"
  "trait"
  "type"
  "unsafe"
  "use"
  "with"
] @keyword

; Elsewhere it is a name.
(test
  ["test" "bench"] @keyword)

(_
  visibility: "local" @keyword)

(fn
  stage: "gpu" @keyword)

[
  "await"
  "catch"
  "else"
  "fail"
  "for"
  "if"
  "in"
  "is"
  "loop"
  "match"
  "return"
  "while"
  (break)
  (continue)
] @keyword.control
