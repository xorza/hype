(attribute) @annotation

(when) @annotation

(fn
  ["export" "pub"]? @context
  ["comptime" "gpu"]? @context
  "async"? @context
  "unsafe"? @context
  "extern"? @context
  "fn" @context
  [
    name: (name)
    made_name: (_)
  ] @name) @item

(test
  ["test" "bench"] @context
  name: (str_text) @name) @item

(struct
  ["export" "pub"]? @context
  "struct" @context
  name: (name) @name) @item

(field_decl
  ["export" "pub"]? @context
  name: (_) @name) @item

(enum
  ["export" "pub"]? @context
  "enum" @context
  name: (name) @name) @item

(variant
  name: (name) @name) @item

(trait
  ["export" "pub"]? @context
  "trait" @context
  name: (name) @name) @item

(assoc_type
  "type" @context
  name: (name) @name) @item

(effect
  ["export" "pub"]? @context
  "effect" @context
  name: (name) @name) @item

(effect_set
  ["export" "pub"]? @context
  "effect" @context
  name: (name) @name) @item

(impl
  "unsafe"? @context
  "impl" @context
  implemented: (_)? @name
  "for"? @context
  ty: (_) @name) @item

(extern_let
  ["export" "pub"]? @context
  "extern" @context
  mutability: _ @context
  name: (name) @name) @item

(comptime_let
  ["export" "pub"]? @context
  "comptime" @context
  name: (name) @name) @item
