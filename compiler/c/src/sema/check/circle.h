#pragma once
#include "sema/drive/check.h"

// A value that is named, as one step of a circle.
typedef struct {
    const Item *item;
    const Module *module;
    const Node *at;
} Step;
typedef struct Circle Circle;
struct Circle {
    Step first;
    Circle *next;
    bool direct;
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
    // How many errors are of the declarations that its own body names.
    size_t errors_elsewhere;
    // The functions that its own body calls: with one that is wrong, nothing is computed.
    Callee *callees;
    // Whether its own body is being checked, whether that names `needed`, whether it needs a value
    // around it, which is computed already, whether one through which it needs itself is wrong,
    // whether its own body names one that is wrong, which is told of there, whether its own body
    // is and whether that names one that needs itself.
    bool own_body, named_here, needs_outer, in_doubt, names_wrong, wrong, names_circular;
};

// Tells, once, that the value `item`, named at `at`, needs itself.
void tell_circular(Syntax *syntax, const Item *item, const Node *at);
// A declaration can be reached through several fields. Report its earliest circular use.
void note_circle(Checked *checked, Step first);
void tell_circles(Checked *checked);
// Whether the fields of `record` wait on a value that is being computed.
bool awaits_value(const Checked *checked, const Record *record);
bool field_cycle(Checked *checked, Record *record);
typedef struct RunningType RunningType;
// A type that is being read, as something first named it: what a `comptime` binding `name`s or an
// `impl` gives for one, or the default of a parameter, which has none.
struct RunningType {
    // The one that asked for it.
    const RunningType *outer;
    const char *name;
    // Where it is declared, by which the first of a circle is chosen.
    const Module *module;
    Span at;
    // The value that was being computed as it was begun.
    const Computing *read_in;
};
void begin_type(Checked *checked, RunningType *type);
void end_type(Checked *checked, const RunningType *type);
// Tells of the circle that naming `type`, which is being read, closes.
void type_cycle(Checked *checked, const RunningType *type);
// Tells of the circle that naming the value `item`, which is being computed, at `at` closes.
void value_cycle(Checker *c, const Item *item, const Node *at);
