#include "type.h"
#include "callable.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static const Type unknown = {.name = "?"};
Type primitive(const char *name) {
    if (!strcmp(name, "Str")) {
        return (Type){.kind = STR_TYPE, .name = "Str"};
    }
    if (!strcmp(name, "char")) {
        return (Type){.kind = CHARACTER, .bits = 32, .name = "char"};
    }
    if (!strcmp(name, "f32")) {
        return (Type){.kind = FLOAT, .bits = 32, .name = name};
    }
    if (!strcmp(name, "f64")) {
        return (Type){.kind = FLOAT, .bits = 64, .name = name};
    }
    if (!strcmp(name, "bool")) {
        return (Type){.kind = BOOLEAN, .bits = 1, .name = "bool"};
    }
    if (!strcmp(name, "Never")) {
        return (Type){.kind = NEVER, .bits = 0, .name = "Never"};
    }
    if (name[0] != 'u' && name[0] != 'i') {
        return unknown;
    }
    const TypeKind kind = name[0] == 'u' ? UNSIGNED : SIGNED;
    if (!strcmp(name + 1, "size")) {
        return (Type){.kind = kind, .bits = 64, .name = name};
    }
    if (name[1] < '1' || name[1] > '9') {
        return unknown;
    }
    unsigned bits = 0;
    for (size_t i = 1; name[i]; i++) {
        if (name[i] < '0' || name[i] > '9') {
            return unknown;
        }
        bits = bits * 10 + (unsigned)(name[i] - '0');
        if (bits > 64) {
            return unknown;
        }
    }
    return (Type){.kind = kind, .bits = bits, .name = name};
}
bool reference(Type type) {
    return type.kind == SHARED_REF || type.kind == MUT_REF;
}
bool pointer(Type type) {
    return type.kind == RAW_PTR || type.kind == MUT_PTR;
}
bool holds_reference(Type type) {
    while (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE || pointer(type)) {
        type = *type.element;
    }
    return reference(type) || type.kind == FUNCTION_TYPE || type.kind == DYN_TYPE ||
           (type.record && type.record->holds_ref);
}
static const Type *inner_type(Arena *arena, Type type) {
    Type *p = NEW(arena, Type, 1);
    *p = type;
    return p;
}
Type slice_of(Arena *arena, Type element) {
    if (element.kind == UNKNOWN) {
        return unknown;
    }
    return (Type){.kind = SLICE_TYPE,
                  .element = inner_type(arena, element),
                  .variable = element.variable,
                  .nested = element.nested + 1,
                  .name = combine(arena, "[", element.name, "]")};
}
Type array_of(Arena *arena, Type element, Argument length) {
    if (element.kind == UNKNOWN) {
        return unknown;
    }
    Buffer name = {.arena = arena};
    write_string(&name, "Array[");
    write_string(&name, element.kind == UNBOUND_INT     ? "{integer}"
                        : element.kind == UNBOUND_FLOAT ? "{float}"
                                                        : element.name);
    write_string(&name, ", ");
    if (length.symbol) {
        write_string(&name, length.symbol->name);
    } else {
        decimal(&name, (size_t)length.bits);
    }
    write_string(&name, "]");
    repeat(&name, 0, 1);
    return (Type){.kind = ARRAY_TYPE,
                  .element = inner_type(arena, element),
                  .variable = (length.symbol && length.symbol->inferred) ? length.symbol->inferred
                                                                         : element.variable,
                  .nested = element.nested + 1,
                  .count = (size_t)length.bits,
                  .parameter = length.symbol,
                  .name = name.data};
}
Type reference_to(Arena *arena, TypeKind kind, Type target) {
    assert(kind == SHARED_REF || kind == MUT_REF || kind == RAW_PTR || kind == MUT_PTR);
    const char *prefix = kind == SHARED_REF ? "&"
                         : kind == MUT_REF  ? "&mut "
                         : kind == RAW_PTR  ? "*"
                                            : "*mut ";
    if (target.kind == UNKNOWN) {
        return target;
    }
    return (Type){.kind = kind,
                  .bits = 64,
                  .element = inner_type(arena, target),
                  .variable = target.variable,
                  .nested = target.nested + 1,
                  .name = combine(arena, prefix, target.name, "")};
}
bool copyable(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *type.element;
    }
    if (type.kind == TYPE_PARAM) {
        return type.parameter->copyable;
    }
    if (type.kind == STRUCT_TYPE || type.kind == ENUM_TYPE) {
        return record_copy(type);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < type.record->count; ++i) {
            if (!copyable(type.record->members[i].type)) {
                return false;
            }
        }
    }
    return !unsized(type) && type.kind != MUT_REF;
}
bool has_destructor(Type type) {
    return type.record && type.record->item && type.record->item->value.record->has_destructor;
}
bool may_destroy(Type type) {
    while (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        type = *type.element;
    }
    if (type.record && type.record->layout.size == SIZE_MAX) {
        return false;
    }
    if (type.kind == FUNCTION_TYPE || type.kind == DYN_TYPE || type.kind == TYPE_PARAM ||
        has_destructor(type)) {
        return true;
    }
    if (type.record && type.record->state == COMPLETE) {
        for (size_t i = 0; i < type.record->count; i++) {
            if (may_destroy(type.record->members[i].type)) {
                return true;
            }
        }
    }
    return false;
}
bool must_close(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *type.element;
    }
    if (type.kind == TYPE_PARAM) {
        return type.parameter->must_close;
    }
    return type.record && (type.record->must_close || type.record->holds_open);
}
bool needs_drop(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *type.element;
    }
    if (type.kind == TUPLE_TYPE || (type.record && type.record->closure)) {
        assert(type.record);
        return type.record->needs_drop;
    }
    return type.kind == FUNCTION_TYPE || type.kind == TYPE_PARAM || type.kind == STRUCT_TYPE ||
           type.kind == ENUM_TYPE;
}
bool unbound_number(Type type) {
    return type.kind == UNBOUND_INT || type.kind == UNBOUND_FLOAT;
}
bool same_type(Type a, Type b) {
    while (a.kind == b.kind && a.element && b.element) {
        if (a.kind == ARRAY_TYPE && (a.count != b.count || a.parameter != b.parameter)) {
            return false;
        }
        a = *a.element;
        b = *b.element;
    }
    if (a.kind != b.kind || a.nested != b.nested || a.threads != b.threads) {
        return false;
    }
    if (a.kind == INFER_TYPE || unbound_number(a)) {
        return a.variable == b.variable;
    }
    if (a.kind == FUNCTION_TYPE) {
        return same_signature(a.signature, b.signature);
    }
    if (a.kind == DYN_TYPE) {
        return a.dynamic == b.dynamic;
    }
    if (a.kind == TYPE_PARAM) {
        return a.parameter == b.parameter;
    }
    if (a.kind == STRUCT_TYPE || a.kind == ENUM_TYPE) {
        return a.record == b.record;
    }
    if (a.kind == TUPLE_TYPE) {
        if (a.record == b.record) {
            return true;
        }
        if (a.record->count != b.record->count) {
            return false;
        }
        for (size_t i = 0; i < a.record->count; i++) {
            const Member *x = &a.record->members[i], *y = &b.record->members[i];
            if (strcmp(x->name, y->name) != 0 || !same_type(x->type, y->type)) {
                return false;
            }
        }
        return true;
    }
    return !strcmp(a.name, b.name);
}

static int by_name(const void *a, const void *b) {
    const Member *lhs = a, *rhs = b;
    return strcmp(lhs->name, rhs->name);
}
Type tag_type(const Record *record) {
    return primitive(record->variant_count <= 256     ? "u8"
                     : record->variant_count <= 65536 ? "u16"
                                                      : "u32");
}
const Variant *variant_named(const Record *record, const char *name) {
    for (size_t i = 0; i < record->variant_count; ++i) {
        if (!strcmp(record->variants[i].name, name)) {
            return &record->variants[i];
        }
    }
    return NULL;
}
const Member *variant_field(const Record *record, const Variant *variant, const char *name) {
    for (size_t i = 0; i < variant->count; i++) {
        const Member *m = &record->members[variant->start + i];
        if (!strcmp(m->name, name)) {
            return m;
        }
    }
    return NULL;
}
const Member *member_of(Type type, const char *name) {
    if (!type.record || type.kind == ENUM_TYPE) {
        return NULL;
    }
    if (type.kind == STRUCT_TYPE) {
        for (size_t i = 0; i < type.record->count; i++) {
            const Member *m = &type.record->members[i];
            if (!strcmp(m->name, name)) {
                return m;
            }
        }
        return NULL;
    }
    const Member key = {.name = name};
    return bsearch(&key, type.record->members, type.record->count, sizeof(Member), by_name);
}

Type tuple_type(Arena *arena, Member *members, size_t count) {
    Record *record = NEW(arena, Record, 1);
    *record = (Record){.count = count, .members = members, .depth = 1, .state = COMPLETE};
    size_t nested = 0;
    Variable *variable = NULL;
    for (size_t i = 0; i < count && nested < TYPE_LIMIT; i++) {
        if (members[i].type.variable) {
            variable = members[i].type.variable;
        }
        nested += members[i].type.nested + 1;
    }
    if (nested >= TYPE_LIMIT) {
        record->layout = (Layout){SIZE_MAX, 1};
        return (Type){.kind = TUPLE_TYPE, .record = record, .name = "(…)", .nested = TYPE_LIMIT};
    }
    Buffer name = {.arena = arena};
    repeat(&name, '(', 1);
    for (size_t i = 0; i < count; i++) {
        Member *field = &members[i];
        if (i) {
            write_string(&name, ", ");
        }
        write_string(&name, field->name);
        write_string(&name, ": ");
        write_string(&name, field->type.name);
        record->needs_drop = record->needs_drop || needs_drop(field->type);
        record->holds_ref = record->holds_ref || holds_reference(field->type);
        record->holds_open = record->holds_open || must_close(field->type);
        if (field->type.record && field->type.record->depth >= record->depth) {
            record->depth = field->type.record->depth + 1;
        }
        field->index = i;
    }
    repeat(&name, ')', 1);
    repeat(&name, 0, 1);
    if (!layout_fields(record)) {
        return unknown;
    }
    return (Type){.kind = TUPLE_TYPE,
                  .name = name.data,
                  .record = record,
                  .variable = variable,
                  .nested = nested};
}
bool depends_on_arguments(Type type) {
    if (type.variable || type.kind == UNKNOWN || type.parameter || type.nested > TYPE_LIMIT) {
        return true;
    }
    if (type.element) {
        return depends_on_arguments(*type.element);
    }
    if (type.kind == FUNCTION_TYPE) {
        const Function *f = type.signature;
        for (size_t i = 0; i < f->arity; i++) {
            if (depends_on_arguments(f->params[i].type)) {
                return true;
            }
        }
        return depends_on_arguments(f->result);
    }
    const Record *r = type.record;
    if (!r) {
        return false;
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < r->count; i++) {
            if (depends_on_arguments(r->members[i].type)) {
                return true;
            }
        }
    }
    return abstract_arguments(r->generics);
}
bool abstract_arguments(Generics args) {
    for (size_t i = 0; i < args.count; i++) {
        const Argument a = args.args[i];
        if (a.symbol || depends_on_arguments(a.type)) {
            return true;
        }
    }
    return false;
}
