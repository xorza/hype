#include "paths.h"
#include "base/arena.h"
#include "mir.h"
#include "sema/program/ty.h"
#include "sema/types/variance.h"
#include <assert.h>
#include <string.h>

Path *inner_path(const Path *path, const Member *member) {
    for (Path *p = path->inner; p; p = p->sibling) {
        if (member->index == p->member->index) {
            return p;
        }
    }
    return NULL;
}
Found find_path(Path *local, const Projection *field) {
    if (!field) {
        return (Found){.path = local, .exact = true};
    }
    Found parent = find_path(local, field->parent);
    if (field->kind != FIELD_PATH) {
        return (Found){.path = parent.path, .exact = false};
    }
    if (!parent.exact) {
        return parent;
    }
    Path *inner = inner_path(parent.path, field->step.member);
    return inner ? (Found){.path = inner, .exact = true}
                 : (Found){.path = parent.path, .exact = false};
}
// Whether any part of what is dropped may hold a value.
bool may_drop(const Drop *drop) {
    for (size_t i = 0; i < drop->count; i++) {
        if (may_hold(drop->states[i])) {
            return true;
        }
    }
    return false;
}
static Path *record_path(Flow *flow, Path *local, const Projection *field) {
    if (!field) {
        return local;
    }
    if (field->kind != FIELD_PATH) {
        return NULL;
    }
    Path *outer = record_path(flow, local, field->parent);
    if (!outer) {
        return NULL;
    }
    const Member *member = field->step.member;
    Path **slot = &outer->inner;
    while (*slot && (*slot)->member->index < member->index) {
        slot = &(*slot)->sibling;
    }
    if (!*slot || (*slot)->member->index != member->index) {
        Path *p = NEW(flow->scratch, Path, 1);
        *p = (Path){.member = member, .sibling = *slot};
        *slot = p;
        flow->count++;
    }
    return *slot;
}
static Path *root(Flow *flow, size_t slot) {
    Path **path = &flow->locals[slot];
    if (!*path) {
        *path = NEW(flow->scratch, Path, 1);
        **path = (Path){0};
        ++flow->count;
    }
    return *path;
}
static size_t number(Path **paths, Path *p, const Local *local, size_t index) {
    p->local = local;
    p->index = index;
    paths[index++] = p;
    for (Path *child = p->inner; child; child = child->sibling) {
        index = number(paths, child, local, index);
    }
    p->end = index;
    return index;
}
void collect_paths(Flow *flow) {
    const Mir *mir = flow->function->mir;
    // A read can meet an empty place only after a move, a deinitialization or a drop.
    flow->locals = (Path **)NEW(flow->scratch, Path *, mir->count);
    memset((void *)flow->locals, 0, mir->count * sizeof(*flow->locals));
    for (const BasicBlock *block = mir->blocks; block; block = block->next) {
        for (const Instruction *i = block->first; i; i = i->next) {
            if (i->kind == DEINIT || i->kind == DESTROY) {
                Path *local = root(flow, i->dest);
                // Only a must-close drop needs the state of that field alone.
                if (i->field && (i->kind == DEINIT || must_close(i->type))) {
                    (void)record_path(flow, local, i->field);
                }
            }
            for (size_t n = 0; n < i->arg_count; n++) {
                const Operand arg = i->args[n];
                if (arg.moving && arg.slot != SIZE_MAX) {
                    (void)record_path(flow, root(flow, arg.slot), arg.field);
                }
            }
        }
    }
    flow->paths = (Path **)NEW(flow->scratch, Path *, flow->count);
    size_t index = 0;
    for (const Local *local = mir->locals; local; local = local->next) {
        if (flow->locals[local->slot]) {
            index = number(flow->paths, flow->locals[local->slot], local, index);
        }
    }
    assert(index == flow->count);
    flow->drops = NEW(flow->scratch, Drop, mir->block_count);
    memset(flow->drops, 0, mir->block_count * sizeof(Drop));
}
