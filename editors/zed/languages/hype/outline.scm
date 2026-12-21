(attribute) @annotation

(fn
  "pub"? @context
  "async"? @context
  "unsafe"? @context
  "extern"? @context
  "fn" @context
  name: (name) @name) @item

(struct
  "pub"? @context
  "struct" @context
  name: (name) @name) @item

(field_decl
  "pub"? @context
  name: (_) @name) @item

(enum
  "pub"? @context
  "enum" @context
  name: (name) @name) @item

(variant
  name: (name) @name) @item

(trait
  "pub"? @context
  "trait" @context
  name: (name) @name) @item

(effect
  "pub"? @context
  "effect" @context
  name: (name) @name) @item

(impl
  "unsafe"? @context
  "impl" @context
  implemented: (_)? @name
  "for"? @context
  ty: (_) @name) @item

(comptime_let
  "pub"? @context
  "comptime" @context
  name: (name) @name) @item
