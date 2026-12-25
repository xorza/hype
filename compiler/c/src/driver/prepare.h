#pragma once
#include "sema/hir.h"

bool prepare(Checked *checked);
void dump_checked(const Checked *checked, Dump form, Buffer *out);
