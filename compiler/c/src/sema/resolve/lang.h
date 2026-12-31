#pragma once
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

// How an `impl` block is marked, with the `@lang` that is wrong of one that is not valid by it.
ImplMark impl_mark(const Syntax *s, const Node *block, const Node **wrong);
// Tells of a `@lang` that states nothing.
void malformed_lang(Syntax *s, const Node *attr);
Lang read_lang(Syntax *s, const Node *n);
const char *lang_label(Lang kind);
// The shape of an item, as `shape.h` has it.
const char *lang_shape(Lang kind);
// The item that the library declares by `name`.
Lang lang_named(Text name);
Lang implicit_type(const char *name);
Lang implicit_variant(Text name);
const Item *require_lang(Syntax *s, const LangItems *items, Lang kind, Span span, const char *use);
