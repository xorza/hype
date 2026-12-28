("(" @open
  ")" @close)

("[" @open
  "]" @close)

(_
  "<" @open
  ">" @close)

("{" @open
  "}" @close)

("${" @open
  "}" @close)

(closure
  "|" @open
  "|" @close)

(("\"" @open
  "\"" @close)
  (#set! rainbow.exclude))

(("'" @open
  "'" @close)
  (#set! rainbow.exclude))
