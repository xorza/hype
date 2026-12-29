#pragma once
#include "sema/mir/paths.h"
#include "sema/types/regions.h"

typedef struct Lifetime Lifetime;
typedef struct Constraint Constraint;
typedef struct Loan Loan;
typedef struct Point Point;
typedef struct LiveRange LiveRange;
typedef struct Conflict Conflict;

struct Constraint {
    Lifetime *shorter;
    // What gives the value to the place, or NULL for what holds of any value of a type.
    const Instruction *at;
    Constraint *next;
};

// Edges run from a reference to every place that may keep it. An invariant
// position also carries writes back from the destination to the source.
struct Lifetime {
    Constraint *first, *last;
    Constraint *guarantees;
    // The last search of the body and the last of the signature's promises that met it.
    size_t visited, known;
    const Instruction *blame;
    Lifetime *next, *via;
    size_t slot, position;
};

struct Point {
    const Instruction *instruction;
    const Loan *live, *reached;
    bool activated, destroying;
    Conflict *conflicts;
};

struct LiveRange {
    Point *begin, *end;
    LiveRange *next;
};

typedef struct {
    Point *points;
    size_t count;
    bool destroying;
} Region;

// What a region of a source is to one of the result that depends on it.
typedef enum { TIE_NONE, TIE_OUTLIVES, TIE_SAME } Tie;

// `OUTLIVES_POINTER` is by a raw pointer made of the reference.
typedef enum { OUTLIVES_USE, OUTLIVES_RESULT, OUTLIVES_CONSTANT, OUTLIVES_POINTER } Escape;
struct Loan {
    Lifetime lifetime;
    Point *made;
    // What leads to the place lent: of one matched behind a pointer, to that pointer.
    const Projection *field;
    Escape escape;
    bool universal, reported_end;
    Loan *next;
};

typedef struct {
    const Local *local;
    size_t count;
    Lifetime *regions;
    LiveRange *live;
    const Instruction *reserved;
} LocalInfo;

// What a value of a type parameter in scope refers to, which the body does not see: such a value
// goes where a `dyn` or a `fn` hides it, and a call takes references out of it.
typedef struct {
    const Parameter *parameter;
    Lifetime *region;
} ParamRegion;

typedef struct {
    Arena *arena;
    Function *function;
    LocalInfo *locals;
    Region *regions;
    Syntax *syntax;
    Lifetime constant;
    const Instruction *at;
    Loan *first, **tail;
    struct RegionJoin *joins;
    ParamRegion *params;
    size_t param_count;
    size_t searches;
} Loans;

void liveness(Loans *loans, const Drop *drops);
void add_constraint(Loans *loans, Lifetime *longer, Lifetime *shorter, const Instruction *at);
void relate(Loans *loans, Lifetime *from, Lifetime *into, bool invariant, const Instruction *at);
Lifetime *place_lifetime(Loans *loans, size_t slot, const Projection *field, size_t position);
Lifetime *argument_lifetime(Loans *loans, Operand arg, size_t position);
Lifetime *new_lifetimes(Loans *loans, size_t count);
size_t reach(Loans *loans, Lifetime *start, const bool *through);
bool holds_parameter(Type type, const Parameter *parameter);
bool handed_parameter(const Function *f, const Parameter *parameter);
void assume_contract(Loans *loans, Contract contract);
Tie source_tie(const Binding *source, Type declared, Type type, size_t position, RegionInfo result);
void constrain_call(Loans *loans, const Instruction *call);
void check_signature(Loans *loans);
void check_effects(Loans *loans);

typedef struct ClosureUse ClosureUse;
struct ClosureUse {
    enum { ASK_PARAMETER, ASK_GIVEN, ASK_CAPTURE } kind;
    const Trait *effect;
    const Node *at;
    const char *name;
    size_t position;
    const ClosureUse *next;
};

// A region of what a closure captured, by its position in the closure's type, of what its `fn`
// gives or takes for a type parameter, by its position there, or of a type parameter of the
// function it is written in, by its place among `Loans.params`. That of the program's constant data
// outlives all, so none is longer.
typedef struct {
    enum { CAPTURED_REGION, GIVEN_REGION, PARAM_REGION, CONSTANT_REGION } kind;
    size_t position;
} ClosureRegion;
// That one of them outlives another in the closure's body.
typedef struct ClosureTie ClosureTie;
struct ClosureTie {
    ClosureRegion longer, shorter;
    const ClosureTie *next;
};
// What the check of a closure's borrows finds, for the body it is written in.
typedef struct ClosureFacts {
    const ClosureUse *asks;
    const ClosureTie *ties;
} ClosureFacts;
const ClosureFacts *closure_facts(const Function *closure);
const ClosureTie *given_ties(Loans *loans, Arena *scratch);
const Function *function_inside(Type type);
const ClosureUse *check_withs(Loans *loans, Arena *scratch);
void check_access(Loans *loans);
void check_kept_pointers(Loans *loans);
// That what the ADDRESS `loan` lends ends at `at`, with what outlives it.
void ended_value(const Loans *loans, const Instruction *loan, Escape escape, const Node *at);
