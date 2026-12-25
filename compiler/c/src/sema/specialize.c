#include "check.h"
#include "dynamic.h"
#include "instance.h"
#include "mir.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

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
    if (i->kind == INVOKE && i->method_slot) {
        assert(i->at);
        assert(i->at->kind == CALL_FN);
        assert(i->args);
        const Type receiver = i->args[0].type;
        i->callee = reference(receiver) ? receiver.element->signature : receiver.signature;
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
static void too_deep(Arena *arena, const Function *caller, const Function *callee,
                     const Instruction *i) {
    const Function *root = caller;
    while (root->caller && root->caller->origin) {
        root = root->caller;
    }
    const char *name = caller->origin ? caller->origin->name : callee->origin->name;
    const Function *stated = i->at->kind == CALL ? i->at->value.callee : NULL;
    const char *called_name =
        stated && stated->origin ? stated->origin->name : callee->origin->name;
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
void note_instance(const Function *f, size_t first) {
    Syntax *s = &f->module->syntax;
    if (first == s->problem_count) {
        return;
    }
    const Function **path = (const Function **)NEW(s->arena, const Function *, f->depth + 1);
    size_t depth = 0;
    for (const Function *at = f->caller; at && at->origin && at->caller; at = at->caller) {
        assert(depth < f->depth);
        path[depth++] = at;
    }
    Note *chain = NEW(s->arena, Note, depth + 1);
    chain[0] = (Note){.text = combine(s->arena, "found in the instance `", f->name, "`")};
    if (f->caller) {
        chain[0].file = &f->caller->module->syntax.file;
        chain[0].span = span_of(f->called_at);
    } else if (f->called_at && f->default_of) {
        chain[0].file = &f->default_of->module->syntax.file;
        chain[0].span = span_of(f->called_at);
    }
    size_t count = 1;
    while (depth) {
        const Function *at = path[--depth];
        const Source *file = &at->caller->module->syntax.file;
        const Span span = span_of(at->called_at);
        size_t i = 1;
        while (i < count && (chain[i].file != file || chain[i].span.start != span.start ||
                             chain[i].span.end != span.end)) {
            ++i;
        }
        if (i == count) {
            chain[count++] = (Note){
                .file = file,
                .span = span,
                .text = combine(s->arena, "an instance of `", at->origin->name, "` is made here")};
        }
    }
    for (size_t i = first; i < s->problem_count; ++i) {
        Problem *issue = &s->problems[i];
        if (issue->warning.length) {
            continue;
        }
        if (issue->note_count) {
            Note *notes = NEW(s->arena, Note, issue->note_count + count);
            memcpy(notes, issue->more_notes, issue->note_count * sizeof(*notes));
            memcpy(notes + issue->note_count, chain, count * sizeof(*notes));
            issue->more_notes = notes;
        } else {
            issue->more_notes = chain;
        }
        issue->note_count += count;
    }
}
void instantiate_body(Checked *checked, Function *f) {
    if (!f->mir && f->trait) {
        const Lang lang = f->trait->lang;
        if (lang == LI_SHOW && !f->origin->mir) {
            show_method(checked, f);
        } else if (lang >= LI_ADD && lang <= LI_ORD) {
            operator_method_body(checked, f);
        }
    }
    if (!f->mir && f->origin->per_instance && !f->origin->invalid) {
        const size_t first = f->module->syntax.problem_count;
        check_body(checked, f);
        lower_body(checked, f);
        if (!f->caller || !f->caller->constant || !f->caller->origin ||
            f->module != f->caller->module) {
            note_instance(f, first);
        }
    } else if (!f->mir && f->origin->mir) {
        f->body = f->origin->body;
        f->mir = body(checked->program->arena, f);
        finish_body(checked, f);
    }
}
static void request(Checked *checked, Function *caller, Function *callee, const Instruction *at) {
    if (!callee || !callee->origin || callee->index != SIZE_MAX) {
        return;
    }
    if (caller->depth >= 128 || argument_types(callee->generics) > TYPE_LIMIT) {
        caller->invalid = true;
        too_deep(checked->program->arena, caller, callee, at);
        return;
    }
    callee->depth = caller->depth + 1;
    callee->caller = caller;
    callee->called_at = at->at->node;
    enqueue(checked, callee);
}
static void pending_bodies(Checked *checked, Function *first) {
    if (first) {
        check_bodies(checked, first);
        lower(checked, first);
    }
}
void specialize(Checked *checked) {
    Arena *arena = checked->program->arena;
    for (Function *caller = checked->functions; caller; caller = caller->next) {
        if (caller->origin) {
            Function **pending = checked->tail;
            instantiate_body(checked, caller);
            pending_bodies(checked, *pending);
        }
        if (!caller->mir || (caller->generics.count && !caller->origin)) {
            continue;
        }
        for (const BasicBlock *b = caller->mir->blocks; b; b = b->next) {
            for (Instruction *i = b->first; i; i = i->next) {
                if (i->kind != ERASE_TYPE) {
                    continue;
                }
                Function **pending = checked->tail;
                const VTable *t = prepare_table(checked, caller, i);
                pending_bodies(checked, *pending);
                for (size_t k = first_method(checked); t && k < t->count; k++) {
                    request(checked, caller, t->methods[k], i);
                }
            }
            if (b->last->method_slot) {
                continue;
            }
            Function *callee = b->last->callee;
            if (callee && callee->trait) {
                b->last->method_slot = method_slot(callee);
                if (b->last->method_slot || lower_operator(checked, caller->mir, b->last)) {
                    continue;
                }
                Function **pending = checked->tail;
                b->last->contract = callee;
                callee = resolve_method(arena, callee);
                pending_bodies(checked, *pending);
                b->last->callee = callee;
            }
            request(checked, caller, callee, b->last);
        }
        Function **pending = checked->tail;
        const BasicBlock *added = finalize_mir(checked, caller);
        pending_bodies(checked, *pending);
        for (const BasicBlock *b = added; b; b = b->next) {
            if (!b->last->method_slot) {
                request(checked, caller, b->last->callee, b->last);
            }
        }
    }
}
