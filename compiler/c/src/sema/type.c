#include "type.h"
#include <stdlib.h>
#include <string.h>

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
    const Member key = {.name = name};
    return bsearch(&key, type.record->members, type.record->count, sizeof(Member), by_name);
}

Type tuple_type(Arena *arena, Member *members, size_t count) {
    Record *record = NEW(arena, Record, 1);
    *record = (Record){.count = count, .members = members};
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
        field->index = i;
        field->offset = record->words;
        record->words += words(field->type);
    }
    repeat(&name, ')', 1);
    repeat(&name, 0, 1);
    return (Type){.kind = TUPLE_TYPE, .name = name.data, .record = record};
}
