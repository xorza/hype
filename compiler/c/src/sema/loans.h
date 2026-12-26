#pragma once
#include "paths.h"
#include "regions.h"

typedef struct Lifetime Lifetime;
typedef struct Constraint Constraint;
typedef struct Loan Loan;
typedef struct Point Point;
typedef struct LiveRange LiveRange;
typedef struct Conflict Conflict;

struct Constraint {
    Lifetime *shorter;
    const Instruction *at;
    Constraint *next;
};

// Edges run from a reference to every place that may keep it. An invariant
// position also carries writes back from the destination to the source.
struct Lifetime {
    Constraint *first, *last;
    Constraint *guarantees;
    const Lifetime *visited, *known;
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

typedef struct Live Live;
struct Live {
    size_t slot;
    bool defined, incoming, outgoing;
    Live *next;
};
typedef struct {
    Live *locals;
    Point *points;
    size_t count;
    bool destroying;
} Region;

typedef enum { OUTLIVES_USE, OUTLIVES_RESULT, OUTLIVES_CONSTANT } Escape;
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

typedef struct {
    const Parameter *parameter;
    Lifetime *lent, *taken;
} ParamRegions;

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
    ParamRegions *params;
    size_t param_count;
} Loans;

void liveness(Loans *loans, const Drop *drops);
void add_constraint(Loans *loans, Lifetime *longer, Lifetime *shorter, const Instruction *at);
void relate(Loans *loans, Lifetime *from, Lifetime *into, bool invariant, const Instruction *at);
Lifetime *place_lifetime(Loans *loans, size_t slot, const Projection *field, size_t position);
Lifetime *argument_lifetime(Loans *loans, Operand arg, size_t position);
Lifetime *new_lifetimes(Loans *loans, size_t count);
void reach(Lifetime *start, const bool *through);
bool holds_parameter(Type type, const Parameter *parameter);
bool handed_parameter(const Function *f, const Parameter *parameter);
void assume_contract(Loans *loans, Contract contract);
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
const Function *function_inside(Type type);
const ClosureUse *check_withs(Loans *loans, Arena *scratch);
void check_access(Loans *loans);
