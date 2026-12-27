#pragma once
#include "sema/drive/check.h"

// A value that is named, as one step of a circle.
typedef struct Step Step;
struct Step {
    const Item *item;
    const Module *module;
    const Node *at;
    // Where the type of a field names it: its struct, and what is needed that holds one.
    const Record *layout;
    Type held_by;
    const Step *next;
};
// Values that need each other.
typedef struct Circle Circle;
struct Circle {
    const Step *steps;
    Circle *next;
    // The one that is told of, where it is.
    const Step *told;
};
// What a value needs that waits on one around it, after the values of `steps`: `name`, a name for a
// type, or `record`, of which a value of `held_by` holds one.
typedef struct Awaited {
    const Constant *name;
    const Record *record;
    Type held_by;
    const Step *steps;
} Awaited;
// A value with one that a name for a type names in its declaration, which what writes the name
// needs.
typedef struct Brought Brought;
struct Brought {
    const Constant *constant;
    Module *module;
    const Node *at;
    const Brought *next;
};

typedef struct Callee Callee;
struct Callee {
    Function *function;
    Callee *next;
};
typedef struct Computing Computing;
struct Computing {
    Computing *outer;
    // The struct whose field needs the value, where one does.
    Record *layout;
    Step step;
    // The struct that the value's own body names, or that of a value it needs, where it is one
    // whose field needs the value: `circles` are told of where the body holds a value of it, and
    // else once nothing else is wrong with either.
    Record *needed;
    Circle *circles;
    const Awaited *awaited;
    // How many errors are of the declarations that its own body names.
    size_t errors_elsewhere;
    // The functions that its own body calls: with one that is wrong, nothing is computed.
    Callee *callees;
    // Whether its own body is being checked, whether that names `needed`, whether it needs a value
    // around it, which is computed already, whether one through which it needs itself is wrong,
    // whether its own body names one that is wrong, which is told of there, whether its own body
    // is, whether that names one that needs itself, and whether `awaited` is of a value that was
    // computed before.
    bool own_body, named_here, needs_outer, in_doubt, names_wrong, wrong, names_circular,
        names_awaiting;
};

// The value `item` as it is named at `at`.
Step step_to(const Checker *c, const Item *item, const Node *at);
// Tells, once, that the value `item`, named at `at`, needs itself.
void tell_circular(Syntax *syntax, const Item *item, const Node *at);
// Keeps a circle until the structs that hold themselves are refused: through a field that is
// refused for that, whether a value needs itself is not known.
void note_circle(Checked *checked, Circle circle);
void tell_circles(Checked *checked);
// The circle of `v`, which is being computed and needs a value of `held_by`, that holds one of the
// struct whose field names it, or the name for a type that does where `held_by` is unknown.
Circle circle_through(const Checked *checked, const Computing *v, Type held_by);
// Whether what is read is the type that a name for one names.
bool reads_name(const Checked *checked);
// Whether the fields of `record` wait on a value that is being computed.
bool awaits_value(const Checked *checked, const Record *record);
// Has the circle be told of that needing `record`, whose fields wait on a value that is being
// computed, closes: `false` where that hangs on what else is wrong with it. A value of `held_by`,
// which is needed, holds one of `record`.
bool field_cycle(Checked *checked, Record *record, Type held_by);
// Tells of the circle that naming `name`, a name for a type that is being read, closes, if a value
// it names waits on it.
bool name_cycle(Checked *checked, const Constant *name);
// Tells of the circle that naming the value `item`, which is being computed, at `at` closes.
void value_cycle(Checker *c, const Item *item, const Node *at);
// Tells of the circle that naming `constant` at `at` closes, which is computed, and needs what
// still waits on a value.
void name_awaiting(Checker *c, const Constant *constant, const Node *at);
// Does so for the values that `name`, a name for a type that is read, names.
void name_brought(Checker *c, const Constant *name);
