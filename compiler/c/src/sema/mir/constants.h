#pragma once
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/resolve/checker.h"

Expr *keep_result(Checker *c);
bool promotable(const Expr *e);
size_t promote(Checked *checked, const Expr *e);
Links sort_links(const Checked *checked);
// The place of the first link at `offset` or after it.
size_t first_link(Links links, size_t offset);
