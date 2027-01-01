#include "type.h"
#include "base/arena.h"
#include "base/intern.h"
#include "instance.h"
#include "layout.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "solve.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

Type primitive(const char *name) {
    if (!strcmp(name, "Str")) {
        return (Type){.kind = STR_TYPE, .name = "Str"};
    }
    if (!strcmp(name, "char")) {
        return (Type){.kind = CHARACTER, .bits = 32, .name = "char"};
    }
    if (!strcmp(name, "f16")) {
        return (Type){.kind = FLOAT, .bits = 16, .name = name};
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
        return unknown_type();
    }
    const TypeKind kind = name[0] == 'u' ? UNSIGNED : SIGNED;
    if (!strcmp(name + 1, "size")) {
        return (Type){.kind = (uint8_t)kind,
                      .bits = 64,
                      .data.address_sized = kind == UNSIGNED,
                      .name = name};
    }
    if (name[1] < '1' || name[1] > '9') {
        return unknown_type();
    }
    unsigned bits = 0;
    for (size_t i = 1; name[i]; i++) {
        if (name[i] < '0' || name[i] > '9') {
            return unknown_type();
        }
        bits = bits * 10 + (unsigned)(name[i] - '0');
        if (bits > 64) {
            return unknown_type();
        }
    }
    return (Type){.kind = (uint8_t)kind, .bits = (uint8_t)bits, .name = name};
}
bool differing_records(Type a, Type b) {
    return record_if_any(a) && record_if_any(b) && named_record(a)->item != named_record(b)->item;
}
bool reference(Type type) {
    return type.kind == SHARED_REF || type.kind == MUT_REF;
}
bool pointer(Type type) {
    return type.kind == RAW_PTR || type.kind == MUT_PTR;
}
static const Type *inner_type(Arena *arena, Type type) {
    Type *p = NEW(arena, Type, 1);
    *p = type;
    return p;
}
Type slice_of(Arena *arena, Type element) {
    if (element.kind == UNKNOWN) {
        return unknown_type();
    }
    return (Type){.kind = SLICE_TYPE,
                  .data.element = inner_type(arena, element),
                  .open = element.open,
                  .nested = count_nested(0, element),
                  .name = COMBINE(arena, "[", nested_type_name(element), "]")};
}
static void write_length(Buffer *out, const Parameter *symbol, uint64_t count) {
    if (symbol) {
        write_string(out, symbol->name);
    } else {
        decimal(out, (size_t)count);
    }
}
Type array_of(Arena *arena, Type element, Argument length) {
    // One of arrays is written with the sizes of all.
    Type inner = element;
    while (inner.kind == ARRAY_TYPE && !unsaid(inner)) {
        inner = *element_of(inner);
    }
    const bool nests = element.kind == ARRAY_TYPE && !unsaid(element);
    Buffer name = {.arena = arena};
    write_string(&name, "Array<");
    write_string(&name, nested_type_name(inner));
    write_string(&name, nests ? ", (" : ", ");
    write_length(&name, length.symbol, length.bits);
    for (Type row = element; row.kind == ARRAY_TYPE && !unsaid(row); row = *element_of(row)) {
        write_string(&name, ", ");
        write_length(&name, parameter_if_any(row), array_length(row));
    }
    write_string(&name, nests ? ")>" : ">");
    repeat(&name, 0, 1);
    ArrayType *array = NEW(arena, ArrayType, 1);
    *array =
        (ArrayType){.element = element, .count = (size_t)length.bits, .parameter = length.symbol};
    return (Type){.kind = ARRAY_TYPE,
                  .data.array = array,
                  .open = (length.symbol && length.symbol->inferred) || element.open,
                  .nested = count_nested(0, element),
                  .name = name.data};
}
static const char *reference_prefix(TypeKind kind) {
    assert(kind == SHARED_REF || kind == MUT_REF || kind == RAW_PTR || kind == MUT_PTR);
    return kind == SHARED_REF ? "&" : kind == MUT_REF ? "&mut " : kind == RAW_PTR ? "*" : "*mut ";
}
Type reference_to(Arena *arena, TypeKind kind, Type target) {
    if (target.kind == UNKNOWN) {
        return target;
    }
    return (Type){.kind = (uint8_t)kind,
                  .bits = 64,
                  .data.element = inner_type(arena, target),
                  .open = target.open,
                  .nested = count_nested(0, target),
                  .name = COMBINE(arena, reference_prefix(kind), nested_type_name(target))};
}
const char *type_phrase(Arena *arena, Type type) {
    if (is_closure(type)) {
        return "a closure";
    }
    if (type.kind == INFER_TYPE) {
        return "a type not known yet";
    }
    return unbound_number(type) ? type.name : COMBINE(arena, "`", type.name, "`");
}
bool copyable(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM) {
        return type_parameter(type)->copyable;
    }
    if (type.kind == STRUCT_TYPE || type.kind == ENUM_TYPE) {
        return record_copy(type);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; ++i) {
            if (!copyable(named_record(type)->members[i].type)) {
                return false;
            }
        }
    }
    return !unsized(type) && type.kind != MUT_REF;
}
bool has_destructor(Type type) {
    return record_if_any(type) && named_record(type)->item &&
           named_record(type)->item->value.record->has_destructor;
}
bool needs_drop(Type type) {
    while (type.kind == ARRAY_TYPE) {
        type = *element_of(type);
    }
    if (type.kind == TUPLE_TYPE || is_closure(type)) {
        assert(record_if_any(type));
        return record_of(type)->needs_drop;
    }
    return type.kind == FUNCTION_TYPE || type.kind == TYPE_PARAM || type.kind == STRUCT_TYPE ||
           type.kind == ENUM_TYPE;
}
// The most types that a part of one is written with: a reader needs no more, and one that doubles
// each time a function calls itself is megabytes of text.
enum { SAID_MAX = 256 };
bool unsaid(Type type) {
    return nested_count(type.nested) >= SAID_MAX;
}
const char *nested_type_name(Type type) {
    if (unsaid(type)) {
        return "…";
    }
    return type.kind == UNBOUND_INT     ? "{integer}"
           : type.kind == UNBOUND_FLOAT ? "{float}"
                                        : type.name;
}
void write_result(Buffer *out, Type type) {
    const char *name = nested_type_name(type);
    const bool elided = unsaid(type);
    size_t prefix = 0;
    while (reference(type) || pointer(type)) {
        prefix += strlen(reference_prefix(type.kind));
        type = *element_of(type);
    }
    // A `from` can belong to either function, and marks to the function or the object. Keep any
    // reference outside the parentheses.
    if (!elided &&
        (type.kind == FUNCTION_TYPE || (type.kind == DYN_TYPE && type.threads != LOCAL_ONLY))) {
        append(out, (Text){.data = name, .length = prefix});
        repeat(out, '(', 1);
        write_string(out, name + prefix);
        repeat(out, ')', 1);
    } else {
        write_string(out, name);
    }
}
bool unbound_number(Type type) {
    return type.kind == UNBOUND_INT || type.kind == UNBOUND_FLOAT;
}
bool integer(Type type) {
    return type.kind == UNSIGNED || type.kind == SIGNED;
}
bool numeric(Type type) {
    return integer(type) || type.kind == FLOAT || unbound_number(type);
}
bool same_given(const Function *a, const Function *b) {
    return a->given_count == b->given_count &&
           (!a->given_count || !memcmp(a->given, b->given, a->given_count * sizeof(*a->given)));
}
bool same_signature(const Function *a, const Function *b) {
    if (a == b) {
        return true;
    }
    if (a->waits != b->waits || a->arity != b->arity || a->effects.passed != b->effects.passed ||
        !same_given(a, b) || !same_type(a->result, b->result)) {
        return false;
    }
    for (size_t i = 0; i < a->arity; i++) {
        const Binding *x = &a->params[i], *y = &b->params[i];
        if (x->source != y->source || x->effect != y->effect || !same_type(x->type, y->type)) {
            return false;
        }
    }
    return true;
}
bool same_type(Type a, Type b) {
    while (a.kind == b.kind && element_if_any(a) && element_if_any(b)) {
        if (a.kind == ARRAY_TYPE &&
            (array_length(a) != array_length(b) || parameter_if_any(a) != parameter_if_any(b))) {
            return false;
        }
        a = *element_of(a);
        b = *element_of(b);
    }
    if (a.kind != b.kind || a.nested != b.nested || a.threads != b.threads) {
        return false;
    }
    if (a.kind == UNKNOWN) {
        return true;
    }
    if (a.kind == INFER_TYPE || unbound_number(a)) {
        return a.data.variable == b.data.variable;
    }
    if (has_signature(a)) {
        return same_signature(signature_of(a), signature_of(b));
    }
    if (a.kind == DYN_TYPE) {
        return bound_if_any(a) == bound_if_any(b);
    }
    if (a.kind == TYPE_PARAM) {
        return parameter_if_any(a) == parameter_if_any(b);
    }
    if (a.kind == STRUCT_TYPE || a.kind == ENUM_TYPE) {
        return record_if_any(a) == record_if_any(b);
    }
    if (a.kind == TUPLE_TYPE) {
        if (record_if_any(a) == record_if_any(b)) {
            return true;
        }
        if (named_record(a)->count != named_record(b)->count) {
            return false;
        }
        for (size_t i = 0; i < named_record(a)->count; i++) {
            const Member *x = &named_record(a)->members[i], *y = &named_record(b)->members[i];
            if (strcmp(x->name, y->name) != 0 || !same_type(x->type, y->type)) {
                return false;
            }
        }
        return true;
    }
    return !strcmp(a.name, b.name);
}

uint64_t type_hash(Type type) {
    uint64_t hash = 0;
    while (element_if_any(type)) {
        hash = hashed(hash, (uint64_t)type.kind);
        if (type.kind == ARRAY_TYPE) {
            hash = pointer_hash(hashed(hash, array_length(type)), parameter_if_any(type));
        }
        type = *element_of(type);
    }
    hash = hashed(hash, (uint64_t)type.kind);
    hash = hashed(hash, (uint64_t)type.nested << 32U | (uint64_t)type.threads);
    switch (type.kind) {
    case UNKNOWN:
        return hash;
    case INFER_TYPE:
    case UNBOUND_INT:
    case UNBOUND_FLOAT:
        return pointer_hash(hash, type.data.variable);
    case EXTERN_FUNCTION:
    case FUNCTION_TYPE: {
        const Function *const f = signature_of(type);
        hash = hashed(hash, f->waits);
        for (size_t i = 0; i < f->arity; i++) {
            hash = hashed(hash, type_hash(f->params[i].type));
        }
        return hashed(hash, type_hash(f->result));
    }
    case DYN_TYPE:
        return pointer_hash(hash, bound_if_any(type));
    case TYPE_PARAM:
        return pointer_hash(hash, parameter_if_any(type));
    case STRUCT_TYPE:
    case ENUM_TYPE:
        return pointer_hash(hash, record_if_any(type));
    case TUPLE_TYPE:
        for (size_t i = 0; i < named_record(type)->count; i++) {
            const Member *const member = &named_record(type)->members[i];
            hash = hashed(hashed(hash, name_hash(member->name)), type_hash(member->type));
        }
        return hash;
    default:
        return hashed(hash, name_hash(type.name));
    }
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
const Member *struct_field(const Record *record, const char *name) {
    for (size_t i = 0; i < record->count; i++) {
        if (!strcmp(record->members[i].name, name)) {
            return &record->members[i];
        }
    }
    return NULL;
}
const Member *member_of(Type type, const char *name) {
    if (!record_if_any(type) || type.kind == ENUM_TYPE) {
        return NULL;
    }
    const Record *record = record_of(type);
    if (type.kind == STRUCT_TYPE) {
        return struct_field(record, name);
    }
    // One of no fields has no list of them, and `bsearch` takes none, whatever the count.
    if (!record->count) {
        return NULL;
    }
    const Member key = {.name = name};
    return bsearch(&key, record->members, record->count, sizeof(Member), by_name);
}

size_t written_types(Type type) {
    size_t count = 1;
    if (element_if_any(type)) {
        return count + written_types(*element_of(type));
    }
    if (has_signature(type)) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity && count <= TYPE_NODES_MAX; ++i) {
            count += written_types(f->params[i].type);
        }
        return count + written_types(f->result);
    }
    const Record *r = record_if_any(type);
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < r->count && count <= TYPE_NODES_MAX; ++i) {
            count += written_types(r->members[i].type);
        }
        return count;
    }
    if (r && r->closure) {
        count += record_of(type)->captured_types;
    }
    const Generics g = r                    ? r->generics
                       : bound_if_any(type) ? object_bound(type)->args
                                            : (Generics){0};
    for (size_t i = 0; i < g.count && count <= TYPE_NODES_MAX; ++i) {
        if (g.params[i]->node->kind != N_VALUE_PARAM) {
            count += written_types(g.args[i].type);
        }
    }
    return count;
}

Type tuple_type(Arena *arena, Member *members, size_t count) {
    Record *record = NEW(arena, Record, 1);
    *record = (Record){.count = count, .members = members, .state = COMPLETE, .unfilled = true};
    Nested nested = 0;
    bool open = false;
    for (size_t i = 0; i < count && !oversized(nested); i++) {
        open = open || members[i].type.open;
        nested = count_nested(nested, members[i].type);
    }
    if (oversized(nested)) {
        // It is told of as too large wherever it stands, and no walk goes through what it holds.
        record->count = 0;
        record->members = NULL;
        record->layout = (Layout){.alignment = 1};
        record->unfilled = false;
        return (Type){.kind = TUPLE_TYPE, .data.record = record, .name = "(…)", .nested = nested};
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
        write_string(&name, nested_type_name(field->type));
        field->index = i;
    }
    repeat(&name, ')', 1);
    repeat(&name, 0, 1);
    return (Type){.kind = TUPLE_TYPE,
                  .name = name.data,
                  .data.record = record,
                  .open = open,
                  .nested = nested};
}
bool depends_on_arguments(Type type) {
    if (type.open || type.kind == UNKNOWN || parameter_if_any(type) || oversized(type.nested)) {
        return true;
    }
    if (type.kind == DYN_TYPE) {
        return abstract_arguments(trait_arguments(object_bound(type)));
    }
    if (element_if_any(type)) {
        return depends_on_arguments(*element_of(type));
    }
    if (has_signature(type)) {
        const Function *f = signature_of(type);
        for (size_t i = 0; i < f->arity; i++) {
            if (depends_on_arguments(f->params[i].type)) {
                return true;
            }
        }
        return depends_on_arguments(f->result);
    }
    const Record *r = record_if_any(type);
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

size_t part_count(Type type) {
    if (element_if_any(type)) {
        return 1;
    }
    if (has_signature(type)) {
        return 1 + signature_of(type)->arity;
    }
    if (type.kind == DYN_TYPE) {
        return trait_arguments(object_bound(type)).count;
    }
    const Record *r = record_if_any(type) ? named_record(type) : NULL;
    return !r ? 0 : type.kind == TUPLE_TYPE || r->closure ? r->count : r->generics.count;
}
Type type_part(Type type, size_t nth) {
    assert(nth < part_count(type));
    if (element_if_any(type)) {
        return *element_of(type);
    }
    if (has_signature(type)) {
        const Function *f = signature_of(type);
        return nth ? f->params[nth - 1].type : f->result;
    }
    if (type.kind == DYN_TYPE) {
        return trait_arguments(object_bound(type)).args[nth].type;
    }
    const Record *r = named_record(type);
    return type.kind == TUPLE_TYPE || r->closure ? r->members[nth].type
                                                 : r->generics.args[nth].type;
}
const Parameter *part_value(Type type, size_t nth) {
    assert(nth < part_count(type));
    if (type.kind == ARRAY_TYPE) {
        return parameter_if_any(type);
    }
    if (type.kind == DYN_TYPE) {
        return trait_arguments(object_bound(type)).args[nth].symbol;
    }
    const Record *r = record_if_any(type);
    return r && type.kind != TUPLE_TYPE && !r->closure ? r->generics.args[nth].symbol : NULL;
}
