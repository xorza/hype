#pragma once
#include "sema/program/checked.h"

void check_body(Checked *checked, Function *f);
void finish_body(Checked *checked, Function *f);
void check_bodies(Checked *checked, Function *first);

// Reads what the program declares, before its bodies: false where nothing is left to check.
bool check_declarations(Checked *checked);
// Checks the bodies and lowers them, once `check_declarations` is through.
void check_all(Checked *checked);
