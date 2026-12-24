#pragma once
#include "syntax/node.h"

typedef enum {
    UNKNOWN,
    UNIT,
    NEVER,
    BOOLEAN,
    CHARACTER,
    SIGNED,
    UNSIGNED,
    FLOAT,
    STRUCT_TYPE,
    TUPLE_TYPE,
    UNBOUND_INT,
    UNBOUND_FLOAT
} TypeKind;
typedef struct Record Record;
typedef struct Member Member;
typedef struct Item Item;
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
    const Node *declaration;
    size_t offset, index;
};

struct Record {
    size_t count, words, depth;
    bool copyable, needs_drop;
    Member *members;
    const Item *item;
    enum { UNREAD, READING, COMPLETE } state;
};

Type primitive(const char *name);
bool copyable(Type type);
bool needs_drop(Type type);
bool same_type(Type a, Type b);
size_t words(Type type);
const Member *member_of(Type type, const char *name);
Type tuple_type(Arena *arena, Member *members, size_t count);
