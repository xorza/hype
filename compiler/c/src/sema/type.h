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
    TYPE_PARAM,
    STRUCT_TYPE,
    ENUM_TYPE,
    TUPLE_TYPE,
    STR_TYPE,
    DYN_TYPE,
    FUNCTION_TYPE,
    ARRAY_TYPE,
    SLICE_TYPE,
    SHARED_REF,
    MUT_REF,
    RAW_PTR,
    MUT_PTR,
    UNBOUND_INT,
    INFER_TYPE,
    UNBOUND_FLOAT
} TypeKind;
enum { TYPE_LIMIT = 65536 };
typedef struct Record Record;
typedef struct Member Member;
typedef struct Variant Variant;
typedef struct Item Item;
typedef struct Function Function;
typedef struct Type Type;
typedef struct Variable Variable;
typedef struct Parameter Parameter;
typedef struct Bound Bound;
typedef struct Trait Trait;
typedef struct Implementation Implementation;
typedef struct Associated Associated;
typedef struct {
    size_t size, alignment;
} Layout;
typedef enum { LOCAL_ONLY = 0, CAN_SEND = 1, CAN_SHARE = 2, BOTH_MARKS = 3 } ThreadMarks;
struct Type {
    TypeKind kind;
    unsigned bits;
    const char *name;
    const Record *record;
    const Type *element;
    size_t count, nested;
    const Parameter *parameter;
    const Bound *dynamic;
    Function *signature;
    Variable *variable;
    ThreadMarks threads;
};

typedef struct {
    const Parameter *owner;
    const Node *loop;
} ReflectedParameter;

struct Parameter {
    const char *name;
    const Node *node;
    size_t index;
    Type value_type, fallback;
    Bound *bounds;
    const Associated *projection;
    const ReflectedParameter *reflected;
    Variable *inferred;
    bool reading_default, invalid_bound;
    bool copyable, unsized, must_close, indirect;
    const Node *exact;
    bool used, lent, invariant, by_value;
};

typedef struct {
    Type type;
    const Parameter *symbol;
    uint64_t bits;
} Argument;

typedef struct {
    Parameter **params;
    size_t count;
    Argument *args;
} Generics;

struct Member {
    const char *name;
    Type type;
    const Token *at;
    const Node *declaration;
    struct Constant *fallback;
    const struct Binding *capture;
    bool captured_by_value, cycle_reported;
    size_t offset, index;
    const Variant *variant;
};

struct Variant {
    const char *name;
    const Token *at;
    size_t index, start, count;
};
typedef struct {
    size_t offset, width;
    uint64_t first, count;
} Spare;
typedef struct {
    size_t offset, width, holder;
    uint64_t first;
} EnumTag;
typedef struct {
    size_t count;
    Member *members;
    const size_t *offsets, *positions;
} DerivedFields;
struct Record {
    size_t count, depth, expanding;
    Layout layout;
    Spare spare;
    EnumTag tag;
    bool needs_drop, has_destructor, holds_destructor, holds_ref, must_close, holds_open,
        non_exhaustive, c_layout;
    DerivedFields *derived;
    bool recursive, incomplete, invalid_fields, invariant, hides;
    Member *members;
    Variant *variants;
    size_t variant_count;
    const Item *item;
    Item *defaults;
    Function *methods, *closure;
    const char *name;
    Generics generics;
    Record *instances;
    enum { UNREAD, READING, COMPLETE } state;
};

Type primitive(const char *name);
bool depends_on_arguments(Type type);
bool abstract_arguments(Generics args);
bool reference(Type type);
bool pointer(Type type);
bool holds_reference(Type type);
Type slice_of(Arena *arena, Type element);
Type array_of(Arena *arena, Type element, Argument length);
Type reference_to(Arena *arena, TypeKind kind, Type target);
static inline bool is_closure(Type type) {
    return type.record && type.record->closure;
}
bool copyable(Type type);
bool record_copy(Type type);
bool needs_drop(Type type);
bool must_close(Type type);
bool has_destructor(Type type);
bool may_destroy(Type type);
bool unbound_number(Type type);
bool same_type(Type a, Type b);
Layout layout_of(Type type);
bool unsized(Type type);
size_t align_up(size_t size, size_t alignment);
bool incomplete_layout(Type type);
bool layout_fields(Record *record);
Type tag_type(const Record *record);
bool tag_bits(const Record *record, size_t variant, uint64_t *out);
size_t variant_index(const Record *record, const unsigned char *bytes);
const Variant *variant_named(const Record *record, const char *name);
const Member *variant_field(const Record *record, const Variant *variant, const char *name);
const Member *member_of(Type type, const char *name);
Type tuple_type(Arena *arena, Member *members, size_t count);
