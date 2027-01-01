#include "shape.h"
#include "base/arena.h"
#include "checker.h"
#include "lang.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/parser.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static Text word(const char **at) {
    const char *start = *at;
    while (!strchr(" <({", **at)) {
        ++*at;
    }
    const Text found = {.data = start, .length = (size_t)(*at - start)};
    *at += **at == ' ';
    return found;
}
ShapeHead shape_head(const char *text) {
    Text first = word(&text);
    bool on_gpu = false;
    while (equals(first, "unsafe") || equals(first, "async") || equals(first, "gpu")) {
        on_gpu = on_gpu || equals(first, "gpu");
        first = word(&text);
    }
    const NodeKind kind = equals(first, "fn")       ? N_FN
                          : equals(first, "struct") ? N_STRUCT
                          : equals(first, "enum")   ? N_ENUM
                                                    : N_TRAIT;
    assert(kind != N_TRAIT || equals(first, "trait"));
    return (ShapeHead){.kind = kind, .on_gpu = on_gpu, .name = word(&text)};
}
ItemShape read_shape(Arena *arena, const char *text) {
    Syntax *syntax = NEW(arena, Syntax, 1);
    const Text whole = {.data = text, .length = strlen(text)};
    *syntax = (Syntax){.arena = arena, .file = source_make(arena, "a shape", whole)};
    const Node *file = parse(syntax, MODULE);
    assert(!syntax->problems.error_count);
    return (ItemShape){.syntax = syntax, .item = required(file, R_ITEMS)};
}
void write_shape(Buffer *out, const ItemShape *shape, Span span) {
    write_string(out, copy_text(out->arena, span_text(shape->syntax, span)));
}

// The place of the parameter `name` among those that a type may name, or `SIZE_MAX`, with the
// node that declares it, of one of the item's own.
static size_t named_parameter(const Within *within, Text name, const Node **declared) {
    size_t i = within->first;
    for (const Node *p = child(within->shape.item, R_GENERICS); p; p = p->next, ++i) {
        if (same_text(spelling(within->shape.syntax, token_of(p, R_NAME)), name)) {
            *declared = p;
            return i;
        }
    }
    return !within->owner.name ? SIZE_MAX
           : equals(name, "T") ? 0
           : equals(name, "N") ? 1
                               : SIZE_MAX;
}
static bool is_parameter(const Parameter *p, size_t index) {
    return p && !p->projection && p->index == index;
}
static bool is_self(const Within *within, Type type) {
    return within->owner.name ? same_type(within->owner, type)
                              : type.kind == TYPE_PARAM && is_parameter(type_parameter(type), 0);
}
static bool name_fits(const Within *within, const Node *form, Type type) {
    const Text name = spelling(within->shape.syntax, form->first);
    if (equals(name, "Self")) {
        return is_self(within, type);
    }
    const Node *declared = NULL;
    const size_t index = named_parameter(within, name, &declared);
    if (index != SIZE_MAX) {
        return type.kind == TYPE_PARAM && is_parameter(type_parameter(type), index) &&
               (!declared || !child(declared, R_ATTRIBUTES) || unsized(type));
    }
    if (equals(name, "Never")) {
        return type.kind == NEVER;
    }
    if (equals(name, "Str")) {
        return type.kind == STR_TYPE;
    }
    const Type built_in = primitive(token_text(within->shape.syntax, form->first));
    if (built_in.kind != UNKNOWN) {
        return same_type(type, built_in);
    }
    const Lang item = lang_named(name);
    if (item != LI_NONE) {
        return is_lang(type, item) && !named_record(type)->generics.count;
    }
    const Record *record = type.kind == STRUCT_TYPE ? named_record(type) : NULL;
    if (!record || !record->item || record->generics.count) {
        return false;
    }
    return equals(name, "S") || equals(name, "Cases") || equals(name, "Bench") ||
           equals(name, record->item->name);
}
// Whether `type` is a struct `Vec4` of four `f32`, with or without a parameter for their type.
static bool is_vec4(Type type) {
    const Record *record = type.kind == STRUCT_TYPE ? named_record(type) : NULL;
    if (!record || !record->item || strcmp(record->item->name, "Vec4") != 0) {
        return false;
    }
    const Record *declared = record->item->value.record;
    if (declared->invalid_fields || declared->count != 4) {
        return false;
    }
    for (size_t i = 0; i < 4; ++i) {
        Type part = declared->members[i].type;
        if (part.kind == TYPE_PARAM) {
            part = record->generics.args[type_parameter(part)->index].type;
        }
        if (!same_type(part, primitive("f32"))) {
            return false;
        }
    }
    return true;
}
// `Array<T, N>`, and `Option<T>` and other items of the library with arguments.
static bool generic_fits(const Within *within, const Node *form, Type type) {
    const Text name = spelling(within->shape.syntax, form->first);
    const Node *arg = required(form, R_ARGS);
    if (equals(name, "Array")) {
        const Node *length = arg->next, *declared = NULL;
        if (type.kind != ARRAY_TYPE || !type_fits(within, arg, *element_of(type))) {
            return false;
        }
        if (length->kind == N_INT) {
            return !parameter_if_any(type) &&
                   array_length(type) ==
                       strtoul(token_text(within->shape.syntax, length->first), NULL, 10);
        }
        return is_parameter(
            parameter_if_any(type),
            named_parameter(within, spelling(within->shape.syntax, length->first), &declared));
    }
    if (equals(name, "Vec4")) {
        return is_vec4(type);
    }
    if (!is_lang(type, lang_named(name)) || named_record(type)->generics.count != node_count(arg)) {
        return false;
    }
    for (size_t i = 0; arg; arg = arg->next, ++i) {
        if (!type_fits(within, arg, named_record(type)->generics.args[i].type)) {
            return false;
        }
    }
    return true;
}
static bool pointer_fits(const Within *within, const Node *form, Type type) {
    const Tag op = tag_of(form, R_OP);
    const TypeKind kind = op == V_REF               ? SHARED_REF
                          : op == V_REF_MUT         ? MUT_REF
                          : op == V_DEREF_MUT       ? MUT_PTR
                          : within->of_each_pointer ? within->owner.kind
                                                    : RAW_PTR;
    return type.kind == kind && type_fits(within, required(form, R_OPERAND), *element_of(type));
}
static bool signature_fits(const Within *within, const Node *form, const Function *f) {
    const Node *param = child(form, R_PARAMS);
    if (f->waits != (tag_of(form, R_ASYNCNESS) == V_ASYNC) ||
        written_arity(f) != node_count(param)) {
        return false;
    }
    for (size_t i = 0; param; param = param->next, ++i) {
        if (!type_fits(within, param->kind == N_PARAM ? required(param, R_TY) : param,
                       f->params[i].type)) {
            return false;
        }
    }
    return type_fits(within, child(form, R_RET), f->result);
}
bool type_fits(const Within *within, const Node *form, Type type) {
    if (type.kind == UNKNOWN) {
        return false;
    }
    if (!form || form->kind == N_UNIT) {
        return type.kind == UNIT;
    }
    switch (form->kind) {
    case N_NAME:
        return name_fits(within, form, type);
    case N_GENERIC:
        return generic_fits(within, form, type);
    case N_UNARY:
        return pointer_fits(within, form, type);
    case N_FIELD: {
        const Parameter *p = type.kind == TYPE_PARAM ? type_parameter(type) : NULL;
        return p && p->projection && is_self(within, projection_owner(p)) &&
               equals(spelling(within->shape.syntax, token_of(form, R_NAME)), projection_name(p));
    }
    case N_ARRAY:
        return type.kind == SLICE_TYPE &&
               type_fits(within, required(form, R_ITEMS), *element_of(type));
    case N_DYN:
        return type.kind == DYN_TYPE && !trait_arguments(object_bound(type)).count &&
               object_bound(type)->trait->lang ==
                   lang_named(spelling(within->shape.syntax, required(form, R_TY)->first));
    case N_FN_TYPE:
        return type.kind == FUNCTION_TYPE && signature_fits(within, form, signature_of(type));
    default:
        abort();
    }
}
bool parameters_fit(const Within *within, const Node *form, Generics declared, size_t first) {
    size_t i = first;
    for (; form && i < declared.count; form = form->next, ++i) {
        if (form->kind != declared.params[i]->node->kind ||
            (form->kind == N_VALUE_PARAM &&
             !type_fits(within, required(form, R_TY), declared.params[i]->value_type))) {
            return false;
        }
    }
    return !form && i == declared.count;
}
bool function_fits(const Within *within, const Node *form, const Function *f) {
    const Node *first = child(form, R_PARAMS);
    const bool receiver =
        first && equals(spelling(within->shape.syntax, token_of(first, R_NAME)), "self");
    return has_receiver(f) == receiver && tag_of(f->node, R_SAFETY) == tag_of(form, R_SAFETY) &&
           tag_of(f->node, R_STAGE) == tag_of(form, R_STAGE) &&
           parameters_fit(within, child(form, R_GENERICS), f->generics, f->impl_count) &&
           signature_fits(within, form, f);
}
