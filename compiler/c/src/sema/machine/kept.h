#pragma once
#include "sema/hir/hir.h"
#include "sema/program/checked.h"

Expr *keep_result(Checked *checked, const Function *f);
