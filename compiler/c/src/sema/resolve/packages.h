#pragma once
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "source/source.h"

bool check_packages(Program *program);
void check_all_grants(const Program *program);
void note_effect_use(const Function *user, const Item *effect, Span at);
