#pragma once
#include "program.h"

typedef struct {
    Package *package;
    Module **tail;
    Omitted **skipped;
} ModuleList;

ModuleList module_list(Package *package);
bool omitted(const Syntax *s);
void blank_halves(Syntax *s);
void known_module(ModuleList *list, Syntax syntax, const char *name);
