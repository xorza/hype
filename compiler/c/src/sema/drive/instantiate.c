#include "instantiate.h"
#include "base/arena.h"
#include "check.h"
#include "finalize.h"
#include "sema/check/comptime.h"
#include "sema/hir/hir.h"
#include "sema/mir/constants.h"
#include "sema/mir/destructor.h"
#include "sema/mir/lower.h"
#include "sema/mir/lower_operator.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/notes.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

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
        path->step.member = &record_of(path->container)->members[field->step.member->index];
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
            arg.source.text = value->text;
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
static void put_constant(const Instance *in, Instruction *i) {
    const Expr *of = i->data.address.of;
    Function *f = in->function;
    Checker c = {.arena = in->arena,
                 .checked = f->module->scope->checked,
                 .function = f,
                 .module = f->module,
                 .syntax = f->module->syntax};
    const Function *from = of->named->function;
    Generics args = substitute_arguments(in->arena, f->generics, from->generics);
    Expr *value = constant_instance(&c, of->node, from->origin, args);
    if (!value->named || !value->named->value) {
        f->invalid = true;
        return;
    }
    i->data.address.of = value;
    i->data.address.start = promote(c.checked, value);
}
static const Type *substituted(const Instance *in, const Type *type) {
    Type *own = NEW(in->storage, Type, 1);
    *own = substitute(in->arena, in->function->generics, *type);
    return own;
}
static Instruction *instruction(const Instance *in, const Instruction *source) {
    Instruction *i = NEW(in->storage, Instruction, 1);
    *i = *source;
    i->type = substitute(in->arena, in->function->generics, source->type);
    i->field = projected(in, source->field);
    if (source->arg_count) {
        i->args = NEW(in->storage, Operand, source->arg_count);
        for (size_t j = 0; j < source->arg_count; ++j) {
            i->args[j] = argument(in, source->args[j]);
        }
    }
    if (i->kind == ADDRESS) {
        const Expr *of = i->data.address.of;
        if (of && of->kind == GLOBAL && !of->named->value) {
            put_constant(in, i);
        }
    } else if (i->kind == DYNAMIC_LAYOUT) {
        measure_pointee(i);
    } else if (i->kind == QUERY_LAYOUT) {
        i->data.measured.of = substituted(in, source->data.measured.of);
    } else if (i->kind == INTRINSIC && i->data.builtin.op == FITS) {
        i->data.builtin.target = substituted(in, source->data.builtin.target);
    } else if (i->kind == SHADER_REF) {
        i->data.function = called(in, source->data.function);
    } else if (i->kind == INVOKE && i->data.call.kind == CALL_DIRECT) {
        i->data.call.callee = called(in, source->data.call.callee);
    } else if (i->kind == INVOKE) {
        assert(call_by_value(i));
        const Type receiver = i->args[0].type;
        i->data.call.callee =
            reference(receiver) ? signature_of(*element_of(receiver)) : signature_of(receiver);
    }
    if (i->target) {
        i->target = &in->blocks[i->target->id];
    }
    if (i->kind == SWITCH) {
        Switch *branch = &i->data.branch;
        branch->other = &in->blocks[branch->other->id];
        branch->cases = NEW(in->storage, SwitchCase, branch->count);
        for (size_t j = 0; j < branch->count; ++j) {
            const SwitchCase of = source->data.branch.cases[j];
            branch->cases[j] =
                (SwitchCase){.value = of.value, .target = &in->blocks[of.target->id]};
        }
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
void refuse_instance(Arena *arena, const Function *caller, const char *name, const Function *last,
                     const Node *call, const char *reason) {
    Problem problem = {.span = span_of(call),
                       .text = COMBINE(arena, "this call makes an instance of `", name, reason)};
    problem.notes = call_chain(arena, last, 0, &problem.note_count);
    diagnose(caller->module->syntax, problem);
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
            if ((i->kind == QUERY_LAYOUT && oversized(i->data.measured.of->nested)) ||
                (i->kind == DYNAMIC_LAYOUT && oversized(i->args[0].type.nested))) {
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
        if (lang >= LI_ADD && lang <= LI_ORD) {
            operator_method_body(checked, f);
        }
    }
    if (!f->mir && f->origin->reflecting && !f->origin->invalid) {
        const size_t first = f->module->syntax->problems.count;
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
