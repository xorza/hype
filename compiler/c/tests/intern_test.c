#include "base/intern.h"
#include "sema/hir/hir.h"
#include "sema/types/type.h"
#include <stdio.h>
#include <stdlib.h>

#define HOLDS(condition) holds((condition), #condition, __LINE__)
static void holds(bool condition, const char *text, int line) {
    if (!condition) {
        (void)fprintf(stderr, "%s:%d: does not hold: %s\n", __FILE__, line, text);
        abort();
    }
}

static bool is_number(const void *value, const void *key) {
    return *(const size_t *)value == *(const size_t *)key;
}
// Four keys share each hash, so what tells them apart is the key.
static void finds_what_was_added(Arena *arena) {
    enum { COUNT = 10000 };
    Interner table = {0};
    size_t *values = NEW(arena, size_t, COUNT);
    for (size_t i = 0; i < COUNT; i++) {
        values[i] = i;
        HOLDS(!interned(&table, hashed(0, i / 4), is_number, &i));
        intern(arena, &table, hashed(0, i / 4), &values[i]);
    }
    HOLDS(table.count == COUNT);
    for (size_t i = 0; i < COUNT; i++) {
        HOLDS(interned(&table, hashed(0, i / 4), is_number, &i) == &values[i]);
    }
    const size_t absent = COUNT;
    HOLDS(!interned(&table, hashed(0, 0), is_number, &absent));
    HOLDS(!interned(&table, hashed(0, COUNT / 4), is_number, &absent));
}

static Type pair_of(Arena *arena, const char *first, Type second) {
    Member *members = NEW(arena, Member, 2);
    members[0] = (Member){.name = first, .type = primitive("u8")};
    members[1] = (Member){.name = "b", .type = second};
    return tuple_type(arena, members, 2);
}
static Type fn_of(Arena *arena, Type param, Type result) {
    Binding *params = NEW(arena, Binding, 1);
    params[0] = (Binding){.type = param};
    Function *signature = NEW(arena, Function, 1);
    *signature = (Function){.params = params, .arity = 1, .result = result};
    return (Type){.kind = FUNCTION_TYPE, .data.signature = signature, .name = "fn"};
}
static Type numbers(Arena *arena, uint64_t count) {
    return array_of(arena, primitive("u8"), (Argument){.bits = count});
}
static Type numbers_of(Arena *arena, const Parameter *count) {
    return array_of(arena, primitive("u8"), (Argument){.symbol = count});
}
static void equal(Type a, Type b) {
    HOLDS(same_type(a, b));
    HOLDS(type_hash(a) == type_hash(b));
}
static void differ(Type a, Type b) {
    HOLDS(!same_type(a, b));
    HOLDS(type_hash(a) != type_hash(b));
}
static void equal_types_have_one_hash(Arena *arena) {
    const Type byte = primitive("u8"), word = primitive("u64");
    const Parameter n = {.name = "N"}, m = {.name = "M"};
    equal(byte, primitive("u8"));
    differ(byte, word);
    equal(pair_of(arena, "a", word), pair_of(arena, "a", word));
    differ(pair_of(arena, "a", word), pair_of(arena, "c", word));
    differ(pair_of(arena, "a", word), pair_of(arena, "a", byte));
    equal(fn_of(arena, byte, word), fn_of(arena, byte, word));
    differ(fn_of(arena, byte, word), fn_of(arena, word, byte));
    equal(numbers(arena, 3), numbers(arena, 3));
    differ(numbers(arena, 3), numbers(arena, 4));
    equal(numbers_of(arena, &n), numbers_of(arena, &n));
    differ(numbers_of(arena, &n), numbers_of(arena, &m));
    equal(pair_of(arena, "a", fn_of(arena, numbers_of(arena, &n), word)),
          pair_of(arena, "a", fn_of(arena, numbers_of(arena, &n), word)));
}

int main(void) {
    jmp_buf exhausted = {0};
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return EXIT_FAILURE;
    }
    finds_what_was_added(&arena);
    equal_types_have_one_hash(&arena);
    arena_clear(&arena);
    return EXIT_SUCCESS;
}
