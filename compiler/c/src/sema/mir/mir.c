#include "mir.h"
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>
#include <string.h>

size_t successor_count(const Instruction *end) {
    return end->kind == SWITCH ? end->data.branch->count + 1 : end->target ? 1 : 0;
}
BasicBlock *successor(const Instruction *end, size_t nth) {
    assert(nth < successor_count(end));
    if (end->kind != SWITCH) {
        return end->target;
    }
    const Switch *branch = end->data.branch;
    return nth < branch->count ? branch->cases[nth].target : branch->other;
}
Operand pointed_to(Arena *arena, Operand base) {
    assert(element_if_any(base.type));
    Projection *path = NEW(arena, Projection, 1);
    *path = (Projection){.kind = DEREF_PATH, .parent = base.field, .container = base.type};
    base.type = *element_of(base.type);
    base.field = path;
    base.moving = false;
    return base;
}

Operand project(Arena *arena, Operand base, const Member *field) {
    Projection *path = NEW(arena, Projection, 1);
    *path = (Projection){
        .kind = FIELD_PATH, .member = field, .container = base.type, .parent = base.field};
    base.type = field->type;
    base.field = path;
    base.moving = !copyable(field->type);
    return base;
}
size_t add_local(Arena *arena, Mir *m, Type type, const char *name) {
    Local *l = NEW(arena, Local, 1);
    *l = (Local){.type = type, .name = name, .slot = m->count++, .next = NULL};
    if (m->last) {
        m->last->next = l;
    } else {
        m->locals = l;
    }
    m->last = l;
    return l->slot;
}
void append_block(Mir *mir, BasicBlock *block) {
    block->id = mir->block_count++;
    block->next = NULL;
    if (mir->end) {
        mir->end->next = block;
    } else {
        mir->blocks = block;
    }
    mir->end = block;
}
void append_instruction(BasicBlock *block, Instruction *i) {
    i->next = NULL;
    if (block->last) {
        block->last->next = i;
    } else {
        block->first = i;
    }
    block->last = i;
}
// Whether a write to the place reads what a local holds: a part of the local itself is written with
// nothing of it read.
bool through_reference(const Projection *field) {
    for (; field; field = field->parent) {
        if (field->kind == DEREF_PATH) {
            return true;
        }
    }
    return false;
}
size_t stride_of(const Projection *field) {
    const Type sequence = field->container;
    return sequence.kind == STR_TYPE ? 1 : layout_of(*element_of(sequence)).size;
}
size_t field_start(const Expr *e) {
    return e->kind == VARIANT ? e->value.variant->start : 0;
}
size_t field_count(const Expr *e) {
    if (e->kind == VARIANT) {
        return e->value.variant->count;
    }
    const Type type = e->type;
    if (type.kind == UNIT) {
        return 0;
    }
    if (type.kind == ARRAY_TYPE) {
        return array_length(type);
    }
    if (type.kind == NEVER) {
        size_t count = 0;
        for (const Expr *field = e->first; field; field = field->next) {
            ++count;
        }
        return count;
    }
    assert(record_if_any(type));
    return record_of(type)->count;
}
size_t field_offset(Type type, size_t index) {
    return type.kind == ARRAY_TYPE ? index * layout_of(*element_of(type)).size
                                   : record_of(type)->members[index].offset;
}
size_t input_count(const Instruction *i) {
    switch (i->kind) {
    case ASSEMBLE:
        return field_count(i->at);
    case INVOKE:
        return i->data.call->arity;
    case INTRINSIC:
        return 1 + method_arity(i->at->value.operation.op);
    case OFFSET:
    case MAKE_SLICE:
        return 2;
    case FUNCTION_REF:
    case QUERY_LAYOUT:
        return 0;
    case CALCULATE:
        return i->data.op == V_NEG || i->data.op == V_NOT ? 1 : 2;
    case COPY:
    case REPEAT_VALUE:
    case DISCRIMINANT:
    case DYNAMIC_LAYOUT:
    case ADDRESS:
    case CAST:
    case LENGTH:
    case TO_SLICE:
    case UPCAST_TYPE:
    case ERASE_TYPE:
    case ASSERT_VALUE:
    case SWITCH:
        return 1;
    case LIVE:
    case DEAD:
    case DEINIT:
    case DESTROY:
    case GOTO:
    case RET:
        return 0;
    }
    return 0;
}
size_t operand_count(const Instruction *i) {
    // The drop and layout queries carry a type without reading a value.
    return i->kind == DESTROY || i->kind == QUERY_LAYOUT ? 1 : input_count(i);
}
Instruction *copy_instruction(Arena *arena, const Instruction *source) {
    Instruction *i = NEW(arena, Instruction, 1);
    *i = *source;
    if (i->kind == INVOKE) {
        i->data.call = NEW(arena, Invocation, 1);
        *i->data.call = *source->data.call;
    } else if (i->kind == SWITCH) {
        const Switch *of = source->data.branch;
        i->data.branch = NEW(arena, Switch, 1);
        *i->data.branch = *of;
        i->data.branch->cases = NEW(arena, SwitchCase, of->count);
        memcpy(i->data.branch->cases, of->cases, of->count * sizeof(SwitchCase));
    }
    return i;
}
Instruction *make_instruction(Arena *arena, BasicBlock *block, Instruction value) {
    Instruction *i = copy_instruction(arena, &value);
    // Constructors and calls assemble their variable-length argument lists in the arena.
    if (value.args && value.kind != ASSEMBLE && value.kind != INVOKE) {
        const size_t count = operand_count(i);
        i->args = NEW(arena, Operand, count);
        memcpy(i->args, value.args, count * sizeof(Operand));
    }
    append_instruction(block, i);
    return i;
}
Instruction *make_switch(Arena *arena, BasicBlock *block, Operand key, const SwitchCase *cases,
                         size_t count, BasicBlock *other) {
    assert(count);
    Switch branch = {.cases = NEW(arena, SwitchCase, count), .count = count, .other = other};
    memcpy(branch.cases, cases, count * sizeof(SwitchCase));
    return make_instruction(arena, block,
                            (Instruction){.kind = SWITCH, .args = &key, .data.branch = &branch});
}

Type written_type(const Instruction *i) {
    if (i->kind == INVOKE) {
        return i->data.call->callee->result;
    }
    if (i->kind == DISCRIMINANT) {
        return tag_type(record_if_any(i->args[0].type));
    }
    if (i->kind == LENGTH || i->kind == DYNAMIC_LAYOUT) {
        return primitive("usize");
    }
    if (i->kind == COPY) {
        return i->args[0].type;
    }
    if (i->kind == CALCULATE) {
        if (i->data.op >= V_EQ && i->data.op <= V_GE) {
            return primitive("bool");
        }
        return i->args[0].type;
    }
    return i->at->type;
}
const char *trap_message(Trap trap) {
    static const char *const messages[] = {[INDEX_BOUNDS] = "index out of bounds",
                                           [ALLOC_FAILED] = "memory allocation failed",
                                           [UNIMPLEMENTED] = "not implemented",
                                           [REACHED_UNREACHABLE] = "reached unreachable code",
                                           [ASSERT_FAILED] = "assertion failed",
                                           [FINISH_PANIC] = "",
                                           [SLICE_BOUNDS] = "slice bounds out of range",
                                           [CHAR_EDGE] = "not at a character's edge",
                                           [OVERFLOW] = "integer overflow",
                                           [ZERO_DIVISION] = "division by zero",
                                           [NOT_CHAR] = "number is not a character",
                                           [STACK_FULL] = "the interpreter's stack is full: 8 MiB"};
    return messages[trap];
}

void write_location(Buffer *out, const Function *f, const Expr *at) {
    const Source *file = &f->module->syntax->file;
    const size_t offset = at->node->first->span.start;
    size_t line = 0;
    while (line + 1 < file->count && file->lines[line + 1] <= offset) {
        line++;
    }
    size_t col = 1;
    for (size_t i = file->lines[line]; i < offset; col++) {
        (void)scalar(file->text.data, &i);
    }
    if (f->package->role != ROLE_BUILT || f->module->scope->checked->built != 1) {
        write_string(out, f->package->manifest.name);
        write_string(out, "/");
    }
    write_string(out, "src/");
    write_string(out, f->module->name);
    write_string(out, ".hype:");
    decimal(out, line + 1);
    write_string(out, ":");
    decimal(out, col);
}
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap) {
    if (trap == FINISH_PANIC) {
        write_string(out, "\n");
        return;
    }
    write_location(out, f, at);
    write_string(out, trap == STACK_FULL ? ": error: " : ": panic: ");
    write_string(out, trap_message(trap));
    write_string(out, "\n");
}

void measure_pointee(Instruction *i) {
    assert(element_if_any(i->args[0].type));
    const Type pointee = *element_of(i->args[0].type);
    if (unsized(pointee)) {
        i->kind = DYNAMIC_LAYOUT;
    } else {
        i->kind = QUERY_LAYOUT;
        i->args[0] = (Operand){.type = pointee, .slot = SIZE_MAX};
    }
}

LayoutQuery value_layout(const Instruction *i) {
    const Type arg = i->args[0].type;
    const Type value = arg.kind == FUNCTION_TYPE ? arg : *element_of(arg);
    if (value.kind == DYN_TYPE || value.kind == FUNCTION_TYPE) {
        return (LayoutQuery){.kind = TABLE_LAYOUT};
    }
    const bool size = i->data.constant == TABLE_SIZE;
    const Layout layout = layout_of(value.kind == SLICE_TYPE ? *element_of(value) : value);
    if (size && (value.kind == STR_TYPE || value.kind == SLICE_TYPE)) {
        return (LayoutQuery){.kind = SLICE_SIZE, .bytes = value.kind == STR_TYPE ? 1 : layout.size};
    }
    return (LayoutQuery){.kind = FIXED_LAYOUT, .bytes = size ? layout.size : layout.alignment};
}

size_t layout_value(const Instruction *i) {
    const Layout layout = layout_of(i->args[0].type);
    return i->data.constant == TABLE_SIZE ? layout.size : layout.alignment;
}
