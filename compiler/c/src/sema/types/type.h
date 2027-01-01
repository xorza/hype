#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include <stdlib.h>

Type primitive(const char *name);
const char *type_phrase(Arena *arena, Type type);
bool depends_on_arguments(Type type);
bool abstract_arguments(Generics args);
bool reference(Type type);
// Whether `a` and `b` are of two structs or enums, whatever the arguments of each are.
bool differing_records(Type a, Type b);
static inline Type without_reference(Type type) {
    return reference(type) ? *element_of(type) : type;
}
bool pointer(Type type);
Type slice_of(Arena *arena, Type element);
Type array_of(Arena *arena, Type element, Argument length);
Type reference_to(Arena *arena, TypeKind kind, Type target);
bool copyable(Type type);
bool needs_drop(Type type);
bool has_destructor(Type type);
bool unbound_number(Type type);
bool integer(Type type);
bool numeric(Type type);
// Whether the name of `type` is left out where it is a part of another.
bool unsaid(Type type);
const char *nested_type_name(Type type);
// Writes `type` as the result of a type of a function, by which one of a function stands in
// parentheses, and an object with marks.
void write_result(Buffer *out, Type type);
bool same_type(Type a, Type b);
// One for all types that `same_type` holds equal.
uint64_t type_hash(Type type);
// How many types `type` is written with, those that the closures in it captured among them: more
// than `TYPE_NODES_MAX` where they are more.
size_t written_types(Type type);
// The types that one is made of: what a reference, a pointer or a sequence is of, the fields of a
// tuple and of a closure, the arguments of a struct, an enum and a `dyn`, and what a function gives
// before what it takes.
size_t part_count(Type type);
Type type_part(Type type, size_t nth);
// The parameter by which the value of the `nth` part is known, of an argument that is a value, or
// the length of an array of it, or NULL.
const Parameter *part_value(Type type, size_t nth);
// Whether the same references of two signatures of one shape are given, and the same are of each
// call alone.
bool same_given(const Function *a, const Function *b);
bool same_signature(const Function *a, const Function *b);
Type tag_type(const Record *record);
const Variant *variant_named(const Record *record, const char *name);
const Member *variant_field(const Record *record, const Variant *variant, const char *name);
const Member *member_of(Type type, const char *name);
// The field `name` of a struct, among those that are read so far.
const Member *struct_field(const Record *record, const char *name);
Type tuple_type(Arena *arena, Member *members, size_t count);
