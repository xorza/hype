#include "check.h"
#include "instance.h"
#include "mir.h"
#include "traits.h"
#include <assert.h>

typedef struct {
    Arena *arena;
    Generics args;
    BasicBlock *blocks;
} Instance;

static const Projection *projected(const Instance *in, const Projection *field) {
    if (!field) {
        return NULL;
    }
    Projection *path = NEW(in->arena, Projection, 1);
    *path = *field;
    path->parent = projected(in, field->parent);
    path->container = substitute(in->arena, in->args, field->container);
    if (field->kind == FIELD_PATH) {
        path->member = &path->container.record->members[field->member->index];
        path->offset = path->member->offset + (path->parent ? path->parent->offset : 0);
    }
    return path;
}
static Operand argument(const Instance *in, Operand arg) {
    arg.type = substitute(in->arena, in->args, arg.type);
    arg.field = projected(in, arg.field);
    if (arg.parameter) {
        const Argument *value = argument_for(in->args, arg.parameter);
        assert(value);
        arg.parameter = value->symbol;
        arg.value = value->bits;
    }
    return arg;
}
static Function *called(const Instance *in, Function *f) {
    if (!f || !f->origin) {
        return f;
    }
    Generics args = substitute_arguments(in->arena, in->args, f->generics);
    return function_instance(in->arena, f->origin, args);
}
static Instruction *instruction(const Instance *in, const Instruction *source) {
    Instruction *i = NEW(in->arena, Instruction, 1);
    *i = *source;
    if (i->at) {
        Expr *at = NEW(in->arena, Expr, 1);
        *at = *source->at;
        at->type = substitute(in->arena, in->args, at->type);
        i->at = at;
    }
    i->field = projected(in, source->field);
    i->callee = called(in, source->callee);
    if (source->args) {
        const size_t count = input_count(source);
        i->args = NEW(in->arena, Operand, count);
        for (size_t j = 0; j < count; ++j) {
            i->args[j] = argument(in, source->args[j]);
        }
    } else {
        i->left = argument(in, source->left);
        i->right = argument(in, source->right);
        i->third = argument(in, source->third);
    }
    if (i->target) {
        i->target = &in->blocks[i->target->id];
    }
    if (i->other) {
        i->other = &in->blocks[i->other->id];
    }
    return i;
}

static Mir *body(Arena *arena, const Function *f) {
    const Mir *template = f->origin->mir;
    Instance in = {.arena = arena,
                   .args = f->generics,
                   .blocks = NEW(arena, BasicBlock, template->block_count)};
    Mir *mir = NEW(arena, Mir, 1);
    *mir = (Mir){.has_moves = template->has_moves};
    for (const Local *l = template->locals; l; l = l->next) {
        add_local(arena, mir, substitute(arena, in.args, l->type), l->name);
    }
    for (const BasicBlock *source = template->blocks; source; source = source->next) {
        BasicBlock *block = &in.blocks[source->id];
        *block = (BasicBlock){0};
        append_block(mir, block);
        for (const Instruction *i = source->first; i; i = i->next) {
            append_instruction(block, instruction(&in, i));
        }
    }
    return mir;
}
static void too_deep(Arena *arena, const Function *caller, const Instruction *i) {
    const Function *root = caller;
    while (root->caller && root->caller->origin) {
        root = root->caller;
    }
    const char *name = i->callee->origin->name;
    const Function *stated = i->at->kind == CALL ? i->at->value.callee : NULL;
    const char *called_name = stated && stated->origin ? stated->origin->name : name;
    Note *again = NEW(arena, Note, 1);
    *again = (Note){&caller->module->syntax.file, span_of(i->at->node),
                    combine(arena, "an instance of `", name, "` is made here")};
    const bool same_module = root->caller && root->caller->module == caller->module;
    diagnose(
        &caller->module->syntax,
        (Problem){.span = again->span,
                  .text = combine(
                      arena, "this call makes an instance of `", called_name,
                      caller->depth >= 128
                          ? "` deeper than the 128 instances a program may make inside one another"
                          : "` whose arguments are written with more than 65536 types"),
                  .note_file = &caller->module->syntax.file,
                  .note_span = same_module ? span_of(root->called_at) : again->span,
                  .more_notes = again,
                  .note_count = same_module ? 1U : 0U,
                  .note = again->text});
}
void instantiate_body(Checked *checked, Function *f) {
    if (!f->mir && f->origin->per_instance && !f->origin->invalid) {
        check_body(checked, f);
        lower_body(checked, f);
    } else if (!f->mir && f->origin->mir) {
        f->body = f->origin->body;
        f->mir = body(checked->program->arena, f);
        finish_body(checked, f);
    }
}
void specialize(Checked *checked) {
    Arena *arena = checked->program->arena;
    for (Function *caller = checked->functions; caller; caller = caller->next) {
        if (caller->origin) {
            instantiate_body(checked, caller);
        }
        if (!caller->mir || (caller->generics.count && !caller->origin)) {
            continue;
        }
        for (const BasicBlock *b = caller->mir->blocks; b; b = b->next) {
            Function *callee = b->last->callee;
            if (callee && callee->trait) {
                if (lower_operator(checked, caller->mir, b->last)) {
                    continue;
                }
                Function **pending = checked->tail;
                callee = resolve_method(arena, callee);
                if (*pending) {
                    check_bodies(checked, *pending);
                    lower(checked, *pending);
                }
                b->last->callee = callee;
            }
            if (!callee || !callee->origin || callee->index != SIZE_MAX) {
                continue;
            }
            if (caller->depth >= 128 || argument_types(callee->generics) > TYPE_LIMIT) {
                caller->invalid = true;
                too_deep(arena, caller, b->last);
                continue;
            }
            callee->depth = caller->depth + 1;
            callee->caller = caller;
            callee->called_at = b->last->at->node;
            enqueue(checked, callee);
        }
    }
}
