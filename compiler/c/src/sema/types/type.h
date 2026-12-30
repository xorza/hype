#pragma once
#include "base/intern.h"
#include "syntax/node.h"
#include <stdlib.h>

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
    EXTERN_FUNCTION,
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
// The most types that a type is written with, and that stand in one another in it: no walk of one
// runs out of stack.
enum { TYPE_NODES_MAX = 65536, TYPE_DEPTH_MAX = 512 };
#define OVERSIZED "written with more than 65536 types or nested more than 512 deep"
// The most types, names for types and defaults that lead to a type as it is read: as deep as a type
// may be, and some for the names.
enum { TYPE_READ_DEPTH_MAX = TYPE_DEPTH_MAX + 256 };
// How many types stand in a type or in a list of arguments, and how far one is inside: each at most
// one past what a list may have. A `Type` is held by the million, so in one word: the count, times
// more than any depth, and the depth.
typedef uint32_t Nested;
enum { NESTED_COUNT = 4096 };
typedef struct Record Record;
typedef struct Member Member;
typedef struct Variant Variant;
typedef struct Item Item;
typedef struct Function Function;
typedef struct Type Type;
typedef struct Variable Variable;
typedef struct Inferred Inferred;
typedef struct Parameter Parameter;
typedef struct Bound Bound;
typedef struct Trait Trait;
typedef struct Implementation Implementation;
typedef struct Associated Associated;
typedef enum {
    // Of a type not read yet, with a parameter in it, with an error of its own or that holds
    // itself.
    NO_LAYOUT,
    LAID_OUT,
    TOO_LARGE
} LayoutState;
// The size and the alignment say something where the type is laid out alone.
typedef struct {
    size_t size, alignment;
    LayoutState state;
} Layout;
static inline Layout laid_out(size_t size, size_t alignment) {
    return (Layout){.size = size, .alignment = alignment, .state = LAID_OUT};
}
typedef enum { LOCAL_ONLY = 0, CAN_SEND = 1, CAN_SHARE = 2, BOTH_MARKS = 3 } ThreadMarks;
typedef struct ArrayType ArrayType;
struct Type {
    uint8_t kind, bits, threads;
    // Whether inference may still change this type or one inside it.
    bool open;
    Nested nested;
    const char *name;
    union {
        bool address_sized;
        Variable *variable;
        Record *record;
        // Of an `UNKNOWN` too, where it is an array whose length is wrong.
        const Type *element;
        const ArrayType *array;
        const Parameter *parameter;
        const Bound *dynamic;
        Function *signature;
    } data;
};

static inline bool address_sized(Type type) {
    return type.kind == UNSIGNED && type.data.address_sized;
}

static inline uint32_t nested_count(Nested nested) {
    return nested / NESTED_COUNT;
}
static inline uint32_t nested_depth(Nested nested) {
    return nested % NESTED_COUNT;
}
static inline Nested count_nested(Nested total, Type child) {
    uint32_t count = nested_count(total) + nested_count(child.nested) + 1U;
    uint32_t depth = nested_depth(child.nested) + 1U;
    if (count > TYPE_NODES_MAX) {
        count = TYPE_NODES_MAX + 1U;
    }
    if (depth > TYPE_DEPTH_MAX + 1U) {
        depth = TYPE_DEPTH_MAX + 2U;
    }
    if (depth < nested_depth(total)) {
        depth = nested_depth(total);
    }
    return count * NESTED_COUNT + depth;
}
// The type itself is one more than what stands in it, and what stands in a list is no deeper for
// it.
static inline bool oversized(Nested inside) {
    return nested_count(inside) >= TYPE_NODES_MAX || nested_depth(inside) > TYPE_DEPTH_MAX;
}
static inline bool oversized_list(Nested list) {
    return nested_count(list) > TYPE_NODES_MAX || nested_depth(list) > TYPE_DEPTH_MAX + 1U;
}

struct ArrayType {
    Type element;
    size_t count;
    const Parameter *parameter;
};

// The record a type names, whose fields may not be known: `record_of` finds them. A tuple's are,
// and what only reads those lays nothing out: what an argument of a type is may have no end.
static inline const Record *record_if_any(Type type) {
    switch (type.kind) {
    case STRUCT_TYPE:
    case ENUM_TYPE:
    case TUPLE_TYPE:
        return type.data.record;
    default:
        return NULL;
    }
}
static inline const Record *named_record(Type type) {
    const Record *record = record_if_any(type);
    if (!record) {
        abort();
    }
    return record;
}
static inline const Type *element_if_any(Type type) {
    switch (type.kind) {
    case ARRAY_TYPE:
        return type.data.array ? &type.data.array->element : NULL;
    case SLICE_TYPE:
    case SHARED_REF:
    case MUT_REF:
    case RAW_PTR:
    case MUT_PTR:
        return type.data.element;
    default:
        return NULL;
    }
}
static inline const Type *element_of(Type type) {
    const Type *element = element_if_any(type);
    if (!element) {
        abort();
    }
    return element;
}
static inline size_t array_length(Type type) {
    return type.kind == ARRAY_TYPE && type.data.array ? type.data.array->count : 0;
}
static inline const Parameter *parameter_if_any(Type type) {
    if (type.kind == ARRAY_TYPE && type.data.array) {
        return type.data.array->parameter;
    }
    return type.kind == TYPE_PARAM ? type.data.parameter : NULL;
}
static inline const Parameter *type_parameter(Type type) {
    const Parameter *parameter = parameter_if_any(type);
    if (!parameter) {
        abort();
    }
    return parameter;
}
static inline const Bound *bound_if_any(Type type) {
    return type.kind == DYN_TYPE ? type.data.dynamic : NULL;
}
static inline const Bound *object_bound(Type type) {
    const Bound *bound = bound_if_any(type);
    if (!bound) {
        abort();
    }
    return bound;
}
static inline bool has_signature(Type type) {
    return type.kind == FUNCTION_TYPE || type.kind == EXTERN_FUNCTION;
}
static inline Function *signature_of(Type type) {
    if (!has_signature(type) || !type.data.signature) {
        abort();
    }
    return type.data.signature;
}

typedef struct {
    const Parameter *owner;
    const Node *loop;
} ReflectedParameter;

// What a type that is kept wherever it is named, the default of a parameter or what a name for a
// type stands for, names that no header and no bound does.
typedef struct {
    bool value;
    // Where one of them is that a header is read before: an associated type, and a value that
    // stands after a type.
    const Node *associated, *member;
    // Whether a value it names is wrong, which is told of where that is computed.
    bool wrong_value;
} KeptNames;
// A type that is read once, as something first asks for it, and kept: what a name for a type stands
// for, what an `impl` gives for an associated type, and the default of a parameter. Till the values
// that it names may be computed, it holds their names.
typedef struct {
    // Where it is declared, by which the first of a circle is chosen, and its name, which a default
    // has none of.
    const char *name;
    const struct Module *module;
    Span at;
    Type type;
    KeptNames names;
    struct ValueRef *references;
    bool is_read, is_settled;
    // As long as it is being read.
    const struct RunningType *running;
} KeptType;
struct Parameter {
    const char *name;
    const Node *node;
    size_t index;
    Type value_type;
    // The value that it stands for until that is computed, which a declaration names.
    struct NamedSymbol *symbol;
    KeptType fallback;
    Bound *bounds;
    const Associated *projection;
    const ReflectedParameter *reflected;
    Variable *inferred;
    // `unread_bound`: one written for it is wrong. `invalid_bound`: that, or what one builds on is.
    bool unread_bound, invalid_bound;
    // `copyable`: a bound says so, or one that is wrong may have.
    bool copyable, unsized, must_close;
    const Node *exact;
    bool used, lent, invariant, by_value;
};

typedef struct {
    Type type;
    const Parameter *symbol;
    // Of a text, where the program's constants hold the reference to it: each text has one there.
    uint64_t bits;
    const struct Expr *text;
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
    size_t count, expanding;
    Layout layout;
    Spare spare;
    EnumTag tag;
    // Of a declaration: an instance holds what it and its arguments do.
    bool holds_destructor, holds_ref, holds_open;
    // Whether what a field of it holds is not known, which is told of.
    bool in_doubt;
    bool needs_drop, has_destructor, must_close, non_exhaustive, c_layout;
    DerivedFields *derived;
    bool recursive, incomplete, invalid_fields, invariant, hides;
    enum { NO_SIZE_REPORT, AT_DECLARATION, IN_FIELD } size_report;
    Member *members;
    Variant *variants;
    size_t variant_count;
    const Item *item;
    Item *defaults;
    Function *methods, *closure;
    // How many types what a closure captured is written with, those of the closures in it among
    // them.
    size_t captured_types;
    struct RunFrame *run;
    size_t run_offset;
    bool settled, has_no_run;
    Record *next_settled;
    const char *name;
    Generics generics;
    // Those of a declaration with other arguments than its own parameters.
    Interner *instances;
    // One that is `DERIVING` computes values that say which fields it has.
    enum { UNREAD, READING, DERIVING, DECLARED, LAYING_OUT, COMPLETE } state;
    struct PendingField *pending;
    // The value that was being computed as its fields were begun to be read, where one was.
    const struct Computing *read_in;
    // As the walk of what holds what by value has it.
    enum { UNSEEN_NEST, OPEN_NEST, NESTED } nesting;
    bool unfilled;
    // The last question of what a type holds that read its fields, as what an argument holds or
    // not.
    size_t read_by[2];
};

// Whether each field is known: not where one is wrong, nor as a value is computed that one waits
// on.
static inline bool known_fields_of(const Record *record) {
    return !record->invalid_fields && record->state != READING && record->state != DERIVING;
}

// Finds the fields of an instance, or lays out a tuple or a declaration with parameters. One that
// is `DERIVING` hangs on itself, which is told.
void fill(Record *record);
// The record of a type with what its fields say. An instance is filled when it is first asked for,
// as what stands behind a pointer may have no end:
//     struct Tree<T> { next: Option<&Tree<(a: T, b: T)>> }
static inline Record *whole_record(Type type) {
    if (!record_if_any(type)) {
        return NULL;
    }
    if ((type.data.record->unfilled && type.data.record->state != LAYING_OUT) ||
        type.data.record->state == DERIVING) {
        fill(type.data.record);
    }
    return type.data.record;
}
static inline const Record *record_of(Type type) {
    (void)named_record(type);
    return whole_record(type);
}

static inline Type unknown_type(void) {
    return (Type){.kind = UNKNOWN, .name = "?"};
}
static inline Type unit_type(void) {
    return (Type){.kind = UNIT, .name = "()"};
}
Type primitive(const char *name);
const char *type_phrase(Arena *arena, Type type);
bool depends_on_arguments(Type type);
bool abstract_arguments(Generics args);
bool reference(Type type);
static inline Type without_reference(Type type) {
    return reference(type) ? *element_of(type) : type;
}
bool pointer(Type type);
bool holds_reference(Type type);
Type slice_of(Arena *arena, Type element);
Type array_of(Arena *arena, Type element, Argument length);
Type reference_to(Arena *arena, TypeKind kind, Type target);
static inline bool is_closure(Type type) {
    const Record *record = record_if_any(type);
    return record && record->closure;
}
bool copyable(Type type);
bool record_copy(Type type);
// Whether no impl of `Copy` is for the struct or the enum `type`, whatever is still open in it.
bool never_copied(Type type);
bool needs_drop(Type type);
bool must_close(Type type);
bool has_destructor(Type type);
bool may_destroy(Type type);
bool unbound_number(Type type);
bool integer(Type type);
bool numeric(Type type);
// Whether the name of `type` is left out where it is a part of another.
bool unsaid(Type type);
const char *nested_type_name(Type type);
// Writes `type` as the result of a type of a function, by which one of a function stands in
// parentheses, and an object with marks.
void write_result(Buffer *out, Type type);
bool same_type(Type a, Type b);
// One for all types that `same_type` holds equal.
uint64_t type_hash(Type type);
// How many types `type` is written with, those that the closures in it captured among them: more
// than `TYPE_NODES_MAX` where they are more.
size_t written_types(Type type);
// Whether the same references of two signatures of one shape are given, and the same are of each
// call alone.
bool same_given(const Function *a, const Function *b);
bool same_signature(const Function *a, const Function *b);
Layout layout_of(Type type);
bool unsized(Type type);
size_t align_up(size_t size, size_t alignment);
bool incomplete_layout(Type type);
LayoutState layout_fields(Record *record);
// Whether a type that is too large is so by a struct or an enum that is told of where it is
// declared, as one is with no arguments.
bool told_too_large(Type type);
Type tag_type(const Record *record);
bool tag_bits(const Record *record, size_t variant, uint64_t *out);
size_t variant_index(const Record *record, const unsigned char *bytes);
const Variant *variant_named(const Record *record, const char *name);
const Member *variant_field(const Record *record, const Variant *variant, const char *name);
const Member *member_of(Type type, const char *name);
// The field `name` of a struct, among those that are read so far.
const Member *struct_field(const Record *record, const char *name);
Type tuple_type(Arena *arena, Member *members, size_t count);
