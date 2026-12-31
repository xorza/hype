#include "type_pair.h"
#include "associated.h"
#include "base/arena.h"
#include "instance.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "type.h"
#include <string.h>

typedef struct {
    Type first, second;
} Differing;

static bool differ(Differing *of, Type first, Type second) {
    if (same_type(first, second)) {
        return false;
    }
    *of = (Differing){.first = first, .second = second};
    return true;
}
static bool argument_apart(Differing *of, Generics first, Generics second) {
    if (first.count != second.count) {
        return false;
    }
    for (size_t i = 0; i < first.count; ++i) {
        if (first.params[i]->node != second.params[i]->node) {
            return false;
        }
        if (first.params[i]->node->kind != N_VALUE_PARAM &&
            differ(of, first.args[i].type, second.args[i].type)) {
            return true;
        }
    }
    return false;
}
static const Node *closure_node(const Record *record) {
    return record->closure ? record->closure->node : NULL;
}
// Goes on to the first parts of two types of one form that differ. False where the types themselves
// do, and no part.
static bool part_apart(Differing *of) {
    const Type first = of->first, second = of->second;
    if (first.kind != second.kind) {
        return false;
    }
    if (element_if_any(first)) {
        return differ(of, *element_of(first), *element_of(second));
    }
    if (has_signature(first)) {
        const Function *a = signature_of(first), *b = signature_of(second);
        for (size_t i = 0; a->arity == b->arity && i < a->arity; ++i) {
            if (differ(of, a->params[i].type, b->params[i].type)) {
                return true;
            }
        }
        return a->arity == b->arity && differ(of, a->result, b->result);
    }
    if (first.kind == DYN_TYPE) {
        const Bound *a = object_bound(first), *b = object_bound(second);
        return a->trait == b->trait && argument_apart(of, trait_arguments(a), trait_arguments(b));
    }
    if (first.kind == TYPE_PARAM) {
        const Parameter *a = type_parameter(first), *b = type_parameter(second);
        return a->projection && b->projection && !strcmp(projection_name(a), projection_name(b)) &&
               argument_apart(of, projection_goal(a)->args, projection_goal(b)->args);
    }
    if (!record_if_any(first) || !record_if_any(second)) {
        return false;
    }
    const Record *a = named_record(first), *b = named_record(second);
    if (first.kind == TUPLE_TYPE) {
        for (size_t i = 0; a->count == b->count && i < a->count; ++i) {
            if (differ(of, a->members[i].type, b->members[i].type)) {
                return true;
            }
        }
        return false;
    }
    return a->item == b->item && closure_node(a) == closure_node(b) &&
           argument_apart(of, a->generics, b->generics);
}

static TypePair paths(Arena *arena, const Checked *checked, Differing of) {
    return (TypePair){
        .first =
            combine(arena, "`", qualified_type(arena, checked, of.first, TYPE_DIAGNOSTIC), "`"),
        .second =
            combine(arena, "`", qualified_type(arena, checked, of.second, TYPE_DIAGNOSTIC), "`")};
}
// The names of two types, with the modules of what they name where the last names are the same.
// False where the types read the same so too.
static bool told_apart(Arena *arena, const Checked *checked, Differing of, TypePair *out) {
    *out =
        (TypePair){.first = type_phrase(arena, of.first), .second = type_phrase(arena, of.second)};
    if (strcmp(out->first, out->second) != 0) {
        return true;
    }
    *out = paths(arena, checked, of);
    return strcmp(out->first, out->second) != 0;
}

TypePair type_pair(Arena *arena, const Checked *checked, Type first, Type second) {
    const Differing whole = {.first = first, .second = second};
    TypePair pair = {0};
    if (told_apart(arena, checked, whole, &pair)) {
        return pair;
    }
    // A part that both leave out differs, or what is not written of a `fn`: whose the regions of
    // its result and of its parameters are.
    Differing inner = whole;
    while (part_apart(&inner)) {
    }
    const char *note =
        "both read the same, and are of different `fn`s: a reference that a `fn` type writes is of "
        "each call alone, and one that a type parameter stands for is the same at every call";
    TypePair part = {0};
    if (told_apart(arena, checked, inner, &part)) {
        const char *start = combine(arena, part.second, " stands where ", part.first);
        note = combine(arena, start, " is asked for", "");
    }
    pair = paths(arena, checked, whole);
    pair.note = note;
    return pair;
}
Problem with_pair_note(Arena *arena, Problem problem, const TypePair *pair) {
    return pair->note ? with_note(arena, problem, (Note){.text = pair->note}) : problem;
}
