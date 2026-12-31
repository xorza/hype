#include "table.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "mir.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/dynamic.h"
#include "sema/types/type.h"
#include <stdlib.h>

VTable *prepare_table(Checked *checked, const Function *caller, Instruction *i) {
    const bool owning = i->at->kind == OWN;
    Type object = owning ? i->at->type : *element_of(i->at->type);
    Type owner = owning ? i->args[0].type : *element_of(i->args[0].type);
    // The thread bounds restrict which values may be erased, not the methods they call.
    object.threads = LOCAL_ONLY;
    if (owner.kind == DYN_TYPE) {
        owner.threads = LOCAL_ONLY;
        if (same_type(owner, object)) {
            i->kind = COPY;
            return NULL;
        }
        size_t slot = table_count(owner);
        const Bound *sup = object_supertrait(owner, object_bound(object));
        for (const Bound *b = object_bound(owner)->next; b; b = b->next, slot++) {
            if (b == sup) {
                i->kind = UPCAST_TYPE;
                i->data.constant = slot * 8;
                return NULL;
            }
        }
        if (caller->module->syntax->error_count) {
            return NULL;
        }
        abort();
    }
    Arena *arena = checked->program->arena;
    const VTable *old = checked->tables;
    VTable *table = table_for(checked, object, owner);
    i->data.table = table;
    if (old == checked->tables || !bound_if_any(object)) {
        return table;
    }
    // Each bound already includes its transitive supertraits. Reserve all their tables
    // before writing relative offsets so a diamond shares the table of its base.
    for (const Bound *b = object_bound(object)->next; b; b = b->next) {
        (void)table_for(checked, object_type(arena, *b), owner);
    }
    for (const VTable *t = checked->tables; t != old; t = t->next) {
        size_t slot = t->count;
        for (const Bound *b = object_bound(t->object)->next; b; b = b->next, slot++) {
            const VTable *sup = find_table(checked, object_type(arena, *b), owner);
            if (!sup) {
                abort();
            }
            unsigned char *data = (unsigned char *)checked->constants.data + t->offset;
            write_bits(data + slot * 8, 8, sup->offset - t->offset);
        }
    }
    return table;
}
