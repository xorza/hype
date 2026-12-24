#pragma once
#include "syntax/token.h"

typedef enum {
    UNKNOWN,
    UNIT,
    NEVER,
    BOOLEAN,
    CHARACTER,
    SIGNED,
    UNSIGNED,
    FLOAT,
    TUPLE_TYPE,
    UNBOUND_INT,
    UNBOUND_FLOAT
} TypeKind;
typedef struct Record Record;
typedef struct Member Member;
typedef struct {
    TypeKind kind;
    unsigned bits;
    const char *name;
    const Record *record;
} Type;

struct Member {
    const char *name;
    Type type;
    const Token *at;
    size_t offset, index;
};

struct Record {
    size_t count, words;
    Member *members;
};

size_t words(Type type);
const Member *member_of(Type type, const char *name);
Type tuple_type(Arena *arena, Member *members, size_t count);
