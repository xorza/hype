#pragma once
#include "sema/program.h"
#include "sema/resolve/intrinsic.h"
#include "sema/resolve/lang.h"

typedef enum {
    EXACT,
    FITS,
    WRAPPING,
    WRAP_ADD,
    WRAP_SUB,
    WRAP_MUL,
    COUNT_ONES,
    LEADING_ZEROS,
    TRAILING_ZEROS,
    SQUARE_ROOT,
    FLOOR,
    CEIL,
    TRUNC,
    MUL_ADD,
    BUILTIN_COUNT
} Builtin;
const char *builtin_name(Builtin op);
size_t method_arity(Builtin op);
typedef struct Machine Machine;
typedef struct Constant Constant;
typedef struct BuildCondition BuildCondition;
// What is known where a condition holds and where it does not. NULL: nothing.
typedef struct {
    const BuildCondition *taken, *missed;
} BuildFacts;
typedef struct FollowedFacts FollowedFacts;
typedef struct Turn Turn;
typedef struct Binding Binding;
struct Binding {
    const char *name;
    Type type;
    const Token *at;
    bool mutable, guarded, invalid_name;
    enum { IMPLICIT_NAME, UNREAD_NAME, READ_NAME } usage;
    enum { NO_BORROW, BORROW_PARAM, BORROW_INNER } source;
    const Node *from;
    size_t slot, guard_slot;
    size_t occurrence;
    Constant *constant;
    Function *function;
    Trait *effect;
    const struct Expr *payload;
    Binding *outer, *previous;
};
typedef struct Expr Expr;
typedef struct Shape Shape;
struct Shape {
    const Expr *pattern;
    Shape *fields;
};
// A side of the `|` `of` that a case of an arm takes, inside of the side `around`, which another
// may stand beside. The next is of the same case.
typedef struct Choice Choice;
struct Choice {
    const Expr *side, *of;
    const Choice *around, *next;
};
typedef enum {
    LITERAL,
    GLOBAL,
    PARAM_VALUE,
    BINDING,
    LET,
    TUPLE,
    ARRAY,
    INDEX,
    SEQUENCE_LENGTH,
    SLICE,
    UNSIZE,
    IMPLEMENTATION,
    ERASE,
    OWN,
    CLOSURE,
    UNMARK,
    TO_POINTER,
    STRUCT,
    VARIANT,
    PROJECT,
    BORROW,
    DEREF,
    UNPACK,
    WILD,
    BOUND,
    ALTERNATIVE,
    MATCH,
    CHOSEN,
    ARM,
    IS,
    BLOCK,
    BINARY,
    UNARY,
    BUILTIN,
    CALL,
    CALL_FN,
    FUNCTION_ADDRESS,
    TAKE,
    DROP,
    IF,
    WHILE,
    LOOP,
    BREAK,
    CONTINUE,
    RETURN,
    DEFER
} ExprKind;
typedef struct {
    Expr *guard;
    Shape **rows;
    const Choice **choices;
    uint32_t count;
    bool looped;
} MatchArm;
struct Expr {
    ExprKind kind;
    // Whether the compiler wrote the call to lend, as `&mut`, what a place leads to.
    bool lends_place;
    Type type;
    const Node *node;
    Expr *first, *next;
    const Member *label;
    const Constant *named;
    union {
        uint64_t bits;
        bool statements_only;
        Text text;
        const struct Number *number;
        const Parameter *parameter;
        Binding *binding;
        const Member *member;
        const Variant *variant;
        Tag op;
        struct {
            Builtin op;
            const Type *target;
        } operation;
        Function *callee;
        bool reserved;
        MatchArm *arm;
        size_t arity;
        size_t chosen;
    } value;
};
typedef struct Mir Mir;
typedef struct VTable VTable;
enum { TABLE_SIZE, TABLE_ALIGNMENT, TABLE_ROOM, TABLE_DROP, TABLE_METHODS };
struct VTable {
    Type owner, object;
    size_t offset, count;
    Function **methods;
    VTable *next, *next_walked;
    // The package that the last walk which came by it was for.
    const struct Package *walked_for;
};
// What a body calls, or a table that it makes.
typedef struct ReachedBy ReachedBy;
struct ReachedBy {
    Function *function;
    VTable *table;
    ReachedBy *next;
};
typedef struct {
    Trait *trait;
    const Node *at;
    enum { DIRECT_EFFECT, TABLE_EFFECT, EXTERNAL_EFFECT } passing;
} UsedEffect;
typedef struct {
    UsedEffect *items;
    size_t count, direct, passed;
} Effects;
// The effects that `effect Web = {Clock, Net}` names, read when it is first named.
typedef struct {
    Effects effects;
    enum { SET_UNREAD, SET_WRONG, SET_READ } state;
} EffectSet;
// What a body puts in force by a `with`, and the effects it asks through what it keeps.
typedef struct Installed Installed;
struct Installed {
    const Binding *binding;
    const Node *at;
    Effects asks;
    const Installed *next;
};
typedef struct {
    const Function *declaration;
    Generics arguments;
} Contract;

typedef struct DestroyedMove DestroyedMove;
struct DestroyedMove {
    const Node *at;
    Type owner;
    const DestroyedMove *next;
};
struct Function {
    const char *name, *qualified;
    Package *package;
    Module *module;
    const Node *node;
    Type result, owner;
    Generics generics;
    Function *origin;
    // Of one that is no instance: those with other arguments than its own parameters.
    Interner *instances;
    const Contract *contract;
    size_t depth;
    const Node *called_at;
    Function *caller;
    Function *enclosing, *first_closure, *last_closure, *next_closure;
    size_t closure_count;
    // The values of the body that are in no part of it, as they are wrong or stand where none does.
    Expr *aside;
    Type callable;
    // NULL until its borrows are checked, which those of the body around it wait for.
    const struct ClosureFacts *facts;
    // Where the body moves a part out of a value with a destructor, the last first.
    const DestroyedMove *destroyed_moves;
    // Positions introduced by type arguments, counting the result before the parameters.
    size_t given_count;
    const size_t *given;
    size_t arity, index, impl_count;
    Binding *params;
    Expr *body;
    // What a closure's code needs in force and passes to nothing, which it captures all the same.
    Expr *held;
    const Installed *installed;
    Trait *trait, *effect_owner;
    Effects effects;
    const Implementation *implementation, *default_of;
    Intrinsic intrinsic;
    bool waits;
    // Of a closure, whether what takes it calls it again, so that it gives nothing it holds away.
    bool called_again;
    // Of a closure whose place states a wrong type for what it returns.
    bool misread_result;
    // Of a closure, whether it is told that its own type is wrong: by that of a parameter, or as
    // the function whose name it is made of does not fit the `fn` that it is given as.
    bool told_wrong;
    // Of an impl's function whose trait's, with the impl's arguments put in, holds an error: what
    // its result may refer to is not known.
    bool unheld;
    // A `misfit` is of another shape than its trait declares: its body is checked, and never run.
    // One that `calls_misread` calls a function whose signature holds an error: its body is
    // checked, and what it moves and lends is not.
    bool invalid, misfit, calls_misread, invalid_signature, invalid_value, unread_signature,
        missing_body, checking, reflecting, queued;
    // Of a `fn` type read before the fields of every struct are, whose sources are settled once
    // they are: the list that it stands in, and what it is with arguments put in, whose sources it
    // has.
    struct OpenFns *open;
    const Function *written;
    Function *next_open;
    Constant *constant;
    Mir *mir;
    struct Start *start;
    // In a check of several packages, for a walk of what one of them reaches.
    ReachedBy *reaches, **reaches_tail;
    const struct Package *walked_for;
    // Whether a ring of frames that it is in is told, and that its own is too large.
    bool ring_told, too_large_told;
    Function *next, *next_method, *next_body, *next_reached, *next_walked;
};

static inline bool run_job(Type type) {
    if (type.kind != MUT_REF || element_of(type)->kind != FUNCTION_TYPE) {
        return false;
    }
    const Function *job = signature_of(*element_of(type));
    return job->waits && !job->arity && job->result.kind == UNIT;
}
static inline bool c_function(const Function *f) {
    return f->node && f->node->kind == N_FN && tag_of(f->node, R_LINKAGE) == V_EXTERN;
}
static inline bool variadic_function(const Function *f) {
    return f->node->kind == N_FN && token_of(f->node, R_VARIADIC);
}
typedef struct {
    Syntax *syntax;
    const Node *field;
} OptionSetting;
struct Constant {
    const OptionSetting *setting;
    // What it says as a condition, by how many constants led to it.
    FollowedFacts *facts;
    const Item *item;
    Function *function;
    Constant *previous;
    Binding *scope;
    Function *enclosing;
    const Turn *turn;
    // Of a condition of a `comptime if`, what `is` binds in it, the last first, down to `scope`.
    const Binding *found;
    // Of a name that such a condition binds, where it is: the value is what the condition finds.
    const Token *finds;
    enum { UNCLASSIFIED, CLASSIFYING, TYPE_NAME, CONSTANT_VALUE } kind;
    enum { PENDING, EVALUATING, EVALUATED } state;
    // Of a name for a type.
    KeptType stands_for;
    struct NamedSymbol *symbols;
    // Whether it has no value for needing one that was being computed.
    bool circular;
    // Whether it is told that it needs itself.
    bool circular_told;
    struct Circle *circle;
    Type type;
    Expr *value;
    // Of one that is data of the program, where that is, and the references in it, which follow one
    // another in the program's.
    size_t offset;
    const struct Relocation *references;
    size_t reference_count;
};

typedef struct {
    enum { HEAP_BYTES, TEXT_BYTES, GLOBAL_BYTES } kind;
    const Expr *expr;
} DataSource;
typedef struct Relocation Relocation;
struct Relocation {
    size_t offset, target, addend;
    DataSource source;
    Layout layout;
    Relocation *next;
};

typedef struct DefaultTaken DefaultTaken;
struct DefaultTaken {
    const Implementation *impl;
    Function *method;
    DefaultTaken *next;
};

typedef struct IdentifiedType IdentifiedType;
struct IdentifiedType {
    Type type;
    IdentifiedType *next;
};

typedef struct Solution Solution;
// A search for what gives a type a trait: how many goals are open, and what was proven that rests
// on one of them.
typedef struct {
    size_t open;
    Solution *held;
} Proofs;

// The values that what is read names, in the order written.
typedef struct NamesInType {
    struct ValueRef *first, *last;
} NamesInType;
// Value arguments of fields and type names, before and after the declarations are complete.
typedef struct {
    struct NamedSymbol *last;
    Generics values;
    // Those of headers and bounds, which take none: each is computed for what is wrong with it.
    NamesInType in_headers;
} NamedValues;

// What of the declarations is read, each after those before it.
typedef enum {
    NOTHING_READ,
    // What each trait builds on, its circles cut.
    SUPERTRAITS_READ,
    // The fields of every struct and enum, and the references they hold, by which a `fn` type says
    // what its result borrows from.
    REFERENCES_READ,
    // Which types a value of each struct and enum holds, by which one is must-close.
    HOLDINGS_READ,
    // Every name that a declaration writes, so a value may be computed: before it, a type holds the
    // names of the values that are written in it.
    NAMES_READ,
    // The shape of each `impl`, by which a type is held to its bounds.
    IMPLS_READ
} Progress;

typedef struct OpenFns {
    Function *first, *last;
} OpenFns;

typedef struct {
    Program *program;
    DefaultTaken *defaults, **default_tail;
    // The types whose `id` was asked, each by its place.
    IdentifiedType *identified;
    Implementation *blocks, **block_tail;
    struct TypeUse *uses;
    struct ArgumentUse *arguments;
    struct StatedUse *stated_uses;
    Progress progress;
    bool untimed, discard_mir, several;
    // Of generic functions, for the values that the compiler runs as for the program.
    size_t instance_count;
    // Whether it is told that they are too many.
    bool is_full_told;
    // Each after those it is made of.
    OpenFns open_fns;
    LangItems lang;
    Function *functions, *entry, **tail, *builtin_methods, *text_eq, *drop_in_place;
    Function *bodies, **body_tail, *reached;
    size_t built, declared_records, constant_depth, constant_levels, effect_count, effect_queries;
    NamedValues named;
    Proofs proofs;
    size_t projection_depth;
    bool endless_projection;
    // What each one was found to be by the walk under way that others led to.
    Interner projected;
    struct Computing *computing;
    // Circular uses discovered in declarations, one per value.
    struct Circle *circles;
    bool circles_refused;
    // The types that are being read, the last first.
    const struct RunningType *types_running;
    // What build conditions ask, by the hash of its words.
    struct Question **questions;
    Machine *machine;
    Buffer constants;
    Relocation *relocations;
    VTable *tables;
    Interner tables_of, tables_at, texts;
    size_t count;
} Checked;
static inline bool has_read(const Checked *checked, Progress what) {
    return checked->progress >= what;
}
Type converted_type(const Expr *expr);
void show_text(Buffer *out, Text text);
void show_literal(Buffer *out, Type type, uint64_t bits);
uint64_t mask_of(Type type);
bool negative(Type type, uint64_t value);
uint64_t stored_bits(Type type, uint64_t value);
bool is_place(const Expr *value);
// Whether the name that `bound` binds, a pattern's `BOUND`, is a reference to what it matches.
bool binds_loan(const Expr *bound);
// Each expression stands at a node, whether a check or the lowering made it: a panic names its
// place.
Expr *new_expr(Arena *arena, const Node *node, ExprKind kind, Type type, Expr *first);
Tag assignment_op(Tag op);
bool check_packages(Program *program);
void check_all_grants(const Program *program);
// Reads what the program declares, before its bodies: false where nothing is left to check.
bool check_declarations(Checked *checked);
// Checks the bodies and lowers them, once `check_declarations` is through.
void check_all(Checked *checked);
const char *op_name(Tag op);
void dump_hir(const Checked *checked, Buffer *out);
