#include "type.h"
#include <stdlib.h>
#include <string.h>

static const Type unknown = {.name = "?"};
Type primitive(const char *name) {
    if (!strcmp(name, "char")) {
        return (Type){CHARACTER, 32, "char", NULL};
    }
    if (!strcmp(name, "f32")) {
        return (Type){FLOAT, 32, name, NULL};
    }
    if (!strcmp(name, "f64")) {
        return (Type){FLOAT, 64, name, NULL};
    }
    if (!strcmp(name, "bool")) {
        return (Type){BOOLEAN, 1, "bool", NULL};
    }
    if (!strcmp(name, "Never")) {
        return (Type){NEVER, 0, "Never", NULL};
    }
    if (name[0] != 'u' && name[0] != 'i') {
        return unknown;
    }
    const TypeKind kind = name[0] == 'u' ? UNSIGNED : SIGNED;
    if (!strcmp(name + 1, "size")) {
        return (Type){kind, 64, name, NULL};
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
    return (Type){kind, bits, name, NULL};
}
bool copyable(Type type) {
    return !type.record || type.record->copyable;
}
bool needs_drop(Type type) {
    return type.kind == STRUCT_TYPE || (type.kind == TUPLE_TYPE && type.record->needs_drop);
}
bool same_type(Type a, Type b) {
    if (a.kind != b.kind) {
        return false;
    }
    if (a.kind == STRUCT_TYPE) {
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

size_t words(Type type) {
    return type.record ? type.record->words : 1;
}
static int by_name(const void *a, const void *b) {
    const Member *lhs = a, *rhs = b;
    return strcmp(lhs->name, rhs->name);
}
const Member *member_of(Type type, const char *name) {
    if (!type.record) {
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
    *record = (Record){
        .count = count, .members = members, .copyable = true, .depth = 1, .state = COMPLETE};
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
        record->copyable = record->copyable && copyable(field->type);
        record->needs_drop = record->needs_drop || needs_drop(field->type);
        if (field->type.record && field->type.record->depth >= record->depth) {
            record->depth = field->type.record->depth + 1;
        }
        field->index = i;
        field->offset = record->words;
        record->words += words(field->type);
    }
    repeat(&name, ')', 1);
    repeat(&name, 0, 1);
    return (Type){.kind = TUPLE_TYPE, .name = name.data, .record = record};
}
