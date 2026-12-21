; A later pattern wins over an earlier one, so the general ones come first.

(path
  module: (name) @module)

(path
  name: (name) @function)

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
  (#match? @type.builtin "^([iu]([1-9]|[1-5][0-9]|6[0-4])|[iu]size|f32|f64|bool|Never|\\(\\))$"))

(op) @operator

(field) @property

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

[
  "goto"
  "switch"
  "else"
  "call"
  (return)
] @keyword.control

"move" @keyword

[
  " = "
  " -> "
] @operator

[
  "("
  ")"
  "["
  "]"
] @punctuation.bracket

[
  ", "
  ": "
  "."
] @punctuation.delimiter
