; A later pattern wins over an earlier one, so the general ones come first.

(path
  module: (name) @module)

; A function of a type is under the type's name, written as a module's is: a capital tells
; them apart, as the language's own queries tell a type from a name.
((path
  module: (name) @type)
  (#match? @type "^[A-Z]"))

(path
  name: (name) @function)

(param
  name: (name) @variable.parameter)

(type) @type

; The types the language names: every other is a struct's.
((type) @type.builtin
  (#match? @type.builtin "^([iu]([1-9]|[1-5][0-9]|6[0-4])|[iu]size|f32|f64|bool|Str|Never|\\(\\)|\\{[a-z]+\\})$"))

(label) @property

(kind) @keyword

; The variants of `BinOp`, `UnOp` and `LogicOp`, as `Hir::dump` writes them.
((kind) @operator
  (#any-of? @operator
    "Mul" "Div" "Rem" "Add" "Sub" "Shl" "Shr" "BitAnd" "BitXor" "BitOr"
    "Eq" "Ne" "Lt" "Le" "Gt" "Ge" "Neg" "Not" "And" "Or"))

(op) @operator

(expr
  binding: (name) @variable)

(expr
  declares: (name) @variable)

(expr
  owner: (name) @type)

(expr
  callee: (name) @function)

(expr
  field: (name) @property)

[
  (int)
  (float)
] @number

[
  (true)
  (false)
] @boolean

(unit) @constant

(string) @string

"mut" @keyword

[
  " -> "
  "&"
] @operator

[
  "("
  ")"
] @punctuation.bracket

[
  ", "
  ": "
  "."
] @punctuation.delimiter
