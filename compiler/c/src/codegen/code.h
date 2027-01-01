#pragma once
#include "codegen/abi.h"
#include "codegen/image.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "source/text.h"
#include "target/platform.h"

// Where the code finds what lies beside it, each as far from the code as in memory, where the image
// may keep it at another distance. One before the code wraps below zero.
typedef struct {
    size_t data, state;
    // The list of the addresses that a start on Linux moves, or `UNPLACED` where there is none.
    size_t moved;
    // The slot of each import, by its number.
    size_t *imports;
} Sites;

// What the emitter of either processor holds. A rule that both follow, as how a value is passed or
// what a panic says, is a function of it.
typedef struct {
    Buffer *out;
    const Link *link;
    Sites sites;
    // Where each function starts, and each block of `function`.
    size_t *entries, *blocks;
    const Function *function, *panic_lock;
    // How C calls `function`, or `NULL` where it does not.
    const CCall *callback;
    Buffer message;
    // Whether a conversion asks if its value fits: a check that fails clears a register, and none
    // panics.
    bool is_asked;
} Code;

#define NOT_MOVED "the system does not let the program write its own addresses\n"

Code code_for(Buffer *out, const Link *link, Sites sites);
static inline Target code_target(const Code *c) {
    return c->link->checked->program->target;
}
// Whether the C library starts the program and calls it, which is so on Linux where one is linked.
static inline bool started_by_libc(const Code *c) {
    return code_target(c).os == OS_LINUX && c->link->imports.count;
}
void begin_function(Code *c, const Function *f);
// After the last function: what the runtime does by itself is done by the C library that is linked.
void end_functions(const Code *c);
// Whether a function is given the address of what the parameter holds, to copy it from there.
bool given_by_address(const Function *f, size_t param);
// What a call from Hype passes. A receiver that is found by a table is its address.
Operand passed_argument(const Instruction *call, size_t index);
const size_t *import_slot(const Code *c, const Function *f);
// What a check that fails calls before it panics, or `NULL`.
const Function *lock_before(const Code *c, Trap trap);
// The call that tells of a check that fails where its caller's line is named, and `false` of any
// other.
bool told_by_call(const Code *c, const Instruction *check, Instruction *call);
Text panic_line(Code *c, const Instruction *i, Trap trap);
void tell_no_code(const Code *c, const Function *f);
