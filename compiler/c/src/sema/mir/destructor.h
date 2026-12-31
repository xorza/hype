#pragma once
#include "sema/program/checked.h"

void drop_method(Checked *checked, Function *drop);
void expand_destructors(Checked *checked, Function *f);
