#include "paths.h"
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
        return (Found){local, true};
    }
    Found parent = find_path(local, field->parent);
    if (field->kind != FIELD_PATH) {
        return (Found){parent.path, false};
    }
    if (!parent.exact) {
        return parent;
    }
    Path *inner = inner_path(parent.path, field->member);
    return inner ? (Found){inner, true} : (Found){parent.path, false};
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
    const Member *member = field->member;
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
static size_t number(Path **paths, Path *p, size_t index) {
    p->index = index;
    paths[index++] = p;
    for (Path *child = p->inner; child; child = child->sibling) {
        index = number(paths, child, index);
    }
    p->end = index;
    return index;
}
void collect_paths(Flow *flow) {
    const Mir *mir = flow->function->mir;
    flow->locals = NEW(flow->scratch, Path, mir->count);
    memset(flow->locals, 0, mir->count * sizeof(Path));
    flow->count = mir->count;
    for (const Local *l = mir->locals; l; l = l->next) {
        flow->locals[l->slot].local = l;
    }
    for (const BasicBlock *block = mir->blocks; block; block = block->next) {
        for (const Instruction *i = block->first; i; i = i->next) {
            // The end of a must-close field is an error, told of the field alone.
            if (i->field &&
                (i->kind == DEINIT || (i->kind == DESTROY && must_close(i->args[0].type)))) {
                (void)record_path(flow, &flow->locals[i->dest], i->field);
            }
            for (size_t n = 0; n < input_count(i); n++) {
                const Operand arg = i->args[n];
                if (arg.moving && arg.field) {
                    (void)record_path(flow, &flow->locals[arg.slot], arg.field);
                }
            }
        }
    }
    flow->paths = (Path **)NEW(flow->scratch, Path *, flow->count);
    size_t index = 0;
    for (size_t i = 0; i < mir->count; i++) {
        index = number(flow->paths, &flow->locals[i], index);
    }
    assert(index == flow->count);
    flow->drops = NEW(flow->scratch, Drop, mir->block_count);
    memset(flow->drops, 0, mir->block_count * sizeof(Drop));
}
