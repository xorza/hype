#pragma once
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/program.h"
#include "source/source.h"
#include "source/text.h"

typedef struct {
    const Function **queue;
    bool *seen;
    size_t count;
} Reached;

typedef enum { STANDALONE, LINKED } Runtime;
const Function *runtime_function(const Checked *checked, Intrinsic op);
void tell_function(Program *p, const Function *of, const char *level, Text message);
void refuse_function(Program *p, const Function *of, const char *before, const char *name,
                     const char *after);
bool reachable_functions(const Checked *checked, Reached *reached, Runtime mode);
void linked_entries(const Checked *checked, size_t *entries, const bool *reachable);
