#pragma once
#include "base/arena.h"
#include "base/intern.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

typedef struct Constant Constant;
typedef struct BuildCondition BuildCondition;
typedef struct FollowedFacts FollowedFacts;
typedef struct VTable VTable;
typedef struct ReachedBy ReachedBy;
typedef struct Installed Installed;
typedef struct DestroyedMove DestroyedMove;
typedef struct Function Function;
typedef struct PreludeItem PreludeItem;
typedef struct Item Item;
typedef struct Deprecation Deprecation;
typedef struct Guard Guard;
typedef struct Scope Scope;
typedef struct Bound Bound;
typedef struct Association Association;
typedef struct Implementation Implementation;
typedef struct ObjectType ObjectType;
typedef struct Solution Solution;
typedef struct Trait Trait;
typedef struct Machine Machine;
typedef struct Relocation Relocation;
typedef struct DefaultTaken DefaultTaken;
typedef struct IdentifiedType IdentifiedType;
typedef struct Checked Checked;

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
struct Installed {
    const struct Binding *binding;
    const Node *at;
    Effects asks;
    const Installed *next;
};
typedef struct {
    const Function *declaration;
    Generics arguments;
} Contract;
struct DestroyedMove {
    const Node *at;
    Type owner;
    const DestroyedMove *next;
};
// What starts a `gpu fn` that no other calls: a dispatch, or a draw for each corner, each pixel,
// each mesh or each task.
typedef enum { NOT_STARTED, S_COMPUTE, S_VERTEX, S_FRAGMENT, S_MESH, S_TASK } ShaderStage;

// A call of a `gpu fn` in another one.
typedef struct GpuCall GpuCall;
struct GpuCall {
    Function *callee;
    // As it is written, with the arguments of the call.
    Function *called;
    const Node *at;
    const GpuCall *next;
};
struct Function {
    const char *name, *qualified;
    Package *package;
    Module *module;
    const Node *node;
    Type result, owner;
    // Of a block of a group of number types, the trait that they alone have.
    Lang numbers;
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
    struct Expr *aside;
    Type callable;
    // NULL until its borrows are checked, which those of the body around it wait for.
    const struct ClosureFacts *facts;
    // Where the body moves a part out of a value with a destructor, the last first.
    const DestroyedMove *destroyed_moves;
    // Positions introduced by type arguments, counting the result before the parameters.
    size_t given_count;
    const size_t *given;
    // Which regions of its arguments are one, once a call of it was checked.
    const struct SameRegions *same;
    size_t arity, index, impl_count;
    struct Binding *params;
    struct Expr *body;
    // What a closure's code needs in force and passes to nothing, which it captures all the same.
    struct Expr *held;
    const Installed *installed;
    Trait *trait, *effect_owner;
    Effects effects;
    const Implementation *implementation, *default_of;
    Intrinsic intrinsic;
    bool waits;
    // Whether a panic in it names the line of its caller, which it is passed after all else.
    bool panics_at_caller;
    // Whether its result, as it is written, is known to be an `Option` or a `Result` before the
    // body is read, so that it is given by a `return`, and which.
    Lang gives;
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
    struct Mir *mir;
    struct Start *start;
    // In a check of several packages, for a walk of what one of them reaches.
    ReachedBy *reaches, **reaches_tail;
    const struct Package *walked_for;
    // Of a `gpu fn`, those that it calls, and of a walk through such calls the last that came by
    // it.
    const GpuCall *gpu_calls;
    size_t gpu_asked;
    // Of a `gpu fn`, what has to be the same for which threads, where that is known, and whether it
    // was asked for.
    const struct Uniformity *uniformity;
    bool uniform_asked;
    // What starts it, where a pipeline does.
    ShaderStage started;
    // Whether what is wrong with it for that is told.
    bool held_to_stage;
    // Whether it is started in groups of one thread.
    bool is_alone;
    Function *next_gpu;
    // Whether a ring of frames that it is in is told.
    bool ring_told;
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
// Where the body of `f` runs.
static inline Tag stage_of(const Function *f) {
    return f->constant                        ? V_COMPTIME
           : f->node && f->node->kind == N_FN ? tag_of(f->node, R_STAGE)
                                              : V_ANY;
}
// Whether it is a test or a bench: its body gives a status, which no source writes, and the library
// tells of an error that leaves it.
static inline bool is_run(const Function *f) {
    return f->node && f->node->kind == N_TEST;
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
    struct Binding *scope;
    Function *enclosing;
    const struct Turn *turn;
    // Of a condition of a `comptime if`, what `is` binds in it, the last first, down to `scope`.
    const struct Binding *found;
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
    struct Expr *value;
    // Of one that is data of the program, where that is, and the references in it, which follow one
    // another in the program's.
    size_t offset;
    const struct Relocation *references;
    size_t reference_count;
};

// An item of `core` that a file sees with no `use`.
struct PreludeItem {
    const Item *item;
    const PreludeItem *next;
};
typedef struct {
    const Item *items[LI_COUNT];
    const PreludeItem *prelude;
    // Whether one is told to be of another shape. A body is built by them, so none is checked then,
    // that of a value among them.
    bool wrong;
} LangItems;
struct Item {
    const char *name;
    const Token *at;
    Module *module;
    const Node *node;
    union {
        Function *function;
        Constant *constant;
        Trait *trait;
        EffectSet *set;
        Record *record;
    } value;
    Item *next;
};
struct Scope {
    Checked *checked;
    Guard *guards;
    struct Absent *absent;
    Deprecation *deprecated;
    struct Marker *markers;
    Package *package;
    const LangItems *lang;
    Item *first;
    Item *slots;
    size_t capacity;
    // Those that a name stands for here, in the order of the sources.
    Trait **traits;
    size_t trait_count;
};
struct Bound {
    Trait *trait;
    Generics args;
    // The associated types that a bound states, each with the parameter whose node declares it.
    // What an object states stands behind the arguments of its trait.
    Generics stated;
    const Node *at;
    Module *module;
    bool inherited, circular;
    Bound *next;
};
struct Association {
    const char *name;
    const Node *node;
    KeptType given;
    const Bound *declared_bounds;
    // Whether it is right by them, but for the references that they write.
    bool meets_bounds;
    Association *next;
};
struct Implementation {
    Module *module;
    const Node *node;
    Generics generics;
    Bound header;
    Association *associated;
    Function *methods;
    // The effects that the implementation of one asks through what it keeps.
    Effects effects;
    Implementation *next, *next_block;
};
struct Trait {
    const Item *item;
    Checked *checked;
    // Its associated types of each type that one was asked of.
    Interner projections;
    Lang lang;
    // An impl of it is written in its own package alone.
    bool sealed;
    Generics generics;
    Bound *supers;
    Function *methods, *functions;
    Implementation *impls, **impl_tail, *initial;
    ObjectType *objects;
    // `order` is its place among the effects of the program, or among the traits, and `read_by` the
    // last question of what a type holds that read it.
    size_t order, read_by;
    Solution **solutions;
};

typedef struct {
    enum { HEAP_BYTES, TEXT_BYTES, GLOBAL_BYTES } kind;
    const struct Expr *expr;
} DataSource;
struct Relocation {
    size_t offset, target, addend;
    DataSource source;
    Layout layout;
    Relocation *next;
};
struct DefaultTaken {
    const Implementation *impl;
    Function *method;
    DefaultTaken *next;
};
struct IdentifiedType {
    Type type;
    IdentifiedType *next;
};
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
struct Checked {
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
    // Whether the program that starts at `entry` has `std`.
    bool entry_holds_std;
    // Of generic functions, for the values that the compiler runs as for the program.
    size_t instance_count;
    // Whether it is told that they are too many.
    bool is_full_told;
    // Each after those it is made of.
    OpenFns open_fns;
    LangItems lang;
    Function *functions, *entry, **tail, *builtin_methods, *text_eq, *drop_in_place;
    Function *bodies, **body_tail, *reached;
    // The functions of the blocks of which nothing else is known.
    struct LoneFunction *lone_functions;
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
};
static inline bool has_read(const Checked *checked, Progress what) {
    return checked->progress >= what;
}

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
    // In a `gpu fn`, for which threads what it holds is the same.
    struct BoundSpread *spread;
    Binding *outer, *previous;
};
static inline bool extern_function(const Node *n) {
    return n->kind == N_FN && tag_of(n, R_LINKAGE) == V_EXTERN;
}

bool is_effect(const Trait *trait);
bool operation(const Function *f);
void enqueue(Checked *checked, Function *f);
bool has_receiver(const Function *f);
// How many parameters its declaration writes: those for its effects follow, and then the line that
// a panic in it names.
size_t written_arity(const Function *f);
void finish_body(Checked *checked, Function *f);
const char *module_path(Arena *arena, const Module *module);
const char *qualified_name(Arena *arena, const Checked *checked, const Module *module,
                           const char *identifier);
size_t name_hash(const char *name);

bool is_lang(Type type, Lang kind);
const Node *trait_item(const Trait *trait, const char *name);
