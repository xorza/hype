; A later pattern wins over an earlier one, so the general ones come first.

(kind) @type

((kind) @variable.special
  (#eq? @variable.special "Error"))

(field) @property

(attribute
  name: (field) @attribute)

(value) @constant

(text) @variable

; A node with no field prints its one token: colored as that token is in its source.
((node
  kind: (kind) @_kind
  text: (text) @number)
  (#any-of? @_kind "Int" "Float"))

((node
  kind: (kind) @_kind
  text: (text) @string)
  (#any-of? @_kind "StrText" "Char"))

((node
  kind: (kind) @_kind
  text: (text) @boolean)
  (#any-of? @_kind "True" "False"))

((node
  kind: (kind) @_kind
  text: (text) @keyword.control)
  (#any-of? @_kind "Break" "Continue"))

((node
  kind: (kind) @_kind
  text: (text) @keyword)
  (#eq? @_kind "Static"))

[
  ":"
  ": "
] @punctuation.delimiter

"=" @operator

(location) @link_uri

(severity) @keyword

(carets) @keyword
