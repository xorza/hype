#pragma once
#include "base/arena.h"
#include "sema/borrowck/same_regions.h"
#include "sema/mir/mir.h"
#include "sema/mir/paths.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/node.h"
#include "syntax/token.h"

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
    // Its place among all of the body.
    size_t id;
    Constraint *first, *last;
    Constraint *guarantees;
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

// The regions of a body and what each has to outlive. It is whole before anything is asked of it:
// what checks the body takes it as `const`.
typedef struct {
    // What outlives the check lies in `arena`, types among it, and all that it works on in the
    // other.
    Arena *arena, *scratch;
    Function *function;
    LocalInfo *locals;
    Region *regions;
    Syntax *syntax;
    Lifetime constant;
    Loan *first, **tail;
    ParamRegion *params;
    size_t param_count;
    size_t region_count;
} Loans;

void add_constraint(Loans *loans, Lifetime *longer, Lifetime *shorter, const Instruction *at);
void relate(Loans *loans, Lifetime *from, Lifetime *into, bool invariant, const Instruction *at);
// The region at `position` of a place, for what `at` does with it: those that the type of a field
// makes one are related by that.
Lifetime *place_lifetime(Loans *loans, size_t slot, const Projection *field, size_t position,
                         const Instruction *at);
Lifetime *argument_lifetime(Loans *loans, Operand arg, size_t position, const Instruction *at);
// The same of a body whose regions are all related.
const Lifetime *place_region(const Loans *loans, size_t slot, const Projection *field,
                             size_t position);
const Lifetime *argument_region(const Loans *loans, Operand arg, size_t position);
Lifetime *new_lifetimes(Loans *loans, size_t count);
// What `arguments` says of its regions, kept in `kept` for each that asks: `at` is told where one
// of its bounds is met for one reference alone.
const SameRegions *kept_same(Loans *loans, const SameRegions **kept, Generics arguments,
                             const Instruction *at);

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
const Function *function_inside(Type type);

void check_loans(const Flow *paths);
