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

(package) @module

(param
  name: (name) @variable.parameter)

(capture
  name: (name) @variable)

(record_field
  name: (field) @property)

(type) @type

; The types the language names: every other is a struct's.
((type) @type.builtin
  (#match? @type.builtin "^([iu]([1-9]|[1-5][0-9]|6[0-4])|[iu]size|f16|f32|f64|bool|char|Str|Never|\\(\\)|\\{(integer|float|error)\\})$"))

(label) @property

(kind) @keyword

; The variants of `BinOp`, `UnOp` and `LogicOp`, as `Hir::dump` writes them.
((kind) @operator
  (#any-of? @operator
    "Mul" "Div" "Rem" "Add" "Sub" "Shl" "Shr" "BitAnd" "BitXor" "BitOr"
    "Eq" "Ne" "Lt" "Le" "Gt" "Ge" "AddWrapping" "SubWrapping" "MulWrapping" "Neg" "Not"
    "CountOnes" "LeadingZeros" "TrailingZeros" "Sqrt" "Floor" "Ceil" "Trunc"
    "And" "Or"))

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

(expr
  variant: (name) @variant)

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

(char) @string

[
  "async"
  "extern"
  "mut"
  "dyn"
  "impl"
  " uses "
  " from "
  "inner("
  (static)
  "fn("
  "captures"
  " as "
  " to "
] @keyword

[
  " -> "
  "&"
  "*"
] @operator

[
  "("
  ")"
  "["
  "]"
  "<"
  ">"
] @punctuation.bracket

[
  ", "
  ": "
  "."
] @punctuation.delimiter
