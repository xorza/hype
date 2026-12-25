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

[
  (label)
  (block_id)
] @label

(local_id) @variable

(local
  name: (name) @variable)

(type) @type

; The types the language names: every other is a struct's.
((type) @type.builtin
  (#match? @type.builtin "^([iu]([1-9]|[1-5][0-9]|6[0-4])|[iu]size|f16|f32|f64|bool|char|Str|Never|\\(\\))$"))

(op) @operator

(field) @property

(variant) @variant

[
  (int)
  (float)
  (case_value)
] @number

[
  (true)
  (false)
] @boolean

(unit) @constant

(string) @string

(char) @string

[
  "goto"
  "switch"
  "else"
  "call"
  "await"
  "drop"
  "assert"
  (return)
] @keyword.control

[
  "async"
  "extern"
  "move"
  "mut"
  "StorageLive"
  "StorageDead"
  "Deinit"
  "slot"
  " of "
  "fn"
  "const"
  "dyn"
  "impl"
  " uses "
  " from "
  "inner("
  (static)
  "fn("
  " as "
  " to "
] @keyword

[
  " = "
  " -> "
  "&"
  "*"
  " + "
  " - "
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
