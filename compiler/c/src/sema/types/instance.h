#pragma once
#include "base/arena.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"

Generics fresh_arguments(Arena *arena, Generics parameters);
const Argument *argument_for(Generics g, const Parameter *param);
const char *symbol_name(Arena *arena, const Function *f, const Checked *program);
typedef enum { TYPE_DIAGNOSTIC, TYPE_SYMBOL } TypeNaming;
const char *qualified_type(Arena *arena, const Checked *checked, Type type, TypeNaming naming);
const char *instance_name(Arena *arena, const char *name, Generics g);
Type substitute(Arena *arena, Generics g, Type pattern);
void infer(Generics g, Type pattern, Type actual);
void infer_arguments(Generics g, Generics from, Generics to);
bool inferred(Generics g);
bool valid_instance_arguments(Generics g);
bool same_argument(Argument a, Argument b);
bool same_arguments(Generics a, Generics b);
uint64_t arguments_hash(Generics g);
Nested argument_types(Generics g);
Type record_instance(Arena *arena, Record *master, Generics args);
Function *function_instance(Arena *arena, Function *master, Generics args);
Generics substitute_arguments(Arena *arena, Generics g, Generics original);

// Finds the fields of an instance, or lays out a tuple or a declaration with parameters. One that
// is `DERIVING` hangs on itself, which is told.
void fill(Record *record);

// The record of a type with what its fields say. An instance is filled when it is first asked for,
// as what stands behind a pointer may have no end:
//     struct Tree<T> { next: Option<&Tree<(a: T, b: T)>> }
static inline Record *whole_record(Type type) {
    if (!record_if_any(type)) {
        return NULL;
    }
    if ((type.data.record->unfilled && type.data.record->state != LAYING_OUT) ||
        type.data.record->state == DERIVING) {
        fill(type.data.record);
    }
    return type.data.record;
}
static inline const Record *record_of(Type type) {
    (void)named_record(type);
    return whole_record(type);
}

Type success_type(Type result);
Generics trait_arguments(const Bound *bound);
bool wraps(Type type, Lang lang);
