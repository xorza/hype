#pragma once
#include "check.h"

typedef struct Test Test;
struct Test {
    const char *name;
    Function *start;
    uint32_t count;
    bool draws, has_effects;
};

void check_entry(Checker *c, Function *f, const Token *at);
void start_entries(Checked *checked);
