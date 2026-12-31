#include "instantiate.h"
#include "base/arena.h"
#include "check.h"
#include "sema/check/comptime.h"
#include "sema/hir/hir.h"
#include "sema/mir/constants.h"
#include "sema/mir/destructor.h"
#include "sema/mir/lower.h"
#include "sema/mir/lower_operator.h"
#include "sema/mir/mir.h"
#include "sema/mir/moves.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef struct {
    Arena *arena, *storage;
    Function *function;
    BasicBlock *blocks;
} Instance;

static const Projection *projected(const Instance *in, const Projection *field) {
    if (!field) {
        return NULL;
    }
    Projection *path = NEW(in->storage, Projection, 1);
    *path = *field;
    path->parent = projected(in, field->parent);
    path->container = substitute(in->arena, in->function->generics, field->container);
    if (field->kind == FIELD_PATH) {
        path->member = &record_of(path->container)->members[field->member->index];
    }
    return path;
}
static Operand argument(const Instance *in, Operand arg) {
    arg.type = substitute(in->arena, in->function->generics, arg.type);
    arg.field = projected(in, arg.field);
    if (arg.kind == PARAMETER_OPERAND) {
        const Argument *value = argument_for(in->function->generics, arg.source.parameter);
        assert(value);
        if (value->symbol) {
            arg.source.parameter = value->symbol;
        } else {
            arg.kind = value->text ? TEXT_OPERAND : PLAIN_OPERAND;
            arg.source.literal = value->text;
        }
        arg.value = value->bits;
    }
    return arg;
}
static Function *called(const Instance *in, Function *f) {
    if (!f || !f->origin || !abstract_arguments(f->generics)) {
        return f;
    }
    Generics args = substitute_arguments(in->arena, in->function->generics, f->generics);
    return function_instance(in->arena, f->origin, args);
}
// A generic body reads an associated constant through a place. Even a scalar
// needs an address when the parameters become concrete.
static void put_constant(const Instance *in, Instruction *i, Expr *at) {
    Function *f = in->function;
    Checker c = {.arena = in->arena,
                 .checked = f->module->scope->checked,
                 .function = f,
                 .module = f->module,
                 .syntax = f->module->syntax};
    const Function *from = at->named->function;
    Generics args = substitute_arguments(in->arena, f->generics, from->generics);
    Expr *value = constant_instance(&c, at->node, from->origin, args);
    if (!value->named || !value->named->value) {
        f->invalid = true;
        return;
    }
    *at = (Expr){.node = at->node, .kind = BORROW, .first = value, .type = at->type};
    i->data.constant = promote(c.checked, value);
}
static Instruction *instruction(const Instance *in, const Instruction *source) {
    Instruction *i = copy_instruction(in->storage, source);
    const bool constant =
        i->kind == ADDRESS && i->at && i->at->kind == GLOBAL && !i->at->named->value;
    if (i->at && (constant || depends_on_arguments(i->at->type))) {
        Expr *at = NEW(in->storage, Expr, 1);
        *at = *source->at;
        at->type = substitute(in->arena, in->function->generics, at->type);
        i->at = at;
        if (constant) {
            put_constant(in, i, at);
        }
    }
    i->field = projected(in, source->field);
    if (i->kind == INVOKE) {
        i->data.call->callee = called(in, source->data.call->callee);
    }
    if (source->args) {
        const size_t count = operand_count(source);
        i->args = NEW(in->storage, Operand, count);
        for (size_t j = 0; j < count; ++j) {
            i->args[j] = argument(in, source->args[j]);
        }
    }
    if (i->kind == DYNAMIC_LAYOUT) {
        measure_pointee(i);
    }
    if (i->kind == INVOKE && indirect_call(i)) {
        assert(i->at);
        assert(i->at->kind == CALL_FN);
        assert(i->args);
        const Type receiver = i->args[0].type;
        i->data.call->callee =
            reference(receiver) ? signature_of(*element_of(receiver)) : signature_of(receiver);
    }
    if (i->target) {
        i->target = &in->blocks[i->target->id];
    }
    if (i->kind == SWITCH) {
        i->data.branch->other = &in->blocks[i->data.branch->other->id];
        assert(!i->data.branch->more);
    }
    return i;
}

Mir *instance_mir(Arena *arena, Function *f, Arena *storage) {
    check_mir(f->module->scope->checked, f->origin);
    const Mir *template = f->origin->mir;
    Instance in = {.arena = arena,
                   .storage = storage,
                   .function = f,
                   .blocks = NEW(storage, BasicBlock, template->block_count)};
    Mir *mir = NEW(storage, Mir, 1);
    *mir = (Mir){.has_moves = template->has_moves, .is_checked = true};
    for (const Local *l = template->locals; l; l = l->next) {
        add_local(storage, mir, substitute(arena, f->generics, l->type), l->name);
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
// The calls that lead to an instance, the outermost first and each once, after `first` other notes.
static Note *call_chain(Arena *arena, const Function *f, size_t first, size_t *count) {
    size_t depth = 0;
    for (const Function *at = f; at && at->origin && at->caller; at = at->caller) {
        ++depth;
    }
    const Function **path = (const Function **)NEW(arena, const Function *, depth);
    Note *chain = NEW(arena, Note, first + depth);
    size_t length = 0;
    for (const Function *at = f; length < depth; at = at->caller) {
        path[length++] = at;
    }
    *count = first;
    while (depth) {
        const Function *at = path[--depth];
        const Source *file = &at->caller->module->syntax->file;
        const Span span = span_of(at->called_at);
        size_t i = first;
        while (i < *count && (chain[i].file != file || chain[i].span.start != span.start ||
                              chain[i].span.end != span.end)) {
            ++i;
        }
        if (i == *count) {
            chain[(*count)++] = (Note){
                .file = file,
                .span = span,
                .text = combine(arena, "an instance of `", at->origin->name, "` is made here")};
        }
    }
    return chain;
}
void refuse_instance(Arena *arena, const Function *caller, const char *name, const Function *last,
                     const Node *call, const char *reason) {
    Problem problem = {.span = span_of(call),
                       .text = combine(arena, "this call makes an instance of `", name, reason)};
    problem.more_notes = call_chain(arena, last, 0, &problem.note_count);
    diagnose(caller->module->syntax, problem);
}
void note_declaration(const Function *f, size_t first) {
    const Syntax *s = f->module->syntax;
    for (size_t i = first; !f->origin && i < s->problem_count; ++i) {
        s->problems[i].of_declaration = true;
    }
}
void note_instance(const Function *f, size_t first) {
    Syntax *s = f->module->syntax;
    if (first == s->problem_count) {
        return;
    }
    size_t count = 0;
    Note *chain = call_chain(s->arena, f->caller, 1, &count);
    chain[0] = (Note){.text = combine(s->arena, "found in the instance `", f->name, "`")};
    if (f->caller) {
        chain[0].file = &f->caller->module->syntax->file;
        chain[0].span = span_of(f->called_at);
    } else if (f->called_at && f->default_of) {
        chain[0].file = &f->default_of->module->syntax->file;
        chain[0].span = span_of(f->called_at);
    }
    for (size_t i = first; i < s->problem_count; ++i) {
        Problem *issue = &s->problems[i];
        if (issue->warning || issue->of_declaration) {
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
bool holds_too_large(const Mir *mir) {
    for (const Local *l = mir->locals; l; l = l->next) {
        if (oversized(l->type.nested) ||
            (l->type.kind == STRUCT_TYPE && record_of(l->type)->closure &&
             record_of(l->type)->captured_types > TYPE_NODES_MAX)) {
            return true;
        }
    }
    for (const BasicBlock *b = mir->blocks; b; b = b->next) {
        for (const Instruction *i = b->first; i; i = i->next) {
            if ((i->kind == QUERY_LAYOUT || i->kind == DYNAMIC_LAYOUT) &&
                oversized(i->args[0].type.nested)) {
                return true;
            }
        }
    }
    return false;
}
bool instantiate_body(Checked *checked, Function *f) {
    if (!f->mir && f->intrinsic == PTR_DROP) {
        drop_method(checked, f);
        return true;
    }
    if (!f->mir && f->trait) {
        const Lang lang = f->trait->lang;
        if ((lang == LI_SHOW && !f->origin->mir) || (lang >= LI_ADD && lang <= LI_ORD)) {
            operator_method_body(checked, f);
        }
    }
    if (!f->mir && f->origin->reflecting && !f->origin->invalid) {
        const size_t first = f->module->syntax->problem_count;
        check_body(checked, f);
        lower_body(checked, f, checked->program->arena);
        if (!f->caller || !f->caller->constant || !f->caller->origin ||
            f->module != f->caller->module) {
            note_instance(f, first);
        }
    } else if (!f->mir && f->origin->mir) {
        const bool first = !f->body;
        f->body = f->origin->body;
        f->mir = instance_mir(checked->program->arena, f, checked->program->arena);
        if (holds_too_large(f->mir)) {
            f->mir = NULL;
            f->invalid = true;
            return false;
        }
        if (first) {
            finish_body(checked, f);
        }
    }
    return true;
}
