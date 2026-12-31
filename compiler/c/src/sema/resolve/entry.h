#pragma once
#include "checker.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "syntax/token.h"

typedef struct {
    const char *name;
    Function *start;
    uint32_t count;
    bool draws;
} Test;

typedef struct Start Start;

struct Start {
    Type *implementations;
    Test test;
};

void check_entry(Checker *c, Function *f, const Token *at);
