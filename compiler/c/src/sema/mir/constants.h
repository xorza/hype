#pragma once
#include "sema/hir/hir.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"

bool promotable(const Expr *e);
size_t promote(Checked *checked, const Expr *e);
// A literal, whose text is among the constants of the program.
Operand literal_operand(Checked *checked, const Expr *e);
Links sort_links(const Checked *checked);
// The place of the first link at `offset` or after it.
size_t first_link(Links links, size_t offset);

Relocation *relocate(Checked *checked, size_t offset, size_t target, DataSource source,
                     Layout layout);
