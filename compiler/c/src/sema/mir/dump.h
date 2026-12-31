#pragma once
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "source/text.h"

// A program whose bodies are dumped. Those of HIR show no link, so none is sorted for them.
typedef struct {
    const Checked *checked;
    Links links;
} Dumped;
// Appends the text of a body, or nothing for one the dump leaves out.
typedef void DumpBody(const Dumped *dumped, Buffer *out, const Function *f);

void dump_hir(const Checked *checked, Buffer *out);
void dump_mir(const Checked *checked, Buffer *out);
